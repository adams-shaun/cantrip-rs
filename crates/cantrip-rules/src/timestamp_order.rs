//! The order of the timestamps that several objects receive at one time (CR 613.7m): entering a zone together, created together,
//! becoming attached, transforming or being turned face up together. "Objects controlled by the active player (or owned by
//! the active player, if they have no controller) have an earlier relative timestamp in the order of that player's choice,
//! followed by each other player in turn order."
//!
//! Every such set comes through `chosen`: turn order is the core's, whatever order the objects are listed in, and the
//! player's own order is asked only where it could ever be told from another. Nothing of the rules reads the order of two
//! timestamps but the layers (CR 613.7), the newest maximum hand size (CR 613.11) and the newest of a player's Roles on one
//! permanent (CR 704.5z). The timestamps of one set are handed out with none between them, so every other effect is older
//! than the whole set or newer than the whole set, and two objects of it can be told apart only where:
//!
//! - **their own effects meet and don't commute** (`Footprint::against`): the same layer, on one object, one of them not a mere
//!   addition. Effects that each add - abilities in layer 6, +N/+N in 7c, subtypes given to lands - come out the same in
//!   either order, and applying one changes nothing that decides when another effect applies, so long as
//! - **nothing reads what they add in that layer** (`Footprint::reads`): an effect older than both ("creatures with flying
//!   have ...") can come to depend on them (CR 613.8a) and be held back until one has applied. One newer than both applies
//!   after them in either order. So the question is asked while such an effect is in force or enters with them.
//! - **they keep the timestamp and become something else**: a permanent that becomes a copy (CR 707.4), one mutated onto (CR
//!   702.140e), one an older static ability gives an ability (CR 613.7a, the later of the two timestamps). Anything else that
//!   comes later - a counter (CR 613.7c), an attachment moved (613.7e), a face turned (613.7f-g), an effect of a spell (613.7b) -
//!   has a timestamp of its own or gives a new one. So while the game holds a card that can make a permanent such a copy, or
//!   merge with it, what the permanent could become is judged with what it is.
//!
//! Two that are the same but for which object they are (two tokens of one kind) are never told apart: their effects are the
//! same effect twice running.

use crate::{Cx, R};
use cantrip_api::footprint::{Acts, Becoming, Footprint};
use cantrip_api::{Answer, Cause, CardId, CardTable, CounterKind, Count, EffectKind, Entering, NewTimestamp, Obj, ObjectId, PlayerId, Purpose, RequestKind, Selection, ZoneKind};

/// What the player is asked, in words for what is happening (`Selection::called`): the first, then each next one.
#[derive(Clone, Copy)]
struct Words {
    first: &'static str,
    next: &'static str,
}

const ENTER: Words = Words {
    first: "permanent to enter first (where their effects conflict, the last one wins)",
    next: "permanent to enter next (where their effects conflict, the last one wins)",
};
const ARRIVE: Words = Words {
    first: "permanent or card to arrive first (where their effects conflict, the last one wins)",
    next: "permanent or card to arrive next (where their effects conflict, the last one wins)",
};
const ATTACH: Words = Words {
    first: "permanent to attach first (where their effects conflict, the last one wins)",
    next: "permanent to attach next (where their effects conflict, the last one wins)",
};
const TURN: Words = Words {
    first: "permanent to turn over first (where their effects conflict, the last one wins)",
    next: "permanent to turn over next (where their effects conflict, the last one wins)",
};

/// An object about to receive a timestamp with others.
#[derive(Clone, Copy)]
pub(crate) struct Receiving {
    pub object: ObjectId,
    /// Its controller, or its owner where it has none.
    pub player: PlayerId,
    does: Footprint,
    /// What the abilities it gives others do.
    lends: Footprint,
    /// What it is attached to, where that says what its effects act on.
    host: Option<ObjectId>,
    /// "This land becomes a copy of ...".
    changes_itself: bool,
    face_down: bool,
    /// What tells it from another of the set but which object it is: its row as it will be, and how it enters.
    row: Obj,
    entering: Option<Entering>,
    /// Its place in no one's choice: a card put where the order of timestamps means nothing (a hand, a library).
    idle: bool,
}

impl Receiving {
    /// The permanent `entering` makes.
    pub fn entering(cx: &Cx, entering: &Entering) -> Receiving {
        let mut row = *cx.s().obj(entering.object);
        // What turned it face down is on the object it still is, not among what it enters with (`ops::arrive`).
        let face_down = crate::ops::turned_face_down(cx, &row).is_some();
        row.copy = entering.copy;
        row.transformed = entering.transformed;
        // Only what a bestowed spell becomes is bestowed (CR 702.103b, 400.7).
        row.bestowed &= cantrip_api::enters_as_spell(cx.s(), entering.object);
        let mut one = Receiving::of(cx, entering.object, entering.controller, row, entering.attach, face_down);
        one.entering = Some(Entering { object: ObjectId::NONE, ..*entering });
        // The keyword counters it enters with have its timestamp (CR 613.7c), and hone counters act on what it is attached to
        // (CR 122.1j).
        if CounterKind::KEYWORDS.iter().any(|&kind| entering.counters[kind as usize] > 0) {
            one.does.own = one.does.own.with(Acts::GIVE);
        }
        if entering.counters[CounterKind::Hone as usize] > 0 {
            one.does.host = one.does.host.with(Acts::GIVE).with(Acts::CHANGE_PT);
        }
        one
    }

    /// The card `object` put into `zone`, its owner's: what its static abilities do that function there (CR 113.6b).
    pub fn put(cx: &Cx, object: ObjectId, zone: ZoneKind) -> Receiving {
        let row = *cx.s().obj(object);
        let cards = cx.cards();
        let mut one = Receiving::blank(object, row.owner, row);
        one.idle = !(matches!(zone, ZoneKind::Graveyard | ZoneKind::Exile | ZoneKind::Command) && cards.statics[row.card.0 as usize]);
        if !one.idle {
            one.does = Footprint::of_card(cards.get(row.card), zone);
        }
        one
    }

    fn blank(object: ObjectId, player: PlayerId, row: Obj) -> Receiving {
        Receiving { object, player, does: Footprint::NONE, lends: Footprint::NONE, host: None, changes_itself: false, face_down: false, row, entering: None, idle: false }
    }

    fn of(cx: &Cx, object: ObjectId, player: PlayerId, row: Obj, host: Option<ObjectId>, face_down: bool) -> Receiving {
        let cards = cx.cards();
        let mut one = Receiving::blank(object, player, row);
        one.host = host;
        one.face_down = face_down;
        // A face-down permanent has no static ability, and turned face up it has a new timestamp (CR 708.2a, 613.7f).
        if !face_down {
            for text in cards.texts(cx.s(), &row) {
                one.does = one.does.union(footprint(cards, text));
                one.lends = one.lends.union(cards.lent[text.0 as usize]);
                one.changes_itself |= cards.becoming[text.0 as usize].itself;
            }
            // A Room's doors are unlocked later, and it keeps its timestamp (CR 709.5).
            if let Some((left, right)) = cards.halves[cards.current(&row).0 as usize] {
                one.does = one.does.union(footprint(cards, left)).union(footprint(cards, right));
            }
        }
        one
    }
}

fn footprint(cards: &CardTable, card: CardId) -> Footprint {
    cards.footprints[card.0 as usize]
}

/// What the rest of the game adds to the judgment (the module's text): what a permanent could become, and what reads.
struct Around {
    /// What any permanent could come to do with the timestamp it has.
    gained: Footprint,
    /// What one that becomes a copy of something could come to do.
    copied: Footprint,
    /// Whether something could make any permanent such a copy, not only the one that says it of itself.
    others: bool,
    read: Acts,
}

fn around(cx: &Cx, receiving: &[Receiving]) -> Around {
    let (s, cards) = (cx.s(), cx.cards());
    let mut around = Around { gained: Footprint::NONE, copied: Footprint::NONE, others: false, read: Acts::NONE };
    let mut becoming = Becoming::default();
    let mut lent = Footprint::NONE;
    // Every object the game has had keeps its row, and nothing enters a game but from its players' cards and what they create.
    for o in &s.objects {
        for card in [o.card, cards.current(o)] {
            let one = cards.becoming[card.0 as usize];
            becoming.itself |= one.itself;
            becoming.others |= one.others;
            becoming.quotes |= one.quotes;
            let does = cards.footprints_of_whole[card.0 as usize];
            around.copied = around.copied.union(does);
            lent = lent.union(cards.lent[card.0 as usize]);
            if one.merges {
                becoming.merges = true;
                around.gained = around.gained.union(does);
            }
            if o.card == cards.current(o) {
                break;
            }
        }
    }
    if becoming.quotes {
        around.copied = Footprint::ALL;
    }
    around.others = becoming.others;
    // Something older can become what reads them, or what gives them abilities.
    if becoming.itself || becoming.others || becoming.merges {
        around.read = around.copied.reads;
        around.gained = around.gained.union(lent);
    }
    // A permanent phased out comes back with the timestamp it had (CR 702.26).
    for &id in s.battlefield().iter().chain(s.zone(cantrip_api::Zone::PHASED_OUT)).chain(s.zone(cantrip_api::Zone::COMMAND)) {
        for text in cards.texts(s, s.obj(id)) {
            around.read = around.read.with(footprint(cards, text).reads);
            around.gained = around.gained.union(cards.lent[text.0 as usize]);
        }
    }
    // An ability a spell or ability gave has the later of its holder's timestamp and its own (CR 613.7a), wherever what gave it is
    // by now.
    for effect in &s.effects {
        if let EffectKind::AddAbility(ability) = effect.kind {
            around.gained = around.gained.union(cards.lent[ability.card.0 as usize]);
        }
        // A static ability's effect that outlasts what had it (CR 611.3a: Titania's Song) keeps that one's timestamp.
        if let Some(st) = crate::layers::outlasting(cards, effect) {
            around.read = around.read.with(Footprint::of_static(st, "").reads);
        }
    }
    // Static abilities that function elsewhere (CR 113.6b).
    for player in s.seats() {
        for zone in [cantrip_api::Zone::graveyard(player), cantrip_api::Zone::exile(player), cantrip_api::Zone::COMMAND] {
            for card in s.zone(zone).iter().map(|&id| s.obj(id).card).filter(|card| cards.statics[card.0 as usize]) {
                around.read = around.read.with(Footprint::of_card(cards.get(card), zone.kind()).reads);
            }
        }
    }
    for one in receiving {
        around.read = around.read.with(one.does.reads);
        around.gained = around.gained.union(one.lends);
    }
    around
}

/// Whether `a` and `b` are the same but for which object each is.
fn alike(a: &Receiving, b: &Receiving) -> bool {
    let (x, mut y) = (a.row, b.row);
    y.timestamp = x.timestamp;
    y.granting_since = x.granting_since;
    y.controlled_since = x.controlled_since;
    y.spent = x.spent;
    y.zone = x.zone;
    a.player == b.player && a.host == b.host && a.entering == b.entering && x == y
}

/// The places of `receiving` in the order their timestamps have (CR 613.7m), earliest first: the active player's first, then each
/// other player's in turn order, and each player's in the order they choose - as listed unless it could matter (the
/// module's text). Asked as the event is worked out, before it happens, after everything else asked for it: a player who
/// concedes here leaves before it (`Cx::one_event`).
pub(crate) fn chosen(cx: &mut Cx, receiving: &[Receiving]) -> R<Vec<usize>> {
    chosen_in(cx, receiving, if receiving.iter().all(|r| r.idle || r.entering.is_some()) { ENTER } else { ARRIVE })
}

fn chosen_in(cx: &mut Cx, receiving: &[Receiving], words: Words) -> R<Vec<usize>> {
    if receiving.len() < 2 {
        return Ok((0..receiving.len()).collect());
    }
    let players: Vec<PlayerId> = cx.s().apnap().collect();
    let seat = |p: PlayerId| players.iter().position(|&q| q == p).unwrap_or(players.len());
    let mut order: Vec<usize> = (0..receiving.len()).collect();
    order.sort_by_key(|&i| seat(receiving[i].player));
    // The rest of the game is looked at once, and only where a player has two that could be told apart.
    let mut rest: Option<Around> = None;
    for player in players {
        let start = order.iter().position(|&i| receiving[i].player == player);
        let Some(start) = start else { continue };
        let mine: Vec<usize> = order[start..].iter().copied().take_while(|&i| receiving[i].player == player).collect();
        let Some(&one) = mine.iter().find(|&&i| !receiving[i].idle) else { continue };
        if mine.iter().all(|&i| receiving[i].idle || alike(&receiving[one], &receiving[i])) {
            continue;
        }
        let around = rest.get_or_insert_with(|| around(cx, receiving));
        let does: Vec<Footprint> = mine
            .iter()
            .map(|&i| {
                let r = &receiving[i];
                // Not a permanent, it is what its card says there and nothing else.
                if r.entering.is_none() && !r.row.zone.is(ZoneKind::Battlefield) {
                    return r.does;
                }
                let mut could = r.does.union(around.gained);
                // Face down it has none of what it copies (CR 613.2b, 708.2), and turned face up it has a new timestamp (613.7f).
                if (r.changes_itself || around.others) && !r.face_down {
                    could = could.union(around.copied);
                }
                // What becomes an Aura or an Equipment acts on nothing until it is attached, which gives it a new timestamp. What is
                // attached already and becomes another keeps the one it has ("each Equipment token you control becomes a copy ...").
                if r.host.is_none() {
                    could.host = Acts::NONE;
                }
                could
            })
            .collect();
        let read = around.read;
        let apart = |a: usize, b: usize| {
            let (x, y) = (&receiving[mine[a]], &receiving[mine[b]]);
            !x.idle && !y.idle && does[a].against(&does[b], x.host.is_some() && x.host == y.host, read) && !alike(x, y)
        };
        // Those that could be told from another, by place in `mine`: they share out the places they hold between them.
        let matter = |left: &[usize]| left.iter().copied().filter(|&a| left.iter().any(|&b| a != b && apart(a, b))).collect::<Vec<usize>>();
        let places = matter(&(0..mine.len()).collect::<Vec<_>>());
        let (mut left, mut placed) = (places.clone(), Vec::with_capacity(places.len()));
        loop {
            let offered = matter(&left);
            if offered.is_empty() {
                break;
            }
            let Some(first) = ask(cx, player, offered.iter().map(|&a| receiving[mine[a]].object).collect(), if placed.is_empty() { words.first } else { words.next })? else { break };
            let Some(&first) = offered.iter().find(|&&a| receiving[mine[a]].object == first) else { break };
            left.retain(|&a| a != first);
            placed.push(first);
        }
        placed.extend(left);
        for (&place, &a) in places.iter().zip(&placed) {
            order[start + place] = mine[a];
        }
    }
    Ok(order)
}

/// The one of `offered` that `player` has first; none where the player has left the game, and no one chooses.
fn ask(cx: &mut Cx, player: PlayerId, offered: Vec<ObjectId>, words: &'static str) -> R<Option<ObjectId>> {
    let source = match cx.cause() {
        Cause::Spell(spell) => spell,
        Cause::Ability { source, .. } => source,
        _ => offered[0],
    };
    let rule = Box::new(Selection::new(Count::Exactly(1)).called(words).by_rule());
    Ok(match cx.ask_rule(player, RequestKind::ChooseCards { source, purpose: Purpose::Choose, cards: offered, rule })? {
        Some(Answer::Cards(cards)) => cards.first().copied(),
        _ => None,
    })
}

/// `chosen` for permanents on the battlefield about to receive a new timestamp together (CR 613.7e-g): `objects` in the order
/// they are to be attached or turned over, one after another. One that won't be is not asked about, and keeps its place.
pub(crate) fn on_the_battlefield(cx: &mut Cx, objects: &[ObjectId], gaining: NewTimestamp) -> R<Vec<ObjectId>> {
    if objects.len() < 2 {
        return Ok(objects.to_vec());
    }
    let receiving: Vec<Receiving> = objects
        .iter()
        .map(|&id| {
            let mut row = *cx.s().obj(id);
            let player = row.controller;
            let (gets_one, host) = match gaining {
                NewTimestamp::Attached(host) => (crate::ops::attachable(cx, id, host), Some(host)),
                NewTimestamp::Transformed => {
                    row.transformed = !row.transformed;
                    (true, row.attached_to)
                }
                NewTimestamp::TurnedFaceUp => {
                    row.face_down = false;
                    row.marks.face_down_as = None;
                    (true, row.attached_to)
                }
            };
            let mut one = Receiving::of(cx, id, player, row, host, row.face_down);
            // What an effect did to it tells it apart from another. Its keyword counters keep their own timestamps (CR 613.7c).
            if cx.s().effects.iter().any(|e| e.affected == id) {
                one.row.timestamp = id.0;
            }
            one.idle = !gets_one;
            one
        })
        .collect();
    let words = if matches!(gaining, NewTimestamp::Attached(_)) { ATTACH } else { TURN };
    Ok(chosen_in(cx, &receiving, words)?.into_iter().map(|i| objects[i]).collect())
}
