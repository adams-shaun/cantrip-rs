//! "Spend only black mana on X" (CR 107.3, 601.2f-h), over test cards: X's generic mana is paid only by the mana the card
//! allows (`XMana`, `ManaCost::x_part`), the rest of the cost by any. The payment refuses other mana for X; mana that
//! could pay either is split between them (`ways`, the payment's own spending, the advice `can_afford`); the most X the
//! mana at hand could pay for comes from that split (`most_affordable_x`); a generic reduction may take X's part (Drain
//! Life's ruling), a cost increase is not X's (Atalya's ruling); and "Spend only colored mana on X. No more than one mana
//! of each color may be spent this way" (Emblazoned Golem) takes one of each color at most.

use crate::advice::most_affordable_x;
use crate::cast::announce::spell_x_mana;
use crate::mana::available::can_afford;
use crate::pay::mana::{ways, Ways};
use crate::{Cx, Game, Setup};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);

fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

static SWAMP: CardDef = CardDef {
    name: "X Mana Test Swamp",
    has_cost: false,
    types: TypeSet::of(&[CardType::Land]),
    abilities: &[mana_ability(TAP, add(Mana::B), "{T}: Add {B}.")],
    ..CardDef::BLANK
};

static MOUNTAIN: CardDef = CardDef {
    name: "X Mana Test Mountain",
    has_cost: false,
    types: TypeSet::of(&[CardType::Land]),
    abilities: &[mana_ability(TAP, add(Mana::R), "{T}: Add {R}.")],
    ..CardDef::BLANK
};

/// Drain Life's cost and its restriction: "{X}{1}{B} ... Spend only black mana on X."
static DRAIN: CardDef = CardDef {
    name: "X Mana Test Drain",
    cost: mana("{X}{1}{B}"),
    types: TypeSet::of(&[CardType::Sorcery]),
    spell: spell(&[], nothing),
    x_mana: XMana::only(Mana::B),
    ..CardDef::BLANK
};

/// Soul Burn's cost and its restriction: "{X}{2}{B} ... Spend only black and/or red mana on X."
static SOUL: CardDef = CardDef {
    name: "X Mana Test Soul",
    cost: mana("{X}{2}{B}"),
    types: TypeSet::of(&[CardType::Sorcery]),
    spell: spell(&[], nothing),
    x_mana: XMana::either(Mana::B, Mana::R),
    ..CardDef::BLANK
};

/// Crypt Rats's ability: "{X}: ... Spend only black mana on X."
static RATS: CardDef = CardDef {
    name: "X Mana Test Rats",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(of_mana(mana("{X}")), nothing, "{X}: Nothing. Spend only black mana on X.").x_mana(XMana::only(Mana::B))],
    ..CardDef::BLANK
};

/// Emblazoned Golem: "{2}. Kicker {X}. Spend only colored mana on X. No more than one mana of each color may be spent this
/// way."
static GOLEM: CardDef = CardDef {
    name: "X Mana Test Golem",
    cost: mana("{2}"),
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    power: Some(1),
    toughness: Some(2),
    kicker: kicker(mana("{X}")),
    x_mana: XMana::COLORED_ONE_EACH,
    ..CardDef::BLANK
};

/// "Sorcery spells you cast cost {1} less to cast."
fn sorceries_cost_less(q: &dyn Query, source: ObjectId, player: PlayerId, costed: Costed, _: &[Target]) -> CostDelta {
    match costed {
        Costed::Spell(spell) if player == q.controller(source) && q.chars(spell).is(CardType::Sorcery) => CostDelta { less: mana("{1}"), ..CostDelta::NONE },
        _ => CostDelta::NONE,
    }
}

static REDUCER: CardDef = CardDef { name: "X Mana Test Reducer", types: TypeSet::of(&[CardType::Artifact]), cost_changes: &[sorceries_cost_less], ..CardDef::BLANK };

/// "Sorcery spells you cast cost {1} more to cast."
fn sorceries_cost_more(q: &dyn Query, source: ObjectId, player: PlayerId, costed: Costed, _: &[Target]) -> CostDelta {
    match costed {
        Costed::Spell(spell) if player == q.controller(source) && q.chars(spell).is(CardType::Sorcery) => CostDelta::more(1),
        _ => CostDelta::NONE,
    }
}

static TAXER: CardDef = CardDef { name: "X Mana Test Taxer", types: TypeSet::of(&[CardType::Artifact]), cost_changes: &[sorceries_cost_more], ..CardDef::BLANK };

fn enchantment_card(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Enchantment)
}

/// The Marches' "you may exile any number of [white] cards from your hand. This spell costs {2} less to cast for each card exiled
/// this way" (March of Otherworldly Light's part, `PayRule::less` by how many alone), the part's filter saying which cards.
static EXILE_FOR_LESS: pay::PayRule = pay::PayRule {
    does: pay::Does::new(pay::Act::Remove, pay::Zones::HAND, pay::Zones::EXILE),
    takes: |q, p| {
        let from = p.hand(q);
        let eligible: Vec<ObjectId> = from.iter().copied().filter(|&c| p.passes(q, c)).collect();
        pay::Take { rule: Selection::listed(Count::UpTo(eligible.len() as u32), &from, eligible).or_fewer(), from, slots: Vec::new() }
    },
    less: Some(pay::Less { by: |_, _, exiled| 2 * exiled.len() as u32, fixed: false }),
    pay: |g, p, chosen| {
        if !chosen.is_empty() {
            p.exile(g, chosen);
        }
        Ok(Some(chosen.to_vec()))
    },
    words: |_, _| "Exile any number of cards from your hand".into(),
    ..pay::PayRule::NOTHING
};

/// Drain with the Marches' "As an additional cost to cast this spell, you may exile any number of [enchantment] cards from
/// your hand. This spell costs {2} less to cast for each card exiled this way."
static MARCH: CardDef = CardDef {
    name: "X Mana Test March",
    additional_cost: Some(Cost { parts: pay::PayParts::one_filtered(&EXILE_FOR_LESS, 0, enchantment_card), ..Cost::NONE }),
    ..DRAIN
};

static FODDER: CardDef = CardDef { name: "X Mana Test Fodder", types: TypeSet::of(&[CardType::Enchantment]), ..CardDef::BLANK };

/// An artifact with a kicker that is not X ("Kicker {1}") and an ability with {X}: the ability's X is no kicker's.
static KICKED_RATS: CardDef = CardDef {
    name: "X Mana Test Kicked Rats",
    cost: mana("{2}"),
    types: TypeSet::of(&[CardType::Artifact]),
    kicker: kicker(mana("{1}")),
    abilities: &[ability(of_mana(mana("{X}")), nothing, "{X}: Nothing.")],
    ..CardDef::BLANK
};

static BEAR: CardDef = CardDef {
    name: "X Mana Test Bear",
    cost: mana("{1}{G}"),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..CardDef::BLANK
};

fn creature(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if q.obj(id).zone.is(ZoneKind::Battlefield) && q.chars(id).is(CardType::Creature))
}

/// "{X}{B} sorcery: target creature. Spend only black mana on X.", its target chosen once X is announced (CR 601.2c).
static SAP: CardDef = CardDef {
    name: "X Mana Test Sap",
    cost: mana("{X}{B}"),
    types: TypeSet::of(&[CardType::Sorcery]),
    spell: spell(&[target(creature)], nothing),
    late_targets: true,
    x_mana: XMana::only(Mana::B),
    ..CardDef::BLANK
};

/// "Spells that target a creature cost {2} more to cast": an increase that waits on the targets (CR 601.2c, 601.2f).
fn targeting_a_creature_costs_more(q: &dyn Query, _: ObjectId, _: PlayerId, costed: Costed, targets: &[Target]) -> CostDelta {
    let creature = targets.iter().any(|&t| matches!(t, Target::Object(id) if q.chars(id).is(CardType::Creature)));
    match costed {
        Costed::Spell(_) if creature => CostDelta::more(2),
        _ => CostDelta::NONE,
    }
}

static WARDEN: CardDef = CardDef { name: "X Mana Test Warden", types: TypeSet::of(&[CardType::Artifact]), cost_changes: &[targeting_a_creature_costs_more], ..CardDef::BLANK };

/// "Sorcery spells cost an additional 3 life to cast" (CR 118.8, 601.2f): Terror of the Peaks's tax, near enough.
fn sorceries_cost_three_life(q: &dyn Query, _: ObjectId, _: PlayerId, costed: Costed, _: &[Target]) -> CostDelta {
    match costed {
        Costed::Spell(spell) if q.chars(spell).is(CardType::Sorcery) => CostDelta::life(3),
        _ => CostDelta::NONE,
    }
}

static LIFE_TAXER: CardDef = CardDef { name: "X Mana Test Life Taxer", types: TypeSet::of(&[CardType::Artifact]), cost_changes: &[sorceries_cost_three_life], ..CardDef::BLANK };

/// "{T}: Add {B}. You gain 2 life.", The Great Henge's kind of mana ability: the life is gained before the cost is paid.
fn add_b_and_gain_two(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::B, 1);
    g.gain_life(asker.controller, 2);
    Ok(())
}

static GAINING_SWAMP: CardDef = CardDef {
    name: "X Mana Test Gaining Swamp",
    has_cost: false,
    types: TypeSet::of(&[CardType::Land]),
    abilities: &[mana_ability(TAP, add(Mana::B).by(add_b_and_gain_two), "{T}: Add {B}. You gain 2 life.")],
    ..CardDef::BLANK
};

/// "{T}: Add {G}." and, for as long as this creature is on the battlefield (CR 611.2b), "black" in the text of the spell
/// being cast changed to "green" (CR 612.1): a text change that begins in the mana abilities' window (CR 601.2g) and ends
/// as the creature is sacrificed - Swirl the Mists, made a creature by Opalescence, near enough, for the casts no
/// implemented card can make yet (Swirl the Mists's own changes the text of spells from CR 601.2a on).
fn add_g_and_change_the_spell(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::G, 1);
    let spell = g.state().stack.iter().rev().find(|i| i.kind == StackKind::Spell).map(|i| i.object);
    if let Some(spell) = spell {
        g.add_effect(asker.source, spell, EffectKind::ChangeText { from: Word::Color(Color::Black), to: Word::Color(Color::Green) }, Duration::WhileSourceOnBattlefield);
        g.end_sentence();
    }
    Ok(())
}

static CHANGER: CardDef = CardDef {
    name: "X Mana Test Changer",
    cost: mana("{G}"),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    abilities: &[mana_ability(TAP, add(Mana::G).by(add_g_and_change_the_spell), "{T}: Add {G}. The spell being cast has \"black\" changed to \"green\" for as long as this is on the battlefield.")],
    ..CardDef::BLANK
};

fn a_creature(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Creature)
}

/// Drain with "As an additional cost to cast this spell, sacrifice a creature."
static DRAIN_SACRIFICING: CardDef = CardDef { name: "X Mana Test Drain Sacrificing", additional_cost: Some(sacrifice(1, a_creature)), ..DRAIN };

/// Drain with "As an additional cost to cast this spell, sacrifice a creature and tap untapped creatures with total power 1
/// or greater": the two parts may take the same creature, so the payer is asked the order its parts are paid in (CR
/// 601.2h, `order_matters`).
static DRAIN_SACRIFICING_AND_TAPPING: CardDef = CardDef {
    name: "X Mana Test Drain Sacrificing And Tapping",
    additional_cost: Some(sacrifice(1, a_creature).and(part(&cantrip_mechanics::tap_for_power::TEAMWORK, 1))),
    ..DRAIN
};

/// Your precombat main phase with priority, nothing anywhere.
fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([
        &SWAMP, &MOUNTAIN, &DRAIN, &RATS, &GOLEM, &REDUCER, &TAXER, &MARCH, &FODDER, &KICKED_RATS, &BEAR, &SAP, &WARDEN, &SOUL,
        &LIFE_TAXER, &GAINING_SWAMP, &CHANGER, &DRAIN_SACRIFICING, &DRAIN_SACRIFICING_AND_TAPPING,
    ])));
    let deck = || vec![table.id_of(&SWAMP); 20];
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
    g.state.update_player(YOU, |p| p.turn_began = 1);
    g
}

fn put(g: &mut Game, def: &'static CardDef, zone: Zone) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), YOU, zone));
    g.state.zone_push(zone, id);
    id
}

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

fn add_mana(g: &mut Game, pool: &[Mana]) {
    for &m in pool {
        g.state.add_mana(YOU, m, 1, ObjectId::NONE, None, ManaLasts::Step, false);
    }
}

fn pool(of: &[Mana]) -> ManaPool {
    let mut p = ManaPool::default();
    for &m in of {
        p.0[m as usize] += 1;
    }
    p
}

fn next(g: &mut Game) -> Request {
    g.run();
    g.pending().cloned().expect("a question")
}

/// Takes the first option `source` has at priority, and gives back the announcement of X it asks.
fn announce(g: &mut Game, source: ObjectId) -> Request {
    let r = next(g);
    let RequestKind::Priority { options } = &r.kind else { panic!("expected priority, got {:?}", r.kind) };
    let options: Vec<_> = options.iter().filter(|o| crate::actions::looks(&g, YOU, o)).cloned().collect();
    let option = options.iter().find(|o| o.source == Some(source) && o.index == 0).expect("it is offered").clone();
    g.answer(r.id, r.player, Answer::Act(Action::of(&option))).expect("a legal answer");
    let r = next(g);
    assert!(matches!(r.kind, RequestKind::PayCosts { announcing: true, .. }), "expected the announcement of X, got {:?}", r.kind);
    r
}

/// Announces X as `x` and gives back the payment it asks.
fn announce_as(g: &mut Game, r: &Request, x: u32) -> Request {
    let r = announce_paid(g, r, x);
    assert!(matches!(r.kind, RequestKind::PayCosts { announcing: false, .. }), "expected the payment, got {:?}", r.kind);
    r
}

/// Announces X as `x` and gives back what is asked next: priority, where the pool paid the cost in its one way.
fn announce_paid(g: &mut Game, r: &Request, x: u32) -> Request {
    g.answer(r.id, r.player, Answer::Announce(x)).expect("a legal announcement");
    next(g)
}

/// The mana the payment offers to spend from the pool.
fn spendable(r: &Request) -> Vec<Mana> {
    let RequestKind::PayCosts { options, .. } = &r.kind else { panic!("expected a payment, got {:?}", r.kind) };
    options.iter().filter(|o| o.kind == ActionKind::AssignMana).filter_map(|o| o.mana).collect()
}

/// Spends one `mana` from the pool, and gives back what is asked next.
fn spend(g: &mut Game, r: &Request, mana: Mana) -> Request {
    let RequestKind::PayCosts { options, .. } = &r.kind else { panic!("expected a payment, got {:?}", r.kind) };
    let option = options.iter().find(|o| o.kind == ActionKind::AssignMana && o.mana == Some(mana)).unwrap_or_else(|| panic!("{mana:?} is not offered")).clone();
    g.answer(r.id, r.player, Answer::Act(Action::of(&option))).expect("a legal answer");
    next(g)
}

/// The most X the announcement `r` says the mana at hand could pay for (`most_affordable_x`), as the host sends it.
fn most_x(g: &Game, r: &Request) -> Option<u32> {
    let RequestKind::PayCosts { source, x_cost, least, most, .. } = &r.kind else { panic!("expected the announcement, got {:?}", r.kind) };
    most_affordable_x(&crate::advice::Advice::new(g), YOU, *source, x_cost.as_deref().expect("an X paid in mana"), *least, *most)
}

/// Drain's cost with X announced as `x`.
fn drain_at(x: u32) -> ManaCost {
    mana("{1}{B}").with_x_mana(XMana::only(Mana::B)).plus_x(x, XMana::only(Mana::B))
}

#[test]
fn x_part_is_the_announced_x_and_an_increase_is_not_x() {
    let mut cost = drain_at(2);
    assert_eq!((cost.generic, cost.x_part(), cost.plain_generic()), (3, 2, 1));
    cost.add_generic(1);
    assert_eq!((cost.generic, cost.x_part()), (4, 2), "a cost increase is not X's (Atalya's ruling)");
    cost.generic -= 1;
    assert_eq!(cost.x_part(), 1, "a generic reduction takes X's part first (Drain Life's ruling)");
    assert_eq!(mana("{1}{B}").with_x_mana(XMana::only(Mana::B)).x_part(), 0, "no X announced, no X's part");
}

#[test]
fn black_only_x_is_refused_other_mana() {
    // {X}{1}{B} with X 2: four mana, three of them red - enough mana, but X's two may only be black.
    assert!(matches!(ways(&pool(&[Mana::B, Mana::R, Mana::R, Mana::R]), &drain_at(2)), Ways::None));
    assert!(matches!(ways(&pool(&[Mana::B, Mana::R, Mana::R, Mana::R]), &drain_at(0)), Ways::Many | Ways::One(_)));

    let mut g = game();
    let drain = put(&mut g, &DRAIN, Zone::hand(YOU));
    add_mana(&mut g, &[Mana::B, Mana::R, Mana::R, Mana::R]);
    let r = announce(&mut g, drain);
    let r = announce_as(&mut g, &r, 2);
    let r = spend(&mut g, &r, Mana::B);
    let r = spend(&mut g, &r, Mana::R);
    assert!(spendable(&r).is_empty(), "with only X's {{2}} owed, red mana is not offered for it: {:?}", spendable(&r));
}

#[test]
fn black_only_x_of_an_ability_is_refused_other_mana() {
    let mut g = game();
    let rats = put(&mut g, &RATS, Zone::BATTLEFIELD);
    add_mana(&mut g, &[Mana::R, Mana::B]);
    let r = announce(&mut g, rats);
    let r = announce_as(&mut g, &r, 2);
    assert_eq!(spendable(&r), vec![Mana::B], "only the black mana pays the ability's X");
    let r = spend(&mut g, &r, Mana::B);
    assert!(spendable(&r).is_empty(), "the red can't pay the second");
}

#[test]
fn a_pool_of_black_and_other_mana_is_split_between_x_and_the_rest() {
    // {X}{1}{B} with X 1 from {B}{B}{R}: the black pays {B} and X, the red the {1} - one way only.
    assert!(matches!(ways(&pool(&[Mana::B, Mana::B, Mana::R]), &drain_at(1)), Ways::One([0, 0, 2, 1, 0, 0])));

    let mut g = game();
    let drain = put(&mut g, &DRAIN, Zone::hand(YOU));
    add_mana(&mut g, &[Mana::B, Mana::B, Mana::R]);
    let r = announce(&mut g, drain);
    // The pool's one way pays it at once.
    let r = announce_paid(&mut g, &r, 1);
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "paid without a question, got {:?}", r.kind);
    assert!(g.state.player(YOU).pool.is_empty(), "the pool paid it all");
    assert_eq!(g.state.stack.len(), 1, "Drain is cast");
}

#[test]
fn spending_a_black_on_the_generic_mana_pays_x_first() {
    let mut g = game();
    let drain = put(&mut g, &DRAIN, Zone::hand(YOU));
    add_mana(&mut g, &[Mana::B, Mana::B, Mana::B, Mana::R, Mana::G]);
    let r = announce(&mut g, drain);
    let r = announce_as(&mut g, &r, 2);
    let r = spend(&mut g, &r, Mana::B);
    let r = spend(&mut g, &r, Mana::B);
    let r = spend(&mut g, &r, Mana::B);
    // The two black after the {B} paid X's {2}: the red or the green pays the {1}.
    assert_eq!(spendable(&r), vec![Mana::R, Mana::G]);
    spend(&mut g, &r, Mana::R);
    assert_eq!(g.state.stack.len(), 1, "Drain is cast");
}

#[test]
fn the_advice_splits_the_sources_between_x_and_the_rest() {
    let mut g = game();
    let drain = put(&mut g, &DRAIN, Zone::hand(YOU));
    for def in [&SWAMP, &SWAMP, &SWAMP, &MOUNTAIN, &MOUNTAIN] {
        put(&mut g, def, Zone::BATTLEFIELD);
    }
    let c = cx(&mut g);
    // Three Swamps and two Mountains: {B}, X's black, and the {1} from a Mountain.
    assert!(can_afford(&c, YOU, drain, &drain_at(2)));
    assert!(!can_afford(&c, YOU, drain, &drain_at(3)), "five mana, but only two Swamps left for X");
    assert!(can_afford(&c, YOU, drain, &mana("{4}{B}")), "unrestricted, the same mana pays {{4}}{{B}}");
}

#[test]
fn the_most_x_offered_comes_from_the_split() {
    let mut g = game();
    let drain = put(&mut g, &DRAIN, Zone::hand(YOU));
    for def in [&SWAMP, &SWAMP, &SWAMP, &MOUNTAIN, &MOUNTAIN] {
        put(&mut g, def, Zone::BATTLEFIELD);
    }
    let r = announce(&mut g, drain);
    assert_eq!(most_x(&g, &r), Some(2), "X up to the Swamps the {{B}} leaves, not five mana's 3");

    // No Swamp: X 0 only.
    let mut g = game();
    let drain = put(&mut g, &DRAIN, Zone::hand(YOU));
    put(&mut g, &SWAMP, Zone::BATTLEFIELD);
    for _ in 0..4 {
        put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    }
    let r = announce(&mut g, drain);
    assert_eq!(most_x(&g, &r), Some(0));
}

#[test]
fn a_reduction_may_take_x_and_other_mana_still_cant_pay_the_rest_of_x() {
    let mut g = game();
    put(&mut g, &REDUCER, Zone::BATTLEFIELD);
    let drain = put(&mut g, &DRAIN, Zone::hand(YOU));
    // X 2: {2}{1}{B} less {1} is {2}{B}, of which X's is {1} (the reduction took X's first): {B}{B}{R} pays it, and a
    // green as well as the red could pay the {1}.
    add_mana(&mut g, &[Mana::B, Mana::B, Mana::R, Mana::G]);
    let r = announce(&mut g, drain);
    let r = announce_as(&mut g, &r, 2);
    let RequestKind::PayCosts { remaining, .. } = &r.kind else { unreachable!() };
    assert_eq!((remaining.generic, remaining.x_part()), (2, 1));
    let r = spend(&mut g, &r, Mana::B);
    spend(&mut g, &r, Mana::R);
    // The red paid the {1}; what is left of X is black only, so the pool's one way pays it with the black, not the green.
    assert_eq!(g.state.stack.len(), 1, "Drain is cast");
    assert_eq!(g.state.player(YOU).pool, pool(&[Mana::G]));

    // With {B}{R}{R}, the reduced X's {1} has no black to pay it.
    let mut g = game();
    put(&mut g, &REDUCER, Zone::BATTLEFIELD);
    let drain = put(&mut g, &DRAIN, Zone::hand(YOU));
    add_mana(&mut g, &[Mana::B, Mana::R, Mana::R]);
    let r = announce(&mut g, drain);
    let r = announce_as(&mut g, &r, 2);
    let r = spend(&mut g, &r, Mana::B);
    let r = spend(&mut g, &r, Mana::R);
    assert!(spendable(&r).is_empty(), "red can't pay what the reduction left of X");
}

#[test]
fn a_cost_increase_is_paid_with_any_mana() {
    let mut g = game();
    put(&mut g, &TAXER, Zone::BATTLEFIELD);
    let drain = put(&mut g, &DRAIN, Zone::hand(YOU));
    // X 1: {1}{1}{B} and {1} more: X's {1} black, the {2} red.
    add_mana(&mut g, &[Mana::B, Mana::B, Mana::R, Mana::R, Mana::G]);
    let r = announce(&mut g, drain);
    let r = announce_as(&mut g, &r, 1);
    let RequestKind::PayCosts { remaining, .. } = &r.kind else { unreachable!() };
    assert_eq!((remaining.generic, remaining.x_part()), (3, 1));
    assert!(matches!(ways(&pool(&[Mana::B, Mana::B, Mana::R, Mana::R]), remaining), Ways::One([0, 0, 2, 2, 0, 0])));
    assert!(matches!(ways(&pool(&[Mana::B, Mana::R, Mana::R, Mana::R]), remaining), Ways::None), "the increase is not X's, but X's {{1}} still is");
}

#[test]
fn colored_x_takes_one_mana_of_each_color_at_most() {
    let golem = |x: u32| mana("{2}").with_x_mana(XMana::COLORED_ONE_EACH).plus_x(x, XMana::COLORED_ONE_EACH);
    assert_eq!(golem(2).x_shapes().len(), 10, "two colors of five");
    assert!(golem(6).x_shapes().is_empty(), "six colors there are not");
    // Two white can't pay X 2: one of each color.
    assert!(matches!(ways(&pool(&[Mana::W, Mana::W, Mana::C, Mana::C]), &golem(2)), Ways::None));
    // Colorless can't pay X at all.
    assert!(matches!(ways(&pool(&[Mana::C, Mana::C, Mana::C]), &golem(1)), Ways::None));
    // White and blue can.
    assert!(matches!(ways(&pool(&[Mana::W, Mana::U, Mana::C, Mana::C]), &golem(2)), Ways::One([1, 1, 0, 0, 0, 2])));
    // Two whites, a blue and two colorless are five mana, but two colors: no X 3.
    assert!(matches!(ways(&pool(&[Mana::W, Mana::W, Mana::U, Mana::C, Mana::C]), &golem(3)), Ways::None));

    // Kicked from the pool: after a white has paid X, a second white is offered only for the {2}.
    let mut g = game();
    let card = put(&mut g, &GOLEM, Zone::hand(YOU));
    add_mana(&mut g, &[Mana::W, Mana::W, Mana::B, Mana::R, Mana::C]);
    let r = announce(&mut g, card);
    assert_eq!(most_x(&g, &r), Some(3), "five mana, three colors: X 3, a white and the {{C}} paying the {{2}}");
    let r = announce_as(&mut g, &r, 2);
    let r = spend(&mut g, &r, Mana::W);
    let r = spend(&mut g, &r, Mana::W);
    let RequestKind::PayCosts { remaining, .. } = &r.kind else { unreachable!() };
    assert_eq!((remaining.generic, remaining.x_part()), (2, 1), "the second white paid the {{2}}, not X");
    let r = spend(&mut g, &r, Mana::B);
    spend(&mut g, &r, Mana::R);
    assert_eq!(g.state.stack.len(), 1, "the Golem is cast, kicked");
}

/// Four black mana in the pool, which pays any part of Drain's cost in one way.
fn four_black(g: &mut Game) {
    add_mana(g, &[Mana::B, Mana::B, Mana::B, Mana::B]);
}

#[test]
fn the_most_x_counts_a_cost_increase() {
    let mut g = game();
    put(&mut g, &TAXER, Zone::BATTLEFIELD);
    let drain = put(&mut g, &DRAIN, Zone::hand(YOU));
    four_black(&mut g);
    // {X}{1}{B} and {1} more (CR 601.2f): X 1 is four mana, X 2 five.
    let r = announce(&mut g, drain);
    assert_eq!(most_x(&g, &r), Some(1), "the tax leaves X 1, not the 2 the cost alone would");
    // And X 1 is paid.
    let r = announce_paid(&mut g, &r, 1);
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "paid, got {:?}", r.kind);
    assert_eq!(g.state.stack.len(), 1, "Drain is cast");
}

#[test]
fn the_most_x_counts_a_cost_reduction() {
    let mut g = game();
    put(&mut g, &REDUCER, Zone::BATTLEFIELD);
    let drain = put(&mut g, &DRAIN, Zone::hand(YOU));
    four_black(&mut g);
    // {X}{1}{B} and {1} less (CR 601.2f): X 3 is four mana.
    let r = announce(&mut g, drain);
    assert_eq!(most_x(&g, &r), Some(3), "the reduction reaches X 3, not the 2 the cost alone would");
    let r = announce_paid(&mut g, &r, 3);
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "paid, got {:?}", r.kind);
    assert_eq!(g.state.stack.len(), 1, "Drain is cast");
}

#[test]
fn the_most_x_counts_the_cards_exiled_from_the_hand_for_less() {
    let mut g = game();
    let march = put(&mut g, &MARCH, Zone::hand(YOU));
    let fodder = put(&mut g, &FODDER, Zone::hand(YOU));
    add_mana(&mut g, &[Mana::B, Mana::B, Mana::B]);
    let r = next(&mut g);
    let RequestKind::Priority { options } = &r.kind else { panic!("expected priority, got {:?}", r.kind) };
    let options: Vec<_> = options.iter().filter(|o| crate::actions::looks(&g, YOU, o)).cloned().collect();
    let option = options.iter().find(|o| o.source == Some(march)).expect("it is offered").clone();
    g.answer(r.id, r.player, Answer::Act(Action::of(&option))).expect("a legal answer");
    // The card exiled for {2} less is chosen before X (CR 601.2b).
    let r = next(&mut g);
    g.answer(r.id, r.player, Answer::Cards(vec![fodder])).expect("a legal answer");
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::PayCosts { announcing: true, .. }), "expected the announcement of X, got {:?}", r.kind);
    // {X}{1}{B} less {2}, X's part first: X 3 is {1}{B} and X's {1}, three mana.
    assert_eq!(most_x(&g, &r), Some(3), "the {{2}} the card takes off reaches X 3");
    let r = announce_paid(&mut g, &r, 3);
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "paid, got {:?}", r.kind);
    assert_eq!(g.state.stack.len(), 1, "it is cast");
}

#[test]
fn an_abilitys_x_is_judged_beside_a_kicker_that_is_not_x() {
    let mut g = game();
    let rats = put(&mut g, &KICKED_RATS, Zone::BATTLEFIELD);
    add_mana(&mut g, &[Mana::B, Mana::R]);
    let r = announce(&mut g, rats);
    assert_eq!(most_x(&g, &r), Some(2), "the card's kicker is its spell's, not the ability's X");
}

#[test]
fn the_most_x_counts_an_increase_the_targets_bring() {
    let mut g = game();
    put(&mut g, &WARDEN, Zone::BATTLEFIELD);
    put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let sap = put(&mut g, &SAP, Zone::hand(YOU));
    four_black(&mut g);
    // Its one target is a creature, so {2} more (CR 601.2c, 601.2f): X 1, not 3.
    let r = announce(&mut g, sap);
    assert_eq!(most_x(&g, &r), Some(1), "the tax its target brings leaves X 1");
}

static PROBE_FOREST: CardDef = CardDef {
    name: "X Mana Probe Forest",
    has_cost: false,
    types: TypeSet::of(&[CardType::Land]),
    abilities: &[mana_ability(TAP, add(Mana::G), "{T}: Add {G}.")],
    ..CardDef::BLANK
};

/// Birds of Paradise, near enough: a 0-power creature that taps for mana.
static PROBE_DORK: CardDef = CardDef {
    name: "X Mana Probe Dork",
    cost: mana("{G}"),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(0),
    toughness: Some(1),
    abilities: &[mana_ability(TAP, add(Mana::G), "{T}: Add {G}.")],
    ..CardDef::BLANK
};

/// A 2-power creature that taps for mana.
static PROBE_BIG_DORK: CardDef = CardDef {
    name: "X Mana Probe Big Dork",
    cost: mana("{1}{G}"),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    abilities: &[mana_ability(TAP, add(Mana::G), "{T}: Add {G}.")],
    ..CardDef::BLANK
};

/// Nature's Rhythm's harmonize: "Harmonize {X}{G}{G}{G}{G}", near enough.
static PROBE_RHYTHM: CardDef = CardDef {
    name: "X Mana Probe Rhythm",
    cost: mana("{X}{G}"),
    types: TypeSet::of(&[CardType::Sorcery]),
    spell: spell(&[], nothing),
    ways: &[way(Cost { mana: mana("{X}{G}"), parts: pay::PayParts::one(&pay::chosen::HARMONIZE, 1), ..Cost::NONE }, ZoneKind::Graveyard, "Harmonize {X}{G}").exile_after()],
    ..CardDef::BLANK
};

/// "Harmonize {2}{G}", with no X: what the cast's offer looks like turns on the creature tapped for it.
static PROBE_CHARGE: CardDef = CardDef {
    name: "X Mana Probe Charge",
    cost: mana("{2}{G}"),
    types: TypeSet::of(&[CardType::Sorcery]),
    spell: spell(&[], nothing),
    ways: &[way(Cost { mana: mana("{2}{G}"), parts: pay::PayParts::one(&pay::chosen::HARMONIZE, 1), ..Cost::NONE }, ZoneKind::Graveyard, "Harmonize {2}{G}").exile_after()],
    ..CardDef::BLANK
};

/// Kessig Wolf Run, near enough: a land whose ability with {X} taps it, and which taps for mana itself.
static PROBE_RUN: CardDef = CardDef {
    name: "X Mana Probe Run",
    has_cost: false,
    types: TypeSet::of(&[CardType::Land]),
    abilities: &[mana_ability(TAP, add(Mana::C), "{T}: Add {C}."), ability(cost("{X}{R}, {T}"), nothing, "{X}{R}, {T}: Nothing.")],
    ..CardDef::BLANK
};

/// "Waterbend {X}: Nothing." on a land: each untapped artifact or creature may pay {1} of X (CR 701.67a-b).
static PROBE_BENDER: CardDef = CardDef {
    name: "X Mana Probe Bender",
    has_cost: false,
    types: TypeSet::of(&[CardType::Land]),
    abilities: &[ability(of_mana(mana("{X}")), nothing, "Waterbend {X}: Nothing.").waterbend()],
    ..CardDef::BLANK
};

fn probe_game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([
        &PROBE_FOREST, &PROBE_DORK, &PROBE_BIG_DORK, &PROBE_RHYTHM, &PROBE_CHARGE, &PROBE_RUN, &PROBE_BENDER, &MOUNTAIN, &SWAMP, &BEAR,
    ])));
    let deck = || vec![table.id_of(&SWAMP); 20];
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
    g.state.update_player(YOU, |p| p.turn_began = 1);
    g
}

/// Casts `spell` from the graveyard by harmonize, tapping `creature` for it, and gives back the announcement of X.
fn harmonize(g: &mut Game, spell: ObjectId, creature: ObjectId) -> Request {
    let r = next(g);
    let RequestKind::Priority { options } = &r.kind else { panic!("expected priority, got {:?}", r.kind) };
    let options: Vec<_> = options.iter().filter(|o| crate::actions::looks(&g, YOU, o)).cloned().collect();
    let option = options.iter().find(|o| o.source == Some(spell)).expect("harmonize offered").clone();
    g.answer(r.id, r.player, Answer::Act(Action::of(&option))).unwrap();
    let r = next(g);
    assert!(matches!(r.kind, RequestKind::TapToReduce { .. }), "expected the creature to tap, got {:?}", r.kind);
    g.answer(r.id, r.player, Answer::Cards(vec![creature])).unwrap();
    let r = next(g);
    assert!(matches!(r.kind, RequestKind::PayCosts { announcing: true, .. }), "expected the announcement of X, got {:?}", r.kind);
    r
}

/// Whether harmonize's offer from the graveyard looks payable (`advice::looks_payable`).
fn harmonize_looks_payable(g: &mut Game, spell: ObjectId) -> bool {
    let r = next(g);
    let RequestKind::Priority { options } = &r.kind else { panic!("expected priority, got {:?}", r.kind) };
    let option = options.iter().find(|o| o.source == Some(spell)).expect("harmonize offered");
    crate::actions::looks(g, YOU, option)
}

/// The creature harmonize taps is kept out of the mana it judges the cast by (#3848, CR 601.2g-h, 702.180a-b): the Big Dork alone
/// can't both tap for harmonize and make the {G} left, nor make all of {2}{G}; with a Forest beside it, it taps for harmonize and
/// the Forest pays the {G}.
#[test]
fn the_creature_harmonize_taps_is_not_also_mana_in_what_looks_payable() {
    let mut g = probe_game();
    put(&mut g, &PROBE_BIG_DORK, Zone::BATTLEFIELD);
    let spell = put(&mut g, &PROBE_CHARGE, Zone::graveyard(YOU));
    assert!(!harmonize_looks_payable(&mut g, spell));

    let mut g = probe_game();
    put(&mut g, &PROBE_BIG_DORK, Zone::BATTLEFIELD);
    put(&mut g, &PROBE_FOREST, Zone::BATTLEFIELD);
    let spell = put(&mut g, &PROBE_CHARGE, Zone::graveyard(YOU));
    assert!(harmonize_looks_payable(&mut g, spell));
}

#[test]
fn the_creature_harmonize_taps_is_not_counted_as_mana() {
    let mut g = probe_game();
    put(&mut g, &PROBE_FOREST, Zone::BATTLEFIELD);
    let dork = put(&mut g, &PROBE_DORK, Zone::BATTLEFIELD);
    let spell = put(&mut g, &PROBE_RHYTHM, Zone::graveyard(YOU));
    let r = harmonize(&mut g, spell, dork);
    // The dork is tapped for harmonize (CR 702.180b, power 0); the Forest pays {G}: X can only be 0.
    assert_eq!(most_x(&g, &r), Some(0));
}

#[test]
fn the_power_of_the_creature_harmonize_taps_comes_off_x() {
    let mut g = probe_game();
    put(&mut g, &PROBE_FOREST, Zone::BATTLEFIELD);
    let dork = put(&mut g, &PROBE_BIG_DORK, Zone::BATTLEFIELD);
    let spell = put(&mut g, &PROBE_RHYTHM, Zone::graveyard(YOU));
    let r = harmonize(&mut g, spell, dork);
    // {X}{G} less {2} (CR 702.180a): X 2 is {G}, which the Forest pays; the tapped dork makes no mana.
    assert_eq!(most_x(&g, &r), Some(2));
}

#[test]
fn the_source_an_ability_taps_is_not_counted_as_mana() {
    let mut g = probe_game();
    put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    put(&mut g, &SWAMP, Zone::BATTLEFIELD);
    let run = put(&mut g, &PROBE_RUN, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let RequestKind::Priority { options } = &r.kind else { panic!("expected priority, got {:?}", r.kind) };
    let options: Vec<_> = options.iter().filter(|o| crate::actions::looks(&g, YOU, o)).cloned().collect();
    let option = options.iter().find(|o| o.source == Some(run) && o.index == 1).expect("offered").clone();
    g.answer(r.id, r.player, Answer::Act(Action::of(&option))).unwrap();
    let r = next(&mut g);
    // The Run taps for its own cost (CR 602.2b, 605.3b); the Mountain pays {R}, the Swamp X = 1.
    assert_eq!(most_x(&g, &r), Some(1));
}

#[test]
fn the_most_x_of_a_waterbend_cost_counts_what_may_be_tapped_for_it() {
    let mut g = probe_game();
    put(&mut g, &BEAR, Zone::BATTLEFIELD);
    put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let bender = put(&mut g, &PROBE_BENDER, Zone::BATTLEFIELD);
    let r = announce(&mut g, bender);
    // No mana, but each Bear may be tapped for {1} of X (CR 701.67a-b): X 2, as the priority menu judges it.
    assert_eq!(most_x(&g, &r), Some(2));
}

/// The mana of each type the casting of the one spell cast spent on its X (`Event::SpentOnX`), recorded for the spell it
/// became on the stack (CR 400.7).
fn spent_on_x(g: &Game) -> [u32; 6] {
    let spell = g.history().all().iter().find_map(|rec| match &rec.event {
        Event::Cast(c) => Some(c.spell),
        _ => None,
    });
    spell.map_or([0; 6], |spell| spent_on_x_of(g, spell))
}

/// The mana of each type the casting of `spell` spent on its X so far (`Event::SpentOnX`).
fn spent_on_x_of(g: &Game, spell: ObjectId) -> [u32; 6] {
    let mut out = [0; 6];
    for rec in g.history().all() {
        if let Event::SpentOnX { on, cast: true, mana, n, .. } = rec.event
            && on == spell
        {
            out[mana as usize] += n;
        }
    }
    out
}

#[test]
fn which_mana_pays_x_is_the_payers_choice_and_is_recorded() {
    let mut g = game();
    let spell = put(&mut g, &SOUL, Zone::hand(YOU));
    add_mana(&mut g, &[Mana::B, Mana::B, Mana::B, Mana::B, Mana::R, Mana::G]);
    let r = announce(&mut g, spell);
    // {3}{2}{B}: X's three may be three black, or two black and the red - the same mana spent either way, but not the same
    // mana spent on X (CR 107.3, 601.2h), so the pool is not spent for the payer: they spend it unit by unit.
    let r = announce_as(&mut g, &r, 3);
    let r = spend(&mut g, &r, Mana::R);
    // The red went on X: what is left of it, two, the black alone may pay, so the pool pays the rest its one way.
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "paid its one way, got {:?}", r.kind);
    assert_eq!(spent_on_x(&g), [0, 0, 2, 1, 0, 0]);
}

#[test]
fn a_pool_that_pays_x_one_way_is_spent_and_records_it() {
    let mut g = game();
    let spell = put(&mut g, &DRAIN, Zone::hand(YOU));
    add_mana(&mut g, &[Mana::B, Mana::B, Mana::R]);
    let r = announce(&mut g, spell);
    let r = announce_paid(&mut g, &r, 1);
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "paid its one way, got {:?}", r.kind);
    assert_eq!(spent_on_x(&g), [0, 0, 1, 0, 0, 0]);
}

#[test]
fn snow_mana_in_the_pool_pays_no_x_only_black_may() {
    let mut g = game();
    let spell = put(&mut g, &DRAIN, Zone::hand(YOU));
    add_mana(&mut g, &[Mana::B, Mana::B]);
    g.state.add_mana(YOU, Mana::G, 1, ObjectId::NONE, None, ManaLasts::Step, true);
    let r = announce(&mut g, spell);
    // {1}{1}{B} from {B}{B} and a snow {G}: black on X and the {B}, the green on {1} - one way, spent at once.
    let r = announce_paid(&mut g, &r, 1);
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "paid its one way, got {:?}", r.kind);
    assert_eq!(spent_on_x(&g), [0, 0, 1, 0, 0, 0]);

    let mut g = game();
    let spell = put(&mut g, &DRAIN, Zone::hand(YOU));
    add_mana(&mut g, &[Mana::B, Mana::G]);
    g.state.add_mana(YOU, Mana::G, 1, ObjectId::NONE, None, ManaLasts::Step, true);
    let r = announce(&mut g, spell);
    // {B}{G} and a snow {G} cover three mana, but not X's black: nothing pays the cost for the payer (CR 107.3, 601.2h).
    let r = announce_paid(&mut g, &r, 1);
    assert!(matches!(r.kind, RequestKind::PayCosts { announcing: false, .. }), "the cost is not paid, got {:?}", r.kind);
    assert_eq!(spent_on_x(&g), [0; 6]);
}

/// A text-changing effect of `source`'s on `id` (CR 612.1): every instance of `from` in its text becomes `to`. Sleight of
/// Mind on a permanent.
fn change(g: &mut Game, source: ObjectId, id: ObjectId, from: Color, to: Color) {
    let mut c = cx(g);
    cantrip_api::Game::add_effect(&mut c, source, id, EffectKind::ChangeText { from: Word::Color(from), to: Word::Color(to) }, Duration::Indefinite);
    cantrip_api::Game::end_sentence(&mut c);
}

#[test]
fn a_restriction_reads_its_color_words_through_the_text() {
    let green = Words::NONE.changed(Word::Color(Color::Black), Word::Color(Color::Green));
    let red = Words::NONE.changed(Word::Color(Color::Black), Word::Color(Color::Red));
    let types = |x: XMana| Mana::ALL.into_iter().filter(|&m| x.may_pay(m)).collect::<Vec<_>>();
    assert_eq!(types(XMana::only(Mana::B).through(&green)), vec![Mana::G], "\"only green mana\"");
    assert_eq!(types(XMana::only(Mana::B).through(&Words::NONE)), vec![Mana::B], "printed, black");
    assert_eq!(types(XMana::either(Mana::B, Mana::R).through(&green)), vec![Mana::R, Mana::G], "\"green and/or red\"");
    assert_eq!(types(XMana::either(Mana::B, Mana::R).through(&red)), vec![Mana::R], "\"red and/or red\": red alone");
    assert_eq!(XMana::only(Mana::R).through(&green), XMana::only(Mana::R), "no black in it to change");
    assert_eq!(XMana::only(Mana::C).through(&green), XMana::only(Mana::C), "\"colorless\" is no color word");
    let swirl = Words::NONE.changed(Word::Color(Color::White), Word::Color(Color::Blue));
    assert_eq!(XMana::COLORED_ONE_EACH.through(&swirl), XMana::COLORED_ONE_EACH, "\"colored\" is no color word");
    assert_eq!(XMana::ANY.through(&green), XMana::ANY);
}

#[test]
fn a_spells_restriction_is_read_through_the_spells_words() {
    // Drain and Soul as spells whose text was changed (Swirl the Mists: "All instances of color words in the text of spells
    // and permanents are changed to the chosen color word"). What their cast and the advice read (`spell_x_mana`): only
    // green mana for Drain's "black" changed to "green"; red alone for Soul's "black and/or red" with "black" changed to
    // "red". No implemented card changes a spell's text before its costs are paid (CR 601.2a-h), so the cast itself is
    // driven only once one does.
    let mut g = game();
    let drain = put(&mut g, &DRAIN, Zone::STACK);
    let soul = put(&mut g, &SOUL, Zone::STACK);
    let printed = put(&mut g, &DRAIN, Zone::STACK);
    change(&mut g, drain, drain, Color::Black, Color::Green);
    change(&mut g, soul, soul, Color::Black, Color::Red);
    let c = cx(&mut g);
    assert_eq!(spell_x_mana(&c, drain, &DRAIN), XMana::only(Mana::G));
    assert_eq!(spell_x_mana(&c, soul, &SOUL), XMana::only(Mana::R));
    assert_eq!(spell_x_mana(&c, printed, &DRAIN), XMana::only(Mana::B), "a text change on another spell changes none of it");
    // The cost it is cast for: X's {2} only green pays, the rest any mana.
    let cost = mana("{1}{B}").with_x_mana(spell_x_mana(&c, drain, &DRAIN)).plus_x(2, spell_x_mana(&c, drain, &DRAIN));
    assert!(matches!(ways(&pool(&[Mana::B, Mana::B, Mana::B, Mana::B]), &cost), Ways::None), "black pays no X");
    assert!(matches!(ways(&pool(&[Mana::B, Mana::B, Mana::G, Mana::G]), &cost), Ways::One(_)), "green pays it");
}

/// Activates the mana ability of `source` the mana abilities' window `r` offers (CR 601.2g), and gives back what is asked
/// next.
fn activate_in_window(g: &mut Game, r: &Request, source: ObjectId) -> Request {
    let RequestKind::PayCosts { options, mana_abilities: true, .. } = &r.kind else { panic!("expected the mana abilities' window, got {:?}", r.kind) };
    let option = options.iter().find(|o| o.kind == ActionKind::ActivateAbility && o.source == Some(source)).expect("its mana ability is offered").clone();
    g.answer(r.id, r.player, Answer::Act(Action::of(&option))).expect("a legal answer");
    next(g)
}

/// Pays the part of the cost of `kind` next, where the payer is asked the order (CR 601.2h), and gives back what is asked
/// next.
fn pay_part(g: &mut Game, r: &Request, kind: CostPaymentKind) -> Request {
    let RequestKind::ChooseCostPayment { choices, .. } = &r.kind else { panic!("expected the order of the cost's parts, got {:?}", r.kind) };
    let at = choices.iter().position(|c| c.kind == kind).unwrap_or_else(|| panic!("{kind:?} is not offered: {choices:?}"));
    g.answer(r.id, r.player, Answer::CostPayment(at)).expect("a legal answer");
    next(g)
}

/// Answers a choice of permanents for a part of the cost with `chosen`, and gives back what is asked next.
fn choose(g: &mut Game, r: &Request, chosen: ObjectId) -> Request {
    g.answer(r.id, r.player, Answer::Cards(vec![chosen])).unwrap_or_else(|e| panic!("{chosen:?} for {:?}: {e:?}", r.kind));
    next(g)
}

#[test]
fn a_text_change_made_in_the_mana_window_changes_what_pays_x() {
    // Drain cast with X 1, announced while its text says "black" (CR 601.2b); then, in the mana abilities' window, the
    // Changer's mana ability changes "black" to "green" (CR 601.2g). The restriction applies as the text says it when the
    // mana is paid (CR 611.3a; the owner's ruling of 2026-12-05, #3450), never as X was announced: the green pays X, the
    // black {B}, the red {1}.
    let mut g = game();
    let changer = put(&mut g, &CHANGER, Zone::BATTLEFIELD);
    let drain = put(&mut g, &DRAIN, Zone::hand(YOU));
    add_mana(&mut g, &[Mana::B, Mana::R]);
    let r = announce(&mut g, drain);
    let r = announce_paid(&mut g, &r, 1);
    let r = activate_in_window(&mut g, &r, changer);
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "paid its one way, green on X, got {:?}", r.kind);
    assert_eq!(g.state.stack.len(), 1, "Drain is cast");
    assert!(g.state.player(YOU).pool.is_empty());
    assert_eq!(spent_on_x(&g), [0, 0, 0, 0, 1, 0], "the green paid X");
}

#[test]
fn a_part_that_changes_the_text_back_is_paid_before_the_mana() {
    // The Changer made Drain's X green in the window, and is the creature its additional cost sacrifices: once it is, the
    // text says "black" again. Which comes first can't change what either part takes, but the mana is paid last (`mana_last`),
    // so what pays X is what the text says as the cast is committed: the black, not the green.
    let mut g = game();
    let changer = put(&mut g, &CHANGER, Zone::BATTLEFIELD);
    let drain = put(&mut g, &DRAIN_SACRIFICING, Zone::hand(YOU));
    add_mana(&mut g, &[Mana::B, Mana::B]);
    let r = announce(&mut g, drain);
    let r = announce_paid(&mut g, &r, 1);
    let mut r = activate_in_window(&mut g, &r, changer);
    if !matches!(r.kind, RequestKind::Priority { .. }) {
        r = choose(&mut g, &r, changer);
    }
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "paid, got {:?}", r.kind);
    assert_eq!(g.state.stack.len(), 1, "Drain is cast");
    assert!(!g.state.battlefield().contains(&changer), "the Changer was sacrificed: {:?}", g.state.obj(changer).zone);
    assert_eq!(spent_on_x(&g), [0, 0, 1, 0, 0, 0], "the black paid X, as the text says once the Changer is gone");
}

#[test]
fn mana_spent_on_x_that_the_text_no_longer_allows_is_refused_at_the_commit() {
    // As above, but the cost also taps creatures, which the sacrifice may take from, so the payer orders the parts (CR
    // 601.2h) - and pays the mana first, the green on X as the changed text allows. Then the Changer is sacrificed and the
    // text says "black" again: as the cast is committed the green on X is no longer allowed, so the payment is refused and
    // taken back to where the paying began, the Changer's mana ability with it (CR 734.1; the owner's ruling of
    // 2026-12-05, #3450). The payer is asked again from the mana abilities' window, and may give the cast up.
    let mut g = game();
    let changer = put(&mut g, &CHANGER, Zone::BATTLEFIELD);
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let drain = put(&mut g, &DRAIN_SACRIFICING_AND_TAPPING, Zone::hand(YOU));
    add_mana(&mut g, &[Mana::B, Mana::R]);
    let r = announce(&mut g, drain);
    let r = announce_paid(&mut g, &r, 1);
    let mut r = activate_in_window(&mut g, &r, changer);
    let spell = g.state.stack.last().map(|i| i.object).expect("Drain is being cast");
    // The mana first, unit by unit, the order asked again between them.
    while matches!(&r.kind, RequestKind::ChooseCostPayment { choices, .. } if choices.iter().any(|c| c.kind == CostPaymentKind::Mana)) {
        r = pay_part(&mut g, &r, CostPaymentKind::Mana);
    }
    assert!(g.state.player(YOU).pool.is_empty(), "the mana is spent: {:?}", g.state.player(YOU).pool);
    assert_eq!(spent_on_x_of(&g, spell), [0, 0, 0, 0, 1, 0], "the green paid X while the text said \"green\"");
    let r = pay_part(&mut g, &r, CostPaymentKind::Tap);
    let r = choose(&mut g, &r, bear);
    let r = if matches!(r.kind, RequestKind::ChooseCostPayment { .. }) { pay_part(&mut g, &r, CostPaymentKind::Sacrifice) } else { r };
    let r = choose(&mut g, &r, changer);
    // Refused at the commit: everything since the paying began is undone, and the window is open again.
    assert!(matches!(r.kind, RequestKind::PayCosts { mana_abilities: true, .. }), "asked to pay again, got {:?}", r.kind);
    assert_eq!(g.state.stack.last().map(|i| i.object), Some(spell), "Drain is still being cast");
    assert!(g.state.obj(changer).zone.is(ZoneKind::Battlefield) && !g.state.obj(changer).tapped, "the Changer is back, untapped");
    assert!(!g.state.obj(bear).tapped, "the Bear is untapped");
    assert_eq!(g.state.player(YOU).pool, pool(&[Mana::B, Mana::R]), "the pool as the paying began");
    assert_eq!(spent_on_x_of(&g, spell), [0; 6], "nothing was spent on X");
    assert!(cantrip_api::words(g.cards, &g.state, spell).is_printed(), "the text says \"black\"");
    // The payer gives the cast up.
    let RequestKind::PayCosts { options, .. } = &r.kind else { unreachable!() };
    let cancel = options.iter().find(|o| o.kind == ActionKind::CancelCasting).expect("the cast may be given up").clone();
    g.answer(r.id, r.player, Answer::Act(Action::of(&cancel))).expect("a legal answer");
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "back to priority, got {:?}", r.kind);
    assert!(g.state.stack.is_empty(), "nothing was cast");
    assert!(g.state.obj(drain).zone == Zone::hand(YOU), "Drain is back in the hand");
    assert_eq!(g.state.player(YOU).pool, pool(&[Mana::B, Mana::R]), "the pool as it was before the cast");
    assert!(g.state.obj(changer).zone.is(ZoneKind::Battlefield) && !g.state.obj(changer).tapped, "the Changer is where it was, untapped");
    assert!(!g.state.obj(bear).tapped, "the Bear is untapped");
}

#[test]
fn an_abilitys_changed_color_word_changes_the_mana_that_pays_its_x() {
    // Sleight of Mind on Crypt Rats, black to red: "{X}: ... Spend only red mana on X."
    let mut g = game();
    let rats = put(&mut g, &RATS, Zone::BATTLEFIELD);
    change(&mut g, rats, rats, Color::Black, Color::Red);
    add_mana(&mut g, &[Mana::B, Mana::R]);
    let r = announce(&mut g, rats);
    assert_eq!(most_x(&g, &r), Some(1), "X up to the red");
    let r = announce_as(&mut g, &r, 2);
    assert_eq!(spendable(&r), vec![Mana::R], "only the red mana pays the ability's X");
    let r = spend(&mut g, &r, Mana::R);
    assert!(spendable(&r).is_empty(), "the black can't pay the second");
}
