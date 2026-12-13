//! The engine's log as the entries the client shows.
//!
//! Two stages. `Tracker::collect` reads what happened, once, over the whole game and without regard to who is
//! watching (`Proto`): every native `Event` through the one function `proto_of`, plus what only a comparison of the
//! position before and after can say (an ability put on the stack or resolved, a player lost). Then `Proto::tell`
//! says what one seat may be told of it, in that seat's handles; the same proto has the same sequence number for every
//! seat, so a later retraction can name it.
//!
//! # Mapping
//!
//! | native                                            | `GameEventView`                                     |
//! |---------------------------------------------------|-----------------------------------------------------|
//! | `StepBegan` (and the untap step, read off a wrap)  | `StepBeganEvent`                                    |
//! | `ZoneChange`                                      | `ObjectMovedEvent`, or `TokenCreatedEvent` from nowhere |
//! | `LifeChange`                                      | `LifeChangedEvent`                                  |
//! | `Damage` to an object                             | `DamageMarkedEvent`                                 |
//! | `Tapped`                                          | `TapChangedEvent`                                   |
//! | `SpellCast`                                       | `SpellCastEvent` (targets, X, modes, kicks)         |
//! | `Revealed`                                        | `CardsRevealedEvent`                                |
//! | `Looked` (those of one player in a row together)  | `CardsLookedAtEvent`, the cards known to the looker alone |
//! | `CountersPut` (every kind, by its name)           | `CountersPutEvent`                                  |
//! | `Transformed`                                     | `TransformedEvent`                                  |
//! | a new activated/triggered item on the stack       | `AbilityActivatedEvent`                             |
//! | an ability item gone from the stack               | `AbilityResolvedEvent`                              |
//! | a player's `lost`, the outcome                    | `PlayerLostEvent`, `GameEndedEvent`                 |
//! | monarch, extra turns                              | `MonarchBecameEvent`, `ExtraTurnAddedEvent`         |
//! | `DieRolled` (the result, modifiers applied)        | `DieRolledEvent`                                    |
//! | `CoinFlipped`                                     | `CoinFlippedEvent`                                  |
//! | `TurnEnded` (an effect ended the turn, CR 725.1)   | `TurnEndedEvent`                                    |
//! | `Scried`, `Surveilled` (CR 701.22, 701.25)        | `ScriedEvent`, `SurveilledEvent` (the number)       |
//! | `Chose` (one question's records together)          | `ChoiceMadeEvent`, a card the seat may not see as none (CR 101.4a-b) |
//! | the answers to the opening's questions            | `StartingPlayerChosenEvent`, `MulliganTakenEvent`, `HandKeptEvent` |
//!
//! Not told, because the engine has no event or state for it: untaps, shuffles (`LibraryShuffledEvent`), where a scry
//! put the cards (`LibraryArrangedEvent`; a surveil's arrive as moves), cycling and discard-as-cost as such (they arrive as moves), extra phases,
//! day and night, a random player chosen (`ChosenAtRandom` is a bare index; the effect that chose says what), fizzling (`SpellFizzledEvent`), retractions (a cast given up is never
//! published), counters other than lore, damage to players as such (life covers it), mana abilities, combat
//! declarations as log lines (combat is in the view).
//!
//! Each seat is told the protos in the order they happened, but for cards a move put on an end of a library for their
//! owner to arrange: the records are in the order arranged, which a seat that doesn't see as that owner may not learn
//! (CR 401.4), so it is told them in an order of its own (`Teller::tell_all`).

use std::collections::{HashMap, HashSet};

use cantrip_engine::*;

use crate::handles::HandleSpace;
use crate::protocol::*;
use crate::view::*;

/// What happened, for nobody in particular.
#[derive(Clone, Debug)]
pub enum Proto {
    Step { turn: i32, step: Step, active: PlayerId },
    /// `part`: the card is one a merged permanent was made of besides its topmost, gone with it (CR 731.3): the permanent's own
    /// move is its topmost's, and this card an object of its own from here on.
    /// `arranged`: the card is one of those a move put on an end of `to`, a library, which their owner arranges there and
    /// doesn't reveal the order of (CR 401.4, 731.3a; `ZoneChange::arranged`), with the number of that move, the same for
    /// each of its cards (`Teller::tell_all`).
    Moved { old: ObjectId, new: ObjectId, from: Zone, to: Zone, reason: ZoneReason, part: bool, arranged: Option<u32> },
    Created { object: ObjectId, controller: PlayerId, name: String },
    Life { player: PlayerId, delta: i32, total: i32 },
    Damage { object: ObjectId, amount: i32 },
    Tap { object: ObjectId, tapped: bool },
    Cast { spell: ObjectId, controller: PlayerId, targets: Vec<Target>, x: Option<i32>, modes: Vec<String>, kicked: i32, gift: Option<PlayerId> },
    AbilityPut { serial: u32, source: ObjectId, controller: PlayerId, text: String, targets: Vec<Target>, triggered: bool, modes: Vec<String> },
    /// `first` is the log sequence of the first entry its effect made: the entries from there up to this one are what it
    /// did, and none before.
    AbilityResolved { serial: u32, source: ObjectId, controller: PlayerId, targets: Vec<Target>, first: u64 },
    Revealed { player: PlayerId, cards: Vec<ObjectId> },
    /// Hidden cards one player looked at: known to that player, and to nobody else.
    Looked { player: PlayerId, cards: Vec<ObjectId> },
    Counters { object: ObjectId, name: String, count: i32 },
    Transformed { object: ObjectId, from: String, to: String },
    Lost { player: PlayerId, reason: LossReasonView },
    Ended { outcome: GameOutcomeView, winning_team: i32, draw_reason: DrawReasonView },
    Monarch { player: PlayerId },
    ExtraTurn { player: PlayerId, count: i32 },
    /// Entries told earlier that no longer stand: a mana ability taken back, and with it what it was told to have done.
    Retracted { sequences: Vec<u64> },
    StartingPlayer { chooser: PlayerId, player: PlayerId },
    Mulligan { player: PlayerId, count: i32 },
    Kept { player: PlayerId, cards: i32 },
    Die { player: PlayerId, sides: i32, result: i32 },
    Coin { player: PlayerId, result: CoinFlip },
    /// An effect ended the turn of `player` (CR 725.1).
    TurnEnded { player: PlayerId },
    /// `player` scried `count` (CR 701.22).
    Scried { player: PlayerId, count: i32 },
    /// `player` surveilled `count` (CR 701.25).
    Surveilled { player: PlayerId, count: i32 },
    /// A choice `player` made as one of several players `source`'s spell or ability asks in turn (`Event::Chose`, CR 101.4b):
    /// the objects, players,
    /// labelled options and number chosen, one record of the history each, those of one question together (none at all for
    /// a choice of nothing); or whether a "you may" was answered yes, or a payment asked of them was made.
    Chose { player: PlayerId, source: ObjectId, to: ChosenTo, objects: Vec<ObjectId>, players: Vec<PlayerId>, options: Vec<String>, number: Option<u32>, paid: Option<bool>, may: Option<bool> },
}

/// The ability a stack item was put on the stack as, kept until it leaves.
#[derive(Clone, Debug)]
struct Seen {
    source: ObjectId,
    ability: AbilityRef,
    controller: PlayerId,
    targets: Vec<Target>,
}

/// What has been told so far, to say what is new.
#[derive(Clone, Default)]
pub struct Tracker {
    turn: i32,
    last_step: Option<Step>,
    /// The turn and its player of the last step told.
    last_turn: (i32, PlayerId),
    active: PlayerId,
    life: Vec<i32>,
    stack: HashMap<u32, Seen>,
    lost: Vec<bool>,
    ended: bool,
    monarch: Option<PlayerId>,
    extra_turns: usize,
    /// What made the latest log record, and the sequence the first entry it made was or will be given: a resolution
    /// that stopped to ask a question carries on in a later collection.
    run: Option<(Cause, u64)>,
    /// Why the game was drawn, once the history has said (CR 104.4).
    draw_reason: DrawReasonView,
    /// The number of the latest move that put cards on an end of a library for their owner to arrange
    /// (`ZoneChange::arranged_first`): `Proto::Moved::arranged`.
    arranged_moves: u32,
}

fn spell_facts(game: &Game, spell: ObjectId) -> (Vec<Target>, Option<i32>, Vec<String>, i32, Option<PlayerId>) {
    let item = game.state.stack.iter().rev().find(|i| i.kind == StackKind::Spell && i.object == spell);
    let Some(item) = item else { return (Vec::new(), None, Vec::new(), 0, None) };
    let def = game.cards.get(game.chars(spell).card);
    let mut modes = Vec::new();
    if let Some(modal) = def.modal {
        // In the words the spell has (CR 612.1), as its chosen modes are shown on the stack.
        let words = if item.modes != 0 { Query::words(game, spell) } else { Words::NONE };
        for (i, mode) in modal.modes.iter().enumerate() {
            if modal.times(item.modes, i) > 0 {
                modes.push(crate::text::changed_text(mode.text, def, game.cards, words));
            }
        }
    }
    let x = (def.cost.x > 0).then_some(item.x as i32);
    // The log says "kicked" for this count, so it is the kicker's alone: an optional additional cost (`paid`: behold, blight,
    // bargain) is not a kicker, and its payment shows in the log as what it did (a card revealed, a creature sacrificed).
    (game.state.targets(item).to_vec(), x, modes, crate::prompt::wire(item.kicked), item.gift)
}

impl Tracker {
    pub fn new(game: &Game) -> Tracker {
        Tracker {
            turn: game.state.turn.number as i32,
            last_step: None,
            active: game.state.turn.active,
            life: game.state.players.iter().map(|p| p.life).collect(),
            lost: vec![false; game.state.players.len()],
            ..Default::default()
        }
    }

    /// The one place a native event becomes something to tell. Everything else a seat hears is a comparison of
    /// positions (`collect`).
    fn proto_of(&mut self, game: &Game, record: &Record, out: &mut Vec<Proto>) {
        match record.event {
            Event::StepBegan { step } => {
                // A new turn, which begins with its untap step (no step event of its own): one whose number or player is not
                // the last step's. A step begun again in the same turn is not one - a second combat damage step (CR 510.4),
                // an additional combat phase (CR 500.8), another cleanup step (CR 514.3a, 725.1d).
                let turn = (record.turn as i32, record.active);
                let wrapped = self.last_step.is_none() || self.last_turn != turn;
                if wrapped {
                    (self.turn, self.active) = turn;
                    out.push(Proto::Step { turn: self.turn, step: Step::Untap, active: self.active });
                }
                self.last_step = Some(step);
                self.last_turn = turn;
                out.push(Proto::Step { turn: turn.0, step, active: turn.1 });
            }
            Event::ZoneChange { old, new, from, to, reason, part, arranged, arranged_first, .. } => {
                if to.is(ZoneKind::Gone) {
                    return;
                }
                if arranged_first {
                    self.arranged_moves += 1;
                }
                let arranged = arranged.then_some(self.arranged_moves);
                // A merged permanent's other component came from the battlefield with the permanent (CR 731.3).
                if part {
                    out.push(Proto::Moved { old, new, from: Zone::BATTLEFIELD, to, reason, part, arranged });
                } else if from.is(ZoneKind::Gone) {
                    let name = game.chars(new).name.to_string();
                    out.push(Proto::Created { object: new, controller: game.state.obj(new).controller, name });
                } else {
                    out.push(Proto::Moved { old, new, from, to, reason, part, arranged });
                }
            }
            Event::LifeChange { player, delta } => {
                let total = self.life.get_mut(player.index()).map(|l| {
                    *l += delta;
                    *l
                });
                out.push(Proto::Life { player, delta, total: total.unwrap_or(game.state.player(player).life) });
            }
            Event::Damage { target: Target::Object(object), amount, .. } => {
                out.push(Proto::Damage { object, amount: amount as i32 });
            }
            Event::Tapped { permanent, .. } => out.push(Proto::Tap { object: permanent, tapped: true }),
            Event::Untapped { permanent } => out.push(Proto::Tap { object: permanent, tapped: false }),
            Event::SpellCast { spell, player, .. } => {
                let (targets, x, modes, kicked, gift) = spell_facts(game, spell);
                out.push(Proto::Cast { spell, controller: player, targets, x, modes, kicked, gift });
            }
            Event::Revealed { player, card } => out.push(Proto::Revealed { player, cards: vec![card] }),
            Event::Looked { player, card } => match out.last_mut() {
                Some(Proto::Looked { player: looker, cards }) if *looker == player => cards.push(card),
                _ => out.push(Proto::Looked { player, cards: vec![card] }),
            },
            Event::CountersPut { object, kind, amount, .. } => {
                out.push(Proto::Counters { object, name: kind.name().to_string(), count: i32::from(amount) });
            }
            Event::Transformed { object } => {
                let def = game.cards.get(game.state.obj(object).card);
                let (front, back) = (def.name.to_string(), def.back.map_or(String::new(), |b| b.name.to_string()));
                let up = game.state.obj(object).transformed;
                let (from, to) = if up { (front, back) } else { (back, front) };
                out.push(Proto::Transformed { object, from, to });
            }
            Event::DieRolled { player, sides, result, .. } => {
                out.push(Proto::Die { player, sides: i32::from(sides), result: i32::from(result) });
            }
            Event::CoinFlipped { player, result } => out.push(Proto::Coin { player, result }),
            Event::TurnEnded { player } => out.push(Proto::TurnEnded { player }),
            // A loss the rules recorded says why (CR 104.3): Phyrexian Unlife's player at -2 life loses to poison, not life.
            Event::GameLost { player, reason, .. } if !self.lost.get(player.index()).copied().unwrap_or(true) => {
                self.lost[player.index()] = true;
                let reason = match reason {
                    LossReason::Life => LossReasonView::Life,
                    LossReason::EmptyLibrary => LossReasonView::EmptyLibrary,
                    LossReason::Poison => LossReasonView::Poison,
                    LossReason::Effect => LossReasonView::Effect,
                    LossReason::Conceded => LossReasonView::Conceded,
                    LossReason::CommanderDamage => LossReasonView::CommanderDamage,
                };
                out.push(Proto::Lost { player, reason });
            }
            Event::GameDrawn { reason } => {
                self.draw_reason = match reason {
                    DrawReason::AllLost => DrawReasonView::AllLost,
                    DrawReason::MandatoryLoop => DrawReasonView::MandatoryLoop,
                    DrawReason::EventLimit => DrawReasonView::EventLimit,
                    DrawReason::Effect => DrawReasonView::Effect,
                };
            }
            Event::Scried { player, count, .. } => out.push(Proto::Scried { player, count: crate::prompt::wire(count) }),
            Event::Surveilled { player, count, .. } => out.push(Proto::Surveilled { player, count: crate::prompt::wire(count) }),
            Event::Chose { player, source, choice, to } => {
                // The records of one answer come one after another: an object, player or option chosen joins the line of the
                // one before it from the same question; a number or a payment is a line of its own.
                let joins = matches!(choice, ChoiceMade::Object(_) | ChoiceMade::Player(_) | ChoiceMade::Option(..))
                    && matches!(out.last(), Some(Proto::Chose { player: p, source: s, to: t, objects, players, options, number: None, paid: None, may: None })
                        if *p == player && *s == source && *t == to && !(objects.is_empty() && players.is_empty() && options.is_empty()));
                if !joins {
                    out.push(Proto::Chose { player, source, to, objects: Vec::new(), players: Vec::new(), options: Vec::new(), number: None, paid: None, may: None });
                }
                let Some(Proto::Chose { objects, players, options, number, paid, may, .. }) = out.last_mut() else { return };
                match choice {
                    ChoiceMade::Object(object) => objects.push(object),
                    ChoiceMade::Player(p) => players.push(p),
                    // In the words it was offered in, as the player chose it (CR 612.1).
                    ChoiceMade::Option(card, index, words) => {
                        options.push(label_text_in(game.cards, &Label::Card(card, index).with_words(words.words())).into_owned())
                    }
                    ChoiceMade::Number(n) => *number = Some(n),
                    ChoiceMade::Paid(made) => *paid = Some(made),
                    ChoiceMade::May(yes) => *may = Some(yes),
                    ChoiceMade::Nothing => {}
                }
            }
            _ => {}
        }
    }

    /// Everything the game did since the last collection: the log entries in `records`, then what the position says
    /// that they do not. `next` is the sequence the first entry returned will be given.
    pub fn collect(&mut self, game: &Game, records: &[Record], next: u64) -> Vec<Proto> {
        let state = &game.state;
        let now: HashSet<u32> = state.stack.iter().filter(|i| i.kind != StackKind::Spell).map(|i| i.serial).collect();

        let mut out = Vec::new();
        for record in records {
            if self.run.is_none_or(|(cause, _)| cause != record.cause) {
                self.run = Some((record.cause, next + out.len() as u64));
            }
            // An ability that has resolved is told of where it did, after the entries its effect made (CR 608.2m).
            if let Event::Resolved { source, ability, .. } = record.event {
                let resolved = self
                    .stack
                    .iter()
                    .filter(|(serial, seen)| seen.source == source && seen.ability == ability && !now.contains(serial))
                    .map(|(serial, _)| *serial)
                    .min();
                if let Some(seen) = resolved.and_then(|serial| self.stack.remove(&serial).map(|seen| (serial, seen))) {
                    let (serial, seen) = seen;
                    let first = match self.run {
                        Some((Cause::Ability { source: s, ability: a, .. }, first)) if s == source && a == ability => first,
                        _ => next + out.len() as u64,
                    };
                    out.push(Proto::AbilityResolved { serial, source: seen.source, controller: seen.controller, targets: seen.targets, first });
                }
                continue;
            }
            self.proto_of(game, record, &mut out);
        }
        self.turn = state.turn.number as i32;
        self.active = state.turn.active;

        // Abilities on the stack: new ones were put there, missing ones left it without resolving - countered, or with
        // every target gone - and did nothing.
        for item in state.stack.iter().filter(|i| i.kind != StackKind::Spell) {
            if !self.stack.contains_key(&item.serial) {
                let text = crate::text::changed_text(game.cards.ability(item.ability).text(), game.cards.get(item.ability.card), game.cards, item.words);
                self.stack.insert(item.serial, Seen { source: item.object, ability: item.ability, controller: item.controller, targets: state.targets(item).to_vec() });
                out.push(Proto::AbilityPut {
                    serial: item.serial,
                    source: item.object,
                    controller: item.controller,
                    text,
                    targets: state.targets(item).to_vec(),
                    triggered: item.kind == StackKind::Triggered,
                    modes: Vec::new(),
                });
            }
        }
        let mut gone: Vec<u32> = self.stack.keys().copied().filter(|s| !now.contains(s)).collect();
        gone.sort();
        for serial in gone {
            if let Some(seen) = self.stack.remove(&serial) {
                let first = next + out.len() as u64;
                out.push(Proto::AbilityResolved { serial, source: seen.source, controller: seen.controller, targets: seen.targets, first });
            }
        }

        for p in state.seats() {
            let player = state.player(p);
            if player.lost && !self.lost[p.index()] {
                self.lost[p.index()] = true;
                let reason = if player.life <= 0 {
                    LossReasonView::Life
                } else if player.poison() >= 10 {
                    LossReasonView::Poison
                } else if player.drew_from_empty {
                    LossReasonView::EmptyLibrary
                } else if state.commander
                    && game.history().players_dealt_21_by_a_commander(state).contains(&p)
                {
                    LossReasonView::CommanderDamage
                } else {
                    LossReasonView::Effect
                };
                out.push(Proto::Lost { player: p, reason });
            }
            if player.monarch && self.monarch != Some(p) {
                self.monarch = Some(p);
                out.push(Proto::Monarch { player: p });
            }
        }
        if state.extra_turns.len() > self.extra_turns {
            for t in &state.extra_turns[self.extra_turns..] {
                out.push(Proto::ExtraTurn { player: t.player, count: 1 });
            }
        }
        self.extra_turns = state.extra_turns.len();

        if state.is_over() && !self.ended {
            self.ended = true;
            out.push(match state.outcome {
                Outcome::Won(p) => Proto::Ended { outcome: GameOutcomeView::TeamWon, winning_team: seat(p), draw_reason: DrawReasonView::None },
                _ => Proto::Ended { outcome: GameOutcomeView::Draw, winning_team: 0, draw_reason: self.draw_reason },
            });
        }
        out
    }

    /// A seat conceded: the host marks the loss, and says so.
    pub fn conceded(&mut self, player: PlayerId) -> Vec<Proto> {
        if let Some(l) = self.lost.get_mut(player.index()) {
            *l = true;
        }
        vec![Proto::Lost { player, reason: LossReasonView::Conceded }]
    }
}

fn reason_view(reason: ZoneReason, from: Zone, to: Zone) -> ZoneChangeReasonView {
    use ZoneChangeReasonView as V;
    match reason {
        ZoneReason::Draw => V::Draw,
        ZoneReason::Discard => V::Discard,
        ZoneReason::Mill => V::Milled,
        ZoneReason::Sacrifice => V::Sacrificed,
        ZoneReason::Destroy | ZoneReason::DestroyNoRegen => V::Destroyed,
        ZoneReason::PlayLand => V::Play,
        ZoneReason::Cast => V::Cast,
        ZoneReason::Resolve => V::Resolve,
        ZoneReason::Counter => V::Countered,
        ZoneReason::StateBased => V::StateBasedAction,
        ZoneReason::Exile => V::Exiled,
        ZoneReason::Created => V::Created,
        ZoneReason::Search => V::Searched,
        ZoneReason::Other => match (from.kind(), to.kind()) {
            (ZoneKind::Stack, _) => V::Resolve,
            (_, ZoneKind::Hand) => V::PutIntoHand,
            (_, ZoneKind::Library) => V::PutOnLibrary,
            (_, ZoneKind::Exile) => V::Exiled,
            (ZoneKind::Battlefield, _) => V::StateBasedAction,
            _ => V::Returned,
        },
    }
}

/// What a chosen object was chosen for, as a choice prompt says it (`CardChoicePurposeView`).
fn chosen_to_view(to: ChosenTo) -> CardChoicePurposeView {
    use CardChoicePurposeView as V;
    match to {
        ChosenTo::Choose => V::Choose,
        ChosenTo::Sacrifice => V::Sacrifice,
        ChosenTo::Discard => V::Discard,
        ChosenTo::Keep => V::Keep,
        ChosenTo::Exile => V::Exile,
        ChosenTo::Destroy => V::Destroy,
        ChosenTo::ReturnToHand => V::ReturnToHand,
        ChosenTo::PutIntoHand => V::PutIntoHand,
        ChosenTo::PutOntoBattlefield => V::PutOntoBattlefield,
        ChosenTo::PutOnTop => V::PutOnTop,
        ChosenTo::PutOnBottom => V::PutOnBottom,
        ChosenTo::PutIntoGraveyard => V::PutIntoGraveyard,
        ChosenTo::Tap => V::Tap,
        ChosenTo::Untap => V::Untap,
        ChosenTo::Reveal => V::Reveal,
        ChosenTo::Vote => V::Vote,
    }
}

/// One of the cards a move arranged on a library (`Teller::tell_all`): its place among a step's protos, its old and new
/// object, and where it came from and why.
type ArrangedCard = (usize, ObjectId, ObjectId, Zone, ZoneReason);

/// What one seat is working with while it is told a batch.
pub struct Teller<'a> {
    pub game: &'a Game,
    pub viewer: PlayerId,
    pub handles: &'a mut HandleSpace,
    /// Objects shown to this seat right now (a reveal, a prompt).
    pub extra: &'a HashSet<ObjectId>,
    /// Every object an event named: their handles outlive this projection by one cycle.
    pub mentioned: HashSet<ObjectId>,
}

impl Teller<'_> {
    fn visible(&self, id: ObjectId) -> bool {
        let s = &self.game.state;
        if is_ability_key(id) {
            return true;
        }
        if self.extra.contains(&id) {
            return true;
        }
        id.index() < s.objects.len() && live(s, id) && sees_into(self.game, self.viewer, s.obj(id).zone)
    }

    /// Tells this seat a step's `protos`: each event with the place among them it is numbered by.
    ///
    /// In the order they happened, but for the cards one move put on an end of a library their owner arranges there
    /// without revealing the order (CR 401.4, 731.3a; `Proto::Moved::arranged`), told to a seat that doesn't see as that
    /// owner (the player controlling them does, CR 724.4). Their records are in the order arranged, top card first, so
    /// they go out in an order of their own and take the places and numbers the move's cards had: by the handle this seat
    /// holds for each as the move is reached (a card it saw in a hand, CR 701.20a; a permanent; a card milled or revealed
    /// earlier in the same step, by the order it was told that), then the card where the move shows it (CR 708.9), then
    /// where it came from and why. The order is decided only once the telling reaches the move, so every handle minted for
    /// what came before it counts. Cards this seat can tell apart come in the order of what it already knew of them, and
    /// cards it can't in an order it can't tell; a handle the move itself mints is minted in that order. So nothing it is
    /// told, nor where or under which number, depends on the order arranged. A card's reveal as it moves (a face-down
    /// permanent's, CR 708.9) goes with it. The cards of one move put on different libraries are each library's own, and
    /// another move's are its own: told in the order they happened.
    pub fn tell_all(&mut self, protos: &[Proto]) -> Vec<(usize, GameEventView)> {
        let groups = self.arranged(protos);
        let mut order: Vec<usize> = (0..protos.len()).collect();
        let mut told = Vec::new();
        for place in 0..protos.len() {
            for (cards, records) in &groups {
                if records.iter().flatten().min() != Some(&place) {
                    continue;
                }
                let known = |&(_, old, new, from, reason): &ArrangedCard| {
                    let card = self.extra.contains(&new).then(|| self.game.state.obj(new).card);
                    (self.handles.existing(old), card, from, reason as u8)
                };
                let mut by: Vec<usize> = (0..cards.len()).collect();
                by.sort_by_key(|&k| known(&cards[k]));
                let mut places: Vec<usize> = records.iter().flatten().copied().collect();
                places.sort_unstable();
                for (at, i) in places.into_iter().zip(by.iter().flat_map(|&k| records[k].iter().copied())) {
                    order[at] = i;
                }
            }
            if let Some(event) = self.tell(&protos[order[place]]) {
                told.push((place, event));
            }
        }
        told
    }

    /// The cards of `protos` whose order this seat may not see (`tell_all`), by move and library, two or more each: each
    /// card with its place, old and new object, and where it came from and why, and its records - its move, and a reveal
    /// of it among the move's records or right after them.
    fn arranged(&self, protos: &[Proto]) -> Vec<(Vec<ArrangedCard>, Vec<Vec<usize>>)> {
        let mut groups: Vec<((u32, Zone), Vec<ArrangedCard>)> = Vec::new();
        for (i, proto) in protos.iter().enumerate() {
            if let Proto::Moved { old, new, from, to, reason, arranged: Some(by), .. } = *proto
                && !self.game.state.sees_as(self.viewer, to.player)
            {
                match groups.iter_mut().find(|(key, _)| *key == (by, to)) {
                    Some((_, cards)) => cards.push((i, old, new, from, reason)),
                    None => groups.push(((by, to), vec![(i, old, new, from, reason)])),
                }
            }
        }
        let mut arranged = Vec::new();
        for (_, cards) in groups {
            let (Some(&(first, ..)), Some(&(mut last, ..))) = (cards.first(), cards.last()) else { continue };
            if cards.len() < 2 {
                continue;
            }
            let mut records: Vec<Vec<usize>> = cards.iter().map(|&(i, ..)| vec![i]).collect();
            for j in first..protos.len() {
                let of = match &protos[j] {
                    Proto::Revealed { cards: shown, .. } => match shown[..] {
                        [card] => cards.iter().position(|&(_, _, new, ..)| new == card),
                        _ => None,
                    },
                    _ => None,
                };
                match of {
                    Some(k) => {
                        records[k].push(j);
                        last = last.max(j);
                    }
                    None if j > last => break,
                    None => {}
                }
            }
            arranged.push((cards, records));
        }
        arranged
    }

    /// Minted for what the viewer can observe now, looked up for what they cannot.
    fn handle_for(&mut self, id: ObjectId) -> ViewHandle {
        self.mentioned.insert(id);
        if self.visible(id) { self.handles.handle(id) } else { self.handles.existing(id) }
    }

    fn target(&mut self, t: Target) -> Option<TargetMessage> {
        match t {
            Target::Player(p) => Some(TargetMessage::player(seat(p))),
            Target::Object(id) => {
                let h = self.handle_for(id);
                (!h.is_none()).then(|| TargetMessage::object(h))
            }
            Target::Ability(serial) => Some(TargetMessage::object(self.handles.handle(ability_key(serial)))),
            Target::None => None,
        }
    }

    pub fn tell(&mut self, proto: &Proto) -> Option<GameEventView> {
        match proto {
            Proto::Step { turn, step, active } => {
                Some(GameEventView::StepBeganEvent(StepBeganEvent { turn: *turn, step: step_view(*step), active_player: seat(*active) }))
            }
            Proto::Moved { old, new, from, to, reason, part, .. } => {
                let owner = self.game.state.obj(*new).owner;
                // Where the seat sees the cards: a zone it may look into, and a hand revealed to every player (CR 701.20a), as a
                // public zone is - a card drawn into a hand Revelation reveals arrives there by name.
                let to_seen = sees_into(self.game, self.viewer, Zone { player: if matches!(to.kind(), ZoneKind::Hand) { owner } else { to.player }, ..*to });
                // The permanent's handle goes with its topmost card, as its own move does. Every other card of a merged permanent is
                // an object the seat has not seen on its own (CR 731.3, 400.7): under a handle of its own where the seat sees
                // it, so that a question offering both is answered with the one picked, and no card's where it does not.
                let existing = if *part { ViewHandle::NONE } else { self.handles.existing(*old) };
                self.mentioned.insert(*old);
                self.mentioned.insert(*new);
                // A card turned face down as it moves (cast by morph or disguise, CR 708.4; manifested or cloaked from a hand,
                // CR 701.40a, 701.58a) is a new object no seat that may not look at it can tell from the others it could
                // have been (CR 708.5, 708.6): a handle it held for the card is not carried over.
                let hidden = !knows_face(self.game, self.viewer, *new);
                let object = if to_seen || self.extra.contains(new) {
                    if existing.is_none() || hidden {
                        self.handles.handle(*new)
                    } else {
                        self.handles.rebind(*old, *new);
                        existing
                    }
                } else {
                    existing
                };
                Some(GameEventView::ObjectMovedEvent(ObjectMovedEvent {
                    object,
                    from: zone_kind_view(from.kind()),
                    from_owner: if from.is(ZoneKind::Command) { seat(self.game.state.obj(*old).owner) } else { zone_owner(*from) },
                    to: zone_kind_view(to.kind()),
                    to_owner: if to.is(ZoneKind::Command) { seat(self.game.state.obj(*new).owner) } else { zone_owner(*to) },
                    reason: reason_view(*reason, *from, *to),
                }))
            }
            Proto::Created { object, controller, name } => {
                let h = self.handle_for(*object);
                Some(GameEventView::TokenCreatedEvent(TokenCreatedEvent { object: h, controller: seat(*controller), name: name.clone() }))
            }
            Proto::Life { player, delta, total } => {
                Some(GameEventView::LifeChangedEvent(LifeChangedEvent { player: seat(*player), delta: *delta, new_total: *total }))
            }
            Proto::Damage { object, amount } => {
                let h = self.handle_for(*object);
                (!h.is_none()).then_some(GameEventView::DamageMarkedEvent(DamageMarkedEvent { object: h, amount: *amount }))
            }
            Proto::Tap { object, tapped } => {
                let h = self.handle_for(*object);
                (!h.is_none()).then_some(GameEventView::TapChangedEvent(TapChangedEvent { object: h, tapped: *tapped }))
            }
            Proto::Cast { spell, controller, targets, x, modes, kicked, gift } => {
                let spell = self.handle_for(*spell);
                let targets = targets.iter().filter_map(|t| self.target(*t)).collect();
                Some(GameEventView::SpellCastEvent(SpellCastEvent {
                    spell,
                    controller: seat(*controller),
                    targets,
                    x: *x,
                    modes: modes.clone(),
                    kicked: *kicked,
                    buyback: false,
                    gift_promised_to: gift.map(seat),
                }))
            }
            Proto::AbilityPut { serial, source, controller, text, targets, triggered, modes } => {
                let ability = self.handles.handle(ability_key(*serial));
                let source = self.handle_for(*source);
                let targets = targets.iter().filter_map(|t| self.target(*t)).collect();
                Some(GameEventView::AbilityActivatedEvent(AbilityActivatedEvent {
                    ability,
                    source,
                    controller: seat(*controller),
                    text: text.clone(),
                    targets,
                    triggered: *triggered,
                    modes: modes.clone(),
                }))
            }
            Proto::AbilityResolved { serial, source, controller, targets, first } => {
                let ability = self.handles.existing(ability_key(*serial));
                let source = self.handle_for(*source);
                let targets = targets.iter().filter_map(|t| self.target(*t)).collect();
                Some(GameEventView::AbilityResolvedEvent(AbilityResolvedEvent {
                    ability,
                    source,
                    controller: seat(*controller),
                    first: *first as i64,
                    targets,
                    power_toughness: Vec::new(),
                }))
            }
            Proto::Revealed { player, cards } => {
                let cards = cards.iter().map(|c| self.handle_for(*c)).collect();
                Some(GameEventView::CardsRevealedEvent(CardsRevealedEvent { player: seat(*player), cards }))
            }
            Proto::Looked { player, cards } => {
                let cards = cards.iter().map(|c| self.handle_for(*c)).collect();
                Some(GameEventView::CardsLookedAtEvent(CardsLookedAtEvent { player: seat(*player), cards }))
            }
            Proto::Counters { object, name, count } => {
                let h = self.handle_for(*object);
                (!h.is_none()).then(|| GameEventView::CountersPutEvent(CountersPutEvent { object: h, name: name.clone(), count: *count }))
            }
            Proto::Transformed { object, from, to } => {
                let h = self.handle_for(*object);
                (!h.is_none()).then(|| GameEventView::TransformedEvent(TransformedEvent { object: h, from: from.clone(), to: to.clone() }))
            }
            Proto::Lost { player, reason } => Some(GameEventView::PlayerLostEvent(PlayerLostEvent { player: seat(*player), reason: *reason })),
            Proto::Ended { outcome, winning_team, draw_reason } => Some(GameEventView::GameEndedEvent(GameEndedEvent {
                outcome: *outcome,
                winning_team: *winning_team,
                draw_reason: *draw_reason,
            })),
            Proto::Retracted { sequences } => Some(GameEventView::EventsRetractedEvent(EventsRetractedEvent {
                sequences: sequences.iter().map(|&s| s as i64).collect(),
            })),
            Proto::Monarch { player } => Some(GameEventView::MonarchBecameEvent(MonarchBecameEvent { player: seat(*player) })),
            Proto::ExtraTurn { player, count } => {
                Some(GameEventView::ExtraTurnAddedEvent(ExtraTurnAddedEvent { player: seat(*player), count: *count }))
            }
            Proto::StartingPlayer { chooser, player } => {
                Some(GameEventView::StartingPlayerChosenEvent(StartingPlayerChosenEvent { chooser: seat(*chooser), player: seat(*player) }))
            }
            Proto::Mulligan { player, count } => {
                Some(GameEventView::MulliganTakenEvent(MulliganTakenEvent { player: seat(*player), count: *count }))
            }
            Proto::Die { player, sides, result } => {
                Some(GameEventView::DieRolledEvent(DieRolledEvent { player: seat(*player), sides: *sides, result: *result }))
            }
            Proto::Coin { player, result } => Some(GameEventView::CoinFlippedEvent(CoinFlippedEvent {
                player: seat(*player),
                won: result.won(),
                called: matches!(result, CoinFlip::Won | CoinFlip::Lost | CoinFlip::WonHeads),
                heads: result.heads(),
            })),
            Proto::Kept { player, cards } => Some(GameEventView::HandKeptEvent(HandKeptEvent { player: seat(*player), cards: *cards })),
            Proto::TurnEnded { player } => Some(GameEventView::TurnEndedEvent(TurnEndedEvent { player: seat(*player) })),
            Proto::Scried { player, count } => Some(GameEventView::ScriedEvent(ScriedEvent { player: seat(*player), count: *count })),
            Proto::Surveilled { player, count } => {
                Some(GameEventView::SurveilledEvent(SurveilledEvent { player: seat(*player), count: *count }))
            }
            // Told to every seat (CR 101.4b), a chosen card each seat may not look at as none: that a card was chosen, and
            // nothing of which (CR 101.4a).
            Proto::Chose { player, source, to, objects, players, options, number, paid, may } => {
                let source = self.handle_for(*source);
                let objects = objects.iter().map(|&o| self.handle_for(o)).collect();
                Some(GameEventView::ChoiceMadeEvent(ChoiceMadeEvent {
                    player: seat(*player),
                    source,
                    objects,
                    players: players.iter().map(|&p| seat(p)).collect(),
                    options: options.clone(),
                    number: number.map(crate::prompt::wire),
                    paid: *paid,
                    may: *may,
                    purpose: chosen_to_view(*to),
                }))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn began(serial: u32, turn: u32, active: PlayerId, step: Step) -> Record {
        Record { serial, turn, step, active, cause: Cause::Turn, event: Event::StepBegan { step } }
    }

    /// A step begun again within one turn is no new turn: another cleanup step (CR 514.3a, 725.1d), a second combat
    /// damage step (CR 510.4). Only a step of another turn starts one, with its untap step.
    #[test]
    fn a_step_begun_again_in_the_same_turn_is_not_a_new_turn() {
        let deck = vec!["Forest".to_string(); 20];
        let game = deal(&[deck.clone(), deck], 1, false, None).expect("a game");
        let (p1, p2) = (PlayerId(0), PlayerId(1));
        let mut tracker = Tracker::new(&game);
        let records = [
            began(0, 3, p1, Step::CombatDamage),
            began(1, 3, p1, Step::CombatDamage),
            began(2, 3, p1, Step::Cleanup),
            began(3, 3, p1, Step::Cleanup),
            began(4, 4, p2, Step::Upkeep),
        ];
        let steps: Vec<(i32, Step)> = tracker
            .collect(&game, &records, 0)
            .into_iter()
            .filter_map(|p| match p {
                Proto::Step { turn, step, .. } => Some((turn, step)),
                _ => None,
            })
            .collect();
        assert_eq!(
            steps,
            vec![
                (3, Step::Untap),
                (3, Step::CombatDamage),
                (3, Step::CombatDamage),
                (3, Step::Cleanup),
                (3, Step::Cleanup),
                (4, Step::Untap),
                (4, Step::Upkeep),
            ]
        );
    }

    #[test]
    fn commander_return_move_reports_the_second_owners_command_zone() {
        let cards = cantrip_engine::cards();
        let commander = cards.find("Balin, Loremaster").expect("commander card");
        let forest = cards.find("Forest").expect("Forest");
        let deck = vec![forest; 20];
        let mut game = Game::new(cards, &Setup {
            decks: vec![deck.clone(), deck],
            commanders: vec![vec![], vec![commander]],
            commander: true,
            ..Default::default()
        });
        let source = *game.state.zone(Zone::COMMAND).iter().find(|&&id| game.state.obj(id).owner == PlayerId(1)).expect("seat two commander");
        let mut old_object = *game.state.obj(source);
        old_object.zone = Zone::graveyard(PlayerId(1));
        let old = game.state.push_obj(old_object);
        let new = game.state.push_obj(*game.state.obj(source));
        let mut handles = HandleSpace::new();
        let mut teller = Teller {
            game: &game,
            viewer: PlayerId(0),
            handles: &mut handles,
            extra: &HashSet::new(),
            mentioned: HashSet::new(),
        };

        let event = teller.tell(&Proto::Moved {
            old,
            new,
            from: Zone::graveyard(PlayerId(1)),
            to: Zone::COMMAND,
            reason: ZoneReason::Other,
            part: false,
            arranged: None,
        }).expect("movement event");
        let moved = match event { GameEventView::ObjectMovedEvent(moved) => moved, other => panic!("{other:?}") };
        assert_eq!((moved.from_owner, moved.to_owner), (2, 2));
    }

    /// A choice made as one of several players in turn is told to every seat (CR 101.4b): a permanent chosen by name to both, a
    /// card chosen in a hand by name to its owner and as none - a card was chosen, not which - to the other (CR 101.4a). The
    /// records of one answer are one event; a "you may" or a payment is its own.
    #[test]
    fn a_choice_is_told_to_every_seat_a_card_in_a_hand_face_down() {
        let deck = vec!["Forest".to_string(); 20];
        let mut game = deal(&[deck.clone(), deck], 1, false, None).expect("a game");
        let (p1, p2) = (PlayerId(0), PlayerId(1));
        let in_hand = game.state.zone(Zone::hand(p1))[0];
        let mut forest = *game.state.obj(in_hand);
        forest.zone = Zone::BATTLEFIELD;
        let permanent = game.state.push_obj(forest);
        game.state.zone_push(Zone::BATTLEFIELD, permanent);
        let record = |serial: u32, choice: ChoiceMade, to: ChosenTo| Record {
            serial,
            turn: 3,
            step: Step::PrecombatMain,
            active: p1,
            cause: Cause::Turn,
            event: Event::Chose { player: p1, source: permanent, choice, to },
        };
        let records = [
            record(0, ChoiceMade::Object(permanent), ChosenTo::Sacrifice),
            record(1, ChoiceMade::Object(in_hand), ChosenTo::Sacrifice),
            record(2, ChoiceMade::May(false), ChosenTo::Choose),
            record(3, ChoiceMade::Paid(true), ChosenTo::Choose),
        ];
        let protos = Tracker::new(&game).collect(&game, &records, 0);
        assert_eq!(protos.len(), 3, "the two objects of one answer together, the may and the payment apart: {protos:?}");

        let told = |viewer: PlayerId| {
            let mut handles = HandleSpace::new();
            let mut teller = Teller { game: &game, viewer, handles: &mut handles, extra: &HashSet::new(), mentioned: HashSet::new() };
            protos.iter().map(|p| match teller.tell(p) {
                Some(GameEventView::ChoiceMadeEvent(e)) => e,
                other => panic!("{other:?}"),
            }).collect::<Vec<_>>()
        };
        let mine = told(p1);
        assert!(mine[0].objects.iter().all(|h| !h.is_none()), "the chooser sees both");
        let theirs = told(p2);
        assert_eq!((theirs[0].player, theirs[0].purpose), (1, CardChoicePurposeView::Sacrifice));
        assert!(!theirs[0].objects[0].is_none(), "the permanent is named");
        assert!(theirs[0].objects[1].is_none(), "the card in a hand is a card, face down");
        assert_eq!((theirs[1].may, theirs[1].paid), (Some(false), None));
        assert_eq!((theirs[2].may, theirs[2].paid), (None, Some(true)));
    }

    static FILLER: CardDef = CardDef { name: "Choice Told Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

    /// "You may put the top card of your library onto the battlefield if it's a land": asked whatever the card is (CR 400.2),
    /// as Nissa, Steward of Elements and Risen Reef ask. One player's own ability: its answer is told to no one.
    fn may_put_the_top_card_in(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
        g.ask(item.controller, RequestKind::May { source: item.object, purpose: Purpose::Optional })?;
        Ok(())
    }

    /// "Each player may [do something]", each in turn before anything is done: every answer is told as it is given.
    fn each_player_may(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
        g.choosing_in_turn(true, &mut |g| {
            for p in g.state().apnap().collect::<Vec<_>>() {
                g.ask(p, RequestKind::May { source: item.object, purpose: Purpose::Optional })?;
            }
            Ok(())
        })
    }

    static ASKER: CardDef = CardDef {
        name: "Choice Told Asker",
        types: TypeSet::of(&[CardType::Artifact]),
        abilities: &[
            ability(Cost::NONE, may_put_the_top_card_in, "{0}: You may put the top card of your library onto the battlefield if it's a land."),
            ability(Cost::NONE, each_player_may, "{0}: Each player may do it."),
        ],
        ..CardDef::BLANK
    };

    /// A game with the asker on the first player's battlefield, in their main phase, and the request its ability `index`
    /// asks first once activated and on its way to resolving.
    fn asked(index: u8) -> (Game, Request) {
        let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, &ASKER])));
        let deck = || vec![table.id_of(&FILLER); 20];
        let mut g = Game::new(table, &Setup { decks: vec![deck(), deck()], ..Default::default() });
        while !g.state.agenda.is_empty() {
            g.state.frame_remove(0);
        }
        g.state.update_turn(|t| {
            t.active = PlayerId(0);
            t.priority = PlayerId(0);
            t.set_step(Step::PrecombatMain);
        });
        g.state.frame_push(Frame::new(FrameKind::Priority));
        let id = g.state.push_obj(Obj::new(table.id_of(&ASKER), PlayerId(0), Zone::BATTLEFIELD));
        g.state.zone_push(Zone::BATTLEFIELD, id);
        g.run();
        let r = g.pending().cloned().expect("priority");
        let RequestKind::Priority { options } = &r.kind else { panic!("priority") };
        let option = options.iter().find(|o| o.source == Some(id) && o.kind == ActionKind::ActivateAbility && o.index == index).expect("offered");
        g.answer(r.id, r.player, Answer::Act(Action::of(option))).expect("a legal answer");
        loop {
            g.run();
            let r = g.pending().cloned().expect("a question");
            match &r.kind {
                RequestKind::Priority { .. } => g.answer(r.id, r.player, Answer::Pass).expect("a legal answer"),
                RequestKind::PayCosts { options, .. } => {
                    let pay = options.iter().find(|o| matches!(o.kind, ActionKind::ConfirmCasting | ActionKind::AssignMana)).expect("free").clone();
                    g.answer(r.id, r.player, Answer::Act(Action::of(&pay))).expect("a legal answer");
                }
                _ => return (g, r),
            }
        }
    }

    /// The choices each seat is told of the whole log.
    fn choices_told(game: &Game, viewer: PlayerId) -> Vec<ChoiceMadeEvent> {
        let protos = Tracker::new(game).collect(game, &game.log, 0);
        let mut handles = HandleSpace::new();
        let mut teller = Teller { game, viewer, handles: &mut handles, extra: &HashSet::new(), mentioned: HashSet::new() };
        protos.iter().filter_map(|p| match teller.tell(p) {
            Some(GameEventView::ChoiceMadeEvent(e)) => Some(e),
            _ => None,
        }).collect()
    }

    /// One player's own "you may" about a hidden card, answered yes with nothing done (Nissa's 0 with a card too large on
    /// top), goes out to no seat: a yes would say what the card is not.
    #[test]
    fn a_single_players_you_may_is_told_to_no_seat() {
        let (mut g, r) = asked(0);
        assert!(matches!(r.kind, RequestKind::May { .. }));
        g.answer(r.id, r.player, Answer::Yes).expect("a legal answer");
        g.run();
        for viewer in [PlayerId(0), PlayerId(1)] {
            assert!(choices_told(&g, viewer).is_empty(), "told to {viewer:?}");
        }
    }

    /// Several players answering in turn: the first's answer goes out to the second seat before the second answers.
    #[test]
    fn a_you_may_among_players_in_turn_is_told_to_the_next() {
        let (mut g, r) = asked(1);
        assert_eq!(r.player, PlayerId(0));
        g.answer(r.id, r.player, Answer::No).expect("a legal answer");
        g.run();
        assert_eq!(g.pending().map(|r| r.player), Some(PlayerId(1)));
        let told = choices_told(&g, PlayerId(1));
        assert_eq!(told.len(), 1);
        assert_eq!((told[0].player, told[0].may), (1, Some(false)));
    }

    /// The cards one move put on a library for their owner to arrange (CR 401.4) are told to another seat in the order of
    /// the handles it holds for them as the telling reaches the move - one minted earlier in the same step counting, as a
    /// card milled or revealed by the same resolution is - each with its reveal as it moved (CR 708.9), in the places the
    /// move's records had; the cards of another move, and every other record, where they happened. Their owner is told
    /// them as they happened.
    #[test]
    fn arranged_cards_are_told_to_another_seat_by_what_it_knew_of_them() {
        let deck = vec!["Forest".to_string(); 20];
        let mut game = deal(&[deck.clone(), deck], 1, false, None).expect("a game");
        let (p1, p2) = (PlayerId(0), PlayerId(1));
        let hand = game.state.zone(Zone::hand(p1)).to_vec();
        let library = Zone::library(p1);
        let arrived = |game: &mut Game, old: ObjectId| {
            let mut card = *game.state.obj(old);
            card.zone = library;
            let new = game.state.push_obj(card);
            game.state.zone_insert(library, 0, new);
            new
        };
        let (a, b, c) = (hand[0], hand[1], hand[2]);
        let (a2, b2, c2) = (arrived(&mut game, a), arrived(&mut game, b), arrived(&mut game, c));
        let moved = |old: ObjectId, new: ObjectId, by: u32| Proto::Moved { old, new, from: Zone::hand(p1), to: library, reason: ZoneReason::Other, part: false, arranged: Some(by) };
        let protos = [
            // The first card is first seen in the step itself, revealed before the move.
            Proto::Revealed { player: p1, cards: vec![a] },
            moved(a, a2, 1),
            Proto::Revealed { player: p1, cards: vec![a2] },
            moved(b, b2, 1),
            Proto::Revealed { player: p1, cards: vec![b2] },
            Proto::Life { player: p1, delta: -1, total: 19 },
            moved(c, c2, 2),
        ];
        let extra: HashSet<ObjectId> = [a, a2, b2].into_iter().collect();
        // Each event told, by its place: its kind and the handles it names.
        let told = |viewer: PlayerId| {
            let mut handles = HandleSpace::new();
            // The viewer saw the second card before the step.
            handles.handle(b);
            let mut teller = Teller { game: &game, viewer, handles: &mut handles, extra: &extra, mentioned: HashSet::new() };
            teller
                .tell_all(&protos)
                .into_iter()
                .map(|(place, event)| match event {
                    GameEventView::ObjectMovedEvent(e) => (place, "moved", vec![e.object.0]),
                    GameEventView::CardsRevealedEvent(e) => (place, "revealed", e.cards.iter().map(|h| h.0).collect()),
                    GameEventView::LifeChangedEvent(_) => (place, "life", vec![]),
                    other => panic!("{other:?}"),
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            told(p2),
            [(0, "revealed", vec![2]), (1, "moved", vec![1]), (2, "revealed", vec![1]), (3, "moved", vec![2]), (4, "revealed", vec![2]), (5, "life", vec![]), (6, "moved", vec![0])],
            "by the handles it holds as the move is reached, each with its reveal"
        );
        assert_eq!(
            told(p1),
            [(0, "revealed", vec![2]), (1, "moved", vec![2]), (2, "revealed", vec![2]), (3, "moved", vec![1]), (4, "revealed", vec![1]), (5, "life", vec![]), (6, "moved", vec![0])],
            "the owner is told them as they happened"
        );
    }

    #[test]
    fn commander_damage_loss_reason_reaches_the_player_lost_event() {
        let cards = cantrip_engine::cards();
        let deck = vec![cards.find("Forest").expect("Forest"); 20];
        let game = Game::new(cards, &Setup { decks: vec![deck.clone(), deck], ..Default::default() });
        let player = PlayerId(1);
        let mut tracker = Tracker::new(&game);
        let record = Record {
            serial: 0,
            turn: 1,
            step: Step::Upkeep,
            active: player,
            cause: Cause::Turn,
            event: Event::GameLost { player, reason: LossReason::CommanderDamage, had: None },
        };
        let proto = tracker.collect(&game, &[record], 0).into_iter().find(|proto| matches!(proto, Proto::Lost { .. })).expect("loss proto");
        assert!(matches!(&proto, Proto::Lost { player: lost, reason: LossReasonView::CommanderDamage } if *lost == player));

        let mut handles = HandleSpace::new();
        let mut teller = Teller { game: &game, viewer: PlayerId(0), handles: &mut handles, extra: &HashSet::new(), mentioned: HashSet::new() };
        let event = teller.tell(&proto).expect("player lost event");
        assert!(matches!(event, GameEventView::PlayerLostEvent(PlayerLostEvent { player: 2, reason: LossReasonView::CommanderDamage })));
    }
}
