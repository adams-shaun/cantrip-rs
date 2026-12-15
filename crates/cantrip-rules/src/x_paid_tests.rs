//! The X a spell is announced with (CR 601.2b) judged by everything that may pay for that spell, as the offer of the cast and
//! its payment are, over test cards: the mana the permission it is cast by lets be spent (CR 609.4b, `XCost::any`), what pays
//! instead of mana (convoke, delve, assist, a waterbend cost's taps) and mana limited by the spell's mana value, in the most X
//! said to be payable (`most_affordable_x`) and in an X its text defines (CR 107.3c, `x_rules::choose`), which is taken back
//! where it could not be paid.

use crate::advice::{most_affordable_x, Advice};
use crate::{Cx, Game, Setup};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);

fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

static FILLER: CardDef = CardDef { name: "X Paid Test Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

static BLAST: CardDef = CardDef { name: "X Paid Test Blast", cost: mana("{X}{R}"), types: TypeSet::of(&[CardType::Sorcery]), spell: spell(&[], nothing), ..CardDef::BLANK };

/// {C}, which mana of any color does not pay and mana of any type does.
static VOID_BLAST: CardDef = CardDef { name: "X Paid Test Void Blast", cost: mana("{X}{C}"), ..BLAST };

static KICKED_BLAST: CardDef = CardDef { name: "X Paid Test Kicked Blast", cost: mana("{R}"), kicker: kicker(mana("{X}{R}")), ..BLAST };

fn opponents(_: &dyn Query, asker: &Asker, player: PlayerId) -> bool {
    player != asker.controller
}

fn graveyard(q: &dyn Query, _: &Asker, player: PlayerId) -> u32 {
    q.state().zone(Zone::graveyard(player)).len() as u32
}

/// Spoils of War's: "X is the number of ... cards in an opponent's graveyard as you cast this spell".
static SPOILS: CardDef = CardDef { name: "X Paid Test Spoils", x_rule: Some(XRule::OfPlayer { players: opponents, value: graveyard }), ..BLAST };

/// Your precombat main phase with priority, nothing anywhere but the libraries.
fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, &BLAST, &VOID_BLAST, &KICKED_BLAST, &SPOILS, &CONVOKED, &BEAR, &DELVED, &ASSISTED, &BENT, &ASSISTED_SPOILS, &BREACH, &STAR, &CHEAPER, &HELM, &AIMED, &OVERLOADED, &CAPPED, &RED_LIFE, &LIFE_BAN, &SACRIFICED, &MODAL, &SNOW_LAND, &EITHER, &PEAKS, &WITCH, &BURN, &AIMED_BURN, &SEARING, &OWN_BURN, &HUSHED, &LEAST_ONE, &LEAST_ONE_AIMED, &LEAST_ONE_OVERLOADED, &GREAT_WITCH, &SMALL_BAN, &BESTOWER, &BESTOWED, &LESS_BESTOWER, &LESS_BESTOWED])));
    let deck = || vec![table.id_of(&FILLER); 20];
    let mut g = Game::new(table, &Setup { decks: vec![deck(), deck()], ..Default::default() });
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    // No card in their hand, any of which could be one that makes a mana to assist with (`assist_could_pay`).
    for id in g.state.zone(Zone::hand(THEM)).to_vec() {
        g.state.zone_remove(Zone::hand(THEM), id);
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

fn put(g: &mut Game, def: &'static CardDef, owner: PlayerId, zone: Zone) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), owner, zone));
    g.state.zone_push(zone, id);
    g.state.see_statics();
    id
}

fn add(g: &mut Game, player: PlayerId, mana: Mana, n: u32, restriction: Option<ManaRestriction>) {
    g.state.add_mana(player, mana, n, ObjectId::NONE, restriction, ManaLasts::Step, false);
}

/// `def` in exile with a permission on these terms for you to cast it.
fn exiled(g: &mut Game, def: &'static CardDef, grant: PlayGrant) -> ObjectId {
    let card = put(g, def, YOU, Zone::exile(YOU));
    g.state.permission_push(PlayPermission { what: Playable::Card(card), player: YOU, grant, by: Grant { object: card, ability: AbilityRef::default() }, turn: 0 });
    card
}

fn next(g: &mut Game) -> Request {
    g.run();
    g.pending().cloned().expect("a question")
}

/// Begins casting `card` by the way `index`, bestowed on the first permanent there is, and gives back what is asked first.
fn begin(g: &mut Game, card: ObjectId, index: u8) -> Request {
    let r = next(g);
    let RequestKind::Priority { options } = &r.kind else { panic!("expected priority, got {:?}", r.kind) };
    let option = options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(card) && o.index == index).expect("it is offered").clone();
    let targets = if index == crate::WAY_BESTOW { vec![Target::Object(g.state.battlefield()[0])] } else { Vec::new() };
    g.answer(r.id, r.player, Answer::Act(Action { targets, ..Action::of(&option) })).expect("a legal answer");
    next(g)
}

/// The most X the announcement `card` is begun to be cast with says could be paid, as the host sends it.
fn most_x(g: &mut Game, card: ObjectId, index: u8) -> Option<u32> {
    let r = begin(g, card, index);
    let RequestKind::PayCosts { source, announcing: true, x_cost, least, most, .. } = &r.kind else { panic!("expected the announcement of X, got {:?}", r.kind) };
    most_affordable_x(&Advice::new(g), YOU, *source, x_cost.as_deref().expect("an X paid in mana"), *least, *most)
}

/// Casts `card`, whose X its text defines, paying from the pool: the X of the spell cast, or `None` where the cast is taken back.
fn cast_with_defined_x(g: &mut Game, card: ObjectId) -> Option<u32> {
    let mut r = begin(g, card, 0);
    while let RequestKind::PayCosts { options, .. } = &r.kind {
        let pay = options.iter().find(|o| matches!(o.kind, ActionKind::ConfirmCasting | ActionKind::AssignMana)).expect("the pool pays").clone();
        g.answer(r.id, r.player, Answer::Act(Action::of(&pay))).expect("a legal answer");
        r = next(g);
    }
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "cast or taken back, got {:?}", r.kind);
    g.state.stack.last().map(|item| item.x)
}

const ANY_COLOR: PlayGrant = PlayGrant { any_color: true, ..PlayGrant::CAST };
const ANY_TYPE: PlayGrant = PlayGrant { any_type: true, ..PlayGrant::CAST };

/// CR 609.4b: the most X of a spell cast by a permission of any color or any type counts the mana that permission lets be
/// spent on its symbols, and {C} is no color.
#[test]
fn the_most_x_counts_mana_the_permission_lets_be_spent() {
    let most = |def: &'static CardDef, grant: PlayGrant, pool: &[(Mana, u32)]| {
        let mut g = game();
        let card = exiled(&mut g, def, grant);
        for &(m, n) in pool {
            add(&mut g, YOU, m, n, None);
        }
        most_x(&mut g, card, 0)
    };
    assert_eq!(most(&BLAST, ANY_COLOR, &[(Mana::W, 4)]), Some(3), "white pays the {{R}} as though it were red");
    assert_eq!(most(&BLAST, ANY_TYPE, &[(Mana::W, 4)]), Some(3));
    assert_eq!(most(&VOID_BLAST, ANY_TYPE, &[(Mana::W, 4)]), Some(3), "mana of any type pays {{C}}");
    assert_eq!(most(&VOID_BLAST, ANY_COLOR, &[(Mana::W, 3), (Mana::C, 1)]), Some(3), "one colorless for the {{C}}");
}

/// CR 609.4b, 702.33a: so does the most X of its kicker with {X}.
#[test]
fn the_most_x_of_a_kicker_counts_mana_the_permission_lets_be_spent() {
    let mut g = game();
    let card = exiled(&mut g, &KICKED_BLAST, ANY_COLOR);
    add(&mut g, YOU, Mana::W, 4, None);
    assert_eq!(most_x(&mut g, card, 0), Some(2), "{{R}} and the kicker's {{R}} leave two");
}

/// CR 609.4b, 107.3c: an X the text defines is paid with what the permission lets be spent, so the cast offered is made.
#[test]
fn a_defined_x_is_paid_with_mana_the_permission_lets_be_spent() {
    for grant in [ANY_COLOR, ANY_TYPE] {
        let mut g = game();
        let card = exiled(&mut g, &SPOILS, grant);
        for _ in 0..2 {
            put(&mut g, &FILLER, THEM, Zone::graveyard(THEM));
        }
        add(&mut g, YOU, Mana::W, 3, None);
        assert_eq!(cast_with_defined_x(&mut g, card), Some(2));
    }
}

/// Convoke, two creatures of no color but green (CR 702.51a).
static CONVOKED: CardDef = CardDef { name: "X Paid Test Convoked", cost: mana("{X}{G}"), pay_with: PayWith { convoke: true, ..PayWith::NONE }, ..BLAST };

static BEAR: CardDef = CardDef { name: "X Paid Test Bear", cost: mana("{1}{G}"), types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2), ..CardDef::BLANK };

/// Delve (CR 702.66a), and cast from the graveyard for {X}{R} and two other cards exiled from it, as by escape.
static DELVED: CardDef = CardDef {
    name: "X Paid Test Delved",
    pay_with: PayWith { delve: true, ..PayWith::NONE },
    ways: &[way(Cost { mana: mana("{X}{R}"), exile_from_graveyard: 2, ..Cost::NONE }, ZoneKind::Graveyard, "Escape")],
    ..BLAST
};

static ASSISTED: CardDef = CardDef { name: "X Paid Test Assisted", pay_with: PayWith { assist: true, ..PayWith::NONE }, ..BLAST };

/// "As an additional cost to cast this spell, waterbend {X}": Crashing Wave's.
static BENT: CardDef = CardDef { name: "X Paid Test Bent", cost: mana("{R}"), additional_cost: Some(Cost::waterbend(0, 1)), ..BLAST };

/// The most X counts what pays instead of mana, as the payment does: convoke's creatures (CR 702.51a), delve's graveyard (CR
/// 702.66a) but not the cards another part of the cost exiles from it, the most another player could assist with (CR
/// 702.132a), and a waterbend cost's taps up to that X (CR 701.67b).
#[test]
fn the_most_x_counts_what_pays_instead_of_mana() {
    let mut g = game();
    let card = put(&mut g, &CONVOKED, YOU, Zone::hand(YOU));
    for _ in 0..2 {
        put(&mut g, &BEAR, YOU, Zone::BATTLEFIELD);
    }
    add(&mut g, YOU, Mana::C, 1, None);
    assert_eq!(most_x(&mut g, card, 0), Some(2), "one Bear pays the {{G}}, the other and the mana X");

    let mut g = game();
    let card = put(&mut g, &DELVED, YOU, Zone::hand(YOU));
    for _ in 0..3 {
        put(&mut g, &FILLER, YOU, Zone::graveyard(YOU));
    }
    add(&mut g, YOU, Mana::R, 1, None);
    assert_eq!(most_x(&mut g, card, 0), Some(3), "three cards exiled for X");

    let mut g = game();
    let card = put(&mut g, &DELVED, YOU, Zone::graveyard(YOU));
    for _ in 0..5 {
        put(&mut g, &FILLER, YOU, Zone::graveyard(YOU));
    }
    add(&mut g, YOU, Mana::R, 1, None);
    assert_eq!(most_x(&mut g, card, 1), Some(3), "two of the five are the cost's own");

    let mut g = game();
    let card = put(&mut g, &ASSISTED, YOU, Zone::hand(YOU));
    add(&mut g, YOU, Mana::R, 2, None);
    add(&mut g, THEM, Mana::G, 3, None);
    assert_eq!(most_x(&mut g, card, 0), Some(4), "theirs pay generic mana beside yours");

    let mut g = game();
    let card = put(&mut g, &BENT, YOU, Zone::hand(YOU));
    for _ in 0..2 {
        put(&mut g, &BEAR, YOU, Zone::BATTLEFIELD);
    }
    add(&mut g, YOU, Mana::R, 2, None);
    assert_eq!(most_x(&mut g, card, 0), Some(3), "each Bear pays {{1}} of the waterbend cost");
}

/// CR 106.6, 202.3e: mana only for spells of mana value 4 or greater pays for a spell whose defined X makes it one.
#[test]
fn a_defined_x_is_paid_with_mana_for_the_mana_value_it_gives_the_spell() {
    let mut g = game();
    let card = put(&mut g, &SPOILS, YOU, Zone::hand(YOU));
    for _ in 0..3 {
        put(&mut g, &FILLER, THEM, Zone::graveyard(THEM));
    }
    add(&mut g, YOU, Mana::R, 4, Some(ManaRestriction::mana_value_at_least(4)));
    assert_eq!(cast_with_defined_x(&mut g, card), Some(3));
}

fn offered(g: &mut Game, card: ObjectId) -> bool {
    let r = next(g);
    let RequestKind::Priority { options } = &r.kind else { panic!("expected priority, got {:?}", r.kind) };
    options.iter().any(|o| crate::actions::looks(g, YOU, o) && o.kind == ActionKind::CastSpell && o.source == Some(card))
}

/// Your spell whose defined X is `x`, put in `zone`.
fn defined(g: &mut Game, def: &'static CardDef, zone: Zone, x: usize) -> ObjectId {
    for _ in 0..x {
        put(g, &FILLER, THEM, Zone::graveyard(THEM));
    }
    put(g, def, YOU, zone)
}

const FOUR_OR_MORE: Option<ManaRestriction> = Some(ManaRestriction::mana_value_at_least(4));

/// CR 107.3c, 202.3e: a defined X is no more than the text says, so mana for spells of mana value 4 or greater never pays for
/// one it makes 2.
#[test]
fn a_defined_x_is_not_raised_to_the_mana_value_limited_mana_asks_for() {
    let mut g = game();
    let card = defined(&mut g, &SPOILS, Zone::hand(YOU), 1);
    add(&mut g, YOU, Mana::R, 4, FOUR_OR_MORE);
    assert!(!offered(&mut g, card), "mana value 2, with mana for 4 or greater alone");
}

static ASSISTED_SPOILS: CardDef = CardDef { name: "X Paid Test Assisted Spoils", pay_with: PayWith { assist: true, ..PayWith::NONE }, ..SPOILS };

/// CR 702.132a, 106.6, 202.3e: the mana another player could assist with is judged at the X announced too: theirs for spells
/// of mana value 4 or greater pays the {3} of a spell X makes one.
#[test]
fn a_defined_x_is_assisted_with_mana_for_the_mana_value_it_gives_the_spell() {
    let mut g = game();
    let card = defined(&mut g, &ASSISTED_SPOILS, Zone::hand(YOU), 3);
    add(&mut g, YOU, Mana::R, 1, None);
    add(&mut g, THEM, Mana::G, 3, FOUR_OR_MORE);
    let r = begin(&mut g, card, 0);
    assert!(!matches!(r.kind, RequestKind::Priority { .. }), "taken back as X is defined");
}

/// Each card in your graveyard may be cast from it for its mana cost, as by Underworld Breach's escape.
static BREACH: CardDef = CardDef {
    name: "X Paid Test Breach",
    types: TypeSet::of(&[CardType::Enchantment]),
    granted_ways: &[GrantedWay { text: "Cast from your graveyard.", cost: |q, _, card, _| Some(Cost::mana(q.card(q.chars(card).card).cost)), ..GrantedWay::CAST }],
    ..CardDef::BLANK
};

/// CR 106.6, 107.3c, 202.3e: so it is where a permanent gives the way it is cast by.
#[test]
fn a_defined_x_of_a_granted_way_is_paid_with_mana_for_the_mana_value_it_gives_the_spell() {
    let mut g = game();
    put(&mut g, &BREACH, YOU, Zone::BATTLEFIELD);
    let card = defined(&mut g, &SPOILS, Zone::graveyard(YOU), 3);
    add(&mut g, YOU, Mana::R, 4, FOUR_OR_MORE);
    assert_eq!(cast_with_defined_x(&mut g, card), Some(3));
}

/// CR 107.3, 106.6: mana for costs that contain {X} pays for a spell whose X is defined (Rosheen Meanderer's).
#[test]
fn a_defined_x_is_paid_with_mana_for_costs_that_contain_x() {
    let mut g = game();
    let card = defined(&mut g, &SPOILS, Zone::hand(YOU), 2);
    add(&mut g, YOU, Mana::R, 3, Some(ManaRestriction::XCosts));
    assert_eq!(cast_with_defined_x(&mut g, card), Some(2));
}

/// "Spend mana as though it were mana of any type to pay that spell's mana cost": North Star's.
static STAR: CardDef = CardDef {
    name: "X Paid Test Star",
    types: TypeSet::of(&[CardType::Artifact]),
    mana_cost_spend_rules: &[ManaCostSpendRule { text: "any type", lets: |_, _, _| AnyMana::Type }],
    ..CardDef::BLANK
};

/// CR 609.4b: a rule that reaches only the spell's mana cost lets it be spent on one whose X is defined.
#[test]
fn a_defined_x_is_paid_as_a_rule_for_the_mana_cost_alone_lets_it_be() {
    let mut g = game();
    let star = put(&mut g, &STAR, YOU, Zone::BATTLEFIELD);
    let timestamp = g.state.timestamp();
    let kind = EffectKind::ManaCostRuleForOneSpell { card: g.cards.id_of(&STAR), index: 0 };
    g.state.effect_push(ContinuousEffect { source: star, controller: YOU, timestamp, affected: star, kind, duration: Duration::EndOfTurn, words: Words::NONE });
    let card = defined(&mut g, &SPOILS, Zone::hand(YOU), 2);
    add(&mut g, YOU, Mana::W, 3, None);
    assert_eq!(cast_with_defined_x(&mut g, card), Some(2));
}

/// "This spell costs {2} less to cast if it targets a creature", with flashback {3}{R}.
static CHEAPER: CardDef = CardDef {
    name: "X Paid Test Cheaper",
    cost: mana("{2}{R}"),
    spell: spell(&[target(a_creature)], nothing),
    own_cost_changes: &[less_for_a_creature],
    ways: &[way(Cost::mana(mana("{3}{R}")), ZoneKind::Graveyard, "Flashback")],
    ..BLAST
};

fn a_creature(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if q.state().obj(id).zone.is(ZoneKind::Battlefield) && q.chars(id).is(CardType::Creature))
}

fn less_for_a_creature(q: &dyn Query, _: ObjectId, _: PlayerId, _: Costed, targets: &[Target]) -> CostDelta {
    if targets.iter().any(|&t| matches!(t, Target::Object(id) if q.chars(id).is(CardType::Creature))) { CostDelta::less(2) } else { CostDelta::NONE }
}

/// {X}{R}, choose one: {U}, or {2}.
static MODES: ModalDef = modes(&[mode(nothing, "{U}").cost(mana("{U}")), mode(nothing, "{2}").cost(mana("{2}"))]);
static MODAL: CardDef = CardDef { name: "X Paid Test Modal", spell: Some(SpellDef::MODAL), modal: Some(&MODES), ..BLAST };

/// "Spells cost {1} less to cast": Helm of Awakening's.
static HELM: CardDef = CardDef { name: "X Paid Test Helm", types: TypeSet::of(&[CardType::Artifact]), cost_changes: &[one_less], ..CardDef::BLANK };

fn one_less(_: &dyn Query, _: ObjectId, _: PlayerId, costed: Costed, _: &[Target]) -> CostDelta {
    if matches!(costed, Costed::Spell(_)) { CostDelta::less(1) } else { CostDelta::NONE }
}

/// {X}{R} aimed at a creature announced with the cast.
static AIMED: CardDef = CardDef { name: "X Paid Test Aimed", spell: spell(&[target(a_creature)], nothing), ..BLAST };

/// {X}{R}, overload {X}{X}{R}: Street Spasm's kind.
static OVERLOADED: CardDef = CardDef { name: "X Paid Test Overloaded", overload: Some(mana("{X}{X}{R}")), ..AIMED };

fn two(_: &dyn Query, _: &Asker, _: &[Target]) -> u32 {
    2
}

/// "X can't be greater than two": Winter's Chill's kind.
static CAPPED: CardDef = CardDef { name: "X Paid Test Capped", x_rule: Some(XRule::AtMost(two)), ..BLAST };

/// CR 107.3a: no X past what the text lets it be is judged.
#[test]
fn limited_mana_asks_for_no_more_x_than_the_text_allows() {
    let mut g = game();
    let card = put(&mut g, &CAPPED, YOU, Zone::hand(YOU));
    add(&mut g, YOU, Mana::R, 4, FOUR_OR_MORE);
    assert!(!offered(&mut g, card), "mana value 3 at most");
}

static SNOW_LAND: CardDef = CardDef { name: "X Paid Test Snow Land", types: TypeSet::of(&[CardType::Land]), supertypes: Supertypes { basic: false, legendary: false, snow: true, world: false }, ..CardDef::BLANK };

/// {C}, or {R}{R} for spells of mana value 4 or greater.
static EITHER: CardDef = CardDef {
    name: "X Paid Test Either",
    types: TypeSet::of(&[CardType::Land]),
    abilities: &[
        mana_ability(TAP, add_each(&[Mana::C]), "{T}: Add {C}."),
        mana_ability(TAP, add_each(&[Mana::R, Mana::R]).only_for(ManaRestriction::mana_value_at_least(4)), "{T}: Add {R}{R}. Spend this mana only to cast spells with mana value 4 or greater."),
    ],
    ..CardDef::BLANK
};

/// CR 701.67a-b, 118.9: the most X of a spell cast by waterbending its mana value rather than paying its mana cost (Hama's),
/// with a waterbend {X} of its own (Crashing Wave's), counts the creatures that may be tapped for both.
#[test]
fn the_most_x_counts_the_taps_of_a_waterbend_cost_paid_instead_of_the_mana_cost() {
    let mut g = game();
    let grant = PlayGrant { instead: Some(mana("{X}")), x_is_mana_value: true, waterbend: true, ..PlayGrant::CAST };
    let card = exiled(&mut g, &BENT, grant);
    for _ in 0..3 {
        put(&mut g, &BEAR, YOU, Zone::BATTLEFIELD);
    }
    assert_eq!(most_x(&mut g, card, 0), Some(2), "{{1}} and X 2 of three Bears");
}

/// "You may pay 2 life rather than pay {R}", and "players can't pay life to cast spells".
static RED_LIFE: CardDef = CardDef { name: "X Paid Test Red Life", life_for_symbols: &[LifeForSymbol { color: Color::Red, life: 2, payer: you_pay }], ..CardDef::BLANK };
static LIFE_BAN: CardDef = CardDef { name: "X Paid Test Life Ban", types: TypeSet::of(&[CardType::Land]), cost_bans: &[no_life], ..CardDef::BLANK };

fn you_pay(_: &dyn Query, asker: &Asker, payer: PlayerId) -> bool {
    asker.controller == payer
}

fn no_life(_: &dyn Query, _: &Asker, _: PlayerId, _: CostFor, payment: CostPayment) -> bool {
    matches!(payment, CostPayment::Life)
}

fn any_permanent(_: &dyn Query, _: &Asker, _: ObjectId) -> bool {
    true
}

/// {X}{R}, cast from the graveyard for {X}{R} and a permanent sacrificed.
static SACRIFICED: CardDef = CardDef {
    name: "X Paid Test Sacrificed",
    ways: &[way(Cost { mana: mana("{X}{R}"), ..Cost::sacrifice(1, any_permanent) }, ZoneKind::Graveyard, "Flashback")],
    ..BLAST
};

/// CR 601.2h: the way a spell is cast by is known as X is announced: one that sacrifices a permanent may take away a ban on
/// paying life before the life is paid, so its {R} is counted as paid with life, as the offer counted it.
#[test]
fn the_most_x_counts_life_that_the_ways_own_sacrifice_may_free() {
    let mut g = game();
    put(&mut g, &RED_LIFE, YOU, Zone::BATTLEFIELD);
    put(&mut g, &LIFE_BAN, YOU, Zone::BATTLEFIELD);
    let card = put(&mut g, &SACRIFICED, YOU, Zone::graveyard(YOU));
    add(&mut g, YOU, Mana::C, 2, None);
    assert_eq!(most_x(&mut g, card, 1), Some(2), "{{R}} with life, the mana for X");
}

/// Terror of the Peaks's "cost an additional 3 life to cast", of a spell that targets a creature.
fn three_life_for_a_creature(q: &dyn Query, _: ObjectId, _: PlayerId, _: Costed, targets: &[Target]) -> CostDelta {
    let creature = targets.iter().any(|&t| matches!(t, Target::Object(id) if q.chars(id).is(CardType::Creature)));
    CostDelta { life: if creature { 3 } else { 0 }, ..CostDelta::NONE }
}

static PEAKS: CardDef = CardDef { name: "X Paid Test Peaks", cost_changes: &[three_life_for_a_creature], ..BEAR };

/// CR 106.6, 107.3c, 202.3e: a cast an effect asks for if able (Word of Command's) is judged at the X its text defines too.
#[test]
fn a_cast_required_if_able_is_judged_at_its_defined_x() {
    for (x, payable) in [(3, true), (2, false)] {
        let mut g = game();
        let card = defined(&mut g, &SPOILS, Zone::hand(YOU), x);
        add(&mut g, YOU, Mana::R, 4, FOUR_OR_MORE);
        let terms = CastTerms { if_able: true, ..CastTerms::default() };
        let cx = Cx { g: &mut g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        let judged = crate::cast::payable::could_pay_cast(&cx, card, YOU, &SPOILS, 0, None, SPOILS.cost, true, terms, false);
        assert_eq!(judged, payable, "mana value {}", x + 1);
    }
}

/// "Spells with mana value 4 or greater cost {2} less to cast": The Scarlet Witch's kind.
static WITCH: CardDef = CardDef { name: "X Paid Test Witch", types: TypeSet::of(&[CardType::Artifact]), cost_changes: &[two_less_from_four], ..CardDef::BLANK };

fn two_less_from_four(q: &dyn Query, _: ObjectId, _: PlayerId, costed: Costed, _: &[Target]) -> CostDelta {
    if matches!(costed, Costed::Spell(spell) if q.mana_value(spell) >= 4) { CostDelta::less(2) } else { CostDelta::NONE }
}

/// {X}{2}{R}: Soul Burn's kind, of mana value 4 from X 1 on.
static BURN: CardDef = CardDef { name: "X Paid Test Burn", cost: mana("{X}{2}{R}"), ..BLAST };
static AIMED_BURN: CardDef = CardDef { name: "X Paid Test Aimed Burn", cost: mana("{X}{2}{R}"), ..AIMED };

/// {X}{R}, bestow {X}{R}.
static BESTOWER: CardDef = CardDef { name: "X Paid Test Bestower", cost: mana("{X}{R}"), bestow: Some(&BESTOWED), bestow_cost: mana("{X}{R}"), ..BEAR };
static BESTOWED: CardDef = CardDef { name: "X Paid Test Bestower", cost: mana("{X}{R}"), types: TypeSet::of(&[CardType::Enchantment]), subtypes: SubtypeSet::of(&[Subtype::Aura]), enchant: Some(target(a_creature)), ..CardDef::BLANK };

/// {X}{R}, bestow {X}{R}: bestowed it costs {2} less if it targets a creature.
static LESS_BESTOWER: CardDef = CardDef { name: "X Paid Test Less Bestower", bestow: Some(&LESS_BESTOWED), ..BESTOWER };
static LESS_BESTOWED: CardDef = CardDef { name: "X Paid Test Less Bestower", own_cost_changes: &[less_for_a_creature], ..BESTOWED };

/// CR 702.103b, 601.2b-c, 601.2f: the most X of a spell being cast bestowed is judged on the Aura it is cast as: what it may target, and
/// what its cost changes take off for that.
#[test]
fn the_most_x_of_a_bestowed_spell_counts_what_its_target_takes_off() {
    for (way, most) in [(crate::WAY_BESTOW, 3), (0, 1)] {
        let mut g = game();
        put(&mut g, &BEAR, THEM, Zone::BATTLEFIELD);
        let card = put(&mut g, &LESS_BESTOWER, YOU, Zone::hand(YOU));
        add(&mut g, YOU, Mana::R, 2, None);
        assert_eq!(most_x(&mut g, card, way), Some(most));
    }
}

/// CR 202.3e, 601.2f: the most X starts from the largest X a cost change takes more off at that is payable: {X}{R} costs {2}{R}
/// at X 2 and {1}{R} at X 3.
#[test]
fn the_most_x_counts_a_cost_change_that_reads_the_mana_value() {
    for (def, way, red, most) in [(&BLAST, 0, 2, 3), (&BLAST, 0, 1, 0), (&BLAST, 0, 4, 5), (&BURN, 0, 2, 1), (&BURN, 0, 3, 2), (&OVERLOADED, crate::WAY_OVERLOAD, 5, 3), (&OVERLOADED, crate::WAY_OVERLOAD, 4, 1)] {
        let mut g = game();
        put(&mut g, &WITCH, YOU, Zone::BATTLEFIELD);
        let card = put(&mut g, def, YOU, Zone::hand(YOU));
        add(&mut g, YOU, Mana::R, red, None);
        assert_eq!(most_x(&mut g, card, way), Some(most), "{} with {red}", def.name);
    }
}

/// CR 202.3e: the X being judged is the one the mana value counts, whatever X the spell on the stack has already.
#[test]
fn the_x_judged_is_counted_in_the_mana_value_instead_of_the_spells_own() {
    let mut g = game();
    put(&mut g, &WITCH, YOU, Zone::BATTLEFIELD);
    let card = put(&mut g, &BLAST, YOU, Zone::hand(YOU));
    add(&mut g, YOU, Mana::R, 2, None);
    let r = begin(&mut g, card, 0);
    let RequestKind::PayCosts { source, x_cost: Some(x_cost), .. } = &r.kind else { panic!("expected the announcement of X, got {:?}", r.kind) };
    for own in [0, 1, 5] {
        g.state.update_obj(*source, |o| o.x = own);
        for (x, payable) in [(1, true), (2, false), (3, true), (4, false)] {
            assert_eq!(most_affordable_x(&Advice::new(&mut g), YOU, *source, x_cost, x, x), payable.then_some(x), "X {x}, with its own {own}");
        }
    }
}

/// "The next spell with mana value 4 or greater you cast this turn costs {2} less to cast."
static HUSHED: CardDef = CardDef {
    name: "X Paid Test Hushed",
    lasting_cost_changes: &[LastingCostChange { text: "", change: two_less, next: Some(|q, spell| q.mana_value(spell) >= 4) }],
    ..FILLER
};

fn two_less(_: &dyn Query, _: ObjectId, _: PlayerId, _: Costed, _: &[Target]) -> CostDelta {
    CostDelta::less(2)
}

/// "This spell costs {2} less to cast if its mana value is 4 or greater."
static OWN_BURN: CardDef = CardDef { name: "X Paid Test Own Burn", own_cost_changes: &[two_less_from_four], ..BURN };

/// "... if X is 1 or more": read from the spell's record.
static SEARING: CardDef = CardDef { name: "X Paid Test Searing", own_cost_changes: &[two_less_with_x], ..BURN };

fn two_less_with_x(q: &dyn Query, _: ObjectId, _: PlayerId, costed: Costed, _: &[Target]) -> CostDelta {
    if matches!(costed, Costed::Spell(spell) if q.obj(spell).x > 0) { CostDelta::less(2) } else { CostDelta::NONE }
}

/// "X can't be 0."
static LEAST_ONE: CardDef = CardDef { name: "X Paid Test Least One", x_cant_be_zero: true, ..BURN };
static LEAST_ONE_AIMED: CardDef = CardDef { name: "X Paid Test Least One Aimed", x_cant_be_zero: true, ..AIMED_BURN };
static LEAST_ONE_OVERLOADED: CardDef = CardDef { name: "X Paid Test Least One Overloaded", overload: Some(mana("{X}{X}{R}")), ..LEAST_ONE_AIMED };

/// "Spells with mana value 12 or greater cost {11} less to cast."
static GREAT_WITCH: CardDef = CardDef { name: "X Paid Test Great Witch", cost_changes: &[eleven_less_from_twelve], ..WITCH };
/// "Spells with mana value 11 or less can't be cast": Brisela, Voice of Nightmares's kind.
static SMALL_BAN: CardDef = CardDef { name: "X Paid Test Small Ban", types: TypeSet::of(&[CardType::Artifact]), spell_rules: &[twelve_or_more], ..CardDef::BLANK };

fn eleven_less_from_twelve(q: &dyn Query, _: ObjectId, _: PlayerId, costed: Costed, _: &[Target]) -> CostDelta {
    if matches!(costed, Costed::Spell(spell) if q.mana_value(spell) >= 12) { CostDelta::less(11) } else { CostDelta::NONE }
}

fn twelve_or_more(q: &dyn Query, _: &Asker, _: PlayerId, spell: ObjectId) -> bool {
    q.mana_value(spell) >= 12
}

/// CR 601.2f, 601.3a: a ban that a larger X lifts is asked at every X a payment could reach, what the cost changes take off at
/// that X counted: X 11 is {R}.
#[test]
fn a_ban_is_lifted_by_an_x_that_only_a_cost_change_at_that_x_makes_payable() {
    let mut g = game();
    put(&mut g, &GREAT_WITCH, YOU, Zone::BATTLEFIELD);
    put(&mut g, &SMALL_BAN, THEM, Zone::BATTLEFIELD);
    let card = put(&mut g, &BLAST, YOU, Zone::hand(YOU));
    add(&mut g, YOU, Mana::R, 1, None);
    assert!(offered(&mut g, card));
    assert_eq!(most_x(&mut g, card, 0), Some(11));
}
