//! An ability that triggers on a spell or ability resolving (`Event::Resolved`, CR 608.2n): it triggers once what resolved has
//! left the stack, and a game with no such ability records the same history and looks for nothing.

use crate::{Cx, Game, Setup};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);

static FILLER: CardDef = CardDef { name: "Resolved Test Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

/// "I / II / III - Nothing." Mana value 3.
static SAGA: CardDef = CardDef {
    name: "Resolved Test Saga",
    cost: mana("{2}{B}"),
    has_cost: true,
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Saga]),
    abilities: &[chapter(1, nothing, "I \u{2014} Nothing."), chapter(2, nothing, "II \u{2014} Nothing."), chapter(3, nothing, "III \u{2014} Nothing.")],
    ..CardDef::BLANK
};

static BEAR: CardDef = CardDef { name: "Resolved Test Bear", types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2), ..CardDef::BLANK };

/// An instant for {0} that does nothing.
static TRICK: CardDef = CardDef { name: "Resolved Test Trick", cost: ManaCost::ZERO, has_cost: true, types: TypeSet::of(&[CardType::Instant]), spell: spell(&[], nothing), ..CardDef::BLANK };

/// What resolved is no longer on the stack (CR 608.2n), and a spell is in its graveyard.
fn it_has_left_the_stack(q: &dyn Query, _: ObjectId, event: &Event) -> Option<Fired> {
    let Event::Resolved { serial, .. } = *event else { return None };
    if q.state().stack.iter().any(|i| i.serial == serial) { None } else { Fired::PLAIN }
}

fn gain_one(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.gain_life(item.controller, 1);
    Ok(())
}

/// "The first time each turn a spell or ability has resolved and left the stack, you gain 1 life."
static WITNESS: CardDef = CardDef {
    name: "Resolved Test Witness",
    abilities: &[triggered(when(EventMask::RESOLVED, it_has_left_the_stack), gain_one, "Whenever a spell or ability resolves, you gain 1 life.").triggers_each_turn(1)],
    ..BEAR
};

fn a_spell(_: &dyn Query, _: ObjectId, event: &Event) -> Option<Fired> {
    matches!(event, Event::Resolved { ability, .. } if ability.is_spell()).then_some(Fired::default())
}

/// "Whenever a spell resolves, you gain 1 life."
static SPELL_WITNESS: CardDef = CardDef {
    name: "Resolved Test Spell Witness",
    abilities: &[triggered(when(EventMask::RESOLVED, a_spell), gain_one, "Whenever a spell resolves, you gain 1 life.")],
    ..BEAR
};

const CARDS: [&CardDef; 6] = [&FILLER, &SAGA, &BEAR, &TRICK, &WITNESS, &SPELL_WITNESS];

fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new(CARDS)));
    let deck = || vec![table.id_of(&FILLER); 20];
    let mut g = Game::new(table, &Setup { decks: vec![deck(), deck()], ..Default::default() });
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.update_turn(|t| {
        t.number = 3;
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    g.state.frame_push(Frame::new(FrameKind::Priority));
    g.verify = true;
    g
}

fn cx(g: &mut Game) -> Cx<'_> {
    Cx { g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: Some(YOU), producing: None, reached: None }
}

fn put_for(g: &mut Game, def: &'static CardDef, zone: Zone, player: PlayerId) -> ObjectId {
    let mut obj = Obj::new(g.cards.id_of(def), player, zone);
    obj.timestamp = g.state.timestamp();
    let id = g.state.push_obj(obj);
    g.state.zone_push(zone, id);
    if !def.statics.is_empty() {
        g.state.see_statics();
    }
    id
}

fn put(g: &mut Game, def: &'static CardDef) -> ObjectId {
    put_for(g, def, Zone::BATTLEFIELD, YOU)
}

/// `def` on your battlefield with `lore` lore counters that nothing saw put there.
fn saga_at(g: &mut Game, def: &'static CardDef, lore: i32) -> ObjectId {
    let saga = put(g, def);
    let mut counts = [0; CounterKind::COUNT];
    counts[CounterKind::Lore as usize] = lore;
    crate::counters::place_arrived(&mut cx(g), saga, counts, YOU, &mut Vec::new());
    saga
}

/// Puts `n` lore counters on `saga`: the chapters they reach are on the stack, with you to act.
fn reach(g: &mut Game, saga: ObjectId, n: i32) {
    cantrip_api::Game::add_counters(&mut cx(g), saga, CounterKind::Lore, n);
    to_priority(g);
}

/// Answers whatever is asked until a player may act.
fn to_priority(g: &mut Game) {
    loop {
        g.run();
        let r = g.pending().cloned().expect("a question");
        let answer = match &r.kind {
            RequestKind::Priority { .. } => return,
            RequestKind::OrderTriggers { sources, .. } => Answer::Order((0..sources.len() as u32).collect()),
            other => panic!("unexpected {other:?}"),
        };
        g.answer(r.id, r.player, answer).expect("a legal answer");
    }
}

/// Both players pass: the top of the stack resolves, and what it triggered is on the stack.
fn resolve_top(g: &mut Game) {
    let count = g.state.stack.len();
    assert!(count > 0, "something to resolve");
    let top = g.state.stack[count - 1].serial;
    while g.state.stack.iter().any(|i| i.serial == top) {
        let r = g.pending().cloned().expect("a question");
        g.answer(r.id, r.player, Answer::Pass).expect("a legal answer");
        to_priority(g);
    }
}

fn resolve_all(g: &mut Game) {
    while !g.state.stack.is_empty() {
        resolve_top(g);
    }
}

fn life(g: &Game, player: PlayerId) -> i32 {
    i32::from(g.state.player(player).life)
}

fn sources_on_stack(g: &Game) -> Vec<ObjectId> {
    g.state.stack.iter().map(|i| i.object).collect()
}

/// CR 608.2n, Tom Bombadil's ruling: it triggers once the ability has been removed from the stack, not while it is still there;
/// a spell's resolution is over once it is in the graveyard.
#[test]
fn it_triggers_once_the_spell_or_ability_has_left_the_stack() {
    let mut g = game();
    let witness = put(&mut g, &WITNESS);
    let saga = saga_at(&mut g, &SAGA, 0);
    reach(&mut g, saga, 1);
    resolve_top(&mut g);
    assert_eq!(sources_on_stack(&g), [witness]);

    let mut g = game();
    let witness = put(&mut g, &WITNESS);
    let trick = put_for(&mut g, &TRICK, Zone::hand(YOU), YOU);
    to_priority(&mut g);
    cast(&mut g, trick);
    resolve_top(&mut g);
    assert_eq!(sources_on_stack(&g), [witness]);
    assert_eq!(g.state.zone(Zone::graveyard(YOU)).len(), 1);
}

/// Casts `card`, which costs {0}, from your hand.
fn cast(g: &mut Game, card: ObjectId) {
    loop {
        let r = g.pending().cloned().expect("a question");
        let option = match &r.kind {
            RequestKind::Priority { .. } if !g.state.zone(Zone::hand(YOU)).contains(&card) => return,
            RequestKind::Priority { options } => options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(card)).expect("it may be cast").clone(),
            RequestKind::PayCosts { options, .. } => options.iter().find(|o| matches!(o.kind, ActionKind::ConfirmCasting | ActionKind::AssignMana)).expect("it costs nothing").clone(),
            other => panic!("unexpected {other:?}"),
        };
        g.answer(r.id, r.player, Answer::Act(Action::of(&option))).expect("a legal answer");
        g.run();
    }
}

/// With nothing in the game that listens, whatever the card table holds, nothing is looked for; the history is the same with
/// and without a listener, each resolution one record, of the same cause.
#[test]
fn nothing_is_looked_for_without_a_listener_and_the_record_is_the_same() {
    let play = |def: &'static CardDef| {
        let mut g = game();
        put(&mut g, def);
        let cards = g.cards;
        let saga = saga_at(&mut g, &SAGA, 1);
        reach(&mut g, saga, 1);
        let listened = crate::settle::listened(&cx(&mut g), &cards.resolved);
        resolve_all(&mut g);
        let at = g.log.iter().position(|r| matches!(r.event, Event::Resolved { .. })).expect("it resolved");
        (listened, g.log.clone(), g.log[at].cause, saga)
    };
    let (quiet, log, cause, saga) = play(&BEAR);
    let (loud, with, _, _) = play(&SPELL_WITNESS);
    assert_eq!((quiet, loud), (false, true));
    assert!(log == with, "a chapter is no spell and triggers nothing: the same history");
    assert!(matches!(cause, Cause::Ability { source, ability } if source == saga && ability.index == 1));
}

/// A listener counts wherever its ability came from: a copy effect, or a resolved effect that gave it (CR 613.1a, 613.1f).
#[test]
fn a_listener_is_found_however_it_has_the_ability() {
    let mut g = game();
    let bear = put(&mut g, &BEAR);
    let values = Copiable::of(g.cards.id_of(&WITNESS));
    cantrip_api::Game::become_copy(&mut cx(&mut g), bear, bear, values, Duration::Indefinite);
    let saga = saga_at(&mut g, &SAGA, 0);
    reach(&mut g, saga, 1);
    resolve_all(&mut g);
    assert_eq!(life(&g, YOU), 21, "a copy");

    let mut g = game();
    let bear = put(&mut g, &BEAR);
    let given = AbilityRef { card: g.cards.id_of(&WITNESS), index: 0 };
    cantrip_api::Game::add_effect(&mut cx(&mut g), bear, bear, EffectKind::AddAbility(given), Duration::Indefinite);
    let saga = saga_at(&mut g, &SAGA, 0);
    reach(&mut g, saga, 1);
    resolve_all(&mut g);
    assert_eq!(life(&g, YOU), 21, "given by an effect");
}
