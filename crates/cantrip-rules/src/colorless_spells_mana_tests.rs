//! Mana spendable only on colorless spells (CR 106.6, 105.2c, 202.2; Shrine of the Forsaken Gods's "Spend this mana only to
//! cast colorless spells"), over test cards: the spell's colors are its colors as it is on the stack - the layers', a devoid
//! spell's none, an effect's color counted - whatever its card types and subtypes; and the advice whether a card in the hand
//! could be cast works those colors out whenever such mana is at hand, so a colored spell is never taken for a colorless
//! one. It pays for no ability, even one of a colorless source.

use crate::{Game, Setup};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);
const SHRINE_MANA: ManaRestriction = ManaRestriction::COLORLESS_SPELLS;

static FILLER: CardDef = CardDef { name: "Colorless Spells Test Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

/// "{T}: Add {C}{C}. Spend this mana only to cast colorless spells."
static SHRINE: CardDef = CardDef {
    name: "Colorless Spells Test Shrine",
    has_cost: false,
    types: TypeSet::of(&[CardType::Land]),
    abilities: &[mana_ability(TAP, add_n(Mana::C, 2).only_for(SHRINE_MANA), "{T}: Add {C}{C}. Spend this mana only to cast colorless spells.")],
    ..CardDef::BLANK
};

fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

/// A colorless artifact for {2} with "{2}: Nothing happens."
static TRINKET: CardDef = CardDef {
    name: "Colorless Spells Test Trinket",
    cost: mana("{2}"),
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(cost("{2}"), nothing, "{2}: Nothing happens.")],
    ..CardDef::BLANK
};

/// The same artifact with a blue color indicator (CR 204, 202.2e): colored, though its mana cost is {2}.
static BLUE_TRINKET: CardDef = CardDef { name: "Colorless Spells Test Blue Trinket", colors: Some(ColorSet::of(Color::Blue)), ..TRINKET };

/// A colorless Eldrazi creature for {2}: any colorless spell, of any type and subtype.
static ELDRAZI: CardDef = CardDef {
    name: "Colorless Spells Test Eldrazi",
    cost: mana("{2}"),
    types: TypeSet::of(&[CardType::Creature]),
    subtypes: SubtypeSet::of(&[Subtype::Eldrazi]),
    power: Some(2),
    toughness: Some(2),
    ..CardDef::BLANK
};

/// An Eldrazi for {2}{G} with devoid (CR 702.114a): colorless though its mana cost has {G}.
static DEVOID_ELDRAZI: CardDef = CardDef { name: "Colorless Spells Test Devoid Eldrazi", cost: mana("{2}{G}"), colors: Some(ColorSet::NONE), ..ELDRAZI };

/// A colorless artifact creature for {2} with "Prototype {1}{U} - 1/1" (Arcane Proxy's kind): cast prototyped it is blue, the
/// color of its prototype's mana cost (CR 719.3b).
static PROXY: CardDef = CardDef {
    name: "Colorless Spells Test Proxy",
    cost: mana("{2}"),
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    text: "Prototype {1}{U} \u{2014} 1/1",
    prototype: Some(Prototype { cost: mana("{1}{U}"), power: 1, toughness: 1, text: "Prototype {1}{U} \u{2014} 1/1" }),
    ..CardDef::BLANK
};

/// Adventures (CR 716.2): a sorcery for {2}, colorless, and one for {1}{U}, blue.
static COLORLESS_RAID: CardDef = CardDef {
    name: "Colorless Spells Test Colorless Raid",
    cost: mana("{2}"),
    types: TypeSet::of(&[CardType::Sorcery]),
    subtypes: SubtypeSet::of(&[Subtype::Adventure]),
    ..CardDef::BLANK
};
static BLUE_RAID: CardDef = CardDef { name: "Colorless Spells Test Blue Raid", cost: mana("{1}{U}"), ..COLORLESS_RAID };
/// A blue creature card for {1}{U} with the colorless Adventure, and a colorless one for {2} with the blue Adventure.
static BLUE_RAIDER: CardDef = CardDef {
    name: "Colorless Spells Test Blue Raider",
    cost: mana("{1}{U}"),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    adventure: Some(&COLORLESS_RAID),
    ..CardDef::BLANK
};
static COLORLESS_RAIDER: CardDef = CardDef { name: "Colorless Spells Test Colorless Raider", cost: mana("{2}"), adventure: Some(&BLUE_RAID), ..BLUE_RAIDER };

/// A split card (CR 709) of a colorless sorcery for {2} and a blue one for {1}{U}: blue in the hand (CR 709.4), each half
/// its own color on the stack (CR 709.3).
static COLORLESS_HALF: CardDef = CardDef { name: "Colorless Spells Test Colorless Half", cost: mana("{2}"), types: TypeSet::of(&[CardType::Sorcery]), ..CardDef::BLANK };
static BLUE_HALF: CardDef = CardDef { name: "Colorless Spells Test Blue Half", cost: mana("{1}{U}"), ..COLORLESS_HALF };
static SPLIT: CardDef = CardDef {
    name: "Colorless Spells Test Colorless Half // Colorless Spells Test Blue Half",
    cost: mana("{3}{U}"),
    types: TypeSet::of(&[CardType::Sorcery]),
    split: Some((&COLORLESS_HALF, &BLUE_HALF)),
    ..CardDef::BLANK
};

/// Modal double-faced cards (CR 712.8b): a blue creature for {1}{U} whose back face is a colorless artifact for {2}, and
/// one the other way round.
static COLORLESS_BACK: CardDef = CardDef { name: "Colorless Spells Test Colorless Back", cost: mana("{2}"), types: TypeSet::of(&[CardType::Artifact]), ..CardDef::BLANK };
static BLUE_BACK: CardDef = CardDef {
    name: "Colorless Spells Test Blue Back",
    cost: mana("{1}{U}"),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..CardDef::BLANK
};
static BLUE_FRONT: CardDef = CardDef { name: "Colorless Spells Test Blue Front", back: Some(&COLORLESS_BACK), ..BLUE_BACK };
static COLORLESS_FRONT: CardDef = CardDef { name: "Colorless Spells Test Colorless Front", back: Some(&BLUE_BACK), ..COLORLESS_BACK };

fn everything(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, _: &Chars) -> bool {
    true
}

fn green_too(_: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    chars.colors = chars.colors.with(Color::Green);
}

fn no_color(_: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    chars.colors = ColorSet::NONE;
}

/// "All cards that aren't on the battlefield, spells, and permanents are green in addition to their other colors."
/// (Painter's Servant's kind, CR 105.3, 613.1e.)
static PAINTER: CardDef = CardDef {
    name: "Colorless Spells Test Painter",
    has_cost: false,
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::Color, everything, green_too, "Everything is green in addition to its other colors.").everywhere()],
    ..CardDef::BLANK
};

/// "All cards that aren't on the battlefield, spells, and permanents are colorless." (Mycosynth Lattice's kind.)
static BLEACH: CardDef = CardDef {
    name: "Colorless Spells Test Bleach",
    has_cost: false,
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::Color, everything, no_color, "Everything is colorless.").everywhere()],
    ..CardDef::BLANK
};

fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([
        &FILLER,
        &SHRINE,
        &TRINKET,
        &BLUE_TRINKET,
        &ELDRAZI,
        &DEVOID_ELDRAZI,
        &PAINTER,
        &BLEACH,
        &PROXY,
        &COLORLESS_RAID,
        &BLUE_RAID,
        &BLUE_RAIDER,
        &COLORLESS_RAIDER,
        &COLORLESS_HALF,
        &BLUE_HALF,
        &SPLIT,
        &COLORLESS_BACK,
        &BLUE_BACK,
        &BLUE_FRONT,
        &COLORLESS_FRONT,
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
    g
}

fn put(g: &mut Game, def: &'static CardDef, zone: Zone) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), YOU, zone));
    g.state.zone_push(zone, id);
    g.state.see_statics();
    id
}

/// {C}{C} under `restriction` in the pool, and `also` ordinary mana beside it.
fn float(g: &mut Game, restriction: ManaRestriction, also: &[Mana]) {
    let source = g.state.zone(Zone::library(YOU))[0];
    g.state.add_mana(YOU, Mana::C, 2, source, Some(restriction), ManaLasts::Step, false);
    for &kind in also {
        g.state.add_mana(YOU, kind, 1, source, None, ManaLasts::Step, false);
    }
}

fn next(g: &mut Game) -> Request {
    g.run();
    g.pending().cloned().expect("a question")
}

fn offered(g: &mut Game, kind: ActionKind, source: ObjectId) -> Option<ActionOption> {
    match next(g).kind {
        RequestKind::Priority { options } => options.into_iter().find(|o| o.looks.worth_trying() && o.kind == kind && o.source == Some(source)),
        other => panic!("expected priority, got {other:?}"),
    }
}

/// Whether `def` in the hand is offered to be cast with {C}{C} under `restriction` (and `also`), with `static_def` on the
/// battlefield.
fn castable_with(restriction: ManaRestriction, def: &'static CardDef, also: &[Mana], static_def: Option<&'static CardDef>) -> bool {
    let mut g = game();
    let card = put(&mut g, def, Zone::hand(YOU));
    if let Some(s) = static_def {
        put(&mut g, s, Zone::BATTLEFIELD);
    }
    float(&mut g, restriction, also);
    offered(&mut g, ActionKind::CastSpell, card).is_some()
}

fn castable(def: &'static CardDef, also: &[Mana], static_def: Option<&'static CardDef>) -> bool {
    castable_with(SHRINE_MANA, def, also, static_def)
}

/// Whether the spell `def` on the stack, being cast, could be paid {2} for with the shrine's mana: what the payment itself
/// judges (CR 601.2g-h), the spell's colors as it is on the stack.
fn payable_on_the_stack(def: &'static CardDef, static_def: Option<&'static CardDef>) -> bool {
    let mut g = game();
    let spell = put(&mut g, def, Zone::STACK);
    if let Some(s) = static_def {
        put(&mut g, s, Zone::BATTLEFIELD);
    }
    float(&mut g, SHRINE_MANA, &[]);
    let cx = crate::Cx { g: &mut g, frame: 0, cursor: 0, mana_source: None, entering: None, lineage: vec![], damage: None, asked_at: None, doer: None, producing: None, reached: None };
    crate::mana::available::can_afford(&cx, YOU, spell, &mana("{2}"))
}

/// CR 106.6, 105.2c: a colorless artifact spell is cast with the mana, and the mana is spent on it.
#[test]
fn a_colorless_spell_is_cast_with_it() {
    let mut g = game();
    let card = put(&mut g, &TRINKET, Zone::hand(YOU));
    float(&mut g, SHRINE_MANA, &[]);
    let option = offered(&mut g, ActionKind::CastSpell, card).expect("the mana casts a colorless artifact");
    let r = next(&mut g);
    g.answer(r.id, r.player, Answer::Act(Action::of(&option))).expect("a legal answer");
    loop {
        let r = next(&mut g);
        let RequestKind::PayCosts { options, .. } = &r.kind else { break };
        let pay = options.iter().find(|o| matches!(o.kind, ActionKind::ConfirmCasting | ActionKind::AssignMana)).expect("the pool pays").clone();
        g.answer(r.id, r.player, Answer::Act(Action::of(&pay))).expect("a legal answer");
    }
    let spell = g.state.stack.last().expect("the spell").object;
    assert_eq!(g.state.obj(spell).card, g.cards.id_of(&TRINKET));
    assert_eq!(g.state.restricted_of(YOU).map(|(_, pool)| pool.total()).sum::<u32>(), 0, "the mana is spent");
    assert!(payable_on_the_stack(&TRINKET, None));
}

/// CR 105.2c: any colorless spell, whatever its card types and subtypes - a colorless Eldrazi creature as well as an
/// artifact.
#[test]
fn a_colorless_creature_spell_is_too() {
    assert!(castable(&ELDRAZI, &[], None));
    assert!(payable_on_the_stack(&ELDRAZI, None));
}

/// CR 105.2, 202.2e: a colored artifact is no colorless spell, so with nothing else it is neither offered nor paid for - the
/// advice works its color out, never taking an unread color for none.
#[test]
fn a_colored_artifact_spell_is_not() {
    assert!(!castable(&BLUE_TRINKET, &[], None));
    assert!(!payable_on_the_stack(&BLUE_TRINKET, None));
}

/// CR 702.114a: a devoid spell is colorless though its mana cost has {G}: the {G} is ordinary mana's, the {2} the shrine's.
#[test]
fn a_devoid_spell_is_colorless() {
    assert!(castable(&DEVOID_ELDRAZI, &[Mana::G], None));
}

/// CR 105.3, 613.1e: an effect that changes a spell's color changes what the mana pays for - a colorless artifact made green
/// is not paid for, a blue one made colorless is.
#[test]
fn a_spell_whose_color_an_effect_changed_is_judged_by_its_color_then() {
    assert!(!castable(&TRINKET, &[], Some(&PAINTER)));
    assert!(!payable_on_the_stack(&TRINKET, Some(&PAINTER)));
    assert!(castable(&BLUE_TRINKET, &[], Some(&BLEACH)));
    assert!(payable_on_the_stack(&BLUE_TRINKET, Some(&BLEACH)));
}

/// CR 719.3a-b, 105.2c: the advice judges the spell the way of casting makes the card, not the card in the hand - a colorless
/// prototype card is offered cast for its {2} with the mana, and not prototyped, a blue spell whose {1} only the mana could
/// pay beside the {U}.
#[test]
fn a_prototyped_spell_is_judged_by_its_prototypes_color() {
    let mut g = game();
    let card = put(&mut g, &PROXY, Zone::hand(YOU));
    float(&mut g, SHRINE_MANA, &[Mana::U]);
    let RequestKind::Priority { options } = next(&mut g).kind else { panic!("expected priority") };
    let cast = |way| options.iter().any(|o| o.looks.worth_trying() && o.kind == ActionKind::CastSpell && o.source == Some(card) && o.index == way && o.paid_by.is_none());
    assert!(cast(0), "cast for its {{2}}, a colorless spell");
    assert!(!cast(WAY_PROTOTYPE), "prototyped, a blue spell");
}

/// The ways `def` in the hand is offered to be cast, paid for with {C}{C} under `restriction` and an ordinary {U}.
fn ways_offered(restriction: ManaRestriction, def: &'static CardDef) -> Vec<u8> {
    let mut g = game();
    let card = put(&mut g, def, Zone::hand(YOU));
    float(&mut g, restriction, &[Mana::U]);
    let RequestKind::Priority { options } = next(&mut g).kind else { panic!("expected priority") };
    options.iter().filter(|o| o.looks.worth_trying() && o.kind == ActionKind::CastSpell && o.source == Some(card) && o.paid_by.is_none()).map(|o| o.index).collect()
}

/// CR 716.3, 709.3, 712.8b, 105.2c: a card cast as one of its faces - an Adventure, a half of a split card, the back face of
/// a modal double-faced card - is judged by that face's colors, never the card's: the colorless face is offered with the
/// mana, the blue one (whose {1} only the mana could pay beside the {U}) is not, whichever face the card is in the hand.
/// So with the shrine's mana alone, and in a union, and with mana limited by subtype beside it.
#[test]
fn a_face_is_judged_by_its_own_color() {
    const COLORLESS_SPELLS_OR_ABILITIES: ManaRestriction = ManaRestriction::AnyOf(&[ManaRestriction::COLORLESS_SPELLS, ManaRestriction::ABILITIES]);
    for restriction in [SHRINE_MANA, COLORLESS_SPELLS_OR_ABILITIES] {
        assert_eq!(ways_offered(restriction, &BLUE_RAIDER), vec![WAY_ADVENTURE], "the colorless Adventure, not the blue creature");
        assert_eq!(ways_offered(restriction, &COLORLESS_RAIDER), vec![0], "the colorless creature, not the blue Adventure");
        assert_eq!(ways_offered(restriction, &SPLIT), vec![WAY_SPLIT_LEFT], "the colorless half, not the blue one");
        assert_eq!(ways_offered(restriction, &BLUE_FRONT), vec![WAY_BACK_FACE], "the colorless back face, not the blue front");
        assert_eq!(ways_offered(restriction, &COLORLESS_FRONT), vec![0], "the colorless front, not the blue back face");
    }
    // Mana limited by subtype beside it (Cavern of Souls's) leaves the colors worked out for the shrine's.
    let mut g = game();
    let card = put(&mut g, &BLUE_RAIDER, Zone::hand(YOU));
    let source = g.state.zone(Zone::library(YOU))[0];
    g.state.add_mana(YOU, Mana::C, 1, source, Some(ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Eldrazi))), ManaLasts::Step, false);
    float(&mut g, SHRINE_MANA, &[Mana::U]);
    let RequestKind::Priority { options } = next(&mut g).kind else { panic!("expected priority") };
    let ways: Vec<u8> = options.iter().filter(|o| o.looks.worth_trying() && o.kind == ActionKind::CastSpell && o.source == Some(card) && o.paid_by.is_none()).map(|o| o.index).collect();
    assert_eq!(ways, vec![WAY_ADVENTURE]);
}

/// CR 106.6, 602.2b: the mana pays for no ability, even one of a colorless artifact.
#[test]
fn it_pays_for_no_ability() {
    let mut g = game();
    let permanent = put(&mut g, &TRINKET, Zone::BATTLEFIELD);
    float(&mut g, SHRINE_MANA, &[]);
    assert!(offered(&mut g, ActionKind::ActivateAbility, permanent).is_none());
}

/// The mana the shrine would add counts toward what can be cast, with its restriction: a colorless artifact is offered with
/// the shrine untapped, a colored one is not.
#[test]
fn the_shrines_mana_ability_offers_only_what_its_mana_pays_for() {
    for (def, offers) in [(&TRINKET, true), (&BLUE_TRINKET, false), (&ELDRAZI, true)] {
        let mut g = game();
        put(&mut g, &SHRINE, Zone::BATTLEFIELD);
        let card = put(&mut g, def, Zone::hand(YOU));
        assert_eq!(offered(&mut g, ActionKind::CastSpell, card).is_some(), offers, "{}", def.name);
    }
}

/// CR 106.6: as a part of a union ("a colorless spell or ... an ability", Sage of the Unknowable's), the colors are worked
/// out as well: a colored spell is not offered, a colorless one is, and an ability is.
#[test]
fn as_a_part_of_a_union_its_colors_are_read_too() {
    const COLORLESS_SPELLS_OR_ABILITIES: ManaRestriction = ManaRestriction::AnyOf(&[ManaRestriction::COLORLESS_SPELLS, ManaRestriction::ABILITIES]);
    assert!(!castable_with(COLORLESS_SPELLS_OR_ABILITIES, &BLUE_TRINKET, &[], None));
    assert!(castable_with(COLORLESS_SPELLS_OR_ABILITIES, &TRINKET, &[], None));
    let mut g = game();
    let permanent = put(&mut g, &BLUE_TRINKET, Zone::BATTLEFIELD);
    float(&mut g, COLORLESS_SPELLS_OR_ABILITIES, &[]);
    assert!(offered(&mut g, ActionKind::ActivateAbility, permanent).is_some());
}
