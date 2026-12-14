//! What a player has to pay with (`available`, advice for CR 601.2g-h) where a mana ability's cost taps other untapped
//! permanents of theirs (CR 602.2, 605.3a): Supportive Parents' "Tap two untapped creatures you control: Add one mana of any
//! color", activated again for as long as two more are untapped, and Springleaf Drum's "{T}, Tap an untapped creature you
//! control", once for each Drum. Each creature is spent once - tapped for such a cost, or for its own {T} mana ability - so
//! the count is exact both ways: never a mana that can't be made, never one left out. Over test cards.

use crate::mana::available::{available, can_afford};
use crate::{Cx, Game, Setup};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);

fn creature(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Creature)
}

static FILLER: CardDef = CardDef { name: "Tap Cost Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };
/// "Tap two untapped creatures you control: Add one mana of any color." (Supportive Parents.)
static PARENTS: CardDef = CardDef {
    name: "Tap Cost Parents",
    types: TypeSet::of(&[CardType::Creature]),
    abilities: &[mana_ability(Cost::tap_untapped(2, creature), add_any_color(1), "Tap two untapped creatures you control: Add one mana of any color.")],
    ..CardDef::BLANK
};
/// "{T}, Tap an untapped creature you control: Add one mana of any color." (Springleaf Drum.)
static DRUM: CardDef = CardDef {
    name: "Tap Cost Drum",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP.and(Cost::tap_untapped(1, creature)), add_any_color(1), "{T}, Tap an untapped creature you control: Add one mana of any color.")],
    ..CardDef::BLANK
};
/// A creature with no ability (Memnite).
static BODY: CardDef = CardDef { name: "Tap Cost Body", types: TypeSet::of(&[CardType::Artifact, CardType::Creature]), ..CardDef::BLANK };
/// "{T}: Add {G}." (Llanowar Elves.)
static ELF: CardDef = CardDef {
    name: "Tap Cost Elf",
    types: TypeSet::of(&[CardType::Creature]),
    abilities: &[mana_ability(TAP, add(Mana::G), "{T}: Add {G}.")],
    ..CardDef::BLANK
};

/// "{T}, Tap an untapped permanent you control: Add one mana of any color." (Gene Pollinator.)
static POLLINATOR: CardDef = CardDef {
    name: "Tap Cost Pollinator",
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    abilities: &[mana_ability(TAP.and(Cost::tap_untapped(1, |_, _, _| true)), add_any_color(1), "{T}, Tap an untapped permanent you control: Add one mana of any color.")],
    ..CardDef::BLANK
};
/// "{T}: Add {W}." (Plains.)
static PLAINS: CardDef = CardDef {
    name: "Tap Cost Plains",
    types: TypeSet::of(&[CardType::Land]),
    abilities: &[mana_ability(TAP, add(Mana::W), "{T}: Add {W}.")],
    ..CardDef::BLANK
};

/// "{T}: Add {G}." and "{1}: Add {B}." (Foraging Wickermaw under Cryptolith Rite, its own {1} and the Rite's {T}.)
static MIXED: CardDef = CardDef {
    name: "Tap Cost Mixed",
    types: TypeSet::of(&[CardType::Creature]),
    abilities: &[mana_ability(TAP, add(Mana::G), "{T}: Add {G}."), mana_ability(cost("{1}"), add(Mana::B), "{1}: Add {B}.")],
    ..CardDef::BLANK
};
/// "{1}: Add {B}." alone.
static FREE: CardDef = CardDef {
    name: "Tap Cost Free",
    types: TypeSet::of(&[CardType::Creature]),
    abilities: &[mana_ability(cost("{1}"), add(Mana::B), "{1}: Add {B}.")],
    ..CardDef::BLANK
};
/// "Tap an untapped creature you control: Add {U}." (Urza, Lord High Artificer's, for creatures.)
static URZA: CardDef = CardDef {
    name: "Tap Cost Urza",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(Cost::tap_untapped(1, creature), add(Mana::U), "Tap an untapped creature you control: Add {U}.")],
    ..CardDef::BLANK
};

/// "Sacrifice this creature: Add {C}." (An Eldrazi Spawn token.)
static SPAWN: CardDef = CardDef {
    name: "Tap Cost Spawn",
    types: TypeSet::of(&[CardType::Creature]),
    abilities: &[mana_ability(SACRIFICE_THIS, add(Mana::C), "Sacrifice this creature: Add {C}.")],
    ..CardDef::BLANK
};
/// "{T}: Add {G}." and "Sacrifice this creature: Add {C}." (An Eldrazi Spawn token under Cryptolith Rite.)
static SPAWN_RITE: CardDef = CardDef {
    name: "Tap Cost Spawn Rite",
    types: TypeSet::of(&[CardType::Creature]),
    abilities: &[mana_ability(TAP, add(Mana::G), "{T}: Add {G}."), mana_ability(SACRIFICE_THIS, add(Mana::C), "Sacrifice this creature: Add {C}.")],
    ..CardDef::BLANK
};
/// "{T}, Sacrifice this creature: Add {C}{C}." (A Treasure-like source, as a creature Urza's test ability may tap.)
static TAP_SACRIFICE: CardDef = CardDef {
    name: "Tap Cost Tap Sacrifice",
    types: TypeSet::of(&[CardType::Creature]),
    abilities: &[mana_ability(TAP.and(SACRIFICE_THIS), add_n(Mana::C, 2), "{T}, Sacrifice this creature: Add {C}{C}.")],
    ..CardDef::BLANK
};

/// "Sacrifice a creature: Add {C}{C}." (Ashnod's Altar.)
static ALTAR: CardDef = CardDef {
    name: "Tap Cost Altar",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(Cost::sacrifice(1, creature), add_n(Mana::C, 2), "Sacrifice a creature: Add {C}{C}.")],
    ..CardDef::BLANK
};
/// "{T}: Add {U}" for cumulative upkeep only, and "Sacrifice this land: Add {B}." (A land with restricted mana under Rain of
/// Filth.)
static RESTRICTED_FILTH: CardDef = CardDef {
    name: "Tap Cost Restricted Filth",
    types: TypeSet::of(&[CardType::Land]),
    abilities: &[
        mana_ability(TAP, add(Mana::U).only_for(ManaRestriction::CumulativeUpkeep), "{T}: Add {U} for cumulative upkeep."),
        mana_ability(SACRIFICE_THIS, add(Mana::B), "Sacrifice this land: Add {B}."),
    ],
    ..CardDef::BLANK
};
/// A snow creature with "Sacrifice this creature: Add {C}."
static SNOW_SPAWN: CardDef = CardDef {
    name: "Tap Cost Snow Spawn",
    types: TypeSet::of(&[CardType::Creature]),
    supertypes: Supertypes { basic: false, legendary: false, snow: true, world: false },
    abilities: &[mana_ability(SACRIFICE_THIS, add(Mana::C), "Sacrifice this creature: Add {C}.")],
    ..CardDef::BLANK
};

fn artifact(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Artifact)
}
/// "Sacrifice a creature: Add one mana of any color." (Phyrexian Altar.)
static ANY_ALTAR: CardDef = CardDef {
    name: "Tap Cost Any Altar",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(Cost::sacrifice(1, creature), add_any_color(1), "Sacrifice a creature: Add one mana of any color.")],
    ..CardDef::BLANK
};
/// "Sacrifice an artifact: Add {C}{C}." (Krark-Clan Ironworks, which may sacrifice itself.)
static IRONWORKS: CardDef = CardDef {
    name: "Tap Cost Ironworks",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(Cost::sacrifice(1, artifact), add_n(Mana::C, 2), "Sacrifice an artifact: Add {C}{C}.")],
    ..CardDef::BLANK
};
/// "{T}: Add {G}", an artifact (a Mox).
static MOX: CardDef = CardDef {
    name: "Tap Cost Mox",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP, add(Mana::G), "{T}: Add {G}.")],
    ..CardDef::BLANK
};
/// "{T}, Sacrifice this artifact: Add one mana of any color." (A Treasure.)
static TREASURE: CardDef = CardDef {
    name: "Tap Cost Treasure",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP.and(SACRIFICE_THIS), add_any_color(1), "{T}, Sacrifice this artifact: Add one mana of any color.")],
    ..CardDef::BLANK
};
/// "{T}: Add one mana of any color." (Birds of Paradise.)
static ANY_ELF: CardDef = CardDef {
    name: "Tap Cost Any Elf",
    types: TypeSet::of(&[CardType::Creature]),
    abilities: &[mana_ability(TAP, add_any_color(1), "{T}: Add one mana of any color.")],
    ..CardDef::BLANK
};

fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([
        &FILLER, &PARENTS, &DRUM, &BODY, &ELF, &POLLINATOR, &PLAINS, &MIXED, &FREE, &URZA, &SPAWN, &SPAWN_RITE, &TAP_SACRIFICE, &ALTAR,
        &RESTRICTED_FILTH, &SNOW_SPAWN, &ANY_ALTAR, &IRONWORKS, &MOX, &TREASURE, &ANY_ELF,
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

/// A board of `defs` and something to pay for (an ability of a land with none, so no restriction applies).
fn board(defs: &[&'static CardDef]) -> (Game, ObjectId) {
    let mut g = game();
    let source = put(&mut g, &FILLER);
    for &def in defs {
        put(&mut g, def);
    }
    (g, source)
}

fn pays(g: &mut Game, source: ObjectId, cost: &str) -> bool {
    can_afford(&cx(g), YOU, source, &mana(cost))
}

/// CR 602.2, 605.3a: two, three, four and five untapped creatures are one, one, two and two activations of Parents - Parents
/// itself among them - and the most it all could make says so where every creature has no other use.
#[test]
fn a_cost_of_two_creatures_is_paid_once_for_each_two_untapped() {
    for (bodies, activations) in [(1, 1), (2, 1), (3, 2), (4, 2)] {
        let mut defs = vec![&PARENTS];
        defs.extend(std::iter::repeat_n(&BODY, bodies));
        let (mut g, source) = board(&defs);
        assert_eq!(available(&cx(&mut g), YOU).most_unrestricted(), activations, "Parents and {bodies} more creatures");
        assert!(pays(&mut g, source, &format!("{{{activations}}}")), "{activations} with {bodies} more creatures");
        assert!(!pays(&mut g, source, &format!("{{{}}}", activations + 1)), "no more than {activations} with {bodies} more creatures");
        // Each activation's mana is of any color, chosen each time.
        let colors = ["{W}", "{W}{U}"][activations as usize - 1];
        assert!(pays(&mut g, source, colors), "{colors} with {bodies} more creatures");
    }
    // Alone, Parents has no second creature to tap.
    let (mut g, source) = board(&[&PARENTS]);
    assert!(!pays(&mut g, source, "{1}"));
}

/// CR 601.2g-h, 602.2b: a creature with "{T}: Add {G}" is tapped for its own mana or for Parents' cost, never both. Parents
/// and one Elf make one mana, not two; with three Elves, {W}{W} (Parents tapping itself and an Elf, then two Elves) and
/// {W}{G}{G} (Parents and an Elf, the other two for {G}) can each be paid, but not {W}{W}{G} nor four.
#[test]
fn a_creature_tapped_for_its_own_mana_is_not_tapped_for_the_cost() {
    let (mut g, source) = board(&[&PARENTS, &ELF]);
    assert!(pays(&mut g, source, "{G}"));
    assert!(pays(&mut g, source, "{W}"));
    assert!(!pays(&mut g, source, "{2}"), "the Elf's {{G}} leaves Parents alone, and Parents tapping the Elf leaves no {{T}}");

    let (mut g, source) = board(&[&PARENTS, &ELF, &ELF, &ELF]);
    assert!(pays(&mut g, source, "{W}{W}"));
    assert!(pays(&mut g, source, "{W}{G}{G}"));
    assert!(pays(&mut g, source, "{3}"));
    assert!(!pays(&mut g, source, "{W}{W}{G}"));
    assert!(!pays(&mut g, source, "{4}"));

    // Parents and two creatures with no other use make one; the Elf adds one either way, and two of any color by joining.
    let (mut g, source) = board(&[&PARENTS, &BODY, &BODY, &ELF]);
    assert!(pays(&mut g, source, "{W}{G}"));
    assert!(pays(&mut g, source, "{W}{U}"));
    assert!(!pays(&mut g, source, "{3}"));
}

/// CR 602.2b: Springleaf Drum's {T} and the creature it taps are both spent: one activation for each Drum, each needing a
/// creature, and a creature tapped for its own mana can't be the one. A Drum and an Elf make one; with a body more, two.
#[test]
fn a_cost_of_its_own_tap_and_a_creature_is_paid_once_for_each_source() {
    let (mut g, source) = board(&[&DRUM, &ELF]);
    assert!(pays(&mut g, source, "{W}"));
    assert!(!pays(&mut g, source, "{2}"));

    let (mut g, source) = board(&[&DRUM, &ELF, &BODY]);
    assert!(pays(&mut g, source, "{W}{G}"));
    assert!(!pays(&mut g, source, "{3}"));

    // Two Drums and one creature: one activation. Two Drums and two: two.
    let (mut g, source) = board(&[&DRUM, &DRUM, &BODY]);
    assert_eq!(available(&cx(&mut g), YOU).most_unrestricted(), 1);
    assert!(!pays(&mut g, source, "{2}"));
    let (mut g, source) = board(&[&DRUM, &DRUM, &BODY, &BODY]);
    assert!(pays(&mut g, source, "{W}{U}"));
    assert!(!pays(&mut g, source, "{3}"));
}

/// Parents and a Drum share the creatures: Parents, a Drum and two bodies make two (the Drum tapping one body, Parents
/// tapping itself and the other), never three.
#[test]
fn two_such_costs_share_the_creatures_they_tap() {
    let (mut g, source) = board(&[&PARENTS, &DRUM, &BODY, &BODY]);
    assert!(pays(&mut g, source, "{W}{U}"));
    assert!(!pays(&mut g, source, "{3}"));
    let (mut g, source) = board(&[&PARENTS, &DRUM, &BODY, &BODY, &BODY, &ELF]);
    // Drum and a body, Parents twice with the other four creatures: three; or the Elf's {G}, the Drum and a body, Parents
    // with the other three creatures: three.
    assert!(pays(&mut g, source, "{W}{U}{B}"));
    assert!(pays(&mut g, source, "{W}{U}{G}"));
    assert!(!pays(&mut g, source, "{4}"));
}

/// CR 302.6: summoning sickness keeps a creature from activating its own {T} abilities, never from being tapped for another
/// cost (the Springleaf Drum and Gene Pollinator rulings). Parents, which has no {T} in its cost, taps itself and a creature
/// that came under its controller's control this turn; a sick Elf can't make {G} but can be tapped for Parents or a Drum.
/// A tapped creature is no use to either.
#[test]
fn a_summoning_sick_creature_is_tapped_for_the_cost_and_a_tapped_one_is_not() {
    let sick = |g: &mut Game, id: ObjectId| g.state.update_obj(id, |o| o.controlled_since = 5);
    let (mut g, source) = board(&[]);
    let parents = put(&mut g, &PARENTS);
    let body = put(&mut g, &BODY);
    sick(&mut g, parents);
    sick(&mut g, body);
    assert!(pays(&mut g, source, "{W}"));

    let (mut g, source) = board(&[&PARENTS]);
    let elf = put(&mut g, &ELF);
    sick(&mut g, elf);
    assert!(pays(&mut g, source, "{W}"));
    assert!(!pays(&mut g, source, "{2}"));
    let (mut g, source) = board(&[&DRUM]);
    let elf = put(&mut g, &ELF);
    sick(&mut g, elf);
    assert!(pays(&mut g, source, "{U}"));

    let (mut g, source) = board(&[&PARENTS]);
    let (one, two) = (put(&mut g, &BODY), put(&mut g, &BODY));
    g.state.update_obj(one, |o| o.tapped = true);
    assert!(pays(&mut g, source, "{1}"));
    g.state.update_obj(two, |o| o.tapped = true);
    assert!(!pays(&mut g, source, "{1}"), "Parents is its only untapped creature");
}

/// CR 602.2b, 601.2g-h: a source with {T} in such a cost can't also be the permanent it taps, two such abilities alike share
/// their permanents, and a source of one may be tapped for another's cost - each permanent spent once. Gene Pollinator taps
/// any untapped permanent: the land the board pays for is one.
#[test]
fn such_costs_share_their_sources_and_alike_abilities_are_one() {
    // The Pollinator and the land: one; with a Plains, its {W} besides.
    let (mut g, source) = board(&[&POLLINATOR]);
    assert!(pays(&mut g, source, "{U}"));
    assert!(!pays(&mut g, source, "{2}"), "the Pollinator taps itself once");
    let (mut g, source) = board(&[&POLLINATOR, &PLAINS]);
    assert!(pays(&mut g, source, "{W}{U}"));
    assert!(!pays(&mut g, source, "{3}"));
    // Two Pollinators and the land: three permanents, two for each activation.
    let (mut g, source) = board(&[&POLLINATOR, &POLLINATOR]);
    assert!(pays(&mut g, source, "{U}"));
    assert!(!pays(&mut g, source, "{2}"));
    // Two Parents and four bodies: six creatures, three activations, of any colors.
    let (mut g, source) = board(&[&PARENTS, &PARENTS, &BODY, &BODY, &BODY, &BODY]);
    assert!(pays(&mut g, source, "{W}{U}{B}"));
    assert!(!pays(&mut g, source, "{4}"));
    // Parents, a Pollinator, a body, a Plains and the land: the Plains' {W}, the Pollinator tapping the land, Parents tapping
    // itself and the body.
    let (mut g, source) = board(&[&PARENTS, &POLLINATOR, &BODY, &PLAINS]);
    assert!(pays(&mut g, source, "{W}{U}{B}"));
    assert!(!pays(&mut g, source, "{4}"));
    // A Drum the Pollinator may tap, and the Pollinator a creature the Drum may: one, and two with a body more.
    let (mut g, source) = board(&[&DRUM, &POLLINATOR]);
    assert!(pays(&mut g, source, "{U}"));
    assert!(!pays(&mut g, source, "{2}"));
    let (mut g, source) = board(&[&DRUM, &POLLINATOR, &BODY]);
    assert!(pays(&mut g, source, "{U}{B}"));
    assert!(!pays(&mut g, source, "{3}"));
}

/// CR 602.2b, 601.2g-h: a creature with a {T} mana ability and one without {T} (Foraging Wickermaw under Cryptolith Rite) is
/// tapped once - for its {G}, for Parents' cost or by Urza's ability - while its "{1}: Add {B}" may be activated whatever it was
/// tapped for. Parents and it make one mana, never two; with a Plains, two (the {1} turning one into {B}), never three.
#[test]
fn a_creature_with_a_mana_ability_without_its_tap_is_still_tapped_once() {
    let (mut g, source) = board(&[&PARENTS, &MIXED]);
    assert!(pays(&mut g, source, "{G}"));
    assert!(pays(&mut g, source, "{W}"));
    assert!(!pays(&mut g, source, "{2}"), "the creature tapped for {{G}} and for Parents both");
    let (mut g, source) = board(&[&PARENTS, &MIXED, &PLAINS]);
    assert!(pays(&mut g, source, "{G}{B}"));
    assert!(pays(&mut g, source, "{W}{U}"));
    assert!(!pays(&mut g, source, "{3}"));
    // Urza's tap likewise: its {U} or the creature's {G}, never both.
    let (mut g, source) = board(&[&URZA, &MIXED]);
    assert!(pays(&mut g, source, "{U}"));
    assert!(pays(&mut g, source, "{B}"));
    assert!(!pays(&mut g, source, "{2}"));
    // One with no {T} ability is tapped for Parents and still turns the Plains' {W} into {B}.
    let (mut g, source) = board(&[&PARENTS, &FREE, &PLAINS]);
    assert!(pays(&mut g, source, "{U}{B}"));
    assert!(!pays(&mut g, source, "{3}"));
}

/// CR 601.2g, 602.2: a permanent tapped - for its own {T} mana ability, for a Drum's or Parents' cost, by Urza's ability - may
/// then be sacrificed for its own mana ("Sacrifice this creature: Add {C}", an Eldrazi Spawn's), the mana abilities activated
/// in the order the player chooses. An Eldrazi Spawn under Cryptolith Rite makes two; a Spawn and a Drum two; Parents and two
/// Spawns three; Urza and a Spawn {U} and {C}.
#[test]
fn a_permanent_tapped_for_mana_may_then_be_sacrificed_for_mana() {
    let (mut g, source) = board(&[&SPAWN_RITE]);
    assert!(pays(&mut g, source, "{G}"));
    assert!(pays(&mut g, source, "{G}{1}"), "tapped for {{G}}, then sacrificed for {{C}}");
    assert!(!pays(&mut g, source, "{3}"));
    let (mut g, source) = board(&[&DRUM, &SPAWN]);
    assert!(pays(&mut g, source, "{W}{1}"), "the Drum taps the Spawn, then it is sacrificed");
    assert!(!pays(&mut g, source, "{3}"));
    let (mut g, source) = board(&[&DRUM, &SPAWN_RITE]);
    assert!(pays(&mut g, source, "{2}"));
    assert!(!pays(&mut g, source, "{3}"));
    let (mut g, source) = board(&[&PARENTS, &SPAWN, &SPAWN]);
    assert!(pays(&mut g, source, "{W}{2}"));
    assert!(!pays(&mut g, source, "{4}"));
    let (mut g, source) = board(&[&URZA, &SPAWN]);
    assert!(pays(&mut g, source, "{U}{1}"));
    assert!(!pays(&mut g, source, "{3}"));
}

/// CR 601.2g: the tap's mana and the sacrifice's after it each keep what their own abilities give them. A land whose {T} adds
/// {U} only for cumulative upkeep and that may be sacrificed for {B} (Rain of Filth's) pays {U}{B} of an upkeep, not of anything
/// else; a snow creature a Drum taps and that is then sacrificed for {C} pays {S} and one more, its {C} snow and the Drum's not.
#[test]
fn a_tap_and_the_sacrifice_after_it_keep_their_own_restriction_and_snow() {
    let (mut g, _) = board(&[&RESTRICTED_FILTH]);
    let a = available(&cx(&mut g), YOU);
    assert!(a.covers_for(&mana("{U}{B}"), &ManaPayment::CumulativeUpkeep), "tapped for {{U}}, then sacrificed for {{B}}");
    assert!(!a.covers_for(&mana("{U}{B}"), &ManaPayment::OTHER), "its {{U}} is for upkeep only");
    assert!(a.covers_for(&mana("{B}"), &ManaPayment::OTHER));
    assert!(!a.covers_for(&mana("{2}{B}"), &ManaPayment::CumulativeUpkeep));
    let (mut g, source) = board(&[&DRUM, &SNOW_SPAWN]);
    assert!(pays(&mut g, source, "{S}{1}"), "the Drum taps it, then it is sacrificed for snow {{C}}");
    assert!(!pays(&mut g, source, "{S}{S}"), "the Drum's mana is not snow");
    assert!(!pays(&mut g, source, "{3}"));
}

/// CR 601.2g, 701.21a: a permanent is sacrificed once - for its own mana or to Ashnod's Altar, not both - though it may be
/// tapped for mana first. An Eldrazi Spawn and the Altar make two; an Eldrazi Spawn under Cryptolith Rite and the Altar three
/// (its {T}, then the Altar's {C}{C}); an Elf and the Altar three.
#[test]
fn a_permanent_is_sacrificed_once_for_its_own_mana_or_to_an_altar() {
    let (mut g, source) = board(&[&ALTAR, &SPAWN]);
    assert!(pays(&mut g, source, "{2}"));
    assert!(!pays(&mut g, source, "{3}"), "sacrificed to the Altar and for its own {{C}} both");
    let (mut g, source) = board(&[&ALTAR, &SPAWN_RITE]);
    assert!(pays(&mut g, source, "{G}{2}"), "tapped for {{G}}, then sacrificed to the Altar");
    assert!(!pays(&mut g, source, "{4}"));
    let (mut g, source) = board(&[&ALTAR, &ELF]);
    assert!(pays(&mut g, source, "{G}{2}"));
    assert!(!pays(&mut g, source, "{4}"));
}

/// A sacrifice alone is left out only where a tap that costs nothing can come before it (`source_units`), so a permanent that
/// can't be tapped - summoning sick for its own {T} (CR 302.6), or tapped already - is still sacrificed alone; tapping it for
/// another's cost is no {T} ability of its own, so Urza's tap or a Drum's still comes first. A sacrifice is left out for
/// another only where that one makes at least the same of each type: an altar's mana of any color pays no {C}, so the
/// Spawn's own {C} stays, and its snow {C} pays {S} that Ashnod's Altar's {C}{C} doesn't.
#[test]
fn a_sacrifice_is_judged_alone_where_no_tap_can_come_before_it_and_by_the_mana_of_each_type() {
    let at = |g: &mut Game, def: &'static CardDef, f: fn(&mut Obj)| {
        let id = put(g, def);
        g.state.update_obj(id, f);
    };
    let (mut g, source) = board(&[]);
    at(&mut g, &SPAWN_RITE, |o| o.controlled_since = 5);
    assert!(pays(&mut g, source, "{1}"), "summoning sick: its sacrifice alone");
    assert!(!pays(&mut g, source, "{2}"));
    let (mut g, source) = board(&[]);
    at(&mut g, &SPAWN_RITE, |o| o.tapped = true);
    assert!(pays(&mut g, source, "{1}"), "tapped: its sacrifice alone");
    let (mut g, source) = board(&[&DRUM]);
    at(&mut g, &SPAWN, |o| o.controlled_since = 5);
    assert!(pays(&mut g, source, "{W}{1}"), "the Drum taps the sick Spawn, then it is sacrificed");
    let (mut g, source) = board(&[]);
    at(&mut g, &DRUM, |o| o.tapped = true);
    put(&mut g, &SPAWN);
    assert!(pays(&mut g, source, "{1}"), "the Drum tapped already: the Spawn's own {{C}}");
    let (mut g, source) = board(&[&URZA]);
    at(&mut g, &SPAWN_RITE, |o| o.controlled_since = 5);
    assert!(pays(&mut g, source, "{U}{1}"), "Urza taps the sick Spawn, then it is sacrificed");
    let (mut g, source) = board(&[&ANY_ALTAR, &SPAWN]);
    assert!(pays(&mut g, source, "{C}"));
    assert!(pays(&mut g, source, "{W}"));
    assert!(!pays(&mut g, source, "{C}{1}"));
    let (mut g, source) = board(&[&ALTAR, &ANY_ALTAR, &SPAWN]);
    assert!(pays(&mut g, source, "{C}{C}"));
    assert!(!pays(&mut g, source, "{W}{C}"), "one sacrifice");
    let (mut g, source) = board(&[&ALTAR, &SNOW_SPAWN]);
    assert!(pays(&mut g, source, "{S}"));
    assert!(pays(&mut g, source, "{2}"));
}

/// CR 602.2b: an ability whose cost taps and sacrifices its source ({T}, Sacrifice) needs it untapped: tapped by Urza's
/// ability first it can't be activated, and activated first there is nothing left to tap. One or the other.
#[test]
fn a_tap_and_sacrifice_ability_is_not_made_after_another_tap() {
    let (mut g, source) = board(&[&URZA, &TAP_SACRIFICE]);
    assert!(pays(&mut g, source, "{2}"), "its own {{C}}{{C}}");
    assert!(pays(&mut g, source, "{U}"));
    assert!(!pays(&mut g, source, "{U}{2}"), "Urza's {{U}} and its {{C}}{{C}} both");
}

/// CR 601.2g-h: the permanents a cost itself taps ("Tap an untapped creature you control", "tap two untapped creatures") are
/// tapped as the cost is paid, after the mana abilities: one tapped for mana, sacrificed for it or tapped to convoke can't be
/// one of them, nor the other way round - every untapped permanent one use. Two bodies and a Plains pay {2} and a creature
/// tapped with convoke (one body tapped for the cost, the other convoking), never {3}; an Elf, a body and a Plains, {2}; a Spawn
/// and a body can't pay {1} and tap two creatures, the Spawn sacrificed for its {C} gone before the cost taps it.
#[test]
fn the_permanents_a_cost_taps_are_kept_for_it_out_of_its_mana() {
    let one = Cost::tap_untapped(1, creature);
    let two = Cost::tap_untapped(2, creature);
    let covers = |defs: &[&'static CardDef], cost: &Cost, mana_cost: &str, convoke: bool| {
        let (mut g, source) = board(defs);
        crate::mana::available::claimed_covers(&cx(&mut g), YOU, source, cost, &mana(mana_cost), convoke)
    };
    assert!(covers(&[&BODY, &BODY, &PLAINS], &one, "{2}", true));
    assert!(!covers(&[&BODY, &BODY, &PLAINS], &one, "{3}", true), "a body tapped for the cost and to convoke both");
    assert!(covers(&[&BODY, &BODY, &BODY, &PLAINS], &one, "{3}", true));
    assert!(!covers(&[&BODY, &BODY, &BODY, &PLAINS], &one, "{4}", true));
    assert!(covers(&[&ELF, &BODY, &PLAINS], &one, "{2}", false));
    assert!(!covers(&[&ELF, &BODY, &PLAINS], &one, "{3}", false), "the Elf tapped for {{G}} and for the cost both");
    assert!(covers(&[&ELF, &ELF], &one, "{G}", false));
    assert!(!covers(&[&ELF, &ELF], &one, "{G}{G}", false));
    assert!(covers(&[&SPAWN, &BODY, &BODY], &two, "{1}", false), "the Spawn's {{C}}, two bodies tapped");
    assert!(!covers(&[&SPAWN, &BODY], &two, "{1}", false), "the Spawn sacrificed for {{C}} can't be tapped for the cost");
}

/// Whether `yes` can each be paid on a board of `defs` and `no` can't.
fn judged(defs: &[&'static CardDef], yes: &[&str], no: &[&str]) {
    let (mut g, source) = board(defs);
    for cost in yes {
        assert!(pays(&mut g, source, cost), "{cost} can be paid");
    }
    for cost in no {
        assert!(!pays(&mut g, source, cost), "{cost} can't be paid");
    }
}

/// CR 601.2g, 701.21a: altars share the creatures and artifacts they sacrifice, each sacrificed once, tapped for its own mana
/// first where it may be - worked out by hand. Five bodies and Ashnod's Altar: ten. Four Elves: {G} then {C}{C} each, twelve.
/// Ashnod's and Phyrexian Altars and three bodies: six, or {W}{U}{B}, never seven. Krark-Clan Ironworks and a Mox: the Mox's
/// {G}, then it and the Ironworks itself sacrificed, five. The Ironworks and a Treasure: the Treasure's {T}, Sacrifice or the
/// Ironworks' sacrifice of it, not both, four. Two Eldrazi Spawns under Cryptolith Rite, a Spawn, a Birds and a body with the
/// Altar: thirteen, two {G} of it. The two altars and two Birds: {W}{U}{B}{R} or six. Parents, the Altar and two bodies: Parents'
/// one, then all three sacrificed, seven.
#[test]
fn altars_share_what_they_sacrifice_with_every_other_use_of_it() {
    judged(&[&ALTAR, &BODY, &BODY, &BODY, &BODY, &BODY], &["{10}"], &["{11}"]);
    judged(&[&ALTAR, &ELF, &ELF, &ELF, &ELF], &["{12}", "{G}{G}{G}{G}{8}"], &["{13}"]);
    judged(&[&ALTAR, &ANY_ALTAR, &BODY, &BODY, &BODY], &["{6}", "{W}{U}{B}", "{W}{U}{2}"], &["{7}", "{W}{U}{3}", "{W}{U}{B}{1}"]);
    judged(&[&IRONWORKS, &MOX], &["{5}", "{G}{4}"], &["{6}"]);
    judged(&[&IRONWORKS, &TREASURE], &["{4}"], &["{5}"]);
    judged(&[&ALTAR, &SPAWN_RITE, &SPAWN_RITE, &SPAWN, &ANY_ELF, &BODY], &["{G}{G}{W}{10}"], &["{G}{G}{W}{11}", "{G}{G}{G}{W}{9}"]);
    judged(&[&ALTAR, &ANY_ALTAR, &ANY_ELF, &ANY_ELF], &["{W}{U}{B}{R}", "{6}", "{W}{U}{4}", "{W}{U}{B}{2}"], &["{W}{U}{B}{R}{1}", "{7}", "{W}{U}{B}{3}"]);
    judged(&[&PARENTS, &ALTAR, &BODY, &BODY], &["{W}{6}"], &["{8}"]);
}

/// The search stays within its budget (`SEARCH_BUDGET`) on large boards of these: altars and Parents with a dozen or more
/// creatures of every kind, each judged for twelve costs, none answered by a guess - a tap that a free sacrifice may follow
/// kept only with it, the pair dominating it (`source_units`).
#[test]
fn large_boards_of_taps_and_sacrifices_are_judged_without_a_guess() {
    use crate::mana::available::attack_total_payable;
    let costs = ["{1}", "{5}", "{G}{G}{W}", "{W}{U}{B}{R}{G}", "{10}", "{G}{G}{G}{G}{G}{G}{W}{U}", "{15}", "{20}", "{25}", "{30}", "{40}", "{W}{W}{W}{W}{W}{W}{U}{U}{U}{U}"];
    let boards: [(&[&'static CardDef], usize); 6] = [
        (&[&ALTAR], 12),
        (&[&ALTAR], 20),
        (&[&ALTAR, &ANY_ALTAR], 12),
        (&[&ALTAR, &PARENTS], 12),
        (&[&ALTAR, &ANY_ALTAR, &PARENTS], 16),
        (&[&PARENTS], 16),
    ];
    let mut guessed = Vec::new();
    for (head, n) in boards {
        let kinds: [&'static CardDef; 5] = [&ELF, &ANY_ELF, &SPAWN, &SPAWN_RITE, &BODY];
        let mut defs: Vec<&'static CardDef> = head.to_vec();
        defs.extend((0..n).map(|i| kinds[i % 5]));
        defs.push(&PLAINS);
        let (mut g, _) = board(&defs);
        let started = std::time::Instant::now();
        let a = available(&cx(&mut g), YOU);
        let built = started.elapsed();
        let started = std::time::Instant::now();
        let guesses = costs.iter().filter(|cost| attack_total_payable(&cx(&mut g), &a, YOU, &mana(cost), false).is_none()).count();
        eprintln!("{} heads, {n} creatures: available {built:?}, {:?} per judgment, {guesses} guesses", head.len(), started.elapsed() / costs.len() as u32);
        if guesses > 0 {
            guessed.push((head.len(), n, guesses));
        }
    }
    assert!(guessed.is_empty(), "boards judged with guesses (heads, creatures, guesses): {guessed:?}");
}

/// The permanents a cost taps for another object (Sephara's fliers, "Tap an untapped creature you control") may have come
/// under their controller's control this turn: that tap is no {T} ability of theirs (CR 302.6). A creature whose mana ability
/// doesn't tap it (Foraging Wickermaw's "{1}: Add ...") is tapped for the cost and still makes its mana. Four creatures cast
/// this turn and a Plains pay {W} and tap four; one with "{1}: Add {B}" tapped for the cost turns the Plains' {W} into {B}.
#[test]
fn a_cost_taps_creatures_cast_this_turn_and_one_whose_mana_does_not_tap_it() {
    let (mut g, source) = board(&[&PLAINS]);
    for _ in 0..4 {
        let id = put(&mut g, &BODY);
        g.state.update_obj(id, |o| o.controlled_since = 5);
    }
    assert!(crate::mana::available::claimed_covers(&cx(&mut g), YOU, source, &Cost::tap_untapped(4, creature), &mana("{W}"), false));
    let (mut g, source) = board(&[&FREE, &PLAINS]);
    assert!(crate::mana::available::claimed_covers(&cx(&mut g), YOU, source, &Cost::tap_untapped(1, creature), &mana("{B}"), false));
    assert!(!crate::mana::available::claimed_covers(&cx(&mut g), YOU, source, &Cost::tap_untapped(1, creature), &mana("{B}{1}"), false));
}
