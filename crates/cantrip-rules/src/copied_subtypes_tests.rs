//! The subtypes a copy's exceptions couldn't give, for want of the card type they belong to (CR 205.3d), are no part of its
//! copiable values (CR 707.9b): a copy of the copy never has them, whatever card type its own exception adds. Over test cards;
//! scenarios show it with Glasspool Mimic, The Scarab God and Applied Geometry.

use crate::ops;
use crate::{Cx, Game, Setup};
use cantrip_api::*;

const YOU: PlayerId = PlayerId(0);

static VEHICLE: CardDef = CardDef {
    name: "Copied Subtypes Test Vehicle",
    types: TypeSet::of(&[CardType::Artifact]),
    subtypes: SubtypeSet::of(&[Subtype::Vehicle]),
    ..CardDef::BLANK
};
static BEAR: CardDef = CardDef {
    name: "Copied Subtypes Test Bear",
    types: TypeSet::of(&[CardType::Creature]),
    subtypes: SubtypeSet::of(&[Subtype::Bear]),
    ..CardDef::BLANK
};
static BOND: CardDef = CardDef {
    name: "Copied Subtypes Test Bond",
    types: TypeSet::of(&[CardType::Kindred, CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Elf]),
    ..CardDef::BLANK
};
/// A creature with an artifact back face (Serah Farron's shape).
static LADY: CardDef = CardDef {
    name: "Copied Subtypes Test Lady",
    types: TypeSet::of(&[CardType::Creature]),
    subtypes: SubtypeSet::of(&[Subtype::Human]),
    back: Some(&CRYSTAL),
    ..CardDef::BLANK
};
static CRYSTAL: CardDef =
    CardDef { name: "Copied Subtypes Test Crystal", has_cost: false, types: TypeSet::of(&[CardType::Artifact]), ..CardDef::BLANK };

fn game() -> (Game, &'static CardTable) {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&VEHICLE, &BEAR, &BOND, &LADY])));
    (Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() }), table)
}

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// A token made as a copy with `values`.
fn token(cx: &mut Cx, values: Copiable) -> ObjectId {
    ops::create_token_copies(cx, values, YOU, 1).expect("nothing is asked")[0]
}

fn subtypes(cx: &Cx, id: ObjectId) -> Vec<Subtype> {
    cx.chars(id).subtypes.iter().collect()
}

/// "Except it's a Fractal creature in addition to its other types."
fn fractal(values: Copiable) -> Copiable {
    values.with_type(CardType::Creature).with_subtype(Subtype::Fractal)
}

/// "Except it's a [Zombie]": the creature types alone.
fn zombie(values: Copiable) -> Copiable {
    values.creature_typed(SubtypeSet::of(&[Subtype::Zombie]))
}

/// CR 205.3d, 707.9b: each way an exception names a subtype - in addition, its creature types alone, or with the card types it
/// states - leaves the copy's copy without one the copy never gained, whether the next exception adds its card type or states it. A
/// type of another set is judged by its own card type: an Equipment in addition on a creature is none, on an artifact is one.
#[test]
fn a_subtype_a_copy_could_not_gain_does_not_come_back_with_the_card_type_a_later_copy_adds() {
    let (mut game, table) = game();
    let cx = &mut cx(&mut game);
    let vehicle = Copiable::of(table.id_of(&VEHICLE));
    let bear = Copiable::of(table.id_of(&BEAR));
    for values in [
        vehicle.with_subtype(Subtype::Rogue),
        zombie(vehicle),
        vehicle.typed(TypeSet::of(&[CardType::Artifact]), SubtypeSet::of(&[Subtype::Rogue, Subtype::Vehicle])),
    ] {
        let copy = token(cx, values);
        assert_eq!(subtypes(cx, copy), [Subtype::Vehicle]);
        let again = token(cx, fractal(cx.copiable_values(copy)));
        assert_eq!(subtypes(cx, again), [Subtype::Fractal, Subtype::Vehicle]);
        // Nor by a copy of a copy in between, with no exception of its own.
        let plain = token(cx, cx.copiable_values(copy));
        let after = token(cx, fractal(cx.copiable_values(plain)));
        assert_eq!(subtypes(cx, after), [Subtype::Fractal, Subtype::Vehicle]);
    }
    let copy = token(cx, bear.with_subtype(Subtype::Equipment));
    assert_eq!(subtypes(cx, copy), [Subtype::Bear]);
    let artifact = token(cx, cx.copiable_values(copy).with_type(CardType::Artifact));
    assert_eq!(subtypes(cx, artifact), [Subtype::Bear]);
    let equipment = token(cx, vehicle.with_subtype(Subtype::Equipment));
    assert!(cx.copiable_values(equipment).extra_subtypes.has(Subtype::Equipment));
    assert_eq!(subtypes(cx, equipment), [Subtype::Equipment, Subtype::Vehicle]);
}

/// Within one exception the order it names them in is nothing: a subtype named before its card type is gained. And what a copy
/// did gain stays its copies': a creature's, a kindred's creature type (CR 308.2), one whose card type the exception added.
#[test]
fn a_subtype_and_its_card_type_in_one_exception_are_gained_in_either_order_and_stay() {
    let (mut game, table) = game();
    let cx = &mut cx(&mut game);
    let vehicle = Copiable::of(table.id_of(&VEHICLE));
    let bond = Copiable::of(table.id_of(&BOND));
    for values in [vehicle.with_type(CardType::Creature).with_subtype(Subtype::Rogue), vehicle.with_subtype(Subtype::Rogue).with_type(CardType::Creature)] {
        let copy = token(cx, values);
        let again = token(cx, zombie(cx.copiable_values(copy)).with_subtype(Subtype::Fractal));
        assert_eq!(subtypes(cx, copy), [Subtype::Rogue, Subtype::Vehicle]);
        assert_eq!(subtypes(cx, again), [Subtype::Fractal, Subtype::Vehicle, Subtype::Zombie]);
        let third = token(cx, cx.copiable_values(again));
        assert_eq!(subtypes(cx, third), subtypes(cx, again));
    }
    let copy = token(cx, bond.with_subtype(Subtype::Rogue));
    let again = token(cx, fractal(cx.copiable_values(copy)));
    assert_eq!(subtypes(cx, again), [Subtype::Elf, Subtype::Fractal, Subtype::Rogue]);
}

/// Card types that are no copiable values count for nothing (CR 707.2): a copy of a Vehicle that is crewed, or otherwise made a
/// creature, as it is copied gained no creature type; a Bear that is for now no creature has kept the one it gained.
#[test]
fn a_card_type_given_or_taken_by_an_effect_decides_nothing() {
    let (mut game, table) = game();
    let cx = &mut cx(&mut game);
    let vehicle = token(cx, Copiable::of(table.id_of(&VEHICLE)).with_subtype(Subtype::Rogue));
    cantrip_api::Game::add_effect(cx, vehicle, vehicle, EffectKind::AddTypes(TypeSet::of(&[CardType::Creature])), Duration::EndOfTurn);
    assert!(cx.chars(vehicle).is(CardType::Creature));
    let copy = token(cx, fractal(cx.copiable_values(vehicle)));
    assert_eq!(subtypes(cx, copy), [Subtype::Fractal, Subtype::Vehicle]);
    let bear = token(cx, Copiable::of(table.id_of(&BEAR)).with_subtype(Subtype::Rogue));
    cantrip_api::Game::add_effect(cx, bear, bear, EffectKind::SetTypes(TypeSet::of(&[CardType::Artifact])), Duration::EndOfTurn);
    assert!(!cx.chars(bear).is(CardType::Creature));
    let copy = token(cx, cx.copiable_values(bear));
    assert_eq!(subtypes(cx, copy), [Subtype::Bear, Subtype::Rogue]);
}

/// A copy effect over a double-faced permanent is over both of its faces (Glasspool Mimic's, CR 707.8a), so what it gained is
/// judged on the card it copies: an Aura in addition on a copy of an enchantment, though neither of its own faces is one.
#[test]
fn a_copy_effect_over_a_double_faced_permanent_is_judged_on_the_card_it_copies() {
    let (mut game, table) = game();
    let cx = &mut cx(&mut game);
    let lady = token(cx, Copiable::of(table.id_of(&LADY)).from_faces(Some(table.id_of(&LADY)), false));
    cantrip_api::Game::become_copy(cx, lady, lady, Copiable::of(table.id_of(&BOND)).with_subtype(Subtype::Curse).with_subtype(Subtype::Equipment), Duration::Indefinite);
    assert!(cx.double_faced(lady));
    let copy = token(cx, cx.copiable_values(lady).with_type(CardType::Artifact));
    assert_eq!(subtypes(cx, copy), [Subtype::Curse, Subtype::Elf]);
}

/// CR 707.8a: each face of a double-faced token is what it is under the exceptions, by itself. "Except it's a Zombie" makes the
/// creature face one and not the artifact face, and so it stays in every copy, whichever face is up as it is copied: a Fractal
/// creature copy of it is a Zombie on that face alone. A copy of the face up alone is that face.
#[test]
fn a_subtype_one_face_alone_gained_is_that_faces_in_every_copy() {
    let (mut game, table) = game();
    let cx = &mut cx(&mut game);
    let lady = Copiable::of(table.id_of(&LADY)).from_faces(Some(table.id_of(&LADY)), false);
    let first = token(cx, zombie(lady));
    assert_eq!(subtypes(cx, first), [Subtype::Zombie]);
    for back_up in [false, true] {
        assert_eq!(cx.s().obj(first).transformed, back_up);
        // Twice over, so that what the first copy keeps apart is kept apart by the second too.
        let copy = token(cx, fractal(cx.copiable_values(first)));
        let again = token(cx, cx.copiable_values(copy).with_subtype(Subtype::Rogue));
        let of_the_face = token(cx, fractal(cx.copiable_values(first).from_faces(None, false)));
        assert!(!cx.double_faced(of_the_face));
        let (creature, artifact) = (vec![Subtype::Fractal, Subtype::Zombie], vec![Subtype::Fractal]);
        assert_eq!(subtypes(cx, of_the_face), if back_up { artifact.clone() } else { creature.clone() });
        let after = token(cx, fractal(cx.copiable_values(of_the_face)));
        assert_eq!(subtypes(cx, after), if back_up { artifact.clone() } else { creature.clone() });
        for up in [back_up, !back_up] {
            assert_eq!(subtypes(cx, copy), if up { artifact.clone() } else { creature.clone() });
            let rogue = |mut s: Vec<Subtype>| {
                s.insert(1, Subtype::Rogue);
                s
            };
            assert_eq!(subtypes(cx, again), rogue(if up { artifact.clone() } else { creature.clone() }));
            for id in [copy, again] {
                assert!(ops::turn_over(cx, id).expect("nothing is asked"));
            }
        }
        assert!(ops::turn_over(cx, first).expect("nothing is asked"));
    }
}

/// A later exception over the subtypes one face alone has: one that states the creature types replaces it, on every face, one
/// that states card types too, and one that names it again, with the card type, gives it to every face.
#[test]
fn a_later_exception_replaces_or_gives_again_a_subtype_one_face_alone_has() {
    let (mut game, table) = game();
    let cx = &mut cx(&mut game);
    let lady = Copiable::of(table.id_of(&LADY)).from_faces(Some(table.id_of(&LADY)), false);
    let first = token(cx, zombie(lady));
    let values = cx.copiable_values(first);
    assert_eq!((values.extra_subtypes, values.one_face_subtypes.set()), (SubtypeSet::NONE, SubtypeSet::of(&[Subtype::Zombie])));
    let creature = TypeSet::of(&[CardType::Creature]);
    let rogue = SubtypeSet::of(&[Subtype::Rogue]);
    for (made, front, back) in [
        (values.creature_typed(rogue).with_type(CardType::Creature), vec![Subtype::Rogue], vec![Subtype::Rogue]),
        (values.typed(creature, rogue), vec![Subtype::Rogue], vec![Subtype::Rogue]),
        (values.with_type(CardType::Creature).with_subtype(Subtype::Zombie), vec![Subtype::Zombie], vec![Subtype::Zombie]),
    ] {
        let copy = token(cx, made);
        assert_eq!(subtypes(cx, copy), front);
        assert!(ops::turn_over(cx, copy).expect("nothing is asked"));
        assert_eq!(subtypes(cx, copy), back);
    }
}
