//! What a player has to pay with (`available`, advice for CR 601.2g-h) where a mana ability costs mana, life or both and no
//! {T}, and so may be activated again for as long as that can be paid (CR 605.3a): Farrelite Priest's "{1}: Add {W}", Prismite's
//! "{2}: Add one mana of any color", Manaforge Cinder's three times each turn, Blood Celebrant's "{B}, Pay 1 life". Each cost a
//! board can pay is judged payable, and one mana more or a color it can't make is not. Over test cards.

use crate::mana::available::{attack_total_payable, available, can_afford};
use crate::{Cx, Game, Setup};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);
const CREATURE: TypeSet = TypeSet::of(&[CardType::Creature]);
const ARTIFACT: TypeSet = TypeSet::of(&[CardType::Artifact]);
const SNOW: Supertypes = Supertypes { basic: false, legendary: false, snow: true, world: false };

static FILLER: CardDef = CardDef { name: "Repeated Mana Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };
/// Farrelite Priest, and one that is snow (a snow creature given its ability by Agatha's Soul Cauldron).
static PRIEST: CardDef = CardDef { name: "Repeated Mana Priest", types: CREATURE, power: Some(1), toughness: Some(3), abilities: &[mana_ability(cost("{1}"), add(Mana::W), "{1}: Add {W}.")], ..CardDef::BLANK };
static SNOW_PRIEST: CardDef = CardDef { name: "Repeated Mana Snow Priest", supertypes: SNOW, ..PRIEST };
/// Skyshroud Elf.
static SKYSHROUD: CardDef = CardDef {
    name: "Repeated Mana Skyshroud",
    types: CREATURE,
    abilities: &[mana_ability(cost("{1}"), add_one_of(&[Color::Red, Color::White]), "{1}: Add {R} or {W}.")],
    ..CardDef::BLANK
};
/// Agent of Stromgald.
static AGENT: CardDef = CardDef { name: "Repeated Mana Agent", types: CREATURE, abilities: &[mana_ability(cost("{R}"), add(Mana::B), "{R}: Add {B}.")], ..CardDef::BLANK };
/// Prismite.
static PRISMITE: CardDef = CardDef { name: "Repeated Mana Prismite", types: CREATURE, abilities: &[mana_ability(cost("{2}"), add_any_color(1), "{2}: Add one mana of any color.")], ..CardDef::BLANK };
/// Energy Refractor: Prismite's ability of an artifact.
static REFRACTOR: CardDef = CardDef { name: "Repeated Mana Refractor", types: ARTIFACT, ..PRISMITE };
/// Llanowar Envoy.
static ENVOY: CardDef = CardDef { name: "Repeated Mana Envoy", types: CREATURE, abilities: &[mana_ability(cost("{1}{G}"), add_any_color(1), "{1}{G}: Add one mana of any color.")], ..CardDef::BLANK };
/// Orochi Leafcaller.
static LEAFCALLER: CardDef = CardDef { name: "Repeated Mana Leafcaller", types: CREATURE, abilities: &[mana_ability(cost("{G}"), add_any_color(1), "{G}: Add one mana of any color.")], ..CardDef::BLANK };
/// Supportive Parents.
static PARENTS: CardDef = CardDef {
    name: "Repeated Mana Parents",
    types: CREATURE,
    abilities: &[mana_ability(Cost::tap_untapped(2, |q, _, id| q.chars(id).is(CardType::Creature)), add_any_color(1), "Tap two untapped creatures you control: Add one mana of any color.")],
    ..CardDef::BLANK
};
/// Manaforge Cinder.
static CINDER: CardDef = CardDef {
    name: "Repeated Mana Cinder",
    types: CREATURE,
    power: Some(1),
    toughness: Some(1),
    abilities: &[mana_ability(cost("{1}"), add_one_of(&[Color::Black, Color::Red]), "{1}: Add {B} or {R}. Activate no more than three times each turn.").times_each_turn(3)],
    ..CardDef::BLANK
};
/// Scarecrow Guide.
static ONCE: CardDef = CardDef {
    name: "Repeated Mana Once",
    types: CREATURE,
    abilities: &[mana_ability(cost("{1}"), add_any_color(1), "{1}: Add one mana of any color. Activate only once each turn.").once_each_turn()],
    ..CardDef::BLANK
};
/// Blood Celebrant, Treasonous Ogre and Kozilek's Translator (its life alone, its once each turn).
static CELEBRANT: CardDef = CardDef { name: "Repeated Mana Celebrant", types: CREATURE, abilities: &[mana_ability(cost("{B}").and(life(1)), add_any_color(1), "{B}, Pay 1 life: Add one mana of any color.")], ..CardDef::BLANK };
static OGRE: CardDef = CardDef { name: "Repeated Mana Ogre", types: CREATURE, abilities: &[mana_ability(life(3), add(Mana::R), "Pay 3 life: Add {R}.")], ..CardDef::BLANK };
static TRANSLATOR: CardDef = CardDef { name: "Repeated Mana Translator", types: CREATURE, abilities: &[mana_ability(life(1), add(Mana::C), "Pay 1 life: Add {C}. Activate only once each turn.").once_each_turn()], ..CardDef::BLANK };

const fn mox(name: &'static str, abilities: &'static [AbilityDef]) -> CardDef {
    CardDef { name, types: ARTIFACT, abilities, ..CardDef::BLANK }
}
static GREEN: CardDef = mox("Repeated Mana Emerald", &[mana_ability(TAP, add(Mana::G), "{T}: Add {G}.")]);
static RED: CardDef = mox("Repeated Mana Ruby", &[mana_ability(TAP, add(Mana::R), "{T}: Add {R}.")]);
static BLACK: CardDef = mox("Repeated Mana Jet", &[mana_ability(TAP, add(Mana::B), "{T}: Add {B}.")]);
static WHITE: CardDef = mox("Repeated Mana Pearl", &[mana_ability(TAP, add(Mana::W), "{T}: Add {W}.")]);
static SNOW_GREEN: CardDef = CardDef { name: "Repeated Mana Snow Emerald", supertypes: SNOW, ..GREEN };
/// Black Lotus.
static LOTUS: CardDef = mox("Repeated Mana Lotus", &[mana_ability(TAP.and(SACRIFICE_THIS), add_any_color(3), "{T}, Sacrifice this artifact: Add three mana of any one color.")]);
/// Azorius Signet.
static SIGNET: CardDef = mox("Repeated Mana Signet", &[mana_ability(cost("{1}, {T}"), Adds { pool: ManaPool([1, 1, 0, 0, 0, 0]), ..add(Mana::W) }, "{1}, {T}: Add {W}{U}.")]);
/// A {B} filter (Graven Cairns).
static CAIRNS: CardDef = mox("Repeated Mana Cairns", &[mana_ability(cost("{B}, {T}"), add_n(Mana::R, 2), "{B}, {T}: Add {R}{R}.")]);
/// Mana to activate abilities with only, as Cryptic Trilobite's is.
static WORKSHOP: CardDef = mox("Repeated Mana Workshop", &[mana_ability(TAP, add_n(Mana::C, 2).only_for(ManaRestriction::ABILITIES), "{T}: Add {C}{C}. Spend this mana only to activate abilities.")]);
/// Mana to activate abilities of artifacts with only (Soldevi Machinist), which pays for Energy Refractor's and not for Prismite's.
static MACHINIST: CardDef = mox("Repeated Mana Machinist", &[mana_ability(TAP, add_n(Mana::C, 2).only_for(ManaRestriction::ABILITIES_OF_ARTIFACTS), "{T}: Add {C}{C}. Spend this mana only to activate abilities of artifacts.")]);
/// Mana to cast creature spells with only, which no ability may be paid with.
static FOR_CREATURES: CardDef = mox("Repeated Mana For Creatures", &[mana_ability(TAP, add(Mana::G).only_for(ManaRestriction::CREATURE_SPELLS), "{T}: Add {G}. Spend this mana only to cast creature spells.")]);
/// The same of {B}.
static FOR_BLACK: CardDef = mox("Repeated Mana For Black", &[mana_ability(TAP, add(Mana::B).only_for(ManaRestriction::ABILITIES), "{T}: Add {B}. Spend this mana only to activate abilities.")]);
/// Sunglasses of Urza, and the second ability of Agatha's Soul Cauldron.
static SUNGLASSES: CardDef = CardDef {
    name: "Repeated Mana Sunglasses",
    types: ARTIFACT,
    spend_as_though: &[|_, asker, player, mana, other| player == asker.controller && mana == Mana::W && other == Mana::R],
    ..CardDef::BLANK
};
static CAULDRON: CardDef = CardDef {
    name: "Repeated Mana Cauldron",
    types: ARTIFACT,
    spend_any_mana: &[|_, _, spending| match spending.purpose {
        SpendingFor::Activating(ManaPayment::Ability { source, .. }, _) if source.has(CardType::Creature) => AnyMana::Color,
        _ => AnyMana::No,
    }],
    ..CardDef::BLANK
};
fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}
/// "You may tap an untapped creature you control rather than pay {1}" (Heirloom Epic's, CR 601.2h): a part whose creatures pay for
/// the generic mana of the activation's cost.
static TAP_CREATURES: pay::PayRule = pay::PayRule {
    does: pay::Does::new(pay::Act::Tap, pay::Zones::BATTLEFIELD, pay::Zones::NONE),
    takes: |q, p| pay::for_mana::untapped(q, p, |c| c.is(CardType::Creature)),
    for_mana: Some(pay::ForMana { may_take: |c| c.is(CardType::Creature), colors: false, own: false, offered: PAY_WATERBEND }),
    ..pay::PayRule::NOTHING
};
/// A creature with Farrelite Priest's ability, a {T} mana ability and "{W}{W}, {T}: ...".
static TAPPING_PRIEST: CardDef = CardDef {
    name: "Repeated Mana Tapping Priest",
    types: CREATURE,
    abilities: &[mana_ability(cost("{1}"), add(Mana::W), "{1}: Add {W}."), mana_ability(TAP, add(Mana::G), "{T}: Add {G}."), ability(cost("{W}{W}, {T}"), nothing, "{W}{W}, {T}: Do nothing.")],
    ..CardDef::BLANK
};
static KEPT: CardDef = CardDef {
    name: "Repeated Mana Kept",
    types: CREATURE,
    abilities: &[
        mana_ability(SACRIFICE_THIS, add(Mana::C), "Sacrifice this creature: Add {C}."),
        ability(cost("{1}, {T}"), nothing, "{1}, {T}: Do nothing."),
        ability(cost("{1}, {T}"), nothing, "{1}, {T}: Do nothing. You may tap an untapped creature you control rather than pay {1}.").paid_for_mana_by(&TAP_CREATURES),
    ],
    ..CardDef::BLANK
};
fn give_first(view: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    let card = view.state().obj(source).card;
    if let Some(slot) = chars.abilities.iter_mut().find(|a| a.is_none()) {
        *slot = Some(AbilityRef::delayed(card, 0));
    }
}
/// Locus of Enlightenment, with the ability of one card.
static LOCUS: CardDef = CardDef {
    name: "Repeated Mana Locus",
    types: ARTIFACT,
    statics: &[static_ability(Layer::Ability, |_, source, id, _| source == id, give_first, "This artifact has \"{1}: Add {B} or {R}.\" You may activate it only once each turn.")],
    delayed: &[mana_ability(cost("{1}"), add_one_of(&[Color::Black, Color::Red]), "{1}: Add {B} or {R}.")],
    granted_once_each_turn: Some(|_, _, _| 1),
    ..CardDef::BLANK
};
static X_ABILITY: CardDef = mox("Repeated Mana X", &[ability(cost("{X}{W}{W}"), nothing, "{X}{W}{W}: Do nothing.")]);

fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([
        &FILLER, &PRIEST, &SNOW_PRIEST, &SKYSHROUD, &AGENT, &PRISMITE, &REFRACTOR, &ENVOY, &CINDER, &ONCE, &CELEBRANT, &OGRE, &TRANSLATOR, &GREEN, &RED,
        &BLACK, &WHITE, &SNOW_GREEN, &LOTUS, &SIGNET, &WORKSHOP, &SUNGLASSES, &CAULDRON, &TAPPING_PRIEST, &X_ABILITY, &FOR_BLACK, &FOR_CREATURES, &CAIRNS,
        &LEAFCALLER, &PARENTS, &MACHINIST, &KEPT, &LOCUS, &TWO, &NOUGHT, &IGNUS,
        &WORKHORSE, &RAMOS, &HENGE, &SPRING, &PAINFUL, &CONFLUENCE, &FORBIDDING, &ALTAR, &LORD,
        &LESS, &ROOTS, &PHIAL, &RECLAIMER, &TAKER, &GROVE,
        &SELVALA, &DRAWING, &MILLING, &PEEKING, &SCRYING, &SEARCHING, &SPYING, &GAMBLING, &METALWORKER, &PARLEY, &UNSTATED, &SIXTEEN,
    ])));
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
    g.state.update_player(YOU, |p| p.turn_began = 1);
    g
}

fn put(g: &mut Game, def: &'static CardDef) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), YOU, Zone::BATTLEFIELD));
    let timestamp = g.state.timestamp();
    g.state.update_obj(id, |o| o.timestamp = timestamp);
    g.state.zone_push(Zone::BATTLEFIELD, id);
    g.state.see_statics();
    id
}

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// A board of `defs` and something to pay for (an ability of a land with none).
fn board(defs: &[&'static CardDef]) -> (Game, ObjectId) {
    let mut g = game();
    let source = put(&mut g, &FILLER);
    for &def in defs {
        put(&mut g, def);
    }
    (g, source)
}

/// Whether `yes` can each be paid on a board of `defs` at `life` life and `no` can't.
fn judged_at(life: i32, defs: &[&'static CardDef], yes: &[&str], no: &[&str]) {
    let (mut g, source) = board(defs);
    g.state.update_player(YOU, |p| p.life = life);
    for (costs, payable) in [(yes, true), (no, false)] {
        for cost in costs {
            assert_eq!(can_afford(&cx(&mut g), YOU, source, &mana(cost)), payable, "{cost}");
        }
    }
}

fn judged(defs: &[&'static CardDef], yes: &[&str], no: &[&str]) {
    judged_at(20, defs, yes, no);
}

/// CR 605.3a: "{1}: Add {W}" turns each mana there is into {W}, however many - and makes no more mana than there was, nor
/// any other color. Two Moxen pay {W}{W}; two such abilities, {W}{B}, whichever mana each takes; mana of one chosen color
/// (Black Lotus) is turned one by one.
#[test]
fn an_ability_that_costs_one_mana_turns_every_mana_there_is() {
    judged(&[&PRIEST], &[], &["{W}", "{1}"]);
    judged(&[&PRIEST, &RED], &["{W}", "{R}"], &["{2}", "{U}", "{W}{W}"]);
    judged(&[&PRIEST, &RED, &GREEN], &["{W}{W}", "{W}{R}", "{W}{G}", "{1}{W}"], &["{W}{W}{W}", "{U}{W}", "{R}{R}", "{W}{W}{1}"]);
    judged(&[&PRIEST, &RED, &GREEN, &GREEN, &GREEN, &GREEN], &["{W}{W}{W}{W}{W}", "{W}{W}{W}{G}{R}"], &["{W}{W}{W}{W}{W}{1}", "{W}{W}{W}{R}{R}", "{5}{W}"]);
    judged(&[&PRIEST, &PRIEST, &RED, &GREEN], &["{W}{W}"], &["{W}{W}{W}"]);
    judged(&[&PRIEST, &LOTUS], &["{W}{W}{W}", "{U}{W}{U}", "{W}{W}{B}"], &["{W}{U}{B}", "{W}{W}{W}{1}"]);
    judged(&[&PRIEST, &RED, &SIGNET], &["{W}{W}", "{W}{U}"], &["{W}{W}{W}", "{U}{U}", "{3}"]);
    // The three {G} of one color, which the cost doesn't name, each into another.
    judged(&[&LEAFCALLER, &LOTUS], &["{W}{U}{B}"], &["{W}{U}{B}{1}"]);
    // It makes no {W} of a permanent that would be tapped to pay rather than for mana.
    let (mut g, source) = board(&[&PRIEST, &GREEN]);
    assert!(crate::mana::available::claimed_covers(&cx(&mut g), YOU, source, &Cost::NONE, &mana("{1}{W}"), true), "the Priest convoking for {{1}} or {{W}}, the Mox's {{G}} turned");
    assert!(!crate::mana::available::claimed_covers(&cx(&mut g), YOU, source, &Cost::NONE, &mana("{W}{W}{1}"), true));
    assert!(!crate::mana::available::claimed_covers(&cx(&mut g), YOU, source, &Cost::NONE, &mana("{W}{W}"), true), "the colorless Priest tapped for a {{W}}");
}

/// One such ability's mana pays for another's: Skyshroud Elf's {R} for Agent of Stromgald's {B}, as many times as there is
/// mana. Two that could feed each other for ever make nothing of nothing, and the judgment ends. Agent alone turns only {R}.
#[test]
fn abilities_that_cost_one_mana_feed_each_other() {
    judged(&[&AGENT, &GREEN, &RED], &["{B}{G}", "{R}{G}"], &["{B}{B}", "{B}{R}"]);
    judged(&[&AGENT, &SKYSHROUD, &GREEN, &GREEN], &["{B}{B}", "{B}{R}", "{W}{B}", "{G}{B}"], &["{B}{B}{B}", "{B}{U}", "{3}"]);
    judged(&[&AGENT, &SKYSHROUD, &PRIEST], &[], &["{1}", "{B}"]);
    // Once each turn, its one {R} makes one {B}.
    judged(&[&AGENT, &ONCE, &GREEN, &GREEN], &["{B}{G}", "{U}{G}"], &["{B}{B}", "{B}{U}"]);
}

/// CR 106.6: mana that may only activate abilities pays for this one, and what it makes has no such limit; mana that may only
/// cast creature spells pays for none. CR 107.4h, 106.3: a
/// snow permanent's mana is snow whatever paid for it, and another's isn't, though snow mana did.
#[test]
fn what_it_makes_has_its_own_restriction_and_snow() {
    let (mut g, _) = board(&[&PRIEST, &WORKSHOP]);
    let a = available(&cx(&mut g), YOU);
    assert!(a.covers_for(&mana("{W}{W}"), &ManaPayment::OTHER));
    assert!(a.covers_for(&mana("{2}"), &ManaPayment::OTHER), "both turned into {{W}}, which pays for anything");
    assert!(!a.covers_for(&mana("{C}"), &ManaPayment::OTHER), "{{C}} for activating abilities only");
    assert!(!a.covers_for(&mana("{3}"), &ManaPayment::OTHER));
    assert_eq!(a.most_for(&ManaPayment::OTHER), 2);
    // The same beside a source whose choice is tried.
    let (mut g, _) = board(&[&PRIEST, &LOTUS, &WORKSHOP]);
    let a = available(&cx(&mut g), YOU);
    assert!(a.covers_for(&mana("{W}{W}{W}{W}{W}"), &ManaPayment::OTHER) && !a.covers_for(&mana("{W}{W}{W}{W}{W}{1}"), &ManaPayment::OTHER));
    // That mana pays a colored symbol of an ability's cost that mana for anything is then left for.
    let (mut g, _) = board(&[&CELEBRANT, &BLACK, &FOR_BLACK]);
    let a = available(&cx(&mut g), YOU);
    assert!(a.covers_for(&mana("{B}{W}"), &ManaPayment::OTHER), "the restricted {{B}} into {{W}}");
    assert!(!a.covers_for(&mana("{B}{W}{1}"), &ManaPayment::OTHER));
    let (mut g, _) = board(&[&PRISMITE, &WORKSHOP]);
    let a = available(&cx(&mut g), YOU);
    assert!(a.covers_for(&mana("{1}"), &ManaPayment::OTHER), "{{C}}{{C}} into one mana that pays for anything");
    assert!(!a.covers_for(&mana("{2}"), &ManaPayment::OTHER));
    judged(&[&PRIEST, &FOR_CREATURES], &[], &["{W}", "{1}"]);
    judged(&[&PRIEST, &FOR_CREATURES, &GREEN], &["{W}"], &["{W}{W}", "{2}"]);
    judged(&[&SNOW_PRIEST, &GREEN, &GREEN], &["{S}{S}", "{S}{W}", "{W}{W}"], &["{S}{S}{S}", "{S}{U}"]);
    judged(&[&PRIEST, &SNOW_GREEN, &GREEN], &["{S}{W}", "{W}{W}"], &["{S}{S}", "{S}{W}{W}"]);
    judged(&[&PRIEST, &SNOW_GREEN], &["{S}", "{W}"], &["{S}{W}"]);
}

/// CR 106.6: the most that could pay for something counts the restricted mana that may be spent on it, and only that, as the
/// one relation says (`Spending::admits`): mana to activate abilities with for an ability, never for a cost to attack or for
/// nothing in particular; mana to cast creature spells with for none of them.
#[test]
fn the_most_that_could_pay_counts_restricted_mana_only_where_it_may_be_spent() {
    let (mut g, _) = board(&[&WORKSHOP, &FOR_CREATURES, &GREEN]);
    let a = available(&cx(&mut g), YOU);
    let ability = ManaPayment::Ability { source: ARTIFACT, subtypes: SubtypeSet::NONE, colors: ColorSet::NONE, on_battlefield: true, equip: false, x_cost: false };
    assert_eq!(a.most_unrestricted(), 1, "the Emerald's {{G}} alone");
    assert_eq!(a.most_for(&ManaPayment::OTHER), 1, "nor the Workshop's {{C}}{{C}} for a cost to attack");
    assert_eq!(a.most_for(&ability), 3, "the Workshop's {{C}}{{C}} for an ability, and never the creature spells' {{G}}");
}

/// CR 609.4b: white mana spent as though it were red pays Agent's {R}, and what the Priest makes is spent so too; with mana
/// spent as though it were of any color to activate abilities of creatures, {G} pays it.
#[test]
fn mana_spent_as_though_it_were_another_pays_for_it() {
    judged(&[&AGENT, &SUNGLASSES, &WHITE, &WHITE], &["{B}{B}", "{R}{B}"], &["{B}{B}{B}", "{B}{G}"]);
    judged(&[&PRIEST, &SUNGLASSES, &GREEN, &GREEN], &["{R}{R}", "{W}{R}"], &["{B}{R}", "{R}{R}{R}"]);
    judged(&[&AGENT, &CAULDRON, &GREEN, &GREEN], &["{B}{B}"], &["{B}{B}{B}", "{R}"]);
    judged(&[&ENVOY, &CAULDRON, &RED, &RED], &["{U}"], &["{U}{1}"]);
}

/// Prismite's {2} for one mana leaves one less each time: {W} takes two mana and {W}{U} four, and each generic mana one more.
/// Another like it changes nothing. Llanowar Envoy's {1}{G} needs a {G} each time.
#[test]
fn an_ability_that_costs_more_mana_than_it_makes_is_paid_for_each_time() {
    for head in [&[&PRISMITE][..], &[&PRISMITE, &PRISMITE], &[&PRISMITE, &REFRACTOR], &[&REFRACTOR, &PRISMITE, &PRISMITE]] {
        let with = |n: usize| -> Vec<&'static CardDef> { head.iter().copied().chain(std::iter::repeat_n(&GREEN, n)).collect() };
        judged(&with(1), &["{G}"], &["{W}", "{2}"]);
        judged(&with(2), &["{W}", "{G}{G}"], &["{W}{1}", "{W}{U}"]);
        judged(&with(3), &["{W}{1}", "{W}{G}"], &["{W}{U}", "{W}{2}"]);
        judged(&with(4), &["{W}{U}", "{W}{W}", "{W}{2}"], &["{W}{U}{1}", "{W}{3}"]);
        judged(&with(9), &["{W}{U}{B}{R}{G}", "{W}{W}{W}{W}{1}", "{8}{G}", "{W}{7}"], &["{W}{U}{B}{R}{2}", "{W}{U}{B}{R}{W}", "{W}{8}"]);
    }
    judged(&[&ENVOY, &GREEN, &RED, &RED], &["{W}", "{W}{R}"], &["{W}{U}", "{W}{G}", "{W}{2}"]);
    judged(&[&ENVOY, &GREEN, &GREEN, &RED, &RED], &["{W}{U}", "{W}{W}"], &["{W}{U}{1}"]);
    // The Priest's {W} where it is asked for, and Prismite's for the rest.
    judged(&[&PRISMITE, &PRIEST, &GREEN, &GREEN, &GREEN], &["{W}{W}{W}", "{U}{W}", "{U}{G}"], &["{U}{W}{W}", "{U}{U}"]);
    judged(&[&PRISMITE, &AGENT, &GREEN, &GREEN, &GREEN], &["{B}{G}"], &["{B}{B}"]);
}

/// Two of different kinds: one's mana pays for another's, as often as each is there for it - Manaforge Cinder's {B} for Blood
/// Celebrant's {W}, three times; its {B} for a {B}, {T} that makes two mana, where the cost asks for no color at all.
#[test]
fn abilities_of_different_costs_feed_each_other() {
    judged(&[&CINDER, &CELEBRANT, &GREEN, &GREEN], &["{W}{U}", "{W}{B}", "{W}{G}"], &["{W}{U}{B}", "{G}{G}{W}"]);
    judged(&[&CINDER, &CELEBRANT, &GREEN, &GREEN, &GREEN, &GREEN], &["{W}{W}{W}", "{W}{U}{B}{G}"], &["{W}{W}{W}{W}", "{W}{U}{B}{R}"]);
    judged(&[&CINDER, &CAIRNS, &GREEN], &["{2}", "{R}{R}", "{B}{R}", "{B}{B}"], &["{3}", "{G}{1}", "{W}"]);
    judged(&[&PRISMITE, &CAIRNS, &GREEN, &GREEN, &GREEN], &["{3}", "{R}{R}{G}"], &["{4}", "{W}{2}"]);
    judged(&[&PRISMITE, &ENVOY, &RED, &RED, &RED, &RED], &["{W}{U}", "{W}{2}"], &["{W}{U}{1}", "{W}{U}{B}"]);
    judged(&[&PRISMITE, &ENVOY, &GREEN, &RED, &RED, &RED], &["{W}{U}"], &["{W}{U}{1}", "{W}{U}{G}"]);
}

/// CR 602.5b: "activate no more than three times each turn" is three for each such permanent, less what it has been.
#[test]
fn a_limit_of_activations_each_turn_bounds_it() {
    let greens = |heads: &[&'static CardDef], n: usize| -> Vec<&'static CardDef> { heads.iter().copied().chain(std::iter::repeat_n(&GREEN, n)).collect() };
    judged(&greens(&[&CINDER], 2), &["{B}{R}", "{B}{B}"], &["{B}{B}{B}"]);
    judged(&greens(&[&CINDER], 5), &["{B}{R}{B}{G}{G}", "{R}{R}{R}{2}"], &["{B}{B}{B}{B}", "{B}{B}{R}{R}", "{B}{W}"]);
    judged(&greens(&[&CINDER, &CINDER], 7), &["{B}{B}{B}{R}{R}{R}{G}"], &["{B}{B}{B}{B}{B}{B}{B}", "{B}{B}{B}{R}{R}{R}{R}"]);
    judged(&greens(&[&ONCE, &ONCE], 4), &["{B}{U}{G}{G}"], &["{B}{U}{R}"]);
}

/// Activated twice already, it may be once more, and at three it isn't offered itself (`limit_reached`).
#[test]
fn what_it_has_been_activated_this_turn_comes_off_its_limit() {
    let (mut g, source) = board(&[&GREEN, &GREEN, &GREEN]);
    let cinder = put(&mut g, &CINDER);
    let offered = |g: &mut Game| crate::actions::payable_options(&mut cx(g), YOU).into_iter().any(|o| o.source == Some(cinder) && o.kind == ActionKind::ActivateAbility);
    for left in [3, 2, 1, 0] {
        for n in 1..=3 {
            let cost = "{B}".repeat(n);
            assert_eq!(can_afford(&cx(&mut g), YOU, source, &mana(&cost)), n <= left, "{cost} with {left} activations left");
        }
        assert_eq!(offered(&mut g), left > 0);
        if left > 0 {
            activate(&mut g, cinder);
        }
    }
}

/// Activates the mana ability of `id` off a mana put into the pool for it, and takes what it made away.
fn activate(g: &mut Game, id: ObjectId) {
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.frame_push(Frame::new(FrameKind::Priority));
    g.state.add_mana(YOU, Mana::C, 1, id, None, ManaLasts::Step, false);
    let count = |g: &Game| g.log.iter().filter(|r| matches!(r.event, Event::AbilityActivated { source, .. } if source == id)).count();
    let before = count(g);
    for _ in 0..10 {
        g.run();
        let r = g.pending().cloned().expect("a question");
        let answer = match &r.kind {
            RequestKind::Priority { .. } if count(g) > before => break,
            RequestKind::Priority { options } => Answer::Act(Action { color: Some(Color::Black), ..Action::of(options.iter().find(|o| o.source == Some(id)).expect("offered")) }),
            RequestKind::PayCosts { options, .. } => {
                let pay = |kind: ActionKind| options.iter().find(|o| o.kind == kind);
                Answer::Act(Action::of(pay(ActionKind::ConfirmCasting).or(pay(ActionKind::AssignMana)).expect("the pool pays")))
            }
            RequestKind::ChooseColors { .. } => Answer::Colors(vec![Color::Black]),
            other => panic!("unexpected {other:?}"),
        };
        g.answer(r.id, r.player, answer.clone()).unwrap_or_else(|e| panic!("{e:?}: {answer:?} to {:?}", r.kind));
    }
    assert_eq!(count(g), before + 1);
    g.state.update_player(YOU, |p| p.pool = ManaPool([0; 6]));
}

/// CR 119.4, 118.3: one that costs life is activated while there is life to pay, whether it costs mana too or not.
#[test]
fn the_life_it_costs_bounds_it() {
    judged_at(2, &[&CELEBRANT, &BLACK, &BLACK, &BLACK], &["{W}{U}{B}", "{W}{W}"], &["{W}{U}{R}", "{W}{U}{B}{1}"]);
    judged_at(20, &[&CELEBRANT, &BLACK, &BLACK, &GREEN], &["{W}{U}{G}"], &["{W}{U}{R}", "{W}{U}{B}"]);
    judged_at(8, &[&OGRE], &["{R}{R}", "{1}{R}"], &["{R}{R}{R}", "{B}"]);
    judged_at(9, &[&OGRE], &["{R}{R}{R}"], &["{4}"]);
    judged_at(2, &[&OGRE], &[], &["{R}"]);
    judged_at(6, &[&OGRE, &PRIEST, &AGENT], &["{W}{W}", "{B}{W}", "{R}{B}"], &["{W}{W}{W}", "{G}"]);
    judged_at(6, &[&OGRE, &PRISMITE], &["{U}"], &["{U}{1}"]);
    judged_at(20, &[&TRANSLATOR], &["{C}"], &["{2}"]);
}

/// The most X a client is told can be paid (CR 601.2b, 107.3) is judged by the same: what is left once {W}{W} is made.
#[test]
fn the_most_x_it_can_pay_for_is_told() {
    for (head, most) in [(&PRIEST, 3), (&REFRACTOR, 1)] {
        let (mut g, _) = board(&[head, &GREEN, &GREEN, &GREEN, &GREEN, &GREEN]);
        let source = put(&mut g, &X_ABILITY);
        g.run();
        let r = g.pending().cloned().expect("a question");
        let RequestKind::Priority { options } = &r.kind else { panic!("{:?}", r.kind) };
        let act = Action::of(options.iter().find(|o| o.source == Some(source)).expect("offered"));
        g.answer(r.id, YOU, Answer::Act(act)).unwrap();
        g.run();
        let r = g.pending().cloned().expect("a question");
        let RequestKind::PayCosts { x_cost: Some(paid), least, most: cap, .. } = &r.kind else { panic!("{:?}", r.kind) };
        assert_eq!(crate::advice::most_affordable_x(&crate::advice::Advice::new(&g), YOU, source, paid, *least, *cap), Some(most), "{}", head.name);
    }
}

/// CR 602.5b: an ability its own static ability gave it to be activated only once each turn (Locus of Enlightenment's) is
/// activated once, however much mana there is, and not again that turn.
#[test]
fn an_ability_given_to_be_activated_once_each_turn_turns_one_mana() {
    let (mut g, source) = board(&[&GREEN, &GREEN, &GREEN]);
    let locus = put(&mut g, &LOCUS);
    for payable in [true, false] {
        assert_eq!(can_afford(&cx(&mut g), YOU, source, &mana("{B}{G}")), payable);
        assert!(!can_afford(&cx(&mut g), YOU, source, &mana("{B}{B}")));
        if payable {
            activate(&mut g, locus);
        }
    }
}

/// The search ends within its steps, none of it a guess, with a dozen Moxen and one or several of every kind of these.
#[test]
fn a_board_of_every_kind_is_judged_without_a_guess() {
    let costs = ["{1}", "{W}", "{W}{U}", "{W}{U}{B}{R}{G}", "{W}{W}{W}{W}{W}{W}{W}{W}", "{U}{U}{U}{U}{U}{U}", "{U}{U}{U}{U}{U}{U}{U}", "{12}", "{13}", "{U}{U}{U}{7}", "{20}"];
    let heads: [&[&'static CardDef]; 7] = [
        &[&PRIEST],
        &[&PRIEST, &SKYSHROUD, &AGENT],
        &[&PRISMITE],
        &[&PRISMITE, &PRISMITE, &REFRACTOR],
        &[&PRISMITE, &PRIEST, &AGENT, &SKYSHROUD],
        &[&CINDER, &PRIEST],
        &[&CELEBRANT, &PRIEST],
    ];
    for (i, head) in heads.into_iter().enumerate() {
        for moxen in [[&GREEN, &RED, &WHITE], [&BLACK, &RED, &WHITE], [&BLACK, &BLACK, &BLACK]] {
            let defs: Vec<&'static CardDef> = head.iter().copied().chain((0..12).map(|k| moxen[k % 3])).collect();
            let (mut g, _) = board(&defs);
            let a = available(&cx(&mut g), YOU);
            for cost in costs {
                assert!(attack_total_payable(&cx(&mut g), &a, YOU, &mana(cost), false).is_some(), "board {i}: {cost} is a guess");
            }
        }
    }
    // Two kinds that each make one mana for what is paid, whatever the cost asks for.
    for head in [[&PRISMITE, &ENVOY], [&PRISMITE, &CELEBRANT], [&ENVOY, &CINDER]] {
        for moxen in [[&GREEN, &RED, &WHITE], [&BLACK, &RED, &WHITE], [&BLACK, &BLACK, &BLACK]] {
            let defs: Vec<&'static CardDef> = head.into_iter().chain((0..12).map(|k| moxen[k % 3])).collect();
            let (mut g, _) = board(&defs);
            let a = available(&cx(&mut g), YOU);
            for cost in ["{1}", "{W}", "{W}{U}", "{4}{U}{U}", "{U}{U}{U}", "{10}{U}", "{11}{U}", "{12}", "{13}", "{W}{U}{B}{R}{G}", "{W}{W}{W}{W}{W}{W}{W}{W}", "{U}{U}{U}{U}{U}{U}", "{U}{U}{U}{U}{U}{U}{U}", "{U}{U}{U}{6}", "{U}{U}{U}{7}"] {
                assert!(attack_total_payable(&cx(&mut g), &a, YOU, &mana(cost), false).is_some(), "{} and {}: {cost} is a guess", head[0].name, head[1].name);
            }
        }
    }
    // One that costs more than it makes, and two dozen Moxen: only so much of their mana is to spare.
    let defs: Vec<&'static CardDef> = [&PRISMITE].into_iter().chain((0..24).map(|k| [&GREEN, &RED, &BLACK][k % 3])).collect();
    let (mut g, _) = board(&defs);
    let a = available(&cx(&mut g), YOU);
    for (cost, payable) in [("{W}{U}{20}", true), ("{W}{U}{21}", false), ("{W}{G}{21}", true), ("{W}{W}{W}{W}{W}{W}{W}{W}{W}{W}{W}{W}", true), ("{W}{W}{W}{W}{W}{W}{W}{W}{W}{W}{W}{W}{1}", false), ("{24}", true), ("{25}", false)] {
        assert_eq!(attack_total_payable(&cx(&mut g), &a, YOU, &mana(cost), false), Some(payable), "{cost}");
    }
}

/// An exhaustive search of what a board's mana abilities can make, written apart from `Available` to compare it with: every
/// order of every activation, each symbol paid with every mana that may pay it.
mod exhaustive {
    use super::*;
    use std::collections::{BTreeSet, HashSet};

    const W: usize = 0;
    const U: usize = 1;
    const B: usize = 2;
    const R: usize = 3;
    const G: usize = 4;
    const C: usize = 5;

    /// One mana ability, as its card reads.
    #[derive(Clone)]
    struct Ability {
        source: usize,
        creature: bool,
        artifact: bool,
        snow: bool,
        /// Its mana, a letter for each symbol ("1G"), whether it has {T}, how many untapped creatures it taps, its life, and how
        /// many times it may be activated (`FREELY`: as often as it is paid for).
        mana: &'static str,
        tap: bool,
        taps_creatures: usize,
        life: u8,
        /// The life its effect gains.
        gains: u8,
        limit: u8,
        /// Each way to make its mana, and what that mana may be spent on.
        ways: Vec<Vec<usize>>,
        only: usize,
    }

    const FREELY: u8 = u8::MAX;
    /// What mana may be spent on (`Ability::only`).
    const ANYTHING: usize = 0;
    const ABILITIES: usize = 1;
    const ABILITIES_OF_ARTIFACTS: usize = 2;

    fn abilities(def: &'static CardDef, source: usize) -> Vec<Ability> {
        let of = |mana, tap, limit, ways| Ability {
            source,
            creature: def.types.has(CardType::Creature),
            artifact: def.types.has(CardType::Artifact),
            snow: def.supertypes.snow,
            mana,
            tap,
            taps_creatures: 0,
            life: 0,
            gains: 0,
            limit,
            ways,
            only: ANYTHING,
        };
        let any = |n: usize| (W..=G).map(|m| vec![m; n]).collect::<Vec<_>>();
        let one = match def.name.strip_prefix("Repeated Mana ").expect("a test card") {
            "Priest" | "Snow Priest" => of("1", false, FREELY, vec![vec![W]]),
            "Skyshroud" => of("1", false, FREELY, vec![vec![R], vec![W]]),
            "Agent" => of("R", false, FREELY, vec![vec![B]]),
            "Leafcaller" => of("G", false, FREELY, any(1)),
            "Prismite" | "Refractor" => of("11", false, FREELY, any(1)),
            "Envoy" => of("1G", false, FREELY, any(1)),
            "Cinder" => of("1", false, 3, vec![vec![B], vec![R]]),
            "Once" => of("1", false, 1, any(1)),
            "Ogre" => Ability { life: 3, ..of("", false, FREELY, vec![vec![R]]) },
            "Celebrant" => Ability { life: 1, ..of("B", false, FREELY, any(1)) },
            "Parents" => Ability { taps_creatures: 2, ..of("", false, FREELY, any(1)) },
            "Emerald" => of("", true, FREELY, vec![vec![G]]),
            "Jet" => of("", true, FREELY, vec![vec![B]]),
            "Signet" => of("1", true, FREELY, vec![vec![W, U]]),
            "Cairns" => of("B", true, FREELY, vec![vec![R, R]]),
            "Workshop" => Ability { only: ABILITIES, ..of("", true, FREELY, vec![vec![C, C]]) },
            "Machinist" => Ability { only: ABILITIES_OF_ARTIFACTS, ..of("", true, FREELY, vec![vec![C, C]]) },
            "Two" => return vec![of("1", false, 1, any(1)), Ability { life: 1, ..of("", false, 1, vec![vec![C]]) }],
            "Nought" => return vec![of("", false, 1, vec![vec![U]]), of("", false, 1, vec![vec![G]])],
            "Lord" => Ability { life: 1, ..of("", false, FREELY, vec![vec![C]]) },
            // With five counters.
            "Workhorse" => of("", false, 5, vec![vec![C]]),
            "Ramos" => of("", false, 1, vec![vec![W, W]]),
            "Confluence" => Ability { life: 2, ..of("", true, FREELY, vec![vec![B]]) },
            "Henge" => Ability { gains: 2, ..of("", true, FREELY, vec![vec![G]]) },
            "Sunglasses" | "Cauldron" => return Vec::new(),
            other => panic!("{other} is not read"),
        };
        vec![one]
    }

    /// How many of each unit of mana: by type, snow or not, and what it may be spent on.
    type Pool = [u8; 36];

    /// Every pool left once `cost` is paid from `pool` with mana that may be spent on `uses`.
    fn paid(pool: &Pool, cost: &str, uses: &[usize], any_color: bool, white_as_red: bool) -> BTreeSet<Pool> {
        let mut left = BTreeSet::from([*pool]);
        for symbol in cost.chars() {
            let mut next = BTreeSet::new();
            for pool in &left {
                for i in (0..36).filter(|&i| pool[i] > 0 && uses.contains(&(i / 12))) {
                    let (m, snow) = (i % 6, i % 12 >= 6);
                    let pays = match symbol {
                        '1' => true,
                        'S' => snow,
                        'C' => m == C,
                        s => any_color || "WUBRG".find(s) == Some(m) || white_as_red && m == W && s == 'R',
                    };
                    if pays {
                        let mut rest = *pool;
                        rest[i] -= 1;
                        next.insert(rest);
                    }
                }
            }
            left = next;
        }
        left
    }

    /// What can be paid with what `defs` make at `life` life, of `costs`, for anything but a spell or an ability.
    pub(super) fn payable(defs: &[&'static CardDef], life: u8, costs: &[String]) -> Vec<bool> {
        let all: Vec<Ability> = defs.iter().enumerate().flat_map(|(i, d)| abilities(d, i)).collect();
        let creatures: Vec<usize> = (0..defs.len()).filter(|&i| defs[i].types.has(CardType::Creature)).collect();
        let has = |name: &str| defs.iter().any(|d| d.name.ends_with(name));
        let (white_as_red, cauldron) = (has("Sunglasses"), has("Cauldron"));
        // The pool, the permanents tapped, the times each limited ability was activated, and the life left.
        let start = ([0u8; 36], 0u32, vec![0u8; all.len()], life);
        let mut seen = HashSet::from([start.clone()]);
        let mut todo = vec![start];
        while let Some((pool, tapped, times, life)) = todo.pop() {
            for (i, a) in all.iter().enumerate() {
                if a.tap && tapped & 1 << a.source != 0 || a.limit != FREELY && times[i] >= a.limit || life < a.life {
                    continue;
                }
                let tapped = tapped | if a.tap { 1 << a.source } else { 0 };
                let untapped: Vec<u32> = creatures.iter().map(|&c| 1 << c).filter(|c| tapped & c == 0).collect();
                let taps: Vec<u32> = match a.taps_creatures {
                    0 => vec![tapped],
                    _ => untapped.iter().enumerate().flat_map(|(i, c)| untapped[i + 1..].iter().map(move |d| tapped | c | d)).collect(),
                };
                let mut times = times.clone();
                times[i] += u8::from(a.limit != FREELY);
                let uses = [ANYTHING, ABILITIES, if a.artifact { ABILITIES_OF_ARTIFACTS } else { ABILITIES }];
                for rest in paid(&pool, a.mana, &uses, cauldron && a.creature, white_as_red) {
                    for (way, &tapped) in a.ways.iter().flat_map(|way| taps.iter().map(move |t| (way, t))) {
                        let mut pool = rest;
                        for m in way {
                            pool[m + 6 * usize::from(a.snow) + 12 * a.only] += 1;
                        }
                        let next = (pool, tapped, times.clone(), life - a.life + a.gains);
                        if seen.insert(next.clone()) {
                            todo.push(next);
                        }
                    }
                }
            }
        }
        let pools: BTreeSet<Pool> = seen.into_iter().map(|(pool, ..)| pool).collect();
        costs.iter().map(|cost| pools.iter().any(|pool| !paid(pool, cost, &[ANYTHING], false, white_as_red).is_empty())).collect()
    }

    /// Every cost of one to `n` of `symbols`.
    pub(super) fn costs(symbols: &[char], n: usize) -> Vec<String> {
        let mut all = vec![String::new()];
        let mut from = 0;
        for _ in 0..n {
            let to = all.len();
            for i in from..to {
                let last = all[i].chars().last().and_then(|c| symbols.iter().position(|&s| s == c)).unwrap_or(0);
                all.extend(symbols[last..].iter().map(|s| format!("{}{s}", all[i])).collect::<Vec<_>>());
            }
            from = to;
        }
        all.split_off(1)
    }
}

/// The boards of any two of these and any two sources of mana, each with every cost of up to three symbols: judged as a search of
/// every order of every activation finds it (CR 605.3a), payable or not. A guess (`attack_total_payable`'s None) is no judgment.
#[test]
fn every_small_board_is_judged_as_every_order_of_its_activations_is() {
    let heads: [&'static CardDef; 14] =
        [&PRIEST, &SNOW_PRIEST, &SKYSHROUD, &AGENT, &LEAFCALLER, &PRISMITE, &REFRACTOR, &ENVOY, &CINDER, &ONCE, &CELEBRANT, &PARENTS, &SUNGLASSES, &CAULDRON];
    let sources: [&'static CardDef; 6] = [&GREEN, &BLACK, &SIGNET, &CAIRNS, &WORKSHOP, &MACHINIST];
    let costs = exhaustive::costs(&['W', 'B', 'R', 'S', '1'], 3);
    let written: Vec<ManaCost> = costs.iter().map(|cost| mana(&cost.chars().map(|c| format!("{{{c}}}")).collect::<String>())).collect();
    let pairs = |of: &[&'static CardDef]| -> Vec<[&'static CardDef; 2]> { (0..of.len()).flat_map(|i| (i..of.len()).map(move |j| (i, j))).map(|(i, j)| [of[i], of[j]]).collect() };
    let mut judged = 0;
    for head in pairs(&heads) {
        for rest in pairs(&sources) {
            let defs = [head, rest].concat();
            let (mut g, _) = board(&defs);
            let a = available(&cx(&mut g), YOU);
            for ((cost, written), payable) in costs.iter().zip(&written).zip(exhaustive::payable(&defs, 20, &costs)) {
                if let Some(found) = attack_total_payable(&cx(&mut g), &a, YOU, written, false) {
                    assert_eq!(found, payable, "{cost} with {:?}", defs.iter().map(|d| d.name).collect::<Vec<_>>());
                    judged += 1;
                }
            }
        }
    }
    assert!(judged > 100_000, "{judged} judged");
}

/// The same of abilities that cost life, counters or nothing, two of one permanent, and life gained while paying, at 2 life: what
/// some order of activations pays for is never refused (CR 601.2g, 605.3a). Life several of them share is judged for each alone
/// (KI-108), so more may be offered.
#[test]
fn no_small_board_of_life_and_counters_is_refused_what_some_order_of_its_activations_pays() {
    let heads: [&'static CardDef; 10] = [&TWO, &NOUGHT, &LORD, &WORKHORSE, &RAMOS, &CONFLUENCE, &HENGE, &CELEBRANT, &OGRE, &PRISMITE];
    let costs = exhaustive::costs(&['W', 'U', 'C', '1'], 4);
    let written: Vec<ManaCost> = costs.iter().map(|cost| mana(&cost.chars().map(|c| format!("{{{c}}}")).collect::<String>())).collect();
    let mut payable_costs = 0;
    for (i, &a) in heads.iter().enumerate() {
        for (j, &b) in heads.iter().enumerate().skip(i) {
            for &c in &heads[j..] {
                let defs = [a, b, c, &GREEN, &BLACK];
                let (mut g, first) = board(&defs);
                g.state.update_player(YOU, |p| p.life = 2);
                for at in 0..3 {
                    if matches!(defs[at].name, "Repeated Mana Workhorse" | "Repeated Mana Ramos") {
                        cantrip_api::Game::add_counters_by(&mut cx(&mut g), YOU, ObjectId(first.0 + 1 + at as u32), CounterKind::PlusOne, 5);
                    }
                }
                let a = available(&cx(&mut g), YOU);
                for ((cost, written), payable) in costs.iter().zip(&written).zip(exhaustive::payable(&defs, 2, &costs)) {
                    if payable {
                        assert_ne!(attack_total_payable(&cx(&mut g), &a, YOU, written, false), Some(false), "{cost} with {:?}", defs.map(|d| d.name));
                        payable_costs += 1;
                    }
                }
            }
        }
    }
    assert!(payable_costs > 5_000, "{payable_costs} payable");
}

/// Necrotic Ooze with Scarecrow Guide and Kozilek's Translator in graveyards; and with Vivi Ornitier and Wall of Roots.
static TWO: CardDef = CardDef {
    name: "Repeated Mana Two",
    types: CREATURE,
    abilities: &[
        mana_ability(cost("{1}"), add_any_color(1), "{1}: Add one mana of any color. Activate only once each turn.").once_each_turn(),
        mana_ability(life(1), add(Mana::C), "Pay 1 life: Add {C}. Activate only once each turn.").once_each_turn(),
    ],
    ..CardDef::BLANK
};
static NOUGHT: CardDef = CardDef {
    name: "Repeated Mana Nought",
    types: CREATURE,
    abilities: &[
        mana_ability(Cost::NONE, add(Mana::U), "{0}: Add {U}. Activate only once each turn.").once_each_turn(),
        mana_ability(put_counters(CounterKind::PlusOne, 1), add(Mana::G), "Put a +1/+1 counter on this creature: Add {G}. Activate only once each turn.").once_each_turn(),
    ],
    ..CardDef::BLANK
};
/// Grinning Ignus, with a {T} mana ability another gives it.
static IGNUS: CardDef = CardDef {
    name: "Repeated Mana Ignus",
    types: CREATURE,
    abilities: &[
        mana_ability(cost("{R}").and(RETURN_THIS), Adds { pool: ManaPool([0, 0, 0, 1, 0, 2]), ..add(Mana::C) }, "{R}, Return this creature to its owner's hand: Add {C}{C}{R}."),
        mana_ability(TAP, add(Mana::G), "{T}: Add {G}."),
    ],
    ..CardDef::BLANK
};
/// Workhorse, and Ramos, Dragon Engine's once each turn.
static WORKHORSE: CardDef = CardDef {
    name: "Repeated Mana Workhorse",
    types: CREATURE,
    abilities: &[mana_ability(remove_counters(CounterKind::PlusOne, 1), add(Mana::C), "Remove a +1/+1 counter from this creature: Add {C}.")],
    ..CardDef::BLANK
};
static RAMOS: CardDef = CardDef {
    name: "Repeated Mana Ramos",
    types: CREATURE,
    abilities: &[mana_ability(remove_counters(CounterKind::PlusOne, 2), add_n(Mana::W, 2), "Remove two +1/+1 counters from this creature: Add {W}{W}. Activate only once each turn.").once_each_turn()],
    ..CardDef::BLANK
};
fn green_and_two_life(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::G, 1);
    g.gain_life(asker.controller, 2);
    Ok(())
}
fn red_for_a_life(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::R, 1);
    g.lose_life(asker.controller, 1);
    Ok(())
}
/// The Great Henge, of one {G}; the same without {T}, for {1}; and mana whose effect does more and gains no life.
static HENGE: CardDef = mox("Repeated Mana Henge", &[mana_ability(TAP, add(Mana::G).by(green_and_two_life), "{T}: Add {G}. You gain 2 life.")]);
static SPRING: CardDef = mox("Repeated Mana Spring", &[mana_ability(cost("{1}"), add(Mana::G).by(green_and_two_life), "{1}: Add {G}. You gain 2 life.")]);
static PAINFUL: CardDef = mox("Repeated Mana Painful", &[mana_ability(TAP, add(Mana::R).by(red_for_a_life), "{T}: Add {R}. You lose 1 life.")]);
/// Mana Confluence, of {B} and 2 life (Boseiju, Who Shelters All's).
static CONFLUENCE: CardDef = mox("Repeated Mana Confluence", &[mana_ability(TAP.and(life(2)), add(Mana::B), "{T}, Pay 2 life: Add {B}.")]);
/// Lord of the Forsaken, of mana for anything.
static LORD: CardDef = CardDef { name: "Repeated Mana Lord", types: CREATURE, abilities: &[mana_ability(life(1), add(Mana::C), "Pay 1 life: Add {C}.")], ..CardDef::BLANK };
/// A creature under which nobody gains life, and Ashnod's Altar, of one {C}.
static FORBIDDING: CardDef = CardDef { name: "Repeated Mana Forbidding", types: CREATURE, cant_gain_life: &[|_, _, _| true], ..CardDef::BLANK };
static ALTAR: CardDef = mox("Repeated Mana Altar", &[mana_ability(Cost::sacrifice(1, |q, _, id| q.chars(id).is(CardType::Creature)), add(Mana::C), "Sacrifice a creature: Add {C}.")]);

/// Blossoming Tortoise's and Mutagen Man's: abilities cost {1} less, which may be nothing.
static LESS: CardDef = CardDef {
    name: "Repeated Mana Less",
    types: CREATURE,
    cost_changes: &[|_, _, _, costed, _| if matches!(costed, Costed::Ability(..)) { CostDelta::less(1) } else { CostDelta::NONE }],
    ..CardDef::BLANK
};
/// Wall of Roots, for {1} more and with no limit.
static ROOTS: CardDef = CardDef {
    name: "Repeated Mana Roots",
    types: CREATURE,
    abilities: &[mana_ability(cost("{1}").and(put_counters(CounterKind::PlusOne, 1)), add(Mana::G), "{1}, Put a +1/+1 counter on this creature: Add {G}.")],
    ..CardDef::BLANK
};
/// Phial of Galadriel: life gained at 5 or less is gained twice.
static PHIAL: CardDef = CardDef {
    name: "Repeated Mana Phial",
    types: ARTIFACT,
    replacements: &[replacement(
        ReplacementKind::LifeChange,
        |q, asker, p| matches!(p, Proposal::LifeChange(l) if l.amount > 0 && l.player == asker.controller && q.state().player(asker.controller).life <= 5),
        |_, _, p| if let Proposal::LifeChange(l) = p { l.amount *= 2 },
        "If you would gain life while you have 5 or less life, you gain twice that much life instead.",
    )],
    ..CardDef::BLANK
};
fn green_and_life_without_a_taker(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::G, 1);
    if !g.state().battlefield().iter().any(|&id| g.chars(id).name == TAKER.name) {
        g.gain_life(asker.controller, 2);
    }
    Ok(())
}
/// Avid Reclaimer, whose Nissa a Hostage Taker holds in exile until it leaves.
static RECLAIMER: CardDef = mox("Repeated Mana Reclaimer", &[mana_ability(TAP, add(Mana::G).by(green_and_life_without_a_taker), "{T}: Add {G}. If you control a Nissa planeswalker, you gain 2 life.")]);
/// Grove of the Burnwillows: the life is an opponent's.
static GROVE: CardDef = mox("Repeated Mana Grove", &[mana_ability(TAP, add(Mana::G).by(|g, asker, _| {
    g.add_mana(asker.controller, Mana::G, 1);
    g.gain_life(PlayerId(1 - asker.controller.0), 1);
    Ok(())
}), "{T}: Add {G}. Each opponent gains 1 life.")]);
static TAKER: CardDef = CardDef { name: "Repeated Mana Taker", types: CREATURE, ..CardDef::BLANK };
/// The top card of the library of the ability's controller, and whether it is no land.
fn top(g: &dyn cantrip_api::Game, asker: &Asker) -> (Vec<ObjectId>, bool) {
    let top: Vec<ObjectId> = g.state().library_top(asker.controller).into_iter().collect();
    let nonland = top.iter().any(|&id| !g.chars(id).is(CardType::Land));
    (top, nonland)
}
fn green_and_a_life_if(g: &mut dyn cantrip_api::Game, asker: &Asker, nonland: bool) -> Result<(), Suspend> {
    if nonland {
        g.add_mana(asker.controller, Mana::G, 1);
        g.gain_life(asker.controller, 1);
    }
    Ok(())
}
/// Selvala, Explorer Returned; the same of a card drawn, milled, looked at, scried and searched for; of the cards of an
/// opponent's hand; of a coin; and of one's own hand (Metalworker).
static SELVALA: CardDef = mox("Repeated Mana Selvala", &[mana_ability(TAP, add(Mana::G).by(|g, asker, _| {
    let (top, nonland) = top(g, asker);
    g.reveal(asker.controller, &top);
    green_and_a_life_if(g, asker, nonland)
}), "{T}: Reveal the top card of your library. If it's a nonland card, add {G} and you gain 1 life.")]);
static PARLEY: CardDef = mox("Repeated Mana Parley", &[mana_ability(TAP, add_by(|g, asker, _| {
    let (top, nonland) = top(g, asker);
    g.reveal(asker.controller, &top);
    green_and_a_life_if(g, asker, nonland)
}), "{T}: Reveal the top card of your library. If it's a nonland card, add {G} and you gain 1 life.")]);
static UNSTATED: CardDef = mox("Repeated Mana Unstated", &[mana_ability(TAP, add_by(green_and_two_life), "{T}: Add {G}. You gain 2 life.")]);
static SIXTEEN: CardDef = mox("Repeated Mana Sixteen", &[mana_ability(TAP, add_by(|g, asker, _| {
    g.add_mana_in_any_combination(asker, ColorSet(0b11111), 16)
}), "{T}: Add sixteen mana in any combination of colors.")]);
static DRAWING: CardDef = mox("Repeated Mana Drawing", &[mana_ability(TAP, add(Mana::G).by(|g, asker, _| {
    let (_, nonland) = top(g, asker);
    g.draw(asker.controller, 1);
    green_and_a_life_if(g, asker, nonland)
}), "{T}: Draw a card. If it's a nonland card, add {G} and you gain 1 life.")]);
static MILLING: CardDef = mox("Repeated Mana Milling", &[mana_ability(TAP, add(Mana::G).by(|g, asker, _| {
    let (_, nonland) = top(g, asker);
    g.mill(asker.controller, 1);
    green_and_a_life_if(g, asker, nonland)
}), "{T}: Mill a card. If it's a nonland card, add {G} and you gain 1 life.")]);
static PEEKING: CardDef = mox("Repeated Mana Peeking", &[mana_ability(TAP, add(Mana::G).by(|g, asker, _| {
    let (top, nonland) = top(g, asker);
    g.look_at(asker.controller, &top);
    green_and_a_life_if(g, asker, nonland)
}), "{T}: Look at the top card of your library. If it's a nonland card, add {G} and you gain 1 life.")]);
static SCRYING: CardDef = mox("Repeated Mana Scrying", &[mana_ability(TAP, add(Mana::G).by(|g, asker, _| {
    let (_, nonland) = top(g, asker);
    let cards: Vec<ObjectId> = g.state().library_top(asker.controller).into_iter().collect();
    let to = |kind| Destination { kind, min: 0, max: u32::MAX, eligible: cards.clone() };
    let destinations = vec![to(DestinationKind::LibraryTop), to(DestinationKind::LibraryBottom)];
    g.ask(asker.controller, RequestKind::DistributeCards { source: asker.source, cards: cards.clone(), destinations, may_shuffle: false })?;
    green_and_a_life_if(g, asker, nonland)
}), "{T}: Scry 1. If it was a nonland card, add {G} and you gain 1 life.")]);
static SEARCHING: CardDef = mox("Repeated Mana Searching", &[mana_ability(TAP, add(Mana::G).by(|g, asker, _| {
    let (_, nonland) = top(g, asker);
    g.searched(asker.controller, asker.controller);
    green_and_a_life_if(g, asker, nonland)
}), "{T}: Search your library for a nonland card. If you find one, add {G} and you gain 1 life.")]);
static SPYING: CardDef = mox("Repeated Mana Spying", &[mana_ability(TAP, add(Mana::G).by(|g, asker, _| {
    let hand = g.state().zone(Zone::hand(PlayerId(1))).to_vec();
    let nonland = hand.iter().any(|&id| !g.chars(id).is(CardType::Land));
    g.reveal(PlayerId(1), &hand);
    green_and_a_life_if(g, asker, nonland)
}), "{T}: An opponent reveals their hand. If it has a nonland card, add {G} and you gain 1 life.")]);
static GAMBLING: CardDef = mox("Repeated Mana Gambling", &[mana_ability(TAP, add(Mana::G).by(|g, asker, _| {
    g.add_mana(asker.controller, Mana::G, 1);
    g.flip_coin(asker.controller);
    Ok(())
}), "{T}: Add {G}. Flip a coin.")]);
static METALWORKER: CardDef = mox("Repeated Mana Metalworker", &[mana_ability(TAP, add(Mana::C).by(|g, asker, _| {
    let hand = g.state().zone(Zone::hand(asker.controller)).to_vec();
    g.reveal(asker.controller, &hand);
    g.add_mana(asker.controller, Mana::C, 1);
    Ok(())
}), "{T}: Reveal your hand. Add {C}.")]);

/// CR 113.2c, 602.5b-c: abilities of one permanent that neither tap nor sacrifice it are each activated for one payment, as
/// often as its own cost and limit allow: one that costs nothing or puts a counter on it once, each with its other.
#[test]
fn each_ability_that_does_not_spend_its_permanent_is_activated_for_itself() {
    judged(&[&TWO, &RED], &["{W}{C}", "{C}{R}"], &["{W}{W}", "{W}{C}{1}"]);
    judged(&[&NOUGHT], &["{U}{G}"], &["{U}{U}", "{3}"]);
    // It is tapped for mana and then returned for more, once.
    judged(&[&IGNUS, &RED, &RED], &["{R}{R}{G}{C}{C}"], &["{R}{R}{G}{C}{C}{1}"]);
}

/// CR 601.2f, 602.2b, 605.3a: a cost reduced to nothing, or to a counter put on its source, is paid as often as its mana is
/// wanted, and no more than the ability's own limit allows, if it has one, or than its source is there for.
#[test]
fn an_ability_whose_cost_is_reduced_to_nothing_is_activated_for_all_that_is_needed() {
    judged(&[&PRIEST, &LESS], &["{W}", "{W}{W}", "{W}{W}{W}{W}{W}"], &["{U}", "{W}{B}"]);
    judged(&[&ROOTS, &LESS], &["{G}{G}{G}{G}{G}"], &["{W}"]);
    judged(&[&ONCE, &LESS], &["{W}"], &["{W}{W}"]);
    judged(&[&CINDER, &LESS], &["{B}{B}{R}"], &["{B}{B}{R}{1}"]);
    judged(&[&SNOW_PRIEST, &LESS], &["{S}{S}{W}{W}"], &["{S}{G}"]);
    // Its mana pays for what costs more, and two of them are more than there is a use for.
    judged(&[&PRIEST, &PRIEST, &ENVOY, &LESS, &GREEN], &["{U}{W}{W}"], &["{U}{U}"]);
    judged(&[&SKYSHROUD, &PRIEST, &PRISMITE, &LESS], &["{R}{W}{U}{B}"], &[]);
    judged(&[&PRIEST, &LESS, &CELEBRANT, &BLACK, &BLACK], &["{U}{U}{W}"], &["{U}{U}{U}"]);
}

/// CR 118.3, 602.5b: an ability that removes counters is activated for those there are, and no more than its limit.
#[test]
fn counters_are_removed_for_mana_while_there_are_any_and_the_limit_allows() {
    for (def, yes, no) in [(&WORKHORSE, "{C}{C}{C}{C}{C}", "{C}{C}{C}{C}{C}{C}"), (&RAMOS, "{W}{W}", "{W}{W}{W}")] {
        let (mut g, source) = board(&[]);
        let id = put(&mut g, def);
        cantrip_api::Game::add_counters_by(&mut cx(&mut g), YOU, id, CounterKind::PlusOne, 5);
        assert!(can_afford(&cx(&mut g), YOU, source, &mana(yes)), "{yes}");
        assert!(!can_afford(&cx(&mut g), YOU, source, &mana(no)), "{no}");
    }
}

/// CR 609.4b: white mana spent as though it were red pays Agent's {R}, whose {B} pays Blood Celebrant's.
#[test]
fn mana_spent_as_though_it_were_another_is_turned_and_then_pays_for_another() {
    judged(&[&AGENT, &CELEBRANT, &SUNGLASSES, &WHITE], &["{U}"], &["{U}{1}"]);
}

/// CR 119.4, 601.2g, 605.3a: life another mana ability gains in the same payment pays for it too, though there was not enough
/// for it before, with {T} in its cost or not. How much it gains is not told, so more may be offered (KI-108): a gain may begin
/// to be doubled as life is paid (Phial of Galadriel: 8 life, 2 of 3 paid, 4 gained, 6 left).
#[test]
fn life_gained_while_paying_pays_for_it() {
    judged_at(4, &[&OGRE, &HENGE], &["{R}{R}{G}"], &["{W}"]);
    judged_at(2, &[&OGRE, &HENGE], &["{R}"], &[]);
    judged_at(1, &[&CELEBRANT, &HENGE, &BLACK, &BLACK], &["{W}{W}"], &[]);
    judged_at(1, &[&CONFLUENCE, &HENGE], &["{B}{G}"], &["{B}{B}"]);
    judged_at(1, &[&CONFLUENCE, &GREEN], &["{G}"], &["{B}"]);
    judged_at(8, &[&OGRE, &HENGE, &PHIAL], &["{R}{R}{R}{R}"], &[]);
    judged_at(8, &[&LORD, &HENGE, &PHIAL], &["{11}{G}"], &[]);
    // Gained as often as there is mana for it.
    judged_at(1, &[&OGRE, &SPRING, &GREEN], &["{R}"], &[]);
    judged_at(1, &[&LORD, &SPRING, &PRISMITE, &RED, &GREEN, &BLACK], &["{9}{G}", "{U}{U}"], &[]);
    // The rest of its cost is not there for the life: it is tapped already.
    let (mut g, source) = board(&[&HENGE]);
    let id = put(&mut g, &CONFLUENCE);
    g.state.update_player(YOU, |p| p.life = 1);
    g.state.update_obj(id, |o| o.tapped = true);
    assert!(!can_afford(&cx(&mut g), YOU, source, &mana("{B}")));
}

/// CR 119.7: where no life can be gained the life there is bounds it, unless a permanent may leave first: what forbids the gain,
/// or what holds a card the gain waits for, which returns at once (CR 610.3: Hostage Taker).
#[test]
fn life_that_cant_be_gained_while_paying_pays_for_nothing() {
    judged_at(5, &[&OGRE, &PAINFUL], &["{R}{R}"], &["{R}{R}{R}"]);
    judged_at(5, &[&OGRE, &HENGE, &FORBIDDING], &["{R}{G}"], &["{R}{R}"]);
    judged_at(5, &[&OGRE, &HENGE, &FORBIDDING, &ALTAR], &["{R}{R}"], &[]);
    judged_at(1, &[&OGRE, &RECLAIMER, &TAKER], &["{G}"], &["{R}"]);
    judged_at(1, &[&OGRE, &RECLAIMER, &TAKER, &ALTAR], &["{R}"], &[]);
    // Another player's gain is none of theirs.
    judged_at(2, &[&OGRE, &GROVE], &["{G}"], &["{R}"]);
    // Nothing that could gain any is there.
    judged_at(5, &[&OGRE, &GREEN, &ALTAR], &["{R}{G}"], &["{R}{R}"]);
}

/// CR 400.2, 706.1: what a mana ability's effect does with a card its controller can't see, or a chance, decides no offer: what is
/// offered is the same whatever the card is. A card of their own hand they see.
#[test]
fn what_is_offered_tells_nothing_of_a_hidden_card() {
    for def in [&SELVALA, &DRAWING, &MILLING, &PEEKING, &SCRYING, &SEARCHING, &SPYING] {
        let offered = [&FILLER, &PRIEST].map(|hidden| {
            let (mut g, source) = board(&[&OGRE, def]);
            g.state.update_player(YOU, |p| p.life = 2);
            for zone in [Zone::library(YOU), Zone::hand(PlayerId(1))] {
                let id = g.state.push_obj(Obj::new(g.cards.id_of(hidden), zone.player, zone));
                g.state.zone_insert(zone, 0, id);
            }
            can_afford(&cx(&mut g), YOU, source, &mana("{R}"))
        });
        assert_eq!(offered, [true, true], "{}", def.name);
    }
    judged_at(2, &[&OGRE, &GAMBLING], &["{R}"], &[]);
    let (mut g, source) = board(&[&OGRE, &METALWORKER]);
    let id = g.state.push_obj(Obj::new(g.cards.id_of(&PRIEST), YOU, Zone::hand(YOU)));
    g.state.zone_push(Zone::hand(YOU), id);
    g.state.update_player(YOU, |p| p.life = 2);
    assert!(!can_afford(&cx(&mut g), YOU, source, &mana("{R}")));
}

/// The same of the mana an ability's effect adds where nothing states it: not worked out from a hidden card for its controller
/// to pay with, though what the rules ask (CR 106.7) is answered as the library is.
#[test]
fn the_mana_worked_out_for_its_controller_tells_nothing_of_a_hidden_card() {
    let (mut g, _) = board(&[]);
    let unstated = [put(&mut g, &PARLEY), put(&mut g, &UNSTATED)];
    for (top, types) in [(&FILLER, 0), (&PRIEST, 1 << Mana::G as u8)] {
        let id = g.state.push_obj(Obj::new(g.cards.id_of(top), YOU, Zone::library(YOU)));
        g.state.zone_insert(Zone::library(YOU), 0, id);
        assert_eq!(crate::advice::worked_out_mana_yields(&g, YOU, unstated[0], 0), None, "{}", top.name);
        assert_eq!(crate::mana::yields::producible_types_in(&g, unstated[0]).0.0, types, "{}", top.name);
    }
    assert_eq!(crate::advice::worked_out_mana_yields(&g, YOU, unstated[1], 0), Some(vec![ManaPool([0, 0, 0, 0, 1, 0])]));
}

/// The same of what is offered where such an ability's mana is worked out (`available_worked_out`): whatever the card is, not
/// known, and worked out where nothing is hidden.
#[test]
fn a_worked_out_offer_tells_nothing_of_a_hidden_card() {
    let judged = |def: &'static CardDef, top: &'static CardDef| {
        let (mut g, _) = board(&[def]);
        let id = g.state.push_obj(Obj::new(g.cards.id_of(top), YOU, Zone::library(YOU)));
        g.state.zone_insert(Zone::library(YOU), 0, id);
        let a = crate::mana::available::available_worked_out(&cx(&mut g), YOU);
        ["{G}", "{G}{G}"].map(|cost| attack_total_payable(&cx(&mut g), &a, YOU, &mana(cost), false))
    };
    for top in [&FILLER, &PRIEST] {
        assert_eq!(judged(&PARLEY, top), [None, None], "{}", top.name);
        assert_eq!(judged(&UNSTATED, top), [Some(true), Some(false)], "{}", top.name);
    }
}

/// Sixteen mana in any combination of colors (Axebane Guardian with as many defenders) is more ways than are run (`MOST_RUNS`), and
/// is worked out all the same: sixteen of any colors, no more.
#[test]
fn a_great_many_mana_in_any_combination_is_worked_out() {
    let (mut g, _) = board(&[&SIXTEEN]);
    let a = crate::mana::available::available_worked_out(&cx(&mut g), YOU);
    let pays = |g: &mut Game, cost| attack_total_payable(&cx(g), &a, YOU, &mana(cost), false);
    assert_ne!(pays(&mut g, "{W}{U}{B}{R}{G}{11}"), Some(false));
    assert_eq!(pays(&mut g, "{W}{U}"), Some(true));
    assert_eq!(pays(&mut g, "{G}{16}"), Some(false));
    assert_eq!(pays(&mut g, "{C}"), Some(false));
}

/// Scale: what nothing stops is not added up for each permanent that has it, so as many as tokens come to (Farrelite Priest's,
/// for nothing; Treasonous Ogre's, beside The Great Henge) pay for what one of them does, with a Mox beside them.
#[test]
fn thousands_of_abilities_that_never_run_out_pay_for_what_one_does() {
    for n in [1, 2048, 2100] {
        judged(&[vec![&PRIEST; n], vec![&LESS, &GREEN]].concat(), &["{5}", "{G}{W}{W}{4}"], &["{G}{G}"]);
        judged(&[vec![&PRIEST; n], vec![&LESS, &BLACK, &BLACK, &CELEBRANT]].concat(), &["{U}{U}{W}"], &["{U}{U}{U}"]);
        judged(&[vec![&SNOW_PRIEST; n], vec![&LESS, &GREEN]].concat(), &["{S}{S}{G}{4}"], &["{G}{G}"]);
        judged_at(1, &[vec![&OGRE; n], vec![&HENGE, &BLACK]].concat(), &["{R}{R}{G}{B}{5}"], &["{B}{B}"]);
    }
}
