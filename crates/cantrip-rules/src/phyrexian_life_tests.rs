//! How many Phyrexian mana symbols a spell's caster chose to pay 2 life for (CR 107.4f, 601.2b) is recorded with the cast
//! (`Event::PaidPhyrexianLife`), what compleated reads (CR 702.150a): none for a spell paid for with mana alone, one record
//! of each symbol paid with life, never the life paid for another part of the cost (compleated's rulings), and nothing
//! for a copy of the spell, which was not cast (CR 707.10). Over test cards.

use crate::{Cx, Game, Setup, ops};
use cantrip_api::*;
use cantrip_state::{ContinuousEffect, Duration, EffectKind, Frame, FrameKind, Words};

const YOU: PlayerId = PlayerId(0);

static FILLER: CardDef = CardDef { name: "Phyrexian Test Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

/// A planeswalker for {1}{B/P}{B/P}.
static WALKER: CardDef = CardDef {
    name: "Phyrexian Test Walker",
    cost: mana("{1}{B/P}{B/P}"),
    has_cost: true,
    types: TypeSet::of(&[CardType::Planeswalker]),
    loyalty: Some(6),
    ..CardDef::BLANK
};

/// A planeswalker for {1}{B/P} that costs 2 life more to cast (CR 118.8): life paid while casting it that pays for no
/// Phyrexian symbol.
static TAXED: CardDef = CardDef {
    name: "Phyrexian Test Taxed Walker",
    cost: mana("{1}{B/P}"),
    has_cost: true,
    types: TypeSet::of(&[CardType::Planeswalker]),
    loyalty: Some(4),
    additional_cost: Some(Cost { life: 2, ..Cost::NONE }),
    ..CardDef::BLANK
};

/// A planeswalker for {B/P} alone.
static ONE: CardDef = CardDef { name: "Phyrexian Test One", cost: mana("{B/P}"), loyalty: Some(1), ..WALKER };

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// Your main phase with priority, an empty stack, and `black` black mana in your pool.
fn game(black: u32) -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, &WALKER, &TAXED, &ONE])));
    let deck = || vec![table.id_of(&FILLER); 20];
    let mut g = Game::new(table, &Setup { decks: vec![deck(), deck()], ..Default::default() });
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.update_turn(|t| {
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    g.state.frame_push(Frame::new(FrameKind::Priority));
    if black > 0 {
        let source = g.state.zone(Zone::library(YOU))[0];
        g.state.add_mana(YOU, Mana::B, black, source, None, ManaLasts::Step, false);
    }
    g
}

fn put(g: &mut Game, def: &'static CardDef, zone: Zone) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), YOU, zone));
    g.state.zone_push(zone, id);
    id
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
    let options: Vec<_> = options.iter().filter(|o| crate::actions::looks(&g, YOU, o)).cloned().collect();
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

/// The symbols paid with life the history records for `spell`, checked to come before its `Cast` where there is one.
fn recorded(g: &mut Game, spell: ObjectId) -> Option<u32> {
    let cx = cx(g);
    let mut paid = None;
    let mut cast = false;
    for r in cx.history().all() {
        match r.event {
            Event::PaidPhyrexianLife { spell: s, symbols } if s == spell => {
                assert!(paid.is_none(), "recorded once");
                assert!(!cast, "recorded before its `Cast`");
                paid = Some(symbols);
            }
            Event::Cast(c) if c.spell == spell => cast = true,
            _ => {}
        }
    }
    paid
}

fn life(g: &Game) -> i32 {
    g.state.player(YOU).life
}

/// Every symbol paid with its color's mana: nothing is recorded, and no life is paid.
#[test]
fn a_spell_paid_for_with_mana_alone_records_no_symbol() {
    let mut g = game(3);
    let card = put(&mut g, &WALKER, Zone::hand(YOU));
    let spell = cast(&mut g, card, &[]);
    assert_eq!(recorded(&mut g, spell), None);
    assert_eq!(life(&g), 20);
}

/// One of the two symbols paid with 2 life: one is recorded.
#[test]
fn one_symbol_paid_with_life_is_recorded_as_one() {
    let mut g = game(2);
    let card = put(&mut g, &WALKER, Zone::hand(YOU));
    let spell = cast(&mut g, card, &[1]);
    assert_eq!(recorded(&mut g, spell), Some(1));
    assert_eq!(life(&g), 18);
}

/// Both symbols paid with life: two are recorded, 4 life paid.
#[test]
fn every_symbol_paid_with_life_is_counted() {
    let mut g = game(1);
    let card = put(&mut g, &WALKER, Zone::hand(YOU));
    let spell = cast(&mut g, card, &[0, 1]);
    assert_eq!(recorded(&mut g, spell), Some(2));
    assert_eq!(life(&g), 16);
}

/// Life paid while casting for another part of the cost (CR 118.8) is no Phyrexian symbol paid with life (compleated's
/// rulings): with its symbol paid with mana, nothing is recorded though 2 life was paid; with it paid with life, one.
#[test]
fn life_paid_for_another_part_of_the_cost_is_not_counted() {
    let mut g = game(2);
    let card = put(&mut g, &TAXED, Zone::hand(YOU));
    let spell = cast(&mut g, card, &[]);
    assert_eq!(recorded(&mut g, spell), None);
    assert_eq!(life(&g), 18);

    let mut g = game(1);
    let card = put(&mut g, &TAXED, Zone::hand(YOU));
    let spell = cast(&mut g, card, &[0]);
    assert_eq!(recorded(&mut g, spell), Some(1));
    assert_eq!(life(&g), 16);
}

/// Paying 2 life for a Phyrexian symbol is only announced as the spell is (CR 601.2b), before the mana abilities' window that
/// may change what may be paid (601.2g): at 3 life both symbols may be announced for life, and the 4 life, which can't be
/// paid then (CR 119.4), is refused as it is paid (601.2h) and the cast taken back (CR 734.1) - the card in the hand, the
/// life and the pool as they were. Announcing one, the cast goes ahead (1 life left).
#[test]
fn life_announced_beyond_what_can_be_paid_is_refused_at_payment_and_the_cast_taken_back() {
    let mut g = game(3);
    g.state.update_player(YOU, |p| p.life = 3);
    let card = put(&mut g, &WALKER, Zone::hand(YOU));
    let r = next(&mut g);
    let RequestKind::Priority { options } = &r.kind else { panic!("expected priority, got {:?}", r.kind) };
    let options: Vec<_> = options.iter().filter(|o| crate::actions::looks(&g, YOU, o)).cloned().collect();
    let option = options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(card)).expect("the cast is offered").clone();
    g.answer(r.id, r.player, Answer::Act(Action::of(&option))).expect("a legal answer");
    let mut asked = None;
    loop {
        let r = next(&mut g);
        match &r.kind {
            RequestKind::ChooseModes { modes, at_most, affordable, .. } if modes.iter().all(|m| matches!(m, Label::PayLife(_))) => {
                asked = Some((*at_most, affordable.clone()));
                g.answer(r.id, r.player, Answer::Modes(vec![0, 1])).expect("both may be announced");
            }
            RequestKind::PayCosts { options, .. } => {
                let Some(pay) = options.iter().find(|o| matches!(o.kind, ActionKind::ConfirmCasting | ActionKind::AssignMana)).cloned() else { break };
                g.answer(r.id, r.player, Answer::Act(Action::of(&pay))).expect("a legal answer");
            }
            _ => break,
        }
    }
    assert_eq!(asked, Some((2, Vec::new())), "both may be announced; none is advised, the mana covering them all");
    assert!(g.state.stack.is_empty(), "refused as it is paid");
    assert!(g.state.zone(Zone::hand(YOU)).contains(&card), "taken back to the hand");
    assert_eq!((life(&g), g.state.player(YOU).pool.total()), (3, 3));
    let spell = cast(&mut g, card, &[0]);
    assert_eq!(recorded(&mut g, spell), Some(1));
    assert_eq!(life(&g), 1);
}

/// Where nothing could change it before the payment - no mana ability that gains life or takes a permanent away - a cost
/// payable only with life the life total can't cover is not offered (CR 119.4).
#[test]
fn a_cost_payable_only_with_life_too_little_for_it_is_not_offered() {
    for (life, offered) in [(1, false), (2, true)] {
        let mut g = game(0);
        g.state.update_player(YOU, |p| p.life = life);
        let card = put(&mut g, &ONE, Zone::hand(YOU));
        let r = next(&mut g);
        let RequestKind::Priority { options } = &r.kind else { panic!("expected priority, got {:?}", r.kind) };
        let options: Vec<_> = options.iter().filter(|o| crate::actions::looks(&g, YOU, o)).cloned().collect();
        assert_eq!(options.iter().any(|o| o.kind == ActionKind::CastSpell && o.source == Some(card)), offered, "at {life} life");
    }
}

/// A life total that can't change for a time (Teferi's Protection's "until your next turn", CR 119.8, 611.2a) stays so through
/// the window, whatever is activated in it: the life is not asked, and the pool pays. One that lasts only while its source
/// stays on the battlefield (CR 611.2b) may end as that source leaves in the window, so the life may still be announced.
#[test]
fn life_that_cant_change_all_the_while_is_not_announced() {
    for (duration, asked) in [(Duration::UntilNextTurnOf(YOU), false), (Duration::WhileSourceOnBattlefield, true)] {
        let mut g = game(3);
        let source = g.state.zone(Zone::library(YOU))[1];
        g.state.effect_push(ContinuousEffect {
            source, affected: source, controller: YOU, timestamp: 1, words: Words::NONE,
            kind: EffectKind::LifeTotalCantChange(YOU), duration,
        });
        let card = put(&mut g, &WALKER, Zone::hand(YOU));
        let r = next(&mut g);
        let RequestKind::Priority { options } = &r.kind else { panic!("expected priority, got {:?}", r.kind) };
        let options: Vec<_> = options.iter().filter(|o| crate::actions::looks(&g, YOU, o)).cloned().collect();
        let option = options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(card)).expect("the cast is offered").clone();
        g.answer(r.id, r.player, Answer::Act(Action::of(&option))).expect("a legal answer");
        let mut life_asked = false;
        loop {
            let r = next(&mut g);
            match &r.kind {
                RequestKind::ChooseModes { modes, .. } if modes.iter().all(|m| matches!(m, Label::PayLife(_))) => {
                    life_asked = true;
                    g.answer(r.id, r.player, Answer::Modes(Vec::new())).expect("a legal answer");
                }
                RequestKind::PayCosts { options, .. } => {
                    let pay = options.iter().find(|o| matches!(o.kind, ActionKind::ConfirmCasting | ActionKind::AssignMana)).expect("the pool pays").clone();
                    g.answer(r.id, r.player, Answer::Act(Action::of(&pay))).expect("a legal answer");
                }
                _ => break,
            }
        }
        assert_eq!(life_asked, asked, "{duration:?}");
        assert_eq!((life(&g), g.state.stack.len()), (20, 1), "{duration:?}");
    }
}

/// A copy of a spell is not cast (CR 707.10): it has no record, whatever the original's.
#[test]
fn a_copy_of_the_spell_records_nothing() {
    let mut g = game(1);
    let card = put(&mut g, &WALKER, Zone::hand(YOU));
    let spell = cast(&mut g, card, &[0, 1]);
    let copy = ops::copy_spell(&mut cx(&mut g), spell, YOU, false).ok().flatten().expect("the spell is copied");
    assert_ne!(copy, spell);
    assert_eq!(recorded(&mut g, spell), Some(2));
    assert_eq!(recorded(&mut g, copy), None);
}
