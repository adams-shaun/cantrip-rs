//! A static ability that makes sources colorless as sources of damage without making them colorless (CR 609.7, 702.16e,
//! `CardDef::colorless_damage_sources`): Ghostly Flame's "Black and/or red permanents and spells are colorless sources of
//! damage", and its rulings. What asks about a source of damage - protection's prevention (CR 702.16e), "a red source" of a
//! prevention shield as it is chosen and rechecked (CR 609.7a-b), past damage looked at now - sees none of its colors, a
//! multicolored source with one of the colors wholly colorless; what asks about the object - targeting (CR 702.16b),
//! blocking (CR 702.16f), "whenever a red creature or spell deals damage" - sees its colors. A spell on the stack is a source
//! as a permanent is; a card in a graveyard is neither. Once the effect ends, the color is seen again. Over test cards shaped
//! like Ghostly Flame, Kor Firewalker, Circle of Protection: Red and Justice.

use crate::{Cx, Game, Setup, StateCheck, layers};
use cantrip_api::Game as _;
use cantrip_api::*;
use cantrip_mechanics::{prevention, protection};
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);
const RED: u8 = Color::Red as u8;
const WHITE: u8 = Color::White as u8;
const RED_SET: u8 = ColorSet::of(Color::Red).0;
const BLACK_RED: ColorSet = ColorSet(ColorSet::of(Color::Black).0 | ColorSet::of(Color::Red).0);
const WHITE_RED: ColorSet = ColorSet(ColorSet::of(Color::White).0 | ColorSet::of(Color::Red).0);

static LAND: CardDef = CardDef { name: "Flame Test Land", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

/// "Black and/or red permanents and spells are colorless sources of damage", the colors in the words of its text (CR 612).
fn black_or_red_permanents_and_spells(q: &dyn Query, asker: &Asker, colors: ColorSet, zone: ZoneKind) -> bool {
    let words = q.words(asker.source);
    matches!(zone, ZoneKind::Battlefield | ZoneKind::Stack) && colors.intersects(ColorSet::of(words.color(Color::Black)).with(words.color(Color::Red)))
}

static FLAME: CardDef = CardDef {
    name: "Flame Test Ghostly Flame",
    colors: Some(BLACK_RED),
    types: TypeSet::of(&[CardType::Enchantment]),
    colorless_damage_sources: &[black_or_red_permanents_and_spells],
    ..CardDef::BLANK
};

const fn creature(name: &'static str, colors: ColorSet, statics: &'static [StaticDef]) -> CardDef {
    CardDef { name, colors: Some(colors), types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(4), statics, ..CardDef::BLANK }
}

static RAKDOS: CardDef = creature("Flame Test Rakdos Creature", BLACK_RED, &[]);
static BOROS: CardDef = creature("Flame Test Boros Creature", WHITE_RED, &[]);
static GREEN: CardDef = creature("Flame Test Green Creature", ColorSet::of(Color::Green), &[]);
static PRO_RED: CardDef = creature("Flame Test Firewalker", ColorSet::of(Color::White), &[protection::from::<RED>("Protection from red")]);
static PRO_WHITE: CardDef = creature("Flame Test White Ward", ColorSet::of(Color::Green), &[protection::from::<WHITE>("Protection from white")]);

fn itself(_: &dyn LayerQuery, source: ObjectId, id: ObjectId, _: &Chars) -> bool {
    source == id
}

fn from_colorless(_: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    chars.protection_colorless = true;
}

static PRO_COLORLESS: CardDef = creature(
    "Flame Test Colorless Ward",
    ColorSet::of(Color::Green),
    &[static_ability(Layer::Ability, itself, from_colorless, "Protection from colorless")],
);

static RED_SPELL: CardDef = CardDef { name: "Flame Test Shock", colors: Some(ColorSet::of(Color::Red)), types: TypeSet::of(&[CardType::Instant]), ..CardDef::BLANK };

/// Circle of Protection: Red's shield: "the next time a red source of your choice would deal damage to you this turn".
static CIRCLE: CardDef = CardDef {
    name: "Flame Test Circle",
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Enchantment]),
    granted_preventions: &[GrantedPreventionDef {
        hint: "prevents the damage",
        damage: "damage",
        of_it: None,
        applies: prevention::from_chosen_source_of_colors::<RED_SET>,
        portion: None,
        then: None,
        gain_prevented: false,
        text: "The next time a red source of your choice would deal damage to you this turn, prevent that damage.",
    }],
    ..CardDef::BLANK
};

/// Justice's "Whenever a red creature or spell deals damage": a question about the object, not the source of damage.
fn red_creature_or_spell_deals_damage(q: &dyn Query, asker: &Asker, event: &Event) -> Option<Fired> {
    let Event::Damage { source, .. } = *event else { return None };
    let zone = q.state().obj(source).zone;
    let is = zone.is(ZoneKind::Stack) || (zone.is(ZoneKind::Battlefield) && q.chars(source).is(CardType::Creature));
    if is && q.chars(source).colors.has(q.words(asker.source).color(Color::Red)) { Fired::about(Target::Object(source)) } else { None }
}

fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

static JUSTICE: CardDef = CardDef {
    name: "Flame Test Justice",
    types: TypeSet::of(&[CardType::Enchantment]),
    abilities: &[triggered(when_asked(EventMask::DAMAGE, red_creature_or_spell_deals_damage), nothing, "Whenever a red creature or spell deals damage, nothing.")],
    ..CardDef::BLANK
};

fn game() -> Game {
    let cards: &'static CardTable = Box::leak(Box::new(CardTable::new([
        &LAND,
        &FLAME,
        &RAKDOS,
        &BOROS,
        &GREEN,
        &PRO_RED,
        &PRO_WHITE,
        &PRO_COLORLESS,
        &RED_SPELL,
        &CIRCLE,
        &JUSTICE,
    ])));
    let mut g = Game::new(cards, &Setup { decks: vec![vec![cards.id_of(&LAND); 20]; 2], ..Default::default() });
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.frame_push(Frame::new(FrameKind::BeginStep));
    g.state.update_turn(|t| {
        t.number = 1;
        t.active = YOU;
    });
    g.verify = true;
    g
}

fn put(g: &mut Game, card: &'static CardDef, controller: PlayerId, zone: Zone) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(card), controller, zone));
    let timestamp = g.state.timestamp();
    g.state.update_obj(id, |o| o.timestamp = timestamp);
    g.state.zone_push(zone, id);
    g.state.see_statics();
    id
}

fn on_battlefield(g: &mut Game, card: &'static CardDef, controller: PlayerId) -> ObjectId {
    put(g, card, controller, Zone::BATTLEFIELD)
}

/// Ghostly Flame leaves the battlefield (however it does): its effect ends.
fn remove(g: &mut Game, id: ObjectId) {
    g.state.zone_remove(Zone::BATTLEFIELD, id);
    g.state.zone_push(Zone::graveyard(g.state.obj(id).owner), id);
    g.state.update_obj(id, |o| o.zone = Zone::graveyard(o.owner));
}

fn context(g: &mut Game, source: ObjectId) -> Cx<'_> {
    g.check = StateCheck { depth: 1, resolving: Some(source), ..StateCheck::NONE };
    Cx { g, frame: 0, cursor: 0, mana_source: None, entering: None, lineage: vec![], damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

fn prevented(g: &Game, source: ObjectId) -> bool {
    g.log.iter().any(|r| matches!(r.event, Event::DamagePrevented { source: s, .. } if s == source))
}

/// "A red spell can't target a creature with Protection from Red due to this" and "the damage itself thinks it came from a
/// colorless source": protection from red prevents nothing a black-and-red creature deals under the effect (CR 702.16e), but
/// still keeps it from targeting and blocking (CR 702.16b, f); the creature is still black and red.
#[test]
fn protection_from_red_does_not_prevent_a_black_and_red_sources_damage_but_still_stops_targeting_and_blocking() {
    let mut g = game();
    on_battlefield(&mut g, &FLAME, THEM);
    let rakdos = on_battlefield(&mut g, &RAKDOS, YOU);
    let firewalker = on_battlefield(&mut g, &PRO_RED, THEM);
    let mut cx = context(&mut g, rakdos);
    assert_eq!(cx.chars(rakdos).colors, ColorSet::of(Color::Black).with(Color::Red), "the object keeps its colors");
    assert_eq!(cx.damage_source_chars(rakdos).colors, ColorSet::NONE, "as a source of damage it has none");
    let asker = cx.ability_asker(rakdos, YOU, 0);
    assert!(!layers::can_target(cx.cards(), cx.s(), &cx.g.log, &asker, Target::Object(firewalker)), "no ability of it can target the Firewalker (CR 702.16b)");
    assert!(!crate::turn::can_block(&cx, rakdos, firewalker, &[]), "nor can it block the Firewalker (CR 702.16f)");
    assert_eq!(cx.damage(rakdos, Target::Object(firewalker), 2), 2, "its damage is dealt (CR 702.16e asks the source of damage)");
    assert_eq!(cx.s().obj(firewalker).damage, 2);
    assert!(!prevented(cx.g, rakdos));
}

/// "If the source has more than one color but at least one is red or black, then the damage is colorless and all the other
/// colors are forgotten": a white-and-red source's damage gets past protection from white, and protection from colorless
/// prevents it. A green source is untouched.
#[test]
fn a_multicolored_source_with_one_affected_color_is_wholly_colorless() {
    let mut g = game();
    on_battlefield(&mut g, &FLAME, THEM);
    let boros = on_battlefield(&mut g, &BOROS, YOU);
    let green = on_battlefield(&mut g, &GREEN, YOU);
    let white_ward = on_battlefield(&mut g, &PRO_WHITE, THEM);
    let colorless_ward = on_battlefield(&mut g, &PRO_COLORLESS, THEM);
    let mut cx = context(&mut g, boros);
    assert_eq!(cx.damage_source_chars(boros).colors, ColorSet::NONE);
    assert_eq!(cx.damage_source_chars(green).colors, ColorSet::of(Color::Green), "a green source is no black or red one");
    assert_eq!(cx.damage(boros, Target::Object(white_ward), 2), 2, "white is forgotten too");
    assert_eq!(cx.damage(boros, Target::Object(colorless_ward), 2), 0, "a colorless source of damage, protection from colorless prevents it");
    assert_eq!(cx.damage(green, Target::Object(colorless_ward), 1), 1);
    assert_eq!((cx.s().obj(white_ward).damage, cx.s().obj(colorless_ward).damage), (2, 1));
}

/// "If this card leaves the battlefield, damage from red and black spells will appear as its normal color": with the effect
/// gone, protection from red prevents the damage again.
#[test]
fn once_the_effect_ends_the_source_is_red_again() {
    let mut g = game();
    let flame = on_battlefield(&mut g, &FLAME, THEM);
    let rakdos = on_battlefield(&mut g, &RAKDOS, YOU);
    let firewalker = on_battlefield(&mut g, &PRO_RED, THEM);
    assert_eq!(context(&mut g, rakdos).damage(rakdos, Target::Object(firewalker), 1), 1);
    remove(&mut g, flame);
    let mut cx = context(&mut g, rakdos);
    assert_eq!(cx.damage_source_chars(rakdos).colors, ColorSet::of(Color::Black).with(Color::Red));
    assert_eq!(cx.damage(rakdos, Target::Object(firewalker), 2), 0, "protection from red prevents it (CR 702.16e)");
    assert!(prevented(cx.g, rakdos));
    assert_eq!(cx.s().obj(firewalker).damage, 1);
}

/// A Ghostly Flame that has lost all its abilities (CR 613.1f) has no such effect.
#[test]
fn a_source_of_the_effect_without_its_abilities_has_none() {
    let mut g = game();
    let flame = on_battlefield(&mut g, &FLAME, THEM);
    let rakdos = on_battlefield(&mut g, &RAKDOS, YOU);
    let timestamp = g.state.timestamp();
    g.state.effect_push(ContinuousEffect { source: flame, controller: YOU, timestamp, affected: flame, kind: EffectKind::LoseAllAbilities, duration: Duration::Indefinite, words: Words::NONE });
    assert_eq!(context(&mut g, rakdos).damage_source_chars(rakdos).colors, ColorSet::of(Color::Black).with(Color::Red));
}

/// "Black and/or red permanents and spells": a red spell on the stack is a colorless source of damage, and protection from
/// red doesn't prevent its damage; a red card in a graveyard is neither a permanent nor a spell, and stays red.
#[test]
fn a_spell_on_the_stack_is_a_source_as_a_permanent_is_and_a_card_elsewhere_is_not() {
    let mut g = game();
    on_battlefield(&mut g, &FLAME, THEM);
    let firewalker = on_battlefield(&mut g, &PRO_RED, THEM);
    let shock = put(&mut g, &RED_SPELL, YOU, Zone::STACK);
    let card = put(&mut g, &RED_SPELL, YOU, Zone::graveyard(YOU));
    let mut cx = context(&mut g, shock);
    assert_eq!(cx.chars(shock).colors, ColorSet::of(Color::Red), "the spell is red");
    assert_eq!(cx.damage_source_chars(shock).colors, ColorSet::NONE);
    assert_eq!(cx.damage_source_chars(card).colors, ColorSet::of(Color::Red), "a card in a graveyard is no permanent or spell");
    assert_eq!(cx.damage(shock, Target::Object(firewalker), 2), 2);
    assert_eq!(cx.damage(card, Target::Object(firewalker), 2), 0);
}

/// A permanent that has left the battlefield deals damage as it last existed (CR 113.7a, 608.2h): a black-and-red permanent
/// then, it is a colorless source of damage under the effect, though its card in the graveyard is a new object.
#[test]
fn a_source_that_has_left_is_judged_as_the_permanent_it_last_was() {
    let mut g = game();
    on_battlefield(&mut g, &FLAME, THEM);
    let rakdos = on_battlefield(&mut g, &RAKDOS, YOU);
    let firewalker = on_battlefield(&mut g, &PRO_RED, THEM);
    let mut cx = context(&mut g, rakdos);
    cx.destroy(rakdos);
    assert!(cx.s().obj(rakdos).became.is_some(), "it has left");
    assert_eq!(cx.chars(rakdos).colors, BLACK_RED);
    assert_eq!(cx.damage_source_chars(rakdos).colors, ColorSet::NONE);
    assert_eq!(cx.damage(rakdos, Target::Object(firewalker), 2), 2);
}

/// "The next time a red source of your choice would deal damage to you" (CR 609.7a-b): under the effect, a black-and-red
/// creature is no red source to choose, and a shield made for it before the effect began rechecks it as it would deal damage
/// and prevents nothing - so it is not used up (CR 609.7b) - and prevents its damage again once the effect has ended.
#[test]
fn a_red_source_shield_sees_a_colorless_source_both_as_chosen_and_as_rechecked() {
    let mut g = game();
    let circle = on_battlefield(&mut g, &CIRCLE, THEM);
    let rakdos = on_battlefield(&mut g, &RAKDOS, YOU);
    let candidates = [rakdos];
    let choice = select::Choice { chooser: THEM, source: circle, candidates: &candidates, selected: &[] };
    assert_eq!(prevention::source_of_colors::<RED_SET>(&context(&mut g, rakdos), &choice, 0).addable_cards(&choice), [rakdos], "a red source to choose");
    let flame = on_battlefield(&mut g, &FLAME, YOU);
    assert!(prevention::source_of_colors::<RED_SET>(&context(&mut g, rakdos), &choice, 0).addable_cards(&choice).is_empty(), "no red source of damage to choose");

    let card = g.state.obj(circle).card;
    let mut cx = context(&mut g, rakdos);
    cx.add_effect(circle, rakdos, EffectKind::Prevention { card, index: 0, to: Target::Player(THEM), shield: Shield::NextTime }, Duration::EndOfTurn);
    cx.end_sentence();
    assert_eq!(cx.damage(rakdos, Target::Player(THEM), 2), 2, "the shield rechecks the source and doesn't apply");
    assert!(cx.s().effects.iter().any(|e| e.affected == rakdos), "it prevented nothing and is not used up");
    drop(cx);
    remove(&mut g, flame);
    let mut cx = context(&mut g, rakdos);
    assert_eq!(cx.damage(rakdos, Target::Player(THEM), 2), 0, "red again, the shield prevents it");
    assert!(!cx.s().effects.iter().any(|e| e.affected == rakdos), "and is used up");
}

/// "It does not change the color of the source, so that things that trigger on a red spell doing damage will still trigger":
/// Justice's "whenever a red creature or spell deals damage" triggers on the black-and-red creature's damage under the effect.
/// That damage keeps its color (`DamageKind::own_colors`); looked at while the effect applies it has none, and once the effect
/// has ended it is red again ("the color was not removed from the damage").
#[test]
fn a_trigger_on_a_red_creature_dealing_damage_still_triggers_and_past_damage_is_red_again_after() {
    let mut g = game();
    let flame = on_battlefield(&mut g, &FLAME, THEM);
    let justice = on_battlefield(&mut g, &JUSTICE, THEM);
    let rakdos = on_battlefield(&mut g, &RAKDOS, YOU);
    let mut cx = context(&mut g, rakdos);
    cx.damage(rakdos, Target::Player(THEM), 3);
    assert_eq!(cx.s().triggers.iter().filter(|t| t.source == justice).count(), 1, "Justice triggers");
    let dealt = |g: &Game| {
        let q: &dyn Query = g;
        g.log
            .iter()
            .filter_map(|r| match r.event {
                Event::Damage { source, kind, .. } => Some((kind.own_colors(), q.damage_colors(source, kind.own_colors()))),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let black_red = BLACK_RED;
    drop(cx);
    assert_eq!(dealt(&g), [(black_red, ColorSet::NONE)], "the damage keeps its colors, which can't be determined now");
    remove(&mut g, flame);
    assert_eq!(dealt(&g), [(black_red, black_red)], "and appears as its normal color once the effect has ended");
}
