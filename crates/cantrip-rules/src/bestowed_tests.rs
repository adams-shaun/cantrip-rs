//! What bestow makes of an object (`Obj::bestowed`, CR 702.103) beside the copy effects on it (`Obj::copy`, CR 707.2), over test
//! cards: a bestowed permanent that becomes a copy has one "enchant creature" whatever it copies, a copy of a bestowed or a Room
//! spell with exceptions is still the Aura or the door it was cast as, and one phasing in unattached is bestowed no more. And beside
//! the other effects of layers 4 and 6, by its timestamp (CR 613.7) or by what depends on it (CR 613.8).

use crate::{Cx, Game, Setup, actions::stack_item, ops};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);

static BEAR: CardDef =
    CardDef { name: "Form Bear", types: TypeSet::of(&[CardType::Creature]), subtypes: SubtypeSet::of(&[Subtype::Bear]), power: Some(2), toughness: Some(2), ..CardDef::BLANK };

fn creature_on_the_battlefield(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if q.is_on_battlefield(id) && q.chars(id).is(CardType::Creature))
}

/// A creature with bestow named `name`, and the Aura it is while it is bestowed.
const fn aura(name: &'static str) -> CardDef {
    CardDef {
        name,
        types: TypeSet::of(&[CardType::Enchantment]),
        subtypes: SubtypeSet::of(&[Subtype::Aura]),
        enchant: Some(target(creature_on_the_battlefield)),
        ..CardDef::BLANK
    }
}
const fn bestower(name: &'static str, aura: &'static CardDef) -> CardDef {
    CardDef {
        name,
        types: TypeSet::of(&[CardType::Enchantment, CardType::Creature]),
        subtypes: SubtypeSet::of(&[Subtype::Nymph]),
        power: Some(1),
        toughness: Some(1),
        bestow: Some(aura),
        ..CardDef::BLANK
    }
}
static FIRST_AURA: CardDef = aura("Form First");
static FIRST: CardDef = bestower("Form First", &FIRST_AURA);
static SECOND_AURA: CardDef = aura("Form Second");
static SECOND: CardDef = bestower("Form Second", &SECOND_AURA);

const fn door(name: &'static str) -> CardDef {
    CardDef { name, types: TypeSet::of(&[CardType::Enchantment]), subtypes: SubtypeSet::of(&[Subtype::Room]), ..CardDef::BLANK }
}
static LEFT: CardDef = door("Form Left");
static RIGHT: CardDef = door("Form Right");
static ROOM: CardDef = CardDef { split: Some((&LEFT, &RIGHT)), ..door("Form Left // Form Right") };

static CLAMP: CardDef =
    CardDef { name: "Form Clamp", types: TypeSet::of(&[CardType::Artifact]), subtypes: SubtypeSet::of(&[Subtype::Equipment]), ..CardDef::BLANK };
/// An Aura with "enchant permanent" and no bestow.
static BOND: CardDef = CardDef { enchant: Some(target(|q, _, t| matches!(t, Target::Object(id) if q.is_on_battlefield(id)))), ..aura("Form Bond") };

const fn says(name: &'static str, statics: &'static [StaticDef]) -> CardDef {
    CardDef { name, types: TypeSet::of(&[CardType::Artifact]), statics, ..CardDef::BLANK }
}
/// "All permanents are artifacts in addition to their other types."
static LATTICE: CardDef = says(
    "Form Lattice",
    &[static_ability(Layer::Type, |_, _, _, _| true, |_, _, chars| chars.types = chars.types.with(CardType::Artifact), "All permanents are artifacts in addition to their other types.")],
);
/// The same, of spells and cards everywhere too.
const EVERYWHERE: StaticDef = LATTICE.statics[0].everywhere();
static LATTICE_EVERYWHERE: CardDef = says("Form Great Lattice", &[EVERYWHERE]);
/// "All non-Aura enchantments are artifacts in addition to their other types."
static SIEVE: CardDef = says(
    "Form Sieve",
    &[static_ability(
        Layer::Type,
        |_, _, _, chars| chars.is(CardType::Enchantment) && !chars.has_subtype(Subtype::Aura),
        |_, _, chars| chars.types = chars.types.with(CardType::Artifact),
        "All non-Aura enchantments are artifacts in addition to their other types.",
    )],
);
/// "All enchantments lose all abilities."
static HUSH: CardDef =
    says("Form Hush", &[loses_all_abilities(|_, _, _, chars| chars.is(CardType::Enchantment), "All enchantments lose all abilities.")]);

fn game() -> Game {
    let table: &'static CardTable =
        Box::leak(Box::new(CardTable::new([&BEAR, &FIRST, &FIRST_AURA, &SECOND, &SECOND_AURA, &LEFT, &RIGHT, &ROOM, &CLAMP, &BOND, &LATTICE, &LATTICE_EVERYWHERE, &SIEVE, &HUSH])));
    let mut g = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
    g.state.update_turn(|t| {
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    g
}

fn put(g: &mut Game, def: &'static CardDef, zone: Zone) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), YOU, zone));
    let timestamp = g.state.timestamp();
    g.state.update_obj(id, |o| o.timestamp = timestamp);
    g.state.zone_push(zone, id);
    g.state.see_statics();
    id
}

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// The spell `def` cast as `face`, on the stack.
fn cast_as(g: &mut Game, def: &'static CardDef, face: &'static CardDef, way: u8, targets: &[Target]) -> ObjectId {
    let spell = put(g, def, Zone::STACK);
    let (cards, face) = (g.cards, g.cards.id_of(face));
    g.state.update_obj(spell, |o| {
        ops::put_as_face(cards, o, face);
        o.cast_way = way;
    });
    let mut item = stack_item(StackKind::Spell, spell, AbilityRef::spell(face), YOU, targets);
    item.way = way;
    g.state.stack_push(item);
    spell
}

fn state_based_actions(g: &mut Game) {
    g.state.frame_push(Frame::new(FrameKind::Settle));
    let frame = g.state.agenda.len() - 1;
    crate::settle::state_based_actions_alone(&mut Cx { frame, ..cx(g) }).expect("nothing is asked");
    g.state.frame_remove(frame);
}

fn is_the_aura(c: &Chars) -> bool {
    c.types == TypeSet::of(&[CardType::Enchantment]) && c.subtypes == SubtypeSet::of(&[Subtype::Aura]) && c.abilities().filter(|a| a.is_enchant()).count() == 1
}

/// CR 702.103b, 613.1: bestow's effects are over what the permanent copied - with bestow or without, and whatever types the copy's
/// own exceptions gave it - until it becomes unattached (CR 702.103f), and it is what it copied then.
#[test]
fn a_bestowed_permanent_that_becomes_a_copy_is_an_aura_with_one_enchant_creature() {
    for copied in [&BEAR, &SECOND, &FIRST] {
        let mut g = game();
        let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
        let aura = put(&mut g, &FIRST, Zone::BATTLEFIELD);
        g.state.update_obj(aura, |o| (o.bestowed, o.attached_to) = (true, Some(bear)));
        assert!(is_the_aura(&cx(&mut g).chars(aura)));
        let values = Copiable::of(g.cards.id_of(copied)).with_type(CardType::Artifact);
        ops::become_copy(&mut cx(&mut g), bear, aura, values, Duration::Indefinite);
        let chars = cx(&mut g).chars(aura);
        assert!(is_the_aura(&chars) && chars.name == copied.name, "{}: {chars:?}", copied.name);
        state_based_actions(&mut g);
        assert_eq!(g.state.obj(aura).attached_to, Some(bear), "{}: it enchants the creature still", copied.name);
        // What a copy of it copies is what it copied, and not the Aura (CR 707.2).
        assert_eq!(cantrip_api::Query::copiable_values(&cx(&mut g), aura).card, g.cards.id_of(copied));

        ops::unattach(&mut cx(&mut g), aura);
        assert!(!g.state.obj(aura).bestowed, "it ceases to be bestowed as it becomes unattached");
        let chars = cx(&mut g).chars(aura);
        assert!(chars.is(CardType::Creature) && chars.is(CardType::Artifact) && !chars.abilities().any(|a| a.is_enchant()), "{}: {chars:?}", copied.name);
    }
}

/// CR 702.103b, 205.1a, 702.5c: what it copied leaves it none of its own types - no Equipment, no Room - and an enchant ability
/// of its own is beside the one bestow gives. Once unattached it is what it copied (CR 702.103f).
#[test]
fn a_bestowed_copy_of_an_equipment_a_room_or_an_aura_is_an_aura_too() {
    for (copied, enchants) in [(&CLAMP, 1), (&ROOM, 1), (&BOND, 2)] {
        let mut g = game();
        let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
        let aura = put(&mut g, &FIRST, Zone::BATTLEFIELD);
        g.state.update_obj(aura, |o| (o.bestowed, o.attached_to) = (true, Some(bear)));
        let values = Copiable::of(g.cards.id_of(copied));
        ops::become_copy(&mut cx(&mut g), bear, aura, values, Duration::Indefinite);
        let chars = cx(&mut g).chars(aura);
        assert_eq!((chars.types, chars.subtypes), (TypeSet::of(&[CardType::Enchantment]), SubtypeSet::of(&[Subtype::Aura])), "{}", copied.name);
        assert_eq!(chars.abilities().filter(|a| a.is_enchant()).count(), enchants, "{}", copied.name);
        state_based_actions(&mut g);
        assert_eq!((g.state.obj(aura).bestowed, g.state.obj(aura).attached_to), (true, Some(bear)), "{}", copied.name);
        ops::unattach(&mut cx(&mut g), aura);
        let chars = cx(&mut g).chars(aura);
        assert_eq!((chars.types, chars.subtypes), (copied.types, copied.subtypes), "{}", copied.name);
        assert_eq!(chars.abilities().filter(|a| a.is_enchant()).count(), enchants - 1, "{}", copied.name);
    }
}

/// CR 702.103c, 707.9b: a copy of a bestowed spell with exceptions is bestowed too, under them, and its token enchants what the
/// copy targets; an object's exceptions are what a copy of it copies.
#[test]
fn a_copy_of_a_bestowed_spell_with_exceptions_is_bestowed() {
    let mut g = game();
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let spell = cast_as(&mut g, &FIRST, &FIRST_AURA, crate::WAY_BESTOW, &[Target::Object(bear)]);
    let values = cantrip_api::Query::copiable_values(&cx(&mut g), spell);
    assert_eq!(values, Copiable::of(g.cards.id_of(&FIRST)), "the card's own values");
    let copy = ops::copy_spell_as(&mut cx(&mut g), spell, YOU, false, Some(values.named("Form Other"))).ok().flatten().expect("the spell is copied");
    let chars = cx(&mut g).chars(copy);
    assert!(is_the_aura(&chars) && chars.name == "Form Other", "{chars:?}");
    let at = g.state.stack.len() - 1;
    let item = g.state.stack[at];
    ops::resolve_copy_as_token(&mut cx(&mut g), &item, at).expect("the copy resolves");
    let token = *g.state.battlefield().iter().find(|&&id| g.state.obj(id).token).expect("the copy became a token");
    assert_eq!((g.state.obj(token).bestowed, g.state.obj(token).attached_to), (true, Some(bear)));
    assert_eq!(cantrip_api::Query::copiable_values(&cx(&mut g), token), values.named("Form Other"));
}

/// CR 709.5b, 707.10: a Room spell's copiable values are both halves', and a copy of it with exceptions is, on the stack, the half
/// the original was cast as.
#[test]
fn a_copy_of_a_room_spell_with_exceptions_is_the_half_it_was_cast_as() {
    let mut g = game();
    let spell = cast_as(&mut g, &ROOM, &RIGHT, crate::WAY_SPLIT_RIGHT, &[]);
    assert_eq!(cx(&mut g).chars(spell).name, "Form Right");
    let values = cantrip_api::Query::copiable_values(&cx(&mut g), spell);
    assert_eq!(values, Copiable::of(g.cards.id_of(&ROOM)), "both halves");
    let copy = ops::copy_spell_as(&mut cx(&mut g), spell, YOU, false, Some(values.colored(ColorSet::of(Color::Red)))).ok().flatten().expect("the spell is copied");
    let chars = cx(&mut g).chars(copy);
    assert_eq!((chars.name, chars.colors), ("Form Right", ColorSet::of(Color::Red)), "the door, under the exceptions");
    assert_eq!(cantrip_api::Query::copiable_values(&cx(&mut g), copy), values.colored(ColorSet::of(Color::Red)));
    let at = g.state.stack.len() - 1;
    let item = g.state.stack[at];
    ops::resolve_copy_as_token(&mut cx(&mut g), &item, at).expect("the copy resolves");
    let token = *g.state.battlefield().iter().find(|&&id| g.state.obj(id).token).expect("the copy became a token");
    assert_eq!((g.state.obj(token).card, g.state.obj(token).marks.doors), (g.cards.id_of(&ROOM), cantrip_state::DOOR_RIGHT));
}

/// CR 702.103f: a bestowed Aura attached to nothing is bestowed no more, however it came to be so, and the check ends there.
#[test]
fn a_bestowed_aura_attached_to_nothing_is_a_creature() {
    let mut g = game();
    let aura = put(&mut g, &FIRST, Zone::BATTLEFIELD);
    g.state.update_obj(aura, |o| o.bestowed = true);
    state_based_actions(&mut g);
    assert!(!g.state.obj(aura).bestowed && cx(&mut g).chars(aura).is(CardType::Creature));
    assert!(g.state.obj(aura).zone.is(ZoneKind::Battlefield));
}

/// `FIRST` bestowed on a creature, with `other` on the battlefield before it (`older`) or after it.
fn bestowed_beside(other: &'static CardDef, older: bool) -> (Game, ObjectId) {
    let mut g = game();
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    if older {
        put(&mut g, other, Zone::BATTLEFIELD);
    }
    let aura = put(&mut g, &FIRST, Zone::BATTLEFIELD);
    g.state.update_obj(aura, |o| (o.bestowed, o.attached_to) = (true, Some(bear)));
    if !older {
        put(&mut g, other, Zone::BATTLEFIELD);
    }
    (g, aura)
}

/// CR 613.7a, 613.7e, 205.1a: what bestow sets the card types to is ordered with the other effects of layer 4 by the Aura's timestamp:
/// an artifact by what is later and not by what is earlier, until it becomes attached anew.
#[test]
fn bestow_sets_card_types_at_the_auras_timestamp() {
    for older in [true, false] {
        let (mut g, aura) = bestowed_beside(&LATTICE, older);
        let chars = cx(&mut g).chars(aura);
        assert_eq!((chars.is(CardType::Artifact), chars.is(CardType::Enchantment), chars.is(CardType::Creature)), (!older, true, false), "{older}");
        assert!(chars.subtypes == SubtypeSet::of(&[Subtype::Aura]) && chars.power.is_none());
        let other = put(&mut g, &BEAR, Zone::BATTLEFIELD);
        ops::attach(&mut cx(&mut g), aura, other);
        assert!(g.state.obj(aura).bestowed && is_the_aura(&cx(&mut g).chars(aura)), "newly attached, it is the later");
        ops::unattach(&mut cx(&mut g), aura);
        let chars = cx(&mut g).chars(aura);
        assert!(chars.is(CardType::Creature) && chars.is(CardType::Artifact) && chars.subtypes == SubtypeSet::of(&[Subtype::Nymph]));
    }
}

/// CR 613.8a: an effect on non-Aura enchantments depends on bestow's, which changes what it applies to, and waits for it whichever is
/// the older.
#[test]
fn an_effect_on_non_aura_enchantments_waits_for_bestows() {
    for older in [true, false] {
        let (mut g, aura) = bestowed_beside(&SIEVE, older);
        assert!(is_the_aura(&cx(&mut g).chars(aura)), "{older}");
        ops::unattach(&mut cx(&mut g), aura);
        assert!(cx(&mut g).chars(aura).is(CardType::Artifact), "{older}");
    }
}

/// CR 613.1f, 613.7a, 303.4c: "enchant creature" is gained at the Aura's timestamp, and lost to a later effect. With no enchant ability
/// to say what it can enchant, the Aura stays on what is no creature.
#[test]
fn enchant_creature_is_lost_to_a_later_effect_and_not_to_an_earlier_one() {
    for older in [true, false] {
        let (mut g, aura) = bestowed_beside(&HUSH, older);
        let host = g.state.obj(aura).attached_to;
        assert_eq!(cx(&mut g).chars(aura).abilities().filter(|a| a.is_enchant()).count(), usize::from(older), "{older}");
        state_based_actions(&mut g);
        assert_eq!((g.state.obj(aura).bestowed, g.state.obj(aura).attached_to), (true, host), "{older}");
        let clamp = put(&mut g, &CLAMP, Zone::BATTLEFIELD);
        g.state.update_obj(aura, |o| o.attached_to = Some(clamp));
        state_based_actions(&mut g);
        assert_eq!((g.state.obj(aura).bestowed, g.state.obj(aura).attached_to), if older { (false, None) } else { (true, Some(clamp)) }, "{older}");
    }
}

/// CR 702.103b, 702.103d, 601.3e, 208.3: the spell is an Aura enchantment with "enchant creature", with the power and toughness its card
/// prints, whatever older effect says otherwise; and so is the card judged as the spell it would be cast as, which has no timestamp yet.
#[test]
fn a_bestowed_spell_is_the_aura_as_it_is_cast_and_as_it_is_judged() {
    let mut g = game();
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    put(&mut g, &SIEVE, Zone::BATTLEFIELD);
    let spell = cast_as(&mut g, &FIRST, &FIRST_AURA, crate::WAY_BESTOW, &[Target::Object(bear)]);
    let chars = cx(&mut g).chars(spell);
    assert!(is_the_aura(&chars) && chars.card == g.cards.id_of(&FIRST), "{chars:?}");
    assert_eq!((chars.power, chars.toughness), (Some(1), Some(1)));
    assert_eq!((g.cards.current(g.state.obj(spell)), g.cards.cast_as(g.state.obj(spell))), (g.cards.id_of(&FIRST), g.cards.id_of(&FIRST_AURA)));

    let hand = Zone::hand(YOU);
    let card = put(&mut g, &FIRST, hand);
    let (as_aura, as_card) = (g.cards.id_of(&FIRST_AURA), g.cards.id_of(&FIRST));
    assert!(is_the_aura(&crate::layers::chars_as_face(g.cards, &g.state, &g.log, card, as_aura)));
    assert!(crate::layers::chars_as_face(g.cards, &g.state, &g.log, card, as_card).is(CardType::Creature), "and as a creature spell it is the card");
    assert!(cx(&mut g).chars(card).is(CardType::Creature), "the card in hand is what it was");

    // An effect younger than the spell and the card, on both: the spell is an artifact too, and the one the card would be, put on the
    // stack after it (CR 613.7d), is none.
    put(&mut g, &LATTICE_EVERYWHERE, Zone::BATTLEFIELD);
    assert!(cx(&mut g).chars(spell).is(CardType::Artifact) && !cx(&mut g).chars(spell).is(CardType::Creature));
    assert!(is_the_aura(&crate::layers::chars_as_face(g.cards, &g.state, &g.log, card, as_aura)));
    assert!(is_the_aura(&ops::as_cast(&mut cx(&mut g), card, Some(as_aura), None, YOU, |cx| cx.chars(card))));
}

/// CR 702.26g, 702.103g: a bestowed Aura that phased out with what it is attached to is the Aura still.
#[test]
fn a_bestowed_aura_is_the_aura_while_it_is_phased_out() {
    let mut g = game();
    let bear = put(&mut g, &BEAR, Zone::PHASED_OUT);
    let aura = put(&mut g, &FIRST, Zone::PHASED_OUT);
    g.state.update_obj(aura, |o| (o.bestowed, o.attached_to) = (true, Some(bear)));
    assert!(is_the_aura(&cx(&mut g).chars(aura)));
}

/// CR 612.1, 613.8, 613.1c: the order of two text changes turns on the text they change, and they apply in layer 3, before bestow's effect:
/// a bestowed spell's is the creature's, with its creature type, and what it enters as is judged in the order it has on the stack.
#[test]
fn the_words_a_bestowed_spells_permanent_enters_with_are_judged_on_the_card() {
    let mut g = game();
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let spell = cast_as(&mut g, &FIRST, &FIRST_AURA, crate::WAY_BESTOW, &[Target::Object(bear)]);
    for (from, to) in [(Subtype::Bear, Subtype::Elf), (Subtype::Nymph, Subtype::Bear)] {
        let timestamp = g.state.timestamp();
        let kind = EffectKind::ChangeText { from: Word::Subtype(from), to: Word::Subtype(to) };
        g.state.effect_push(cantrip_state::ContinuousEffect { source: bear, controller: YOU, timestamp, affected: spell, kind, duration: Duration::Indefinite, words: Words::NONE });
    }
    let serial = g.state.stack.last().expect("the spell").serial;
    g.state.frame_push(Frame::new(FrameKind::Resolve { serial }));
    let there = cantrip_api::current_words(g.cards, &g.state, spell);
    assert_eq!(cantrip_api::words_for_entry(g.cards, &g.state, &Entering::new(spell, YOU)), there);
    g.state.update_obj(spell, |o| o.bestowed = false);
    assert_eq!(cantrip_api::current_words(g.cards, &g.state, spell), there, "bestowed or not");
}

/// CR 702.103g: "If a bestowed Aura phases in unattached, it ceases to be bestowed" - as it phases in, before any state-based action.
#[test]
fn a_bestowed_aura_that_phases_in_unattached_is_a_creature_at_once() {
    for stays in [true, false] {
        let mut g = game();
        let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
        let aura = put(&mut g, &FIRST, Zone::BATTLEFIELD);
        g.state.update_obj(aura, |o| (o.bestowed, o.attached_to) = (true, Some(bear)));
        crate::phasing::phase_out(&mut cx(&mut g), &[aura], None, false);
        if !stays {
            ops::move_to_for(&mut cx(&mut g), bear, Zone::graveyard(YOU), ZoneReason::Destroy);
        }
        crate::phasing::untap_step(&mut cx(&mut g), YOU);
        assert!(g.state.obj(aura).zone.is(ZoneKind::Battlefield), "it phased in");
        assert_eq!((g.state.obj(aura).bestowed, cx(&mut g).chars(aura).is(CardType::Creature)), (stays, !stays));
    }
}
