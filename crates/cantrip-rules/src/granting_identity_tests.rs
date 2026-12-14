//! Which ability it is that a static ability gives an object (CR 607.5, 113.2c; `Acquired`), when the permanent the static ability is
//! on gets a new timestamp (CR 613.7e-g). The timestamp orders the effect. The ability given is the one it was, with what it exiled
//! linked to it and what it triggered this turn counted, as long as the object has had it; it is another where the giving began anew.

use crate::given_words_tests::{cx, game_with, koh_with, nothing, put, real, BEAR};
use crate::{layers, ops, Game};
use cantrip_api::*;
use cantrip_mechanics::attach::attached_object;
use cantrip_mechanics::statics::{has_delayed_ability, itself, your_creatures};

const GIVEN: &[AbilityDef] = &[
    ability(TAP, nothing, "{T}: Exile a card. Then nothing."),
    ability(TAP, nothing, "{T}: Return the exiled card. Then nothing."),
];

fn the_pair(view: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    has_delayed_ability::<0>(view, source, chars);
    has_delayed_ability::<1>(view, source, chars);
}

/// "Creatures you control have '{T}: Exile a card' and '{T}: Return the exiled card.'"
static LORD: CardDef = CardDef {
    name: "Granting Lord",
    statics: &[static_ability(Layer::Ability, your_creatures, the_pair, "Creatures you control have two linked abilities.")],
    delayed: GIVEN,
    ..BEAR
};
/// The same for the enchanted permanent alone, and for every creature you control though it is attached to one.
static AURA: CardDef = CardDef {
    name: "Granting Aura",
    types: TypeSet::of(&[CardType::Artifact]),
    subtypes: SubtypeSet::of(&[Subtype::Equipment]),
    statics: &[static_ability(Layer::Ability, attached_object, the_pair, "Equipped creature has two linked abilities.")],
    delayed: GIVEN,
    ..CardDef::BLANK
};
static BANNER: CardDef = CardDef {
    name: "Granting Banner",
    statics: &[static_ability(Layer::Ability, your_creatures, the_pair, "Creatures you control have two linked abilities.")],
    ..AURA
};
/// A double-faced card whose front alone is a Lord, and one with nothing on either face.
static LORDS_BACK: CardDef = CardDef { name: "Granting Back", ..BEAR };
static LORDS_FRONT: CardDef = CardDef { name: "Granting Front", back: Some(&LORDS_BACK), ..LORD };
static PLAIN_BACK: CardDef = CardDef { name: "Granting Plain Back", ..BEAR };
static PLAIN: CardDef = CardDef { name: "Granting Plain", back: Some(&PLAIN_BACK), ..BEAR };
/// What gives a static ability that gives others the pair: "[It] gains 'Creatures you control have ...'"
static TEACHER: CardDef = CardDef {
    name: "Granting Teacher",
    delayed: &[granted_static_ability(Layer::Ability, your_creatures, teachers_pair, "Creatures you control have two linked abilities."), GIVEN_0, GIVEN_1],
    ..BEAR
};
const GIVEN_0: AbilityDef = ability(TAP, nothing, "{T}: Exile a card. Then nothing.");
const GIVEN_1: AbilityDef = ability(TAP, nothing, "{T}: Return the exiled card. Then nothing.");
fn teachers_pair(view: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    let card = view.cards().id_of(&TEACHER);
    for k in 1..3 {
        chars.grant_ability_lent(AbilityRef::delayed(card, k), Lent::NONE);
    }
}
/// A card with the pair printed, for Koh to lend.
static PAIRED: CardDef = CardDef { name: "Granting Paired", abilities: GIVEN, ..BEAR };
/// "This creature has the pair", given by its own static ability out of its own text.
static SELF: CardDef = CardDef { name: "Granting Itself", statics: &[static_ability(Layer::Ability, itself, the_pair, "This creature has two linked abilities.")], delayed: GIVEN, ..BEAR };

fn game() -> Game {
    game_with(&[&LORD, &AURA, &BANNER, &LORDS_FRONT, &LORDS_BACK, &PLAIN, &PLAIN_BACK, &TEACHER, &PAIRED, &SELF])
}

/// The abilities `id` has that were given it, each as linked abilities know it and as an instance, as a trigger's and as an
/// activation's limit count it.
fn given(g: &mut Game, id: ObjectId) -> Vec<(Linked, Acquired, AbilityAcquisition)> {
    let cx = cx(g);
    let chars = cx.chars(id);
    (0..chars.abilities.len())
        .filter(|&slot| chars.abilities[slot].is_some())
        .map(|slot| {
            let (acquired, instance) = layers::acquired_instance(cx.cards(), cx.s(), &cx.g.log, id, &chars, slot);
            let by = Linked { object: id, text: cx.cards().linked_card(chars.abilities[slot].expect("an ability").card), acquired };
            (by, instance, layers::instance(cx.cards(), cx.s(), &cx.g.log, id, &chars, slot))
        })
        .collect()
}

/// `id`'s first ability of the pair exiles a new card; how many cards the second finds exiled after `then`.
fn finds_after(g: &mut Game, id: ObjectId, then: impl FnOnce(&mut Game)) -> usize {
    let card = put(g, &BEAR);
    let pair = given(g, id);
    assert_eq!(pair.len(), 2);
    assert_eq!(pair[0].0, pair[1].0, "acquired as part of one effect");
    cantrip_api::Game::exile_with(&mut cx(g), &[card], pair[0].0, false);
    assert_eq!(Query::exiled_with(&cx(g), pair[1].0).len(), 1);
    then(g);
    let pair = given(g, id);
    assert_eq!(pair.len(), 2);
    assert_eq!(pair[0].0, pair[1].0);
    Query::exiled_with(&cx(g), pair[1].0).len()
}

fn become_copy_of(g: &mut Game, id: ObjectId, of: &'static CardDef, duration: Duration) {
    let values = Copiable::of(g.cards.id_of(of));
    cantrip_api::Game::become_copy(&mut cx(g), id, id, values, duration);
}

fn turn_over(g: &mut Game, id: ObjectId) {
    let was = g.state.obj(id).timestamp;
    assert!(ops::turn_over(&mut cx(g), id).expect("nothing is asked"));
    assert!(g.state.obj(id).timestamp > was, "CR 613.7g");
}

fn attach(g: &mut Game, attachment: ObjectId, host: ObjectId) {
    let was = g.state.obj(attachment).timestamp;
    assert!(ops::attach(&mut cx(g), attachment, host));
    assert!(g.state.obj(attachment).timestamp > was, "CR 613.7e");
}

/// A permanent that is a copy of a granter transforms: the copy goes on (CR 707.2), and so do the abilities it gives the others, the
/// abilities it lends itself and those its own text gives it. Each is the same instance and finds what it exiled.
#[test]
fn a_copy_that_transforms_gives_the_abilities_it_gave() {
    let mut g = game();
    let bear = put(&mut g, &BEAR);
    let copy = put(&mut g, &PLAIN);
    become_copy_of(&mut g, copy, &LORD, Duration::EndOfTurn);
    for id in [bear, copy] {
        let before = given(&mut g, id);
        assert_eq!(finds_after(&mut g, id, |g| turn_over(g, copy)), 1);
        assert_eq!(given(&mut g, id), before);
    }

    let koh = real(&g, "Koh, the Face Stealer");
    let copy = put(&mut g, &PLAIN);
    become_copy_of(&mut g, copy, koh, Duration::Indefinite);
    let card = put(&mut g, &PAIRED);
    crate::given_words_tests::choose_for(&mut g, copy, card);
    let lent = |g: &mut Game| given(g, copy).into_iter().filter(|(by, _, _)| by.acquired.lent.is_some()).collect::<Vec<_>>();
    let before = lent(&mut g);
    assert_eq!(before.len(), 2);
    turn_over(&mut g, copy);
    assert_eq!(lent(&mut g), before);
}

/// A copy effect put on it a second time is a new static ability, and what it gives is new, linked to nothing the first gave (CR
/// 607.5) and not limited by it (CR 113.2c, Lazav, the Multifarious's ruling).
#[test]
fn a_second_copy_effect_gives_new_abilities() {
    let mut g = game();
    let bear = put(&mut g, &BEAR);
    let copy = put(&mut g, &BEAR);
    become_copy_of(&mut g, copy, &LORD, Duration::Indefinite);
    let before = given(&mut g, bear);
    assert_eq!(finds_after(&mut g, bear, |g| become_copy_of(g, copy, &LORD, Duration::EndOfTurn)), 0);
    let after = given(&mut g, bear);
    assert_ne!(after[0].1, before[0].1);
    assert_ne!(after[0].2, before[0].2);
}

/// The front face's static ability is lost as the back comes up, and begins anew as the front does: what it gives then is another
/// ability (CR 607.5; Thranduil, the Elvenking's ruling of 2026-06-29: lost and had again, "the link is lost").
#[test]
fn a_face_that_comes_back_gives_new_abilities() {
    let mut g = game();
    let bear = put(&mut g, &BEAR);
    let lord = put(&mut g, &LORDS_FRONT);
    let before = given(&mut g, bear);
    let found = finds_after(&mut g, bear, |g| {
        turn_over(g, lord);
        assert!(given(g, bear).is_empty());
        turn_over(g, lord);
    });
    assert_eq!(found, 0);
    assert_ne!(given(&mut g, bear)[0].1, before[0].1);
}

/// A permanent turned face down has no abilities (CR 708.2a), and turned face up again gives new ones. No card built yet turns one on the
/// battlefield face down, as Ixidron does, so the test does it by hand.
#[test]
fn a_permanent_turned_face_up_again_gives_new_abilities() {
    let mut g = game();
    let bear = put(&mut g, &BEAR);
    let lord = put(&mut g, &LORD);
    let before = given(&mut g, bear);
    let found = finds_after(&mut g, bear, |g| {
        let values = g.cards.face_down_values(FaceDown::Bare);
        g.state.give_new_timestamp(lord);
        g.state.update_obj(lord, |o| (o.face_down, o.marks.face_down_as) = (true, Some(values)));
        assert!(given(g, bear).is_empty());
        ops::turn_face_up(&mut cx(g), lord, PlayerId(0));
    });
    assert_eq!(found, 0);
    assert_ne!(given(&mut g, bear)[0].1, before[0].1);
}

/// An Equipment that gives an ability to the creature it is attached to gives it anew each time it is attached to that creature; one
/// that gives it to every creature you control gives on what it gave, to the creature it leaves, the one it comes to and the rest.
#[test]
fn an_equipment_that_moves_begins_only_what_it_gives_its_host() {
    let mut g = game();
    let (one, other, third) = (put(&mut g, &BEAR), put(&mut g, &BEAR), put(&mut g, &BEAR));
    let equipment = put(&mut g, &AURA);
    attach(&mut g, equipment, one);
    let before = given(&mut g, one);
    let found = finds_after(&mut g, one, |g| {
        attach(g, equipment, other);
        assert!(given(g, one).is_empty());
        attach(g, equipment, one);
    });
    assert_eq!(found, 0);
    assert_ne!(given(&mut g, one)[0].1, before[0].1);
    ops::unattach(&mut cx(&mut g), equipment);
    assert_eq!(given(&mut g, one).len(), 0);

    let banner = put(&mut g, &BANNER);
    attach(&mut g, banner, one);
    for creature in [one, other, third] {
        let before = given(&mut g, creature);
        let from = if g.state.obj(banner).attached_to == Some(one) { other } else { one };
        assert_eq!(finds_after(&mut g, creature, |g| attach(g, banner, from)), 1);
        assert_eq!(given(&mut g, creature), before);
    }
}

/// A granter that leaves and comes back is a new object with a new static ability (CR 400.7; Nadu, Winged Wisdom's ruling), and two
/// granters at once give two pairs, each linked only within itself.
#[test]
fn another_granter_gives_other_abilities() {
    let mut g = game();
    let bear = put(&mut g, &BEAR);
    let lord = put(&mut g, &LORD);
    let found = finds_after(&mut g, bear, |g| {
        cantrip_api::Game::return_to_hand(&mut cx(g), &[lord]);
        put(g, &LORD);
    });
    assert_eq!(found, 0);
    put(&mut g, &LORD);
    let both = given(&mut g, bear);
    assert_eq!(both.len(), 4);
    assert_eq!(both[0].0, both[1].0);
    assert_eq!(both[2].0, both[3].0);
    assert_ne!(both[0].0, both[2].0);
    assert_ne!(both[0].1, both[2].1);
}

/// A text change on the granter changes the words of what it gives and not which ability it is (CR 612.1).
#[test]
fn a_text_changed_granter_gives_the_abilities_it_gave() {
    let mut g = game();
    let bear = put(&mut g, &BEAR);
    let lord = put(&mut g, &LORD);
    let before = given(&mut g, bear);
    crate::given_words_tests::change(&mut g, lord, Subtype::Goblin, Subtype::Elf);
    assert_eq!(given(&mut g, bear), before);
}

/// A granter another card merges with, over it or under it, is the same permanent (CR 731.2c) and has the static ability still (CR
/// 702.140e), so it gives what it gave.
#[test]
fn a_merged_granter_gives_the_abilities_it_gave() {
    for on_top in [true, false] {
        let mut g = game();
        let bear = put(&mut g, &BEAR);
        let lord = put(&mut g, &LORD);
        let before = given(&mut g, bear);
        let found = finds_after(&mut g, bear, |g| {
            let (own_face, card) = (g.cards.id_of(&LORD), g.cards.id_of(&PLAIN));
            let timestamp = g.state.timestamp();
            let part = cantrip_state::MergedPart { card, face: card, token: false, commander_id: None, copy: None, on_top, timestamp, prior: None, melded: false };
            g.state.set_merge(lord, cantrip_state::Merge { own_face, own_token: false, own_commander_id: None, own_face_down: None, parts: vec![part] });
        });
        assert_eq!(found, 1, "on top: {on_top}");
        assert_eq!(given(&mut g, bear), before, "on top: {on_top}");
    }
}

/// A static ability an effect gave its object is that effect's, whatever new timestamp the object gets; given again, it is another.
#[test]
fn a_given_static_ability_gives_by_the_effect_that_gave_it() {
    let mut g = game();
    let bear = put(&mut g, &BEAR);
    let holder = put(&mut g, &PLAIN);
    let teach = |g: &mut Game| {
        let ability = AbilityRef::delayed(g.cards.id_of(&TEACHER), 0);
        cantrip_api::Game::add_effect(&mut cx(g), holder, holder, EffectKind::AddAbility(ability), Duration::EndOfTurn);
    };
    teach(&mut g);
    let before = given(&mut g, bear);
    assert_eq!(finds_after(&mut g, bear, |g| turn_over(g, holder)), 1);
    assert_eq!(given(&mut g, bear), before);
    g.state.effects_retain(|_| false);
    teach(&mut g);
    assert_ne!(given(&mut g, bear)[0].1, before[0].1);
}

/// What its own static ability gives an object out of its own text is linked as its text is (CR 607.1a), and its instance is as
/// steady as the rest; Koh's lending too, though nothing else tells it from its timestamp.
#[test]
fn what_an_object_gives_itself_is_the_same_under_a_new_timestamp() {
    let mut g = game();
    let itself = put(&mut g, &SELF);
    let (koh, _) = koh_with(&mut g, &PAIRED);
    for id in [itself, koh] {
        let before = given(&mut g, id);
        g.state.give_new_timestamp(id);
        assert_eq!(given(&mut g, id), before);
    }
}
