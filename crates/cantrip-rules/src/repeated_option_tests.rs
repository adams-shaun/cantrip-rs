//! An optional cost to cast a spell that may be paid any number of times (CR 702.56a: replicate another object gives it,
//! `OptionalCost::repeated`), over test cards. Each instance of it is paid separately and triggers on the payments made for
//! it (CR 702.56b): two instances paid twice and once trigger with two and one, whichever is announced first. The number
//! of payments has no bound play can reach: forty {C} pay a {1} forty times.

use crate::{Game, Setup};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};
use std::collections::VecDeque;

const YOU: PlayerId = PlayerId(0);

static FILLER: CardDef = CardDef { name: "Repeated Test Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

/// The first instance's payments: a life each.
fn gain_one_each(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.gain_life(item.controller, item.data[0] as _);
    Ok(())
}

/// The second instance's payments: ten life each.
fn gain_ten_each(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.gain_life(item.controller, (10 * item.data[0]) as _);
    Ok(())
}

/// A sorcery for {0} with two abilities that each offer an additional {1} any number of times, each triggering as it is
/// cast with its own count (the shape of a spell given replicate by Hugh, First of Many and by a copy of it).
static SPELL: CardDef = CardDef {
    name: "Repeated Test Spell",
    types: TypeSet::of(&[CardType::Sorcery]),
    has_cost: true,
    abilities: &[
        paid_as_it_is_cast(OptionalCost::repeated(mana("{1}")), gain_one_each, "Pay {1} any number of times: you gain 1 life for each."),
        paid_as_it_is_cast(OptionalCost::repeated(mana("{1}")), gain_ten_each, "Pay {1} any number of times: you gain 10 life for each."),
    ],
    ..CardDef::BLANK
};

/// Your precombat main phase, `colorless` {C} in your pool and the Spell in your hand.
fn game(colorless: u32) -> (Game, ObjectId) {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, &SPELL])));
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
    let spell = g.state.push_obj(Obj::new(table.id_of(&SPELL), YOU, Zone::hand(YOU)));
    g.state.zone_push(Zone::hand(YOU), spell);
    g.state.add_mana(YOU, Mana::C, colorless, ObjectId::NONE, None, ManaLasts::Step, false);
    (g, spell)
}

fn next(g: &mut Game) -> Request {
    g.run();
    g.pending().cloned().expect("a question")
}

/// Casts the Spell announcing `counts` for its instances in turn, pays from the pool and lets everything resolve: the most
/// each announcement allowed.
fn cast(g: &mut Game, spell: ObjectId, counts: &[u32]) -> Vec<u32> {
    let mut counts: VecDeque<u32> = counts.iter().copied().collect();
    let mut mosts = Vec::new();
    let r = next(g);
    let RequestKind::Priority { options } = &r.kind else { panic!("priority first, got {:?}", r.kind) };
    let o = options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(spell)).expect("the cast is offered");
    g.answer(r.id, r.player, Answer::Act(Action::of(o))).expect("the cast");
    loop {
        let r = next(g);
        match &r.kind {
            RequestKind::PayCosts { announcing: true, most, .. } => {
                mosts.push(*most);
                let n = counts.pop_front().expect("a count for each instance");
                g.answer(r.id, r.player, Answer::Announce(n)).expect("a count it allows");
            }
            RequestKind::ChooseCostPayment { choices, .. } => {
                let chosen = choices.iter().position(|c| c.kind == CostPaymentKind::Mana).unwrap_or(0);
                g.answer(r.id, r.player, Answer::CostPayment(chosen)).expect("a legal cost order");
            }
            RequestKind::PayCosts { options, .. } => {
                let o = options.iter().find(|o| o.kind == ActionKind::AssignMana)
                    .or_else(|| options.iter().find(|o| o.kind == ActionKind::ConfirmCasting))
                    .expect("the payment goes on");
                g.answer(r.id, r.player, Answer::Act(Action::of(o))).expect("a legal payment");
            }
            RequestKind::OrderTriggers { sources, .. } => {
                g.answer(r.id, r.player, Answer::Order((0..sources.len() as u32).collect())).expect("an order");
            }
            RequestKind::Priority { .. } if g.state.stack.is_empty() => return mosts,
            RequestKind::Priority { .. } => g.answer(r.id, r.player, Answer::Pass).unwrap(),
            other => panic!("unexpected {other:?}"),
        }
    }
}

/// CR 702.56b: each instance triggers on its own payments - twice and once is 2 + 10 life, once and twice 1 + 20, never a
/// count one instance's payments wrote over the other's.
#[test]
fn each_instance_of_a_repeated_cost_triggers_on_its_own_payments() {
    for (counts, gained) in [([2, 1], 12), ([1, 2], 21), ([0, 3], 30), ([3, 0], 3)] {
        let (mut g, spell) = game(6);
        let life = g.state.player(YOU).life;
        cast(&mut g, spell, &counts);
        assert_eq!(g.state.player(YOU).life, life + gained, "paid {counts:?}");
        assert_eq!(g.state.player(YOU).pool.get(Mana::C), 6 - counts.iter().sum::<u32>(), "each payment paid {{1}}");
    }
}

/// CR 702.56a: "any number of times" - forty {C} pay the {1} forty times; the announcement is bounded by nothing play can
/// reach, and the payment judges what the pool can pay.
#[test]
fn a_repeated_cost_may_be_paid_as_many_times_as_the_caster_can_pay() {
    let (mut g, spell) = game(40);
    let life = g.state.player(YOU).life;
    let mosts = cast(&mut g, spell, &[40, 0]);
    assert!(mosts.iter().all(|&most| most >= 1_000_000), "no practical bound on the count: {mosts:?}");
    assert_eq!(g.state.player(YOU).life, life + 40);
    assert_eq!(g.state.player(YOU).pool.get(Mana::C), 0);
}

/// CR 702.56a: past 255 - three hundred {C} pay the {1} three hundred times, each counted.
#[test]
fn repeated_cost_can_be_paid_300_times() {
    let (mut g, spell) = game(300);
    let life = g.state.player(YOU).life;
    let mosts = cast(&mut g, spell, &[300, 0]);
    assert!(mosts.iter().all(|&most| most >= 300));
    assert_eq!(g.state.player(YOU).life, life + 300);
    assert_eq!(g.state.player(YOU).pool.get(Mana::C), 0);
}

/// A sorcery for {0} with multikicker {1} (CR 702.33c).
static MULTIKICKED: CardDef = CardDef {
    name: "Multikicked Test Spell",
    types: TypeSet::of(&[CardType::Sorcery]),
    has_cost: true,
    kicker: multikicker(mana("{1}")),
    ..CardDef::BLANK
};

/// A multikicker is paid any number of times (CR 702.33c): with 300 mana it is announced 300 times, past what a byte holds,
/// and all 300 kicks are counted.
#[test]
fn a_multikicker_is_announced_as_many_times_as_the_mana_pays() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, &MULTIKICKED])));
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
    let spell = g.state.push_obj(Obj::new(table.id_of(&MULTIKICKED), YOU, Zone::hand(YOU)));
    g.state.zone_push(Zone::hand(YOU), spell);
    g.state.add_mana(YOU, Mana::C, 300, ObjectId::NONE, None, ManaLasts::Step, false);
    let r = next(&mut g);
    let RequestKind::Priority { options } = &r.kind else { panic!("priority first, got {:?}", r.kind) };
    let o = options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(spell)).expect("the cast is offered");
    g.answer(r.id, r.player, Answer::Act(Action::of(o))).expect("the cast");
    let r = next(&mut g);
    let RequestKind::PayCosts { announcing: true, most, .. } = r.kind else { panic!("the kicks are announced, got {:?}", r.kind) };
    assert!(most >= 300, "300 mana pays 300 kicks, offered {most}");
    g.answer(r.id, r.player, Answer::Announce(300)).expect("300 kicks");
    loop {
        let r = next(&mut g);
        match &r.kind {
            RequestKind::ChooseCostPayment { choices, .. } => {
                let chosen = choices.iter().position(|c| c.kind == CostPaymentKind::Mana).unwrap_or(0);
                g.answer(r.id, r.player, Answer::CostPayment(chosen)).expect("a legal cost order");
            }
            RequestKind::PayCosts { options, .. } => {
                let o = options.iter().find(|o| o.kind == ActionKind::AssignMana)
                    .or_else(|| options.iter().find(|o| o.kind == ActionKind::ConfirmCasting))
                    .expect("the payment goes on");
                g.answer(r.id, r.player, Answer::Act(Action::of(o))).expect("a legal payment");
            }
            RequestKind::Priority { .. } => break,
            other => panic!("unexpected {other:?}"),
        }
    }
    assert_eq!(g.state.stack.last().expect("the spell is cast").kicked, 300);
    assert_eq!(g.state.player(YOU).pool.get(Mana::C), 0);
}

/// A sorcery for {0} with a multikicker that is more than mana: exile 100 cards from your graveyard for each kick (the shape
/// of Ruthless Radrat's squad cost, "exile four cards from your graveyard", CR 702.33c, 702.157a, made large so that a few
/// kicks pass a byte).
static MULTIKICKED_EXILE: CardDef = CardDef {
    name: "Multikicked Exile Test Spell",
    types: TypeSet::of(&[CardType::Sorcery]),
    has_cost: true,
    kicker: multikicker_cost(exile_from_graveyard(100)),
    ..CardDef::BLANK
};

/// A sorcery for {0} with a multikicker {1} whose part beside its mana asks nothing: nothing but the mana grows with the
/// kicks.
static MULTIKICKED_FREE: CardDef = CardDef {
    name: "Multikicked Free Test Spell",
    types: TypeSet::of(&[CardType::Sorcery]),
    has_cost: true,
    kicker: Some(Kicker { cost: mana("{1}"), extra: Some(Cost::NONE), multi: true, waterbend: false }),
    ..CardDef::BLANK
};

/// "{T}: Add {C}", with an effect of its own: a mana ability whose effect the payability check can't foresee
/// (`ManaFeed::opaque`), as Ancient Tomb's damage, a painland's or Gaea's Cradle's count.
fn add_colorless(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::C, 1);
    Ok(())
}

static OPAQUE_LAND: CardDef = CardDef {
    name: "Repeated Test Opaque Land",
    types: TypeSet::of(&[CardType::Land]),
    abilities: &[mana_ability(TAP, add_n(Mana::C, 0).by(add_colorless), "{T}: Add {C}.")],
    ..CardDef::BLANK
};

/// Your precombat main phase with the `spell` in hand, `graveyard` cards in your graveyard, `colorless` {C} in your pool
/// and the `permanents` on your battlefield.
fn kicker_game(spell: &'static CardDef, graveyard: usize, colorless: u32, permanents: &[&'static CardDef]) -> (Game, ObjectId) {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, spell, &OPAQUE_LAND])));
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
    let card = g.state.push_obj(Obj::new(table.id_of(spell), YOU, Zone::hand(YOU)));
    g.state.zone_push(Zone::hand(YOU), card);
    for _ in 0..graveyard {
        let filler = g.state.push_obj(Obj::new(table.id_of(&FILLER), YOU, Zone::graveyard(YOU)));
        g.state.zone_push(Zone::graveyard(YOU), filler);
    }
    for &def in permanents {
        let id = g.state.push_obj(Obj::new(table.id_of(def), YOU, Zone::BATTLEFIELD));
        let timestamp = g.state.timestamp();
        g.state.update_obj(id, |o| o.timestamp = timestamp);
        g.state.zone_push(Zone::BATTLEFIELD, id);
    }
    g.state.see_statics();
    if colorless > 0 {
        g.state.add_mana(YOU, Mana::C, colorless, ObjectId::NONE, None, ManaLasts::Step, false);
    }
    (g, card)
}

/// Casts `spell` and returns the most kicks its announcement offers, how long that took, and the request asking it.
fn kicks_offered(g: &mut Game, spell: ObjectId) -> (u32, std::time::Duration, Request) {
    let r = next(g);
    let RequestKind::Priority { options } = &r.kind else { panic!("priority first, got {:?}", r.kind) };
    let o = options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(spell)).expect("the cast is offered");
    let started = std::time::Instant::now();
    g.answer(r.id, r.player, Answer::Act(Action::of(o))).expect("the cast");
    let r = next(g);
    let took = started.elapsed();
    let RequestKind::PayCosts { announcing: true, most, .. } = r.kind else { panic!("the kicks are announced, got {:?}", r.kind) };
    (most, took, r)
}

/// Where a mana ability that could be activated before the costs are paid has an effect of its own, what it could put into
/// the graveyard can't be worked out ahead, so every count looks payable (CR 601.2g-h, `ManaFeed::opaque`). The announcement
/// is then bounded by the cards the caster owns in the game - 20 in the library, 10 in the graveyard and the land, four for
/// each kick: seven - found at once, never walked one count at a time up to the 32-bit limit (the hang the review found with
/// Ancient Tomb).
#[test]
fn a_multikicker_beyond_mana_with_an_opaque_mana_ability_is_bounded_by_the_cards_there_are() {
    static RADRAT_SHAPED: CardDef = CardDef {
        name: "Multikicked Four Test Spell",
        types: TypeSet::of(&[CardType::Sorcery]),
        has_cost: true,
        kicker: multikicker_cost(exile_from_graveyard(4)),
        ..CardDef::BLANK
    };
    let (mut g, spell) = kicker_game(&RADRAT_SHAPED, 10, 0, &[&OPAQUE_LAND]);
    let (most, took, r) = kicks_offered(&mut g, spell);
    assert_eq!(most, 31 / 4, "the 31 cards owned (library, graveyard and the land), the spell apart, four for each kick");
    assert!(took < std::time::Duration::from_secs(20), "announced at once, took {took:?}");
    // Two kicks, eight of the ten cards, are paid as any are.
    g.answer(r.id, r.player, Answer::Announce(2)).expect("two kicks");
    pay_through(&mut g);
    assert_eq!(g.state.stack.last().expect("the spell is cast").kicked, 2);
    assert_eq!(g.state.zone(Zone::graveyard(YOU)).len(), 2);
}

/// A multikicker whose parts beside its mana are all free is paid as many times as its mana can be (CR 702.33c), as any
/// multikicker: its announcement is bounded as an X paid in mana is (`most_x`) and found at once, and five {C} pay five
/// kicks.
#[test]
fn a_multikicker_whose_other_parts_are_free_is_bounded_by_its_mana() {
    let (mut g, spell) = kicker_game(&MULTIKICKED_FREE, 0, 5, &[]);
    let (most, took, r) = kicks_offered(&mut g, spell);
    assert!(most >= 1_000_000, "no bound play can reach: {most}");
    assert!(took < std::time::Duration::from_secs(20), "announced at once, took {took:?}");
    g.answer(r.id, r.player, Answer::Announce(5)).expect("five kicks");
    pay_through(&mut g);
    assert_eq!(g.state.stack.last().expect("the spell is cast").kicked, 5);
    assert_eq!(g.state.player(YOU).pool.get(Mana::C), 0);
}

/// A payment of many equal parts judges whether their order matters once for each step it runs, never for each pair of
/// parts left (#3823): each kick of a multikicker that exiles four cards from the graveyard (Ruthless Radrat's squad cost)
/// is a step, and every pair of them judged over the whole graveyard made 65 kicks from 262 cards take 35 s. A cast's
/// payment is run again from its start with each answer, so twenty kicks run 20 · 21 / 2 steps and some more; judging
/// every pair again would be thousands of judgements. Each kick's cards are still chosen by hand.
#[test]
fn a_payment_of_many_equal_parts_judges_their_order_once_a_step() {
    static FOUR_EACH: CardDef = CardDef {
        name: "Multikicked Four Test Spell",
        types: TypeSet::of(&[CardType::Sorcery]),
        has_cost: true,
        kicker: multikicker_cost(exile_from_graveyard(4)),
        ..CardDef::BLANK
    };
    const KICKS: u32 = 20;
    let (mut g, spell) = kicker_game(&FOUR_EACH, 90, 0, &[]);
    let (most, _, r) = kicks_offered(&mut g, spell);
    assert_eq!(most, 90 / 4);
    crate::pay::executor::FOOTPRINT_MEETINGS.with(|n| n.set(0));
    g.answer(r.id, r.player, Answer::Announce(KICKS)).expect("twenty kicks");
    let mut chosen = 0;
    loop {
        let r = next(&mut g);
        match &r.kind {
            RequestKind::ChooseCards { cards, rule, .. } => {
                let chosen_now: Vec<ObjectId> = cards.iter().copied().filter(|&c| rule.listed_card(c)).take(4).collect();
                g.answer(r.id, r.player, Answer::Cards(chosen_now)).expect("cards the cost may exile");
                chosen += 1;
            }
            RequestKind::PayCosts { options, .. } => {
                let o = options.iter().find(|o| o.kind == ActionKind::ConfirmCasting).expect("the payment goes on");
                g.answer(r.id, r.player, Answer::Act(Action::of(o))).expect("a legal payment");
            }
            RequestKind::Priority { .. } => break,
            other => panic!("unexpected {other:?}"),
        }
    }
    assert_eq!(chosen, KICKS, "each kick's cards are chosen");
    assert_eq!(g.state.stack.last().expect("the spell is cast").kicked, KICKS);
    assert_eq!(g.state.zone(Zone::graveyard(YOU)).len(), 90 - 4 * KICKS as usize);
    let judged = crate::pay::executor::FOOTPRINT_MEETINGS.with(|n| n.get());
    let steps = (KICKS as usize + 1) * (KICKS as usize + 2) / 2;
    assert!(judged <= steps, "{judged} judgements of two steps' order for at most {steps} steps run");
}

/// Answers the rest of a cast's payment: the first cost each time, the cards an exile asks, the pool's mana, until priority.
fn pay_through(g: &mut Game) {
    loop {
        let r = next(g);
        match &r.kind {
            RequestKind::ChooseCostPayment { choices, .. } => {
                let chosen = choices.iter().position(|c| c.kind == CostPaymentKind::Mana).unwrap_or(0);
                g.answer(r.id, r.player, Answer::CostPayment(chosen)).expect("a legal cost order");
            }
            RequestKind::ChooseCards { cards, rule, .. } => {
                let n = rule.count.most().map_or(1, |n| n as usize);
                let chosen: Vec<ObjectId> = cards.iter().copied().filter(|&c| rule.listed_card(c)).take(n).collect();
                g.answer(r.id, r.player, Answer::Cards(chosen)).expect("cards the cost may exile");
            }
            RequestKind::PayCosts { options, .. } => {
                let o = options.iter().find(|o| o.kind == ActionKind::AssignMana)
                    .or_else(|| options.iter().find(|o| o.kind == ActionKind::ConfirmCasting))
                    .expect("the payment goes on");
                g.answer(r.id, r.player, Answer::Act(Action::of(o))).expect("a legal payment");
            }
            RequestKind::Priority { .. } => return,
            other => panic!("unexpected {other:?}"),
        }
    }
}

/// A multikicker that is more than mana is announced as many times as all of it can be paid (CR 601.2b, 702.33c), with no
/// count of it held in a byte: with 301 cards in the graveyard, exiling 100 for each kick is announced three times - not the
/// two that kept the cards it exiles within a byte - its 300 cards are exiled, and all three kicks are counted.
#[test]
fn a_multikicker_beyond_mana_is_announced_as_many_times_as_it_can_be_paid() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, &MULTIKICKED_EXILE])));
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
    let spell = g.state.push_obj(Obj::new(table.id_of(&MULTIKICKED_EXILE), YOU, Zone::hand(YOU)));
    g.state.zone_push(Zone::hand(YOU), spell);
    for _ in 0..301 {
        let card = g.state.push_obj(Obj::new(table.id_of(&FILLER), YOU, Zone::graveyard(YOU)));
        g.state.zone_push(Zone::graveyard(YOU), card);
    }
    let r = next(&mut g);
    let RequestKind::Priority { options } = &r.kind else { panic!("priority first, got {:?}", r.kind) };
    let o = options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(spell)).expect("the cast is offered");
    g.answer(r.id, r.player, Answer::Act(Action::of(o))).expect("the cast");
    let r = next(&mut g);
    let RequestKind::PayCosts { announcing: true, most, .. } = r.kind else { panic!("the kicks are announced, got {:?}", r.kind) };
    assert_eq!(most, 3, "301 cards pay three kicks of 100 and no more");
    g.answer(r.id, r.player, Answer::Announce(3)).expect("three kicks");
    loop {
        let r = next(&mut g);
        match &r.kind {
            RequestKind::ChooseCostPayment { .. } => g.answer(r.id, r.player, Answer::CostPayment(0)).expect("a legal cost order"),
            RequestKind::ChooseCards { cards, rule, .. } => {
                let n = rule.count.most().map_or(1, |n| n as usize);
                let chosen: Vec<ObjectId> = cards.iter().copied().filter(|&c| rule.listed_card(c)).take(n).collect();
                g.answer(r.id, r.player, Answer::Cards(chosen)).expect("cards the cost may exile");
            }
            RequestKind::PayCosts { options, .. } => {
                let o = options.iter().find(|o| o.kind == ActionKind::AssignMana)
                    .or_else(|| options.iter().find(|o| o.kind == ActionKind::ConfirmCasting))
                    .expect("the payment goes on");
                g.answer(r.id, r.player, Answer::Act(Action::of(o))).expect("a legal payment");
            }
            RequestKind::Priority { .. } => break,
            other => panic!("unexpected {other:?}"),
        }
    }
    assert_eq!(g.state.stack.last().expect("the spell is cast").kicked, 3);
    assert_eq!(g.state.zone(Zone::graveyard(YOU)).len(), 1, "100 cards exiled for each kick");
    assert_eq!(g.state.zone(Zone::exile(YOU)).len(), 300);
}
