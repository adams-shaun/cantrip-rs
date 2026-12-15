//! Mana spendable only on colorless spells of a subtype or abilities of colorless permanents of it (CR 106.6, 105.2c,
//! 109.2; Eldrazi Temple's "Spend this mana only to cast colorless Eldrazi spells or activate abilities of colorless
//! Eldrazi"), over test cards: the spell's colors are its colors as it is on the stack, and an ability's source's its colors
//! as the ability is activated - the layers', an effect's color counted - never its printed ones.

use crate::{Game, Setup};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);
const TEMPLE_MANA: ManaRestriction = ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Eldrazi).colorless().or_abilities_of_permanents());

static FILLER: CardDef = CardDef { name: "Colorless Mana Test Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

/// "{T}: Add {C}{C}. Spend this mana only to cast colorless Eldrazi spells or activate abilities of colorless Eldrazi."
static TEMPLE: CardDef = CardDef {
    name: "Colorless Mana Test Temple",
    has_cost: false,
    types: TypeSet::of(&[CardType::Land]),
    abilities: &[mana_ability(TAP, add_n(Mana::C, 2).only_for(TEMPLE_MANA), "{T}: Add {C}{C}. Spend this mana only to cast colorless Eldrazi spells or activate abilities of colorless Eldrazi.")],
    ..CardDef::BLANK
};

fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

/// A colorless Eldrazi 2/2 for {2} with "{2}: Nothing happens."
static ELDRAZI: CardDef = CardDef {
    name: "Colorless Mana Test Eldrazi",
    cost: mana("{2}"),
    types: TypeSet::of(&[CardType::Creature]),
    subtypes: SubtypeSet::of(&[Subtype::Eldrazi]),
    power: Some(2),
    toughness: Some(2),
    abilities: &[ability(cost("{2}"), nothing, "{2}: Nothing happens.")],
    ..CardDef::BLANK
};

/// The same Eldrazi with a green color indicator (CR 204): colored, whatever its mana cost.
static GREEN_ELDRAZI: CardDef = CardDef { name: "Colorless Mana Test Green Eldrazi", colors: Some(ColorSet::of(Color::Green)), ..ELDRAZI };

/// An Eldrazi for {1}{G} with devoid (CR 702.114a): colorless though its mana cost has {G}.
static DEVOID_ELDRAZI: CardDef = CardDef { name: "Colorless Mana Test Devoid Eldrazi", cost: mana("{1}{G}"), colors: Some(ColorSet::NONE), ..ELDRAZI };

/// A colorless creature with changeling (CR 702.73a): every creature type, an Eldrazi among them.
static CHANGELING: CardDef = CardDef {
    name: "Colorless Mana Test Changeling",
    subtypes: SubtypeSet::NONE,
    keywords: Keywords::of(&[Keyword::Changeling]),
    ..ELDRAZI
};

/// The same changeling, green.
static GREEN_CHANGELING: CardDef = CardDef { name: "Colorless Mana Test Green Changeling", colors: Some(ColorSet::of(Color::Green)), ..CHANGELING };

/// A colorless artifact creature that is no Eldrazi.
static CONSTRUCT: CardDef = CardDef {
    name: "Colorless Mana Test Construct",
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    subtypes: SubtypeSet::of(&[Subtype::Construct]),
    ..ELDRAZI
};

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
    name: "Colorless Mana Test Painter",
    has_cost: false,
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::Color, everything, green_too, "Everything is green in addition to its other colors.").everywhere()],
    ..CardDef::BLANK
};

/// "All cards that aren't on the battlefield, spells, and permanents are colorless." (Mycosynth Lattice's kind.)
static BLEACH: CardDef = CardDef {
    name: "Colorless Mana Test Bleach",
    has_cost: false,
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::Color, everything, no_color, "Everything is colorless.").everywhere()],
    ..CardDef::BLANK
};

fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([
        &FILLER,
        &TEMPLE,
        &ELDRAZI,
        &GREEN_ELDRAZI,
        &DEVOID_ELDRAZI,
        &CHANGELING,
        &GREEN_CHANGELING,
        &CONSTRUCT,
        &PAINTER,
        &BLEACH,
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

/// {C}{C} of the temple's in the pool, and `also` ordinary mana beside it.
fn float(g: &mut Game, also: &[Mana]) {
    let source = g.state.zone(Zone::library(YOU))[0];
    g.state.add_mana(YOU, Mana::C, 2, source, Some(TEMPLE_MANA), ManaLasts::Step, false);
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
        RequestKind::Priority { options } => options.into_iter().find(|o| crate::actions::looks(g, YOU, o) && o.kind == kind && o.source == Some(source)),
        other => panic!("expected priority, got {other:?}"),
    }
}

/// Whether `def` in the hand is offered to be cast with the temple's mana (and `also`), with `static_def` on the
/// battlefield.
fn castable(def: &'static CardDef, also: &[Mana], static_def: Option<&'static CardDef>) -> bool {
    let mut g = game();
    let card = put(&mut g, def, Zone::hand(YOU));
    if let Some(s) = static_def {
        put(&mut g, s, Zone::BATTLEFIELD);
    }
    float(&mut g, also);
    offered(&mut g, ActionKind::CastSpell, card).is_some()
}

/// Whether the ability of `def` on the battlefield is offered with the temple's mana, with `static_def` on the battlefield.
fn activatable(def: &'static CardDef, static_def: Option<&'static CardDef>) -> bool {
    let mut g = game();
    let permanent = put(&mut g, def, Zone::BATTLEFIELD);
    if let Some(s) = static_def {
        put(&mut g, s, Zone::BATTLEFIELD);
    }
    float(&mut g, &[]);
    offered(&mut g, ActionKind::ActivateAbility, permanent).is_some()
}

/// Whether the spell `def` on the stack, being cast, could be paid {2} for with the temple's mana: what the payment
/// itself judges (CR 601.2g-h), the spell's colors as it is on the stack.
fn payable_on_the_stack(def: &'static CardDef, static_def: Option<&'static CardDef>) -> bool {
    let mut g = game();
    let spell = put(&mut g, def, Zone::STACK);
    if let Some(s) = static_def {
        put(&mut g, s, Zone::BATTLEFIELD);
    }
    float(&mut g, &[]);
    let cx = crate::Cx { g: &mut g, frame: 0, cursor: 0, mana_source: None, entering: None, lineage: vec![], damage: None, asked_at: None, doer: None, producing: None, reached: None };
    crate::mana::available::can_afford(&cx, YOU, spell, &mana("{2}"))
}

/// CR 106.6, 105.2c: a colorless Eldrazi spell is cast with the mana, and the mana is spent on it.
#[test]
fn a_colorless_eldrazi_spell_is_cast_with_it() {
    let mut g = game();
    let card = put(&mut g, &ELDRAZI, Zone::hand(YOU));
    float(&mut g, &[]);
    let option = offered(&mut g, ActionKind::CastSpell, card).expect("the mana casts a colorless Eldrazi");
    let r = next(&mut g);
    g.answer(r.id, r.player, Answer::Act(Action::of(&option))).expect("a legal answer");
    loop {
        let r = next(&mut g);
        let RequestKind::PayCosts { options, .. } = &r.kind else { break };
        let pay = options.iter().find(|o| matches!(o.kind, ActionKind::ConfirmCasting | ActionKind::AssignMana)).expect("the pool pays").clone();
        g.answer(r.id, r.player, Answer::Act(Action::of(&pay))).expect("a legal answer");
    }
    let spell = g.state.stack.last().expect("the spell").object;
    assert_eq!(g.state.obj(spell).card, g.cards.id_of(&ELDRAZI));
    assert_eq!(g.state.restricted_of(YOU).map(|(_, pool)| pool.total()).sum::<u32>(), 0, "the mana is spent");
    assert!(payable_on_the_stack(&ELDRAZI, None));
}

/// CR 105.2, 202.2e: a colored Eldrazi is no colorless Eldrazi spell, so with nothing else it is not offered, nor paid for.
#[test]
fn a_colored_eldrazi_spell_is_not() {
    assert!(!castable(&GREEN_ELDRAZI, &[], None));
    assert!(!payable_on_the_stack(&GREEN_ELDRAZI, None));
}

/// CR 205.3: a colorless spell that is no Eldrazi is not paid for.
#[test]
fn a_colorless_spell_that_is_no_eldrazi_is_not() {
    assert!(!castable(&CONSTRUCT, &[], None));
    assert!(!payable_on_the_stack(&CONSTRUCT, None));
}

/// CR 702.114a: a devoid Eldrazi is colorless though its mana cost has {G}: the {G} is ordinary mana's, the {1} the
/// temple's.
#[test]
fn a_devoid_eldrazi_spell_is_colorless() {
    assert!(castable(&DEVOID_ELDRAZI, &[Mana::G], None));
}

/// CR 702.73a: a changeling is an Eldrazi spell - colorless, the mana pays for it; colored, it does not (the ruling of Eye
/// of Ugin: a changeling is an Eldrazi, and a colorless one is a colorless Eldrazi).
#[test]
fn a_changeling_is_an_eldrazi_spell_and_its_color_decides() {
    assert!(castable(&CHANGELING, &[], None));
    assert!(payable_on_the_stack(&CHANGELING, None));
    assert!(!castable(&GREEN_CHANGELING, &[], None));
    assert!(!payable_on_the_stack(&GREEN_CHANGELING, None));
}

/// CR 105.3, 613.1e: an effect that changes a spell's color changes what the mana pays for - a colorless Eldrazi made
/// green is not paid for, a green one made colorless is (the ruling of Eye of Ugin: an Eldrazi Mycosynth Lattice made
/// colorless).
#[test]
fn a_spell_whose_color_an_effect_changed_is_judged_by_its_color_then() {
    assert!(!castable(&ELDRAZI, &[], Some(&PAINTER)));
    assert!(!payable_on_the_stack(&ELDRAZI, Some(&PAINTER)));
    assert!(castable(&GREEN_ELDRAZI, &[], Some(&BLEACH)));
    assert!(payable_on_the_stack(&GREEN_ELDRAZI, Some(&BLEACH)));
}

/// CR 106.6, 109.2, 602.2b: an ability of a colorless Eldrazi permanent is paid for; of a colored one, of one an effect made
/// colored, or of a colorless permanent that is no Eldrazi, it is not; of a colored one an effect made colorless, it is.
#[test]
fn abilities_of_colorless_eldrazi_permanents() {
    assert!(activatable(&ELDRAZI, None));
    assert!(!activatable(&GREEN_ELDRAZI, None));
    assert!(!activatable(&CONSTRUCT, None));
    assert!(!activatable(&ELDRAZI, Some(&PAINTER)));
    assert!(activatable(&GREEN_ELDRAZI, Some(&BLEACH)));
}

/// The mana the temple would add counts toward what can be cast, with its restriction: a colorless Eldrazi is offered with
/// the temple untapped, a colored one is not.
#[test]
fn the_temples_mana_ability_offers_only_what_its_mana_pays_for() {
    for (def, offers) in [(&ELDRAZI, true), (&GREEN_ELDRAZI, false), (&CONSTRUCT, false)] {
        let mut g = game();
        put(&mut g, &TEMPLE, Zone::BATTLEFIELD);
        let card = put(&mut g, def, Zone::hand(YOU));
        assert_eq!(offered(&mut g, ActionKind::CastSpell, card).is_some(), offers, "{}", def.name);
    }
}
