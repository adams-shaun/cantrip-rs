//! What a player has to pay with (`available`, advice for CR 601.2g-h) where a mana ability costs mana, life or both and no
//! {T}, and so may be activated again for as long as that can be paid (CR 605.3a): Farrelite Priest's "{1}: Add {W}", Prismite's
//! "{2}: Add one mana of any color", Manaforge Cinder's three times each turn, Blood Celebrant's "{B}, Pay 1 life". Each cost a
//! board can pay is judged payable, and one mana more or a color it can't make is not. Over test cards.

use crate::actions::{attack_total_payable, available, can_afford};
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
/// A creature with Farrelite Priest's ability, a {T} mana ability and "{W}{W}, {T}: ...".
static TAPPING_PRIEST: CardDef = CardDef {
    name: "Repeated Mana Tapping Priest",
    types: CREATURE,
    abilities: &[mana_ability(cost("{1}"), add(Mana::W), "{1}: Add {W}."), mana_ability(TAP, add(Mana::G), "{T}: Add {G}."), ability(cost("{W}{W}, {T}"), nothing, "{W}{W}, {T}: Do nothing.")],
    ..CardDef::BLANK
};
static X_ABILITY: CardDef = mox("Repeated Mana X", &[ability(cost("{X}{W}{W}"), nothing, "{X}{W}{W}: Do nothing.")]);

fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([
        &FILLER, &PRIEST, &SNOW_PRIEST, &SKYSHROUD, &AGENT, &PRISMITE, &REFRACTOR, &ENVOY, &CINDER, &ONCE, &CELEBRANT, &OGRE, &TRANSLATOR, &GREEN, &RED,
        &BLACK, &WHITE, &SNOW_GREEN, &LOTUS, &SIGNET, &WORKSHOP, &SUNGLASSES, &CAULDRON, &TAPPING_PRIEST, &X_ABILITY, &FOR_BLACK, &FOR_CREATURES, &CAIRNS,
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
    // It makes no {W} of a permanent that would be tapped to pay rather than for mana.
    let (mut g, source) = board(&[&PRIEST, &GREEN]);
    assert!(crate::actions::claimed_covers(&cx(&mut g), YOU, source, &Cost::NONE, &mana("{1}{W}"), true), "the Priest convoking for {{1}} or {{W}}, the Mox's {{G}} turned");
    assert!(!crate::actions::claimed_covers(&cx(&mut g), YOU, source, &Cost::NONE, &mana("{W}{W}{1}"), true));
    assert!(!crate::actions::claimed_covers(&cx(&mut g), YOU, source, &Cost::NONE, &mana("{W}{W}"), true), "the colorless Priest tapped for a {{W}}");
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
    let offered = |g: &mut Game| crate::actions::priority_options(&mut cx(g), YOU).into_iter().any(|o| o.source == Some(cinder) && o.kind == ActionKind::ActivateAbility);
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
        assert_eq!(crate::actions::most_affordable_x(&crate::actions::Advice::new(&g), YOU, source, paid, *least, *cap), Some(most), "{}", head.name);
    }
}

/// CR 602.2b: a permanent whose own {T} is in the cost being paid stays untapped for it, but what neither taps nor takes it still
/// makes mana for that cost: "{W}{W}, {T}" of a creature with the Priest's ability, off two Moxen and not its own {T}: Add {G}.
#[test]
fn a_permanent_kept_for_its_own_tap_still_makes_mana_that_does_not_tap_it() {
    for (moxen, payable) in [(1, false), (2, true)] {
        let (mut g, _) = board(&vec![&GREEN; moxen]);
        let priest = put(&mut g, &TAPPING_PRIEST);
        let offered = crate::actions::priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(priest) && o.index == 2);
        assert_eq!(offered, payable, "{moxen} Moxen");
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
