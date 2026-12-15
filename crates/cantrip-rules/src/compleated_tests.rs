//! Compleated (CR 702.150a, `cantrip_mechanics::compleated`): a planeswalker whose caster chose to pay life for Phyrexian
//! mana symbols of its cost enters with two fewer loyalty counters for each. Over test cards: all mana, one symbol and two
//! paid with life, life paid while casting for another part of the cost (the rulings: not counted), a copy of the spell
//! (not cast, CR 707.10), a card put onto the battlefield without being cast, one cast again after it left (CR 400.7), a
//! doubler of counters ordered with it by the player it enters under (CR 616.1; the rulings: other replacement effects
//! apply as normal), more taken than it has (none, CR 107.1b), and counters put on it later or other planeswalkers entering
//! while it is on the battlefield (its own entry only).

use crate::{Cx, Game, Setup};
use cantrip_api::*;
use cantrip_mechanics::compleated::COMPLEATED;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);

static FILLER: CardDef = CardDef { name: "Compleated Test Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

/// A planeswalker with compleated for {1}{B/P}{B/P}, loyalty 6.
static WALKER: CardDef = CardDef {
    name: "Compleated Test Walker",
    cost: mana("{1}{B/P}{B/P}"),
    has_cost: true,
    types: TypeSet::of(&[CardType::Planeswalker]),
    loyalty: Some(6),
    replacements: &[COMPLEATED],
    ..CardDef::BLANK
};

/// A planeswalker with compleated for {1}{B/P}, loyalty 4, that costs 2 life more to cast (CR 118.8): life paid while
/// casting it that pays for no Phyrexian symbol.
static TAXED: CardDef = CardDef {
    name: "Compleated Test Taxed Walker",
    cost: mana("{1}{B/P}"),
    has_cost: true,
    types: TypeSet::of(&[CardType::Planeswalker]),
    loyalty: Some(4),
    additional_cost: Some(Cost::pay_life(2)),
    replacements: &[COMPLEATED],
    ..CardDef::BLANK
};

/// A planeswalker with compleated for {B/P}{B/P}, loyalty 3: both symbols paid with life take more than it has.
static FRAIL: CardDef = CardDef {
    name: "Compleated Test Frail Walker",
    cost: mana("{B/P}{B/P}"),
    has_cost: true,
    types: TypeSet::of(&[CardType::Planeswalker]),
    loyalty: Some(3),
    replacements: &[COMPLEATED],
    ..CardDef::BLANK
};

/// "If an effect would put one or more counters on a permanent you control, it puts twice that many of those counters on
/// that permanent instead" (Doubling Season's): a permanent's entering counters too.
fn effect_puts_counters_on_your_permanent(q: &dyn Query, asker: &Asker, proposal: &Proposal) -> bool {
    let Proposal::Counters(c) = proposal else { return false };
    c.effect && c.controller == asker.controller && (c.entering || q.is_on_battlefield(c.object)) && c.counts.iter().any(|&n| n > 0)
}

fn twice_that_many(_: &dyn Query, _: &Asker, proposal: &mut Proposal) {
    if let Proposal::Counters(c) = proposal {
        for n in c.counts.iter_mut().filter(|n| **n > 0) {
            *n *= 2;
        }
    }
}

static DOUBLER: CardDef = CardDef {
    name: "Compleated Test Doubler",
    types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::Counters, effect_puts_counters_on_your_permanent, twice_that_many, "puts twice that many counters instead")],
    ..CardDef::BLANK
};

/// "Copy target planeswalker spell": the one on the stack below it.
fn copy_the_planeswalker_spell(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let spell = g.state().stack.iter().find(|i| i.kind == StackKind::Spell && i.object != item.object && g.chars(i.object).is(CardType::Planeswalker)).map(|i| i.object);
    if let Some(spell) = spell {
        g.copy_spell(spell, item.controller, false)?;
    }
    Ok(())
}

static FORK: CardDef = CardDef {
    name: "Compleated Test Fork",
    cost: mana("{0}"),
    has_cost: true,
    types: TypeSet::of(&[CardType::Instant]),
    spell: spell(&[], copy_the_planeswalker_spell),
    ..CardDef::BLANK
};

/// "Return each planeswalker you control to its owner's hand."
fn return_your_planeswalkers(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let walkers: Vec<ObjectId> = g.state().battlefield().iter().copied().filter(|&id| g.controller(id) == item.controller && g.chars(id).is(CardType::Planeswalker)).collect();
    g.return_to_hand(&walkers);
    Ok(())
}

static BOUNCE: CardDef = CardDef {
    name: "Compleated Test Bounce",
    cost: mana("{0}"),
    has_cost: true,
    types: TypeSet::of(&[CardType::Instant]),
    spell: spell(&[], return_your_planeswalkers),
    ..CardDef::BLANK
};

/// "Put two loyalty counters on each planeswalker you control."
fn two_loyalty_on_your_planeswalkers(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let walkers: Vec<ObjectId> = g.state().battlefield().iter().copied().filter(|&id| g.controller(id) == item.controller && g.chars(id).is(CardType::Planeswalker)).collect();
    for walker in walkers {
        g.add_counters(walker, CounterKind::Loyalty, 2);
    }
    Ok(())
}

static GROW: CardDef = CardDef {
    name: "Compleated Test Grow",
    cost: mana("{0}"),
    has_cost: true,
    types: TypeSet::of(&[CardType::Instant]),
    spell: spell(&[], two_loyalty_on_your_planeswalkers),
    ..CardDef::BLANK
};

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// Your main phase with priority and an empty stack.
fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, &WALKER, &TAXED, &FRAIL, &DOUBLER, &FORK, &BOUNCE, &GROW])));
    let deck = || vec![table.id_of(&FILLER); 20];
    let mut g = Game::new(table, &Setup { decks: vec![deck(), deck()], ..Default::default() });
    g.verify = true;
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.update_turn(|t| {
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    g.state.frame_push(Frame::new(FrameKind::Priority));
    g
}

fn put(g: &mut Game, def: &'static CardDef, zone: Zone) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), YOU, zone));
    g.state.zone_push(zone, id);
    id
}

fn add_black(g: &mut Game, amount: u32) {
    let source = g.state.zone(Zone::library(YOU))[0];
    g.state.add_mana(YOU, Mana::B, amount, source, None, ManaLasts::Step, false);
}

fn next(g: &mut Game) -> Request {
    g.run();
    g.pending().cloned().expect("a question")
}

/// Casts `card` from the hand, paying life for the Phyrexian symbols at `with_life` (their indices in the announcement)
/// and the rest from the pool, and returns the spell.
fn cast(g: &mut Game, card: ObjectId, with_life: &[u8]) -> ObjectId {
    let r = next(g);
    let RequestKind::Priority { options } = &r.kind else { panic!("expected priority, got {:?}", r.kind) };
    let option = options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(card)).expect("the cast is offered").clone();
    g.answer(r.id, r.player, Answer::Act(Action::of(&option))).expect("a legal answer");
    loop {
        let r = next(g);
        match &r.kind {
            RequestKind::ChooseModes { modes, .. } if modes.iter().all(|m| matches!(m, Label::PayLife(_))) => {
                g.answer(r.id, r.player, Answer::Modes(with_life.to_vec())).expect("a legal answer");
            }
            RequestKind::PayCosts { options, .. } => {
                let pay = options.iter().find(|o| matches!(o.kind, ActionKind::ConfirmCasting | ActionKind::AssignMana)).expect("the pool pays").clone();
                g.answer(r.id, r.player, Answer::Act(Action::of(&pay))).expect("a legal answer");
            }
            _ => break,
        }
    }
    g.state.stack.last().expect("the spell is on the stack").object
}

/// Passes priority until the stack is empty, ordering replacement effects with compleated's first or last as `compleated_first`
/// says, and returns how many times the player was asked to order them.
fn resolve_all(g: &mut Game, compleated_first: bool) -> usize {
    let mut asked = 0;
    for _ in 0..100 {
        let r = next(g);
        match &r.kind {
            RequestKind::Priority { .. } if g.state.stack.is_empty() => return asked,
            RequestKind::Priority { .. } => g.answer(r.id, r.player, Answer::Pass).expect("a legal answer"),
            RequestKind::ChooseReplacement { hints, .. } => {
                asked += 1;
                let compleated = hints.iter().position(|h| h.starts_with("compleated")).expect("compleated is offered");
                let pick = if compleated_first { compleated } else { (0..hints.len()).find(|&i| i != compleated).expect("another effect") };
                g.answer(r.id, r.player, Answer::Index(pick as u8)).expect("a legal answer");
            }
            other => panic!("unexpected question {other:?}"),
        }
    }
    panic!("the stack did not empty");
}

/// The loyalty of each planeswalker of `def` on the battlefield, in order.
fn loyalties(g: &Game, def: &'static CardDef) -> Vec<i32> {
    let card = g.cards.id_of(def);
    g.state.battlefield().iter().filter(|&&id| g.state.obj(id).card == card).map(|&id| g.state.obj(id).counters(CounterKind::Loyalty)).collect()
}

/// Cast with `with_life` symbols paid with life and the rest with mana, it enters with two fewer for each of them.
fn enters_with(with_life: &[u8]) -> (i32, i32) {
    let mut g = game();
    add_black(&mut g, 3 - with_life.len() as u32);
    let card = put(&mut g, &WALKER, Zone::hand(YOU));
    cast(&mut g, card, with_life);
    assert_eq!(resolve_all(&mut g, true), 0, "nothing to order");
    (loyalties(&g, &WALKER)[0], g.state.player(YOU).life)
}

#[test]
fn cast_for_mana_alone_it_enters_with_all_its_loyalty() {
    assert_eq!(enters_with(&[]), (6, 20));
}

#[test]
fn one_symbol_paid_with_life_takes_two_counters() {
    assert_eq!(enters_with(&[0]), (4, 18));
}

#[test]
fn each_symbol_paid_with_life_takes_two_counters() {
    assert_eq!(enters_with(&[0, 1]), (2, 16));
}

/// The rulings: life paid while casting it for anything but a Phyrexian symbol does not reduce its loyalty.
#[test]
fn life_paid_for_another_part_of_the_cost_takes_no_counter() {
    let mut g = game();
    add_black(&mut g, 2);
    let card = put(&mut g, &TAXED, Zone::hand(YOU));
    cast(&mut g, card, &[]);
    resolve_all(&mut g, true);
    assert_eq!((loyalties(&g, &TAXED), g.state.player(YOU).life), (vec![4], 18));

    let mut g = game();
    add_black(&mut g, 1);
    let card = put(&mut g, &TAXED, Zone::hand(YOU));
    cast(&mut g, card, &[0]);
    resolve_all(&mut g, true);
    assert_eq!((loyalties(&g, &TAXED), g.state.player(YOU).life), (vec![2], 16));
}

/// CR 707.10: a copy of the spell was not cast, so no player chose to pay life for it, and the token it becomes enters with
/// all its loyalty (CR 707.10f, 306.5b); the original, cast with both symbols paid with life, with two.
#[test]
fn a_copy_of_the_spell_enters_with_all_its_loyalty() {
    let mut g = game();
    add_black(&mut g, 1);
    let card = put(&mut g, &WALKER, Zone::hand(YOU));
    let fork = put(&mut g, &FORK, Zone::hand(YOU));
    let spell = cast(&mut g, card, &[0, 1]);
    cast(&mut g, fork, &[]);
    resolve_all(&mut g, true);
    let copies = g.log.iter().filter(|r| matches!(r.event, Event::Copied { original, .. } if original == spell)).count();
    assert_eq!(copies, 1, "the spell was copied");
    let token = |g: &Game, id: ObjectId| g.state.obj(id).token;
    let walkers: Vec<(bool, i32)> = g.state.battlefield().iter().map(|&id| (token(&g, id), g.state.obj(id).counters(CounterKind::Loyalty))).collect();
    assert!(walkers.contains(&(true, 6)), "{walkers:?}");
    assert!(walkers.contains(&(false, 2)), "{walkers:?}");
}

/// CR 107.1b: two fewer for each symbol paid with life past the loyalty it would enter with is none, never fewer - it
/// enters with no loyalty counter and is put into its owner's graveyard (CR 704.5i). No printed compleated planeswalker
/// pays more than its loyalty takes, so this is a test card's.
#[test]
fn more_than_its_loyalty_leaves_none() {
    let mut g = game();
    let card = put(&mut g, &FRAIL, Zone::hand(YOU));
    cast(&mut g, card, &[0, 1]);
    resolve_all(&mut g, true);
    let frail = g.cards.id_of(&FRAIL);
    let entered = g.log.iter().any(|r| matches!(r.event, Event::Entered { permanent, .. } if g.state.obj(permanent).card == frail));
    assert!(entered, "it entered");
    assert!(loyalties(&g, &FRAIL).is_empty(), "it is no longer on the battlefield");
    assert_eq!(g.state.zone(Zone::graveyard(YOU)).iter().filter(|&&id| g.state.obj(id).card == frail).count(), 1, "it died with no loyalty");
    assert_eq!(g.state.player(YOU).life, 16);
}

/// Compleated replaces only how its own permanent enters: counters an effect puts on it later are all put on, and another
/// planeswalker entering while it is on the battlefield - cast for mana alone, or one not cast - has all its loyalty.
#[test]
fn only_its_own_entry_is_replaced() {
    let mut g = game();
    add_black(&mut g, 4);
    let card = put(&mut g, &WALKER, Zone::hand(YOU));
    let grow = put(&mut g, &GROW, Zone::hand(YOU));
    let second = put(&mut g, &WALKER, Zone::hand(YOU));
    cast(&mut g, card, &[0, 1]);
    resolve_all(&mut g, true);
    assert_eq!(loyalties(&g, &WALKER), [2]);
    cast(&mut g, grow, &[]);
    resolve_all(&mut g, true);
    assert_eq!(loyalties(&g, &WALKER), [4]);
    cast(&mut g, second, &[]);
    resolve_all(&mut g, true);
    let third = put(&mut g, &WALKER, Zone::graveyard(YOU));
    cantrip_api::Game::put_onto_battlefield(&mut cx(&mut g), third, YOU, false).expect("it enters");
    assert_eq!(loyalties(&g, &WALKER), [4, 6, 6]);
}

/// A permanent put onto the battlefield without being cast: no player cast it, and it enters with all its loyalty.
#[test]
fn a_permanent_not_cast_enters_with_all_its_loyalty() {
    let mut g = game();
    let card = put(&mut g, &WALKER, Zone::graveyard(YOU));
    cantrip_api::Game::put_onto_battlefield(&mut cx(&mut g), card, YOU, false).expect("it enters");
    assert_eq!(loyalties(&g, &WALKER), [6]);
}

/// CR 400.7: one that leaves and is cast again is a new object, and only the new cast's payment counts - with mana alone,
/// all its loyalty, whatever the first cast paid.
#[test]
fn cast_again_it_is_judged_by_the_new_cast() {
    let mut g = game();
    // One for the first cast's generic mana, three for the second's whole cost.
    add_black(&mut g, 4);
    let card = put(&mut g, &WALKER, Zone::hand(YOU));
    let bounce = put(&mut g, &BOUNCE, Zone::hand(YOU));
    cast(&mut g, card, &[0, 1]);
    resolve_all(&mut g, true);
    assert_eq!(loyalties(&g, &WALKER), [2]);
    cast(&mut g, bounce, &[]);
    resolve_all(&mut g, true);
    let walker = g.cards.id_of(&WALKER);
    let back = g.state.zone(Zone::hand(YOU)).iter().copied().find(|&id| g.state.obj(id).card == walker).expect("back in the hand");
    cast(&mut g, back, &[]);
    resolve_all(&mut g, true);
    assert_eq!(loyalties(&g, &WALKER), [6]);
}

/// CR 616.1, the rulings: a doubler of the counters it enters with applies as normal, in the order the player it enters under
/// chooses - compleated first, (6 - 2) * 2; the doubler first, 6 * 2 - 2.
#[test]
fn another_counter_replacement_is_ordered_with_it() {
    for (compleated_first, loyalty) in [(true, 8), (false, 10)] {
        let mut g = game();
        put(&mut g, &DOUBLER, Zone::BATTLEFIELD);
        add_black(&mut g, 2);
        let card = put(&mut g, &WALKER, Zone::hand(YOU));
        cast(&mut g, card, &[0]);
        assert_eq!(resolve_all(&mut g, compleated_first), 1, "the order is asked");
        assert_eq!(loyalties(&g, &WALKER), [loyalty]);
    }
}
