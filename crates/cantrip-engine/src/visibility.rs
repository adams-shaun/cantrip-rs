//! What a seat may see (CR 400.2, 401.2, 402.3, 406.3, 708.5): the one rule the host's views and the AI's observations
//! both follow, so neither can see more than the other.
//!
//! A seat sees the zones it may look into, every spell and ability on the stack, the hidden cards a reveal in effect shows
//! everyone (what a cost on the stack revealed: behold, splice; a miracle card), and what is being shown to it right now
//! (`extra`: a reveal, a look, the objects its own outstanding request names). A face-down object's face goes to its
//! controller on the battlefield and to those who saw it go there in exile. While the asked player is part way through
//! announcing or paying, the log past the frame's start can still be cut back; it is theirs alone until then
//! (`deferred`). A resolution waiting on a question holds back only what an action under way within it could still cut
//! back (`publishable`).

use std::collections::HashSet;

use crate::*;

/// The viewer who is no player: the public, as an in-person table's shared board shows the game (docs/in-person.md). It
/// sees what every player may see and nothing any one of them alone may: it sees as no player (`GameState::sees_as` is
/// false for it), so it looks into no hand and no library, and a run in progress is never its to see (`deferred`). No
/// per-player structure is ever indexed by it: a seat's handles, events and views are kept by seat, and the public's
/// beside them.
pub const PUBLIC: PlayerId = PlayerId(u8::MAX);

/// The key an ability on the stack has in a handle space: abilities are no objects of the engine, but a client points
/// at one (to target it, to order it), so each is named by the serial it was put on the stack with.
pub fn ability_key(serial: u32) -> ObjectId {
    ObjectId(0x8000_0000 | serial)
}

pub fn is_ability_key(id: ObjectId) -> bool {
    id.0 & 0x8000_0000 != 0
}

/// Whether `viewer` may look into a zone: a hand is its player's, and the player controlling them (CR 724.4).
pub fn looks_into(state: &GameState, viewer: PlayerId, zone: Zone) -> bool {
    looks_into_as(viewer, zone, |p| state.sees_as(viewer, p))
}

/// `looks_into`, with whether `viewer` sees what a player sees given (`sees_as`): as it was when something happened, for
/// what a seat learnt then (`GameState::sees_as` is now).
pub fn looks_into_as(viewer: PlayerId, zone: Zone, sees_as: impl Fn(PlayerId) -> bool) -> bool {
    match zone.kind() {
        ZoneKind::Hand => sees_as(zone.player),
        // A player may look at their own sideboard at any time (CR 400.11a; North Wind Avatar's ruling); nobody else may,
        // not even the player controlling them: it is outside the game (CR 724.4).
        ZoneKind::Sideboard => zone.player == viewer,
        ZoneKind::Library | ZoneKind::Gone => false,
        _ => true,
    }
}

/// Whether `viewer` sees the cards in a zone now: one it may look into (`looks_into`), or a hand a rule reveals to every player
/// for as long as it applies (CR 701.20a, 400.2: Revelation, `Game::revealed_hands`). What a view shows of the zone's
/// contents, and whether a card arriving there is told by name.
pub fn sees_into(game: &Game, viewer: PlayerId, zone: Zone) -> bool {
    looks_into(&game.state, viewer, zone) || (zone.is(ZoneKind::Hand) && game.revealed_hands() & (1 << zone.player.0) != 0)
}

/// One entry of the stack as a viewer sees it.
#[derive(Clone, Copy, Debug)]
pub enum StackEntry {
    /// A spell (its object), and the item announced for it once it is paid for.
    Spell { id: ObjectId, item: Option<StackItem> },
    /// An activated or triggered ability, named by its serial.
    Ability { item: StackItem },
}

impl StackEntry {
    /// What a handle space keys it by.
    pub fn key(&self) -> ObjectId {
        match self {
            StackEntry::Spell { id, .. } => *id,
            StackEntry::Ability { item } => ability_key(item.serial),
        }
    }
}

/// The stack as the rules have it, bottom first: its items, then a spell still being announced (on the stack by its
/// zone, with no item yet).
pub fn stack_entries(state: &GameState) -> Vec<StackEntry> {
    let mut out: Vec<StackEntry> = Vec::new();
    for item in &state.stack {
        match item.kind {
            StackKind::Spell => out.push(StackEntry::Spell { id: item.object, item: Some(*item) }),
            _ => out.push(StackEntry::Ability { item: *item }),
        }
    }
    for &id in state.zone(Zone::STACK) {
        if !out.iter().any(|e| matches!(e, StackEntry::Spell { id: s, .. } if *s == id)) {
            out.push(StackEntry::Spell { id, item: None });
        }
    }
    out
}

/// Every object this viewer can observe: the contents of the zones they may look into, every spell and ability on the
/// stack, the hidden cards a reveal in effect shows everyone (`Game::revealed_in_hidden_zones`), and what is being shown
/// to them right now (`extra`).
pub fn observable(game: &Game, viewer: PlayerId, extra: &HashSet<ObjectId>) -> HashSet<ObjectId> {
    let s = &game.state;
    let mut visible = HashSet::new();
    let hands = game.revealed_hands();
    for p in s.seats() {
        if p == viewer {
            visible.extend(s.zone(Zone::sideboard(p)).iter().copied());
        }
        // A companion revealed before the game is shown to everyone while it stays outside the game (CR 103.2b).
        visible.extend(revealed_companion(s, p));
        if hands & (1 << p.0) != 0 {
            visible.extend(s.zone(Zone::hand(p)).iter().copied());
        }
        if s.sees_as(viewer, p) {
            visible.extend(s.zone(Zone::hand(p)).iter().copied());
            // "You may look at the top card of your library any time" (CR 401.2): its player sees it while a permanent says
            // so, and so does the player controlling them (CR 724.4).
            if game.may_look_at_library_top(p)
                && let Some(top) = game.visible_library_top(p)
            {
                visible.insert(top);
            }
        }
        visible.extend(s.zone(Zone::graveyard(p)).iter().copied());
        visible.extend(s.zone(Zone::exile(p)).iter().copied());
    }
    visible.extend(s.battlefield().iter().copied());
    visible.extend(s.zone(Zone::PHASED_OUT).iter().copied());
    visible.extend(s.zone(Zone::COMMAND).iter().copied());
    // The cards of hands a rule keeps public one by one, beside the whole hands above (Firestorm Phoenix's "that card").
    visible.extend(game.revealed_hand_cards());
    visible.extend(stack_entries(s).iter().map(StackEntry::key));
    // A card in a hand or a library while a reveal of it is in effect: what the cost or announcement of a spell or ability
    // on the stack revealed, a miracle card (CR 701.20a). The card an ability was activated from there is shown by the
    // activation's reveal event alone (CR 602.2a, RX-7), not while the ability waits.
    visible.extend(game.revealed_in_hidden_zones());
    for &id in extra {
        if !is_ability_key(id) && (id.index() < s.objects.len()) && live(s, id) {
            visible.insert(id);
        }
    }
    visible
}

/// Whether `viewer` may see what a face-down object really is (CR 708.5, 406.3): its controller on the battlefield or on
/// the stack (a face-down spell, CR 708.4), those who saw it go there anywhere else, a player a rule lets look at it on the
/// battlefield (`Game::may_look_at_face_down`) - and the player controlling any of them (CR 724.4). True of an object that is
/// face up. Every seat once the game is over, which reveals every face-down permanent and spell (CR 708.9, `ops::end_game`);
/// one revealed as its owner left the game was seen by every seat as it ceased to exist (`ops::leave_game`).
///
/// The public (`PUBLIC`) knows a face-down permanent or spell only once the game is over, and a face-down card elsewhere
/// only when every player still in the game saw it (CR 406.3): what no player is hiding.
pub fn knows_face(game: &Game, viewer: PlayerId, id: ObjectId) -> bool {
    let state = &game.state;
    if viewer == PUBLIC {
        let obj = state.obj(id);
        if !obj.face_down {
            return true;
        }
        if obj.zone.is(ZoneKind::Battlefield) || obj.zone.is(ZoneKind::PhasedOut) || obj.zone.is(ZoneKind::Stack) {
            return state.is_over();
        }
        return state.apnap().all(|p| obj.seen_by & (1 << p.0) != 0);
    }
    // Beside what the rules let every player see of their own, a rule may let a player look at others' face-down permanents
    // (CR 708.5: Found Footage, Lumbering Laundry), and the player controlling them sees it too (CR 724.4). Only while the
    // rule applies: it shows the face now, it doesn't reveal it, so nothing of it is remembered once the rule is gone.
    knows_face_as(state, id, |p| state.sees_as(viewer, p)) || state.seats().any(|p| state.sees_as(viewer, p) && game.may_look_at_face_down(p, id))
}

/// `knows_face`, with whether the viewer sees what a player sees given (`sees_as`), as `looks_into_as` has it.
pub fn knows_face_as(state: &GameState, id: ObjectId, sees_as: impl Fn(PlayerId) -> bool) -> bool {
    let obj = state.obj(id);
    if !obj.face_down {
        return true;
    }
    if obj.zone.is(ZoneKind::Battlefield) || obj.zone.is(ZoneKind::PhasedOut) || obj.zone.is(ZoneKind::Stack) {
        state.is_over() || sees_as(obj.controller)
    } else {
        state.seats().any(|p| obj.seen_by & (1 << p.0) != 0 && sees_as(p))
    }
}

/// The objects a request names, which its player must be able to see for as long as it is outstanding: a library being
/// searched, the cards looked at, an opponent's hand taken from. They are shown to that seat alone.
pub fn request_objects(request: &Request) -> HashSet<ObjectId> {
    let mut out = HashSet::new();
    request.kind.objects(&mut |id| {
        out.insert(id);
    });
    out
}

/// The log up to where it is told while a frame waits on an answer. A resolution's (CR 608.2) up to where it can no longer be
/// cut back (`Frame::log_kept`): what it did before its question is the game's whatever is answered, but for an action still
/// under way within it that may yet be given up or taken back (a cast or a payment the effect makes, CR 734.1), so the cards
/// a player draws while it waits on them reach every seat that may see them - a hand Revelation reveals (CR 701.20a, 400.2).
/// Any other frame's up to its start, told once it is done: an action being announced and paid for (CR 601.2), which may
/// be given up whole, and the turn's own procedures (the opening's mulligans, a step's turn-based actions, putting triggers
/// on the stack), whose clients are told each as one. All of it once the game is over, whatever frame was left waiting:
/// nothing is answered again, and what ended it (the reveals of CR 708.9 among it) reaches every seat.
pub fn publishable(game: &Game) -> usize {
    let len = game.log.len();
    if game.is_over() {
        return len;
    }
    match game.state.agenda.last() {
        Some(frame) if frame.pending.is_some() => match frame.kind {
            FrameKind::Resolve { .. } => (frame.log_kept as usize).min(len),
            _ => (frame.log_mark as usize).min(len),
        },
        _ => len,
    }
}

/// Whether what `seat` sees must wait: another player is part way through a run (announcing, paying) whose log can
/// still be cut back, so that seat keeps what it was last shown. The run is seen by the player asked and by the player
/// answering for them (CR 724.5).
pub fn deferred(game: &Game, seat: PlayerId) -> bool {
    publishable(game) < game.log.len() && !game.is_over() && game.pending().is_some_and(|r| !game.state.sees_as(seat, r.player))
}

/// The seat that answers `request`: the player it is asked of, or the player controlling them (CR 724.5).
pub fn answering(game: &Game, request: &Request) -> PlayerId {
    game.state.player_controller(request.player)
}
