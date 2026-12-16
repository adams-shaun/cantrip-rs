//! "You may pay {X}" as a spell or ability resolves, with X bounded by the text or defined by it (CR 107.3c, 107.3f, 118.12):
//! `Game::may_pay_x` with `PayX::up_to` - Well of Lost Dreams's "where X is less than or equal to the amount of life you
//! gained", Shanna, Purifying Blade's "X can't be greater than the amount of life you gained this turn" - and `Game::may_pay`
//! with `ManaCost::defined_x` - Primordial Ooze's "where X is the number of +1/+1 counters on it". The cost keeps its {X} either way; the payment is one
//! question, X raised no further than the bound and not chosen at all where the text defines it. Over test sorceries whose
//! effect is "if you do, you gain 10 + X life", so that paying X = 0 is told from declining.

use crate::{Game, Setup};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);

const ASK: Question = Question::new("Pay", "pay {cost}?", "", "Pay {cost}", "Don't pay");

/// "You may pay {X}, where X is less than or equal to 3. If you do, you gain 10 + X life."
fn up_to_three(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(x) = g.may_pay_x(g.item_asker(item, item.controller), item.object, cost("{X}"), PayX::up_to(3), &ASK)? {
        g.gain_life(item.controller, 10 + x as i32);
    }
    Ok(())
}

/// "You may pay {X}, where X is 2. If you do, you gain 10 + X life."
fn exactly_two(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    if g.may_pay(g.item_asker(item, item.controller), item.object, of_mana(ManaCost::defined_x(2)), &ASK)? {
        g.gain_life(item.controller, 10 + 2);
    }
    Ok(())
}

/// "You may pay {X}. If you do, you gain 10 + X life. X can't be greater than 0" - Shanna, Purifying Blade's end step after
/// a turn with no life gained.
fn up_to_zero(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(x) = g.may_pay_x(g.item_asker(item, item.controller), item.object, cost("{X}"), PayX::up_to(0), &ASK)? {
        g.gain_life(item.controller, 10 + x as i32);
    }
    Ok(())
}

static FILLER: CardDef = CardDef { name: "Bound X Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };
static UP_TO_THREE: CardDef =
    CardDef { name: "Bound X Up To Three", types: TypeSet::of(&[CardType::Sorcery]), spell: spell(&[], up_to_three), ..CardDef::BLANK };
static EXACTLY_TWO: CardDef =
    CardDef { name: "Bound X Exactly Two", types: TypeSet::of(&[CardType::Sorcery]), spell: spell(&[], exactly_two), ..CardDef::BLANK };
static UP_TO_ZERO: CardDef =
    CardDef { name: "Bound X Up To Zero", types: TypeSet::of(&[CardType::Sorcery]), spell: spell(&[], up_to_zero), ..CardDef::BLANK };

/// Your precombat main phase with priority, `card` in your hand and `colorless` {C} in your pool.
fn game(card: &'static CardDef, colorless: u32) -> (Game, ObjectId) {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, &UP_TO_THREE, &EXACTLY_TWO, &UP_TO_ZERO])));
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
    let id = g.state.push_obj(Obj::new(g.cards.id_of(card), YOU, Zone::hand(YOU)));
    g.state.zone_push(Zone::hand(YOU), id);
    if colorless > 0 {
        g.state.add_mana(YOU, Mana::C, colorless, id, None, ManaLasts::Step, false);
    }
    (g, id)
}

fn next(g: &mut Game) -> Request {
    g.run();
    g.pending().cloned().expect("a question")
}

fn answer(g: &mut Game, r: &Request, a: Answer) {
    g.answer(r.id, r.player, a).expect("a legal answer");
}

/// Casts the card and passes until it resolves, giving back the payment question.
fn to_payment(g: &mut Game, card: ObjectId) -> Request {
    let r = next(g);
    let RequestKind::Priority { options } = &r.kind else { panic!("expected priority, got {:?}", r.kind) };
    let cast = options.iter().find(|o| o.source == Some(card)).cloned().expect("the card is offered");
    answer(g, &r, Answer::Act(Action::of(&cast)));
    loop {
        let r = next(g);
        if !matches!(r.kind, RequestKind::Priority { .. }) {
            assert!(matches!(r.kind, RequestKind::UnlessPays { .. }), "expected the payment, got {:?}", r.kind);
            return r;
        }
        answer(g, &r, Answer::Pass);
    }
}

fn option(r: &Request, kind: ActionKind) -> Option<ActionOption> {
    match &r.kind {
        RequestKind::UnlessPays { options, .. } => options.iter().find(|o| o.kind == kind).cloned(),
        _ => None,
    }
}

/// The X so far, its bound and the cost at it, as the payment question shows them.
fn shown(r: &Request) -> (Option<u32>, Option<u32>, ManaCost) {
    match &r.kind {
        RequestKind::UnlessPays { x, x_most, total, .. } => (*x, *x_most, *total),
        other => panic!("expected the payment, got {other:?}"),
    }
}

/// Takes the `kind` step the question offers, giving back the next question.
fn step(g: &mut Game, r: &Request, kind: ActionKind) -> Request {
    let o = option(r, kind).unwrap_or_else(|| panic!("{kind:?} is offered"));
    answer(g, r, Answer::Act(Action::of(&o)));
    next(g)
}

/// Raises X to `n`, then pays, giving back the question after it.
fn pay_at(g: &mut Game, mut r: Request, n: u32) -> Request {
    while shown(&r).0 != Some(n) {
        r = step(g, &r, ActionKind::IncreaseX);
    }
    step(g, &r, ActionKind::PayCost)
}

fn life(g: &Game) -> i32 {
    g.state.player(YOU).life
}

#[test]
fn x_runs_from_zero_to_the_bound_and_no_further_whatever_the_mana() {
    let (mut g, card) = game(&UP_TO_THREE, 5);
    let mut r = to_payment(&mut g, card);
    assert_eq!(shown(&r), (Some(0), Some(3), ManaCost::ZERO), "X starts at 0, and the question says it can't be more than 3");
    assert!(option(&r, ActionKind::DecreaseX).is_none(), "no X below 0");
    for n in 1..=3 {
        r = step(&mut g, &r, ActionKind::IncreaseX);
        assert_eq!(shown(&r), (Some(n), Some(3), generic(n)), "the cost at X = {n} is {{{n}}}");
    }
    assert!(option(&r, ActionKind::IncreaseX).is_none(), "X can't be 4, though five mana could pay it");
    assert!(option(&r, ActionKind::PayCost).is_some() && option(&r, ActionKind::DecreaseX).is_some());
}

#[test]
fn a_raise_past_the_bound_is_refused() {
    let (mut g, card) = game(&UP_TO_THREE, 5);
    let mut r = to_payment(&mut g, card);
    for _ in 0..3 {
        r = step(&mut g, &r, ActionKind::IncreaseX);
    }
    let raise = Answer::Act(Action::of(&ActionOption::simple(ActionKind::IncreaseX)));
    assert!(g.answer(r.id, r.player, raise).is_err(), "X = 4 is refused");
    let r = next(&mut g);
    assert_eq!(shown(&r).0, Some(3), "the question stands at X = 3");
}

#[test]
fn below_the_bound_paying_waits_for_the_mana() {
    // Two mana: X may be raised to 3, but paying is offered only up to the X the pool covers (CR 118.3, 605.3a).
    let (mut g, card) = game(&UP_TO_THREE, 2);
    let mut r = to_payment(&mut g, card);
    r = step(&mut g, &r, ActionKind::IncreaseX);
    r = step(&mut g, &r, ActionKind::IncreaseX);
    assert!(option(&r, ActionKind::PayCost).is_some(), "the pool pays X = 2");
    r = step(&mut g, &r, ActionKind::IncreaseX);
    assert!(option(&r, ActionKind::PayCost).is_none(), "nothing pays X = 3");
    r = step(&mut g, &r, ActionKind::DecreaseX);
    let before = life(&g);
    step(&mut g, &r, ActionKind::PayCost);
    assert_eq!(g.state.player(YOU).pool.total(), 0, "X = 2 spent both");
    assert_eq!(life(&g), before + 12, "if you do: 10 + X");
}

#[test]
fn each_x_paid_spends_what_the_question_showed() {
    for n in 0..=3 {
        let (mut g, card) = game(&UP_TO_THREE, 5);
        let mut r = to_payment(&mut g, card);
        while shown(&r).0 != Some(n) {
            r = step(&mut g, &r, ActionKind::IncreaseX);
        }
        let total = shown(&r).2;
        let before = life(&g);
        step(&mut g, &r, ActionKind::PayCost);
        assert_eq!(5 - g.state.player(YOU).pool.total(), total.mana_value(), "the {total:?} offered at X = {n} is what is spent");
        assert_eq!(life(&g), before + 10 + n as i32);
    }
}

#[test]
fn paying_x_zero_is_paying_and_declining_is_not() {
    // Paying {0} is still paying (CR 118.5): "if you do" happens, with X = 0.
    let (mut g, card) = game(&UP_TO_THREE, 1);
    let r = to_payment(&mut g, card);
    let before = life(&g);
    pay_at(&mut g, r, 0);
    assert_eq!(life(&g), before + 10, "paid with X = 0");
    assert_eq!(g.state.player(YOU).pool.total(), 1, "nothing spent");

    let (mut g, card) = game(&UP_TO_THREE, 1);
    let r = to_payment(&mut g, card);
    let before = life(&g);
    step(&mut g, &r, ActionKind::DeclineCost);
    assert_eq!(life(&g), before, "declined: nothing happens");
    assert_eq!(g.state.player(YOU).pool.total(), 1);
}

#[test]
fn a_bound_of_zero_leaves_x_nothing_to_choose_and_paying_zero_is_still_paying() {
    // "X can't be greater than the amount of life you gained this turn" after no life gained: X can only be 0, so there is
    // nothing to choose, and the payer is still asked to pay {0} (CR 118.5) - "if you do" happens with X = 0.
    let (mut g, card) = game(&UP_TO_ZERO, 1);
    let r = to_payment(&mut g, card);
    assert_eq!(shown(&r), (None, None, ManaCost::ZERO), "no X to choose: the cost at X = 0");
    assert!(option(&r, ActionKind::IncreaseX).is_none() && option(&r, ActionKind::DecreaseX).is_none());
    let raise = Answer::Act(Action::of(&ActionOption::simple(ActionKind::IncreaseX)));
    assert!(g.answer(r.id, r.player, raise).is_err(), "X = 1 is refused");
    let r = next(&mut g);
    let before = life(&g);
    step(&mut g, &r, ActionKind::PayCost);
    assert_eq!(life(&g), before + 10, "paid with X = 0");
    assert_eq!(g.state.player(YOU).pool.total(), 1, "nothing spent");

    let (mut g, card) = game(&UP_TO_ZERO, 1);
    let r = to_payment(&mut g, card);
    let before = life(&g);
    step(&mut g, &r, ActionKind::DeclineCost);
    assert_eq!(life(&g), before, "declined: nothing happens");
}

#[test]
fn an_x_the_text_defines_is_paid_at_it_with_nothing_to_choose() {
    let (mut g, card) = game(&EXACTLY_TWO, 5);
    let r = to_payment(&mut g, card);
    assert_eq!(shown(&r), (None, None, generic(2)), "no X to choose: the cost at X = 2");
    assert!(option(&r, ActionKind::IncreaseX).is_none() && option(&r, ActionKind::DecreaseX).is_none());
    let lower = Answer::Act(Action::of(&ActionOption::simple(ActionKind::DecreaseX)));
    assert!(g.answer(r.id, r.player, lower).is_err(), "X can't be changed");
    let r = next(&mut g);
    let before = life(&g);
    step(&mut g, &r, ActionKind::PayCost);
    assert_eq!(g.state.player(YOU).pool.total(), 3, "{{2}} paid");
    assert_eq!(life(&g), before + 12, "paid with X = 2");
}

#[test]
fn an_x_the_text_defines_waits_for_the_mana_and_may_be_declined() {
    let (mut g, card) = game(&EXACTLY_TWO, 1);
    let r = to_payment(&mut g, card);
    assert!(option(&r, ActionKind::PayCost).is_none(), "one mana doesn't pay X = 2");
    let before = life(&g);
    step(&mut g, &r, ActionKind::DeclineCost);
    assert_eq!(life(&g), before);
    assert_eq!(g.state.player(YOU).pool.total(), 1);
}
