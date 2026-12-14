//! Which ability it is that an effect gives an object (CR 607.5, 113.2c; `Acquired`): the one it was, with what it exiled linked to
//! it and what it triggered this turn counted, as long as the object has had it - though the permanent whose static ability gives it
//! gets a new timestamp (CR 613.7e-g), which orders the effect and names nothing - and another once the object lost it and has it
//! again, by whatever way (`given`; the rulings of Thranduil, the Elvenking and Conspicuous Snoop).

use crate::given_words_tests::{cx, game_with, koh_with, nothing, put, real, to_priority, BEAR};
use crate::{layers, ops, phasing, Game, StateCheck};
use cantrip_api::*;
use cantrip_mechanics::attach::attached_object;
use cantrip_mechanics::statics::{has_delayed_ability, itself, your_creatures, your_creatures_during_your_turn};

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
        chars.grant_ability_from(AbilityRef::delayed(card, k), ObjectId::NONE);
    }
}
/// A card with the pair printed, for Koh to lend.
static PAIRED: CardDef = CardDef { name: "Granting Paired", abilities: GIVEN, ..BEAR };
/// The same cast prototyped.
static PROTOTYPE: CardDef = CardDef { name: "Granting Prototype", prototype: Some(Prototype { cost: mana("{1}{U}"), power: 1, toughness: 1, text: "Prototype {1}{U} \u{2014} 1/1" }), ..PAIRED };
/// "This creature has the pair", given by its own static ability out of its own text.
static SELF: CardDef = CardDef { name: "Granting Itself", statics: &[static_ability(Layer::Ability, itself, the_pair, "This creature has two linked abilities.")], delayed: GIVEN, ..BEAR };

/// "As long as equipped creature is tapped, it has [the pair]."
static STRAP: CardDef = CardDef {
    name: "Granting Strap",
    statics: &[static_ability(Layer::Ability, tapped_host, the_pair, "As long as equipped creature is tapped, it has two linked abilities.")],
    ..AURA
};
fn tapped_host(view: &dyn LayerQuery, source: ObjectId, id: ObjectId, chars: &Chars) -> bool {
    attached_object(view, source, id, chars) && view.state().obj(id).tapped
}
/// A Room whose doors each give the pair, the left one another door's worth besides.
static LEFT_DOOR: CardDef = CardDef {
    name: "Granting Left Door",
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Room]),
    statics: &[static_ability(Layer::PtModify, itself, unchanged, "Nothing."), static_ability(Layer::Ability, your_creatures, the_pair, "Creatures you control have two linked abilities.")],
    delayed: GIVEN,
    ..CardDef::BLANK
};
static RIGHT_DOOR: CardDef = CardDef { name: "Granting Right Door", statics: &[static_ability(Layer::Ability, your_creatures, the_pair, "Creatures you control have two linked abilities.")], ..LEFT_DOOR };
static ROOM: CardDef = CardDef { name: "Granting Left Door // Granting Right Door", split: Some((&LEFT_DOOR, &RIGHT_DOOR)), statics: &[], delayed: &[], ..LEFT_DOOR };
fn unchanged(_: &dyn LayerQuery, _: ObjectId, _: &mut Chars) {}
/// "Creatures you control have '{T}: Add {G}.'"
static LANTERN: CardDef = CardDef {
    name: "Granting Lantern",
    statics: &[static_ability(Layer::Ability, your_creatures, has_delayed_ability::<0>, "Creatures you control have a mana ability.")],
    delayed: &[mana_ability(TAP, add_any_color(1), "{T}: Add one mana of any color.")],
    ..BEAR
};

/// "Creatures you control have '{0}: Add {G}. Activate only once each turn.'"
static LAMP: CardDef = CardDef {
    name: "Granting Lamp",
    delayed: &[mana_ability(Cost::NONE, add(Mana::G), "{0}: Add {G}. Activate only once each turn.").once_each_turn()],
    ..LANTERN
};
/// Locus of Enlightenment, with a plain mana ability.
static LOCUS: CardDef = CardDef {
    name: "Granting Locus",
    statics: &[static_ability(Layer::Ability, itself, has_delayed_ability::<0>, "This has \"{0}: Add {G}.\" You may activate it only once each turn.")],
    delayed: &[mana_ability(Cost::NONE, add(Mana::G), "{0}: Add {G}.")],
    granted_once_each_turn: Some(|_, _, _| 1),
    ..BEAR
};
/// "During your turn, creatures you control have [the pair]."
static DAYLIGHT: CardDef = CardDef {
    name: "Granting Daylight",
    statics: &[static_ability(Layer::Ability, your_creatures_during_your_turn, the_pair, "During your turn, creatures you control have two linked abilities.")],
    ..LORD
};

/// "As long as the number of coins flipped is even, creatures you control have [the pair]."
static EVEN: CardDef = CardDef {
    name: "Granting Even",
    statics: &[static_ability(Layer::Ability, after_even_flips, the_pair, "As long as the number of coins flipped is even, creatures you control have two linked abilities.")],
    ..LORD
};
fn after_even_flips(view: &dyn LayerQuery, source: ObjectId, id: ObjectId, chars: &Chars) -> bool {
    your_creatures(view, source, id, chars) && view.history().count(EventQuery::kind(EventMask::COIN_FLIPPED)) % 2 == 0
}
/// "During your turn, this has an ability lent from itself."
static MORNING: CardDef = CardDef {
    name: "Granting Morning",
    statics: &[static_ability(Layer::Ability, itself_during_your_turn, lent_by_itself, "During your turn, this has an ability.")],
    delayed: GIVEN,
    ..BEAR
};
fn itself_during_your_turn(view: &dyn LayerQuery, source: ObjectId, id: ObjectId, chars: &Chars) -> bool {
    source == id && your_creatures_during_your_turn(view, source, id, chars)
}
fn lent_by_itself(view: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    chars.grant_ability_from(AbilityRef::delayed(view.state().obj(source).card, 0), source);
}

fn game() -> Game {
    game_with(&[&EVEN, &MORNING, &LAMP, &LOCUS, &DAYLIGHT, &LORD, &AURA, &BANNER, &LORDS_FRONT, &LORDS_BACK, &PLAIN, &PLAIN_BACK, &TEACHER, &PAIRED, &SELF, &STRAP, &LEFT_DOOR, &RIGHT_DOOR, &ROOM, &LANTERN, &PROTOTYPE])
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

/// `id`'s first ability of the pair, the last two it has, exiles a new card; how many cards the second finds exiled after `then`, and
/// that the limits of both count anew exactly when it finds none. The pair had then is linked within itself as the first was.
fn finds_after(g: &mut Game, id: ObjectId, then: impl FnOnce(&mut Game)) -> usize {
    let pair = |g: &mut Game| {
        let all = given(g, id);
        let pair = [all[all.len() - 2], all[all.len() - 1]];
        assert_eq!(pair[0].0, pair[1].0, "acquired as part of one effect");
        pair
    };
    let exile = |g: &mut Game, by: Linked| {
        let card = put(g, &BEAR);
        cantrip_api::Game::exile_with(&mut cx(g), &[card], by, false);
    };
    let before = pair(g);
    let already = Query::exiled_with(&cx(g), before[1].0).len();
    exile(g, before[0].0);
    assert_eq!(Query::exiled_with(&cx(g), before[1].0).len(), already + 1);
    then(g);
    let after = pair(g);
    let found = Query::exiled_with(&cx(g), after[1].0).len().saturating_sub(already);
    for k in 0..2 {
        assert_eq!(after[k].1 == before[k].1, found == 1, "a trigger's limit");
        assert_eq!(after[k].2 == before[k].2, found == 1, "an activation's limit");
    }
    let now = Query::exiled_with(&cx(g), after[1].0).len();
    exile(g, after[0].0);
    assert_eq!(Query::exiled_with(&cx(g), after[1].0).len(), now + 1);
    found
}

/// `id` loses all abilities until end of turn.
fn lose_all(g: &mut Game, id: ObjectId) {
    cantrip_api::Game::add_effect(&mut cx(g), id, id, EffectKind::LoseAllAbilities, Duration::EndOfTurn);
}

/// The effects that last until end of turn end, as in the cleanup step.
fn end_of_turn(g: &mut Game) {
    g.state.effects_retain(|e| e.duration != Duration::EndOfTurn);
    ops::settle_lasting_and_control(&mut cx(g));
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
    let lent = |g: &mut Game| given(g, copy).into_iter().filter(|(by, _, _)| by.acquired.donor != ObjectId::NONE).collect::<Vec<_>>();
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
        cx(g).state_changed();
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

/// CR 607.5, 113.2c: whatever made an object lose an ability and have it again, it is another: its granter lost its own abilities, or
/// was a copy of something else, for a while; the object itself lost all it had, or another player controlled it; the granter phased
/// out and in; or the object did, whom no other object's ability affects meanwhile (CR 702.26b).
#[test]
fn an_ability_lost_and_had_again_is_another() {
    type Way = fn(&mut Game, ObjectId, ObjectId);
    let ways: [(&str, Way, Way); 6] = [
        ("the granter loses all abilities", |g, lord, _| lose_all(g, lord), |g, _, _| end_of_turn(g)),
        ("the granter is a copy", |g, lord, _| become_copy_of(g, lord, &BEAR, Duration::EndOfTurn), |g, _, _| end_of_turn(g)),
        ("the object loses all abilities", |g, _, bear| lose_all(g, bear), |g, _, _| end_of_turn(g)),
        ("the object leaves the group", |g, _, bear| assert!(cantrip_api::Game::gain_control(&mut cx(g), bear, bear, PlayerId(1), Duration::EndOfTurn)), |g, _, _| end_of_turn(g)),
        ("the granter phases out", |g, lord, _| phasing::phase_out(&mut cx(g), &[lord], None, false), |g, _, _| phasing::untap_step(&mut cx(g), PlayerId(0))),
        ("the object phases out", |g, _, bear| phasing::phase_out(&mut cx(g), &[bear], None, false), |g, _, _| phasing::untap_step(&mut cx(g), PlayerId(0))),
    ];
    for (way, lose, regain) in ways {
        let mut g = game();
        let bear = put(&mut g, &BEAR);
        let lord = put(&mut g, &LORD);
        let found = finds_after(&mut g, bear, |g| {
            lose(g, lord, bear);
            assert!(layers::given_now(g.cards, &g.state, &g.log, bear).is_empty(), "{way}");
            regain(g, lord, bear);
        });
        assert_eq!(found, 0, "{way}");
        // And each time anew.
        let found = finds_after(&mut g, bear, |g| {
            lose(g, lord, bear);
            regain(g, lord, bear);
        });
        assert_eq!(found, 0, "{way}, again");
    }
}

/// A granter whose copy effect another covered for a while gives anew as the first shows again.
#[test]
fn a_copy_effect_that_shows_again_gives_new_abilities() {
    let mut g = game();
    let bear = put(&mut g, &BEAR);
    let copy = put(&mut g, &BEAR);
    become_copy_of(&mut g, copy, &LORD, Duration::Indefinite);
    let found = finds_after(&mut g, bear, |g| {
        become_copy_of(g, copy, &PAIRED, Duration::EndOfTurn);
        assert!(given(g, bear).is_empty());
        end_of_turn(g);
    });
    assert_eq!(found, 0);
}

/// The abilities a copy effect gives a permanent as its text are linked as long as it copies that object (Nascent Metamorph's ruling of
/// 2020-04-17): covered by another copy effect for a while it did not, and losing all abilities for a while it did.
#[test]
fn a_copied_text_is_linked_as_long_as_it_is_copied() {
    for covered in [true, false] {
        let mut g = game();
        let copy = put(&mut g, &BEAR);
        become_copy_of(&mut g, copy, &PAIRED, Duration::Indefinite);
        let found = finds_after(&mut g, copy, |g| {
            if covered {
                become_copy_of(g, copy, &BEAR, Duration::EndOfTurn);
            } else {
                lose_all(g, copy);
            }
            assert!(given(g, copy).is_empty());
            end_of_turn(g);
        });
        assert_eq!(found, usize::from(!covered), "covered: {covered}");
    }
}

/// An object's own printed abilities are linked by being printed on it (CR 607.1): lost for a while they are the ones they were, and so is
/// what its own static ability gives it out of its own text (CR 607.1a), as linked abilities know it.
#[test]
fn printed_abilities_had_again_are_the_same() {
    let mut g = game();
    let paired = put(&mut g, &PAIRED);
    let found = finds_after(&mut g, paired, |g| {
        lose_all(g, paired);
        assert!(given(g, paired).is_empty());
        end_of_turn(g);
    });
    assert_eq!(found, 1);
    assert!(g.state.given.is_empty());
    let itself = put(&mut g, &SELF);
    let link = given(&mut g, itself)[0].0;
    lose_all(&mut g, itself);
    end_of_turn(&mut g);
    assert_eq!(given(&mut g, itself)[0].0, link);
}

/// The abilities Koh, the Face Stealer lends itself of the last chosen card are lost with all the others, and as another card is the last
/// chosen one for a moment, within one resolution too (CR 608.2c). What Koh and a resolved effect gave a permanent itself it has still as it
/// phases in (CR 702.26d, 702.26f).
#[test]
fn lent_abilities_had_again_are_others() {
    type Way = fn(&mut Game, ObjectId, [ObjectId; 2]);
    let ways: [(&str, Way, usize); 4] = [
        ("loses all", |g, koh, _| { lose_all(g, koh); assert!(given(g, koh).len() < 2); end_of_turn(g) }, 0),
        ("another is chosen between", |g, koh, [first, other]| {
            let by = g.cards.linked_to(&g.state, koh);
            g.check = StateCheck { depth: 1, resolving: Some(koh), ..StateCheck::NONE };
            cantrip_api::Game::remember_chosen_object(&mut cx(g), by, other);
            cantrip_api::Game::remember_chosen_object(&mut cx(g), by, first);
            g.check = StateCheck::NONE;
        }, 0),
        ("the same is chosen", |g, koh, [first, _]| {
            let by = g.cards.linked_to(&g.state, koh);
            cantrip_api::Game::remember_chosen_object(&mut cx(g), by, first);
        }, 1),
        ("phases out", |g, koh, _| { phasing::phase_out(&mut cx(g), &[koh], None, false); phasing::untap_step(&mut cx(g), PlayerId(0)) }, 1),
    ];
    for (way, then, found) in ways {
        let mut g = game();
        let (koh, card) = koh_with(&mut g, &PAIRED);
        let other = put(&mut g, &BEAR);
        let by = g.cards.linked_to(&g.state, koh);
        let other = cantrip_api::Game::exile_with(&mut cx(&mut g), &[other], by, false)[0];
        assert_eq!(finds_after(&mut g, koh, |g| then(g, koh, [card, other])), found, "{way}");
    }
    let mut g = game();
    let bear = put(&mut g, &BEAR);
    for k in 0..2 {
        let ability = AbilityRef { card: g.cards.id_of(&PAIRED), index: k };
        let mut effect = cx(&mut g);
        effect.g.effect_scope = None;
        cantrip_api::Game::add_effect(&mut effect, bear, bear, EffectKind::AddAbility(ability), Duration::Indefinite);
    }
    let timestamp = g.state.effects[0].timestamp;
    for at in 0..2 {
        let e = g.state.effects[at];
        g.state.effect_set(at, ContinuousEffect { timestamp, ..e });
    }
    let found = finds_after(&mut g, bear, |g| {
        phasing::phase_out(&mut cx(g), &[bear], None, false);
        phasing::untap_step(&mut cx(g), PlayerId(0));
    });
    assert_eq!(found, 1, "a resolved effect goes on");
    let found = finds_after(&mut g, bear, |g| {
        lose_all(g, bear);
        end_of_turn(g);
    });
    assert_eq!(found, 0, "and what it gives was lost");
}

/// An ability still on the stack as its object phases out exiles a card with the one its object has again as it phases in, or with the one
/// it lost (CR 702.26b, 702.26d): its own static ability's, and another object's.
#[test]
fn a_card_exiled_while_the_object_is_phased_out() {
    for own in [true, false] {
        let mut g = game();
        let id = if own { koh_with(&mut g, &PAIRED).0 } else { put(&mut g, &BEAR) };
        if !own {
            put(&mut g, &LORD);
        }
        let by = given(&mut g, id).last().expect("the pair").0;
        let card = put(&mut g, &BEAR);
        phasing::phase_out(&mut cx(&mut g), &[id], None, false);
        cantrip_api::Game::exile_with(&mut cx(&mut g), &[card], by, false);
        phasing::untap_step(&mut cx(&mut g), PlayerId(0));
        let now = given(&mut g, id).last().expect("the pair").0;
        assert_eq!(Query::exiled_with(&cx(&mut g), now).len(), usize::from(own), "own: {own}");
    }
}

/// What one instruction takes away and gives back was never lost (CR 608.2c), and what two do was.
#[test]
fn an_instruction_is_one_moment() {
    for (one, found) in [(true, 1), (false, 0)] {
        let mut g = game();
        let bear = put(&mut g, &BEAR);
        let lord = put(&mut g, &LORD);
        let after = finds_after(&mut g, bear, |g| {
            g.check = StateCheck { depth: 1, resolving: Some(lord), ..StateCheck::NONE };
            let mut away_and_back = |g: &mut dyn cantrip_api::Game| {
                for player in [PlayerId(1), PlayerId(0)] {
                    g.add_effect(lord, bear, EffectKind::Control(player), Duration::EndOfTurn);
                    if !one {
                        g.end_sentence();
                    }
                }
                Ok(())
            };
            if one {
                cantrip_api::Game::one_instruction(&mut cx(g), &mut away_and_back).expect("nothing is asked");
            } else {
                away_and_back(&mut cx(g)).expect("nothing is asked");
            }
            g.check = StateCheck::NONE;
        });
        assert_eq!(after, found, "one instruction: {one}");
    }
}

/// A Room's door locked and unlocked again gives anew; the other door's abilities are those they were (CR 709.5).
#[test]
fn a_door_unlocked_again_gives_new_abilities() {
    for (door, found) in [(DOOR_RIGHT, 0), (DOOR_LEFT, 1)] {
        let mut g = game();
        let bear = put(&mut g, &BEAR);
        let room = put(&mut g, &ROOM);
        g.state.update_obj(room, |o| o.marks.doors = DOOR_LEFT | DOOR_RIGHT);
        // `put` sees only the static abilities of the card itself, and a Room's are its doors'.
        g.state.see_statics();
        assert_eq!(given(&mut g, bear).len(), 4);
        // The pair `finds_after` follows is the right door's.
        let after = finds_after(&mut g, bear, |g| {
            cantrip_api::Game::lock_door(&mut cx(g), room, door);
            assert_eq!(given(g, bear).len(), 2);
            cantrip_api::Game::unlock_door(&mut cx(g), room, door, PlayerId(0));
        });
        assert_eq!(after, found, "door {door}");
    }
}

/// "As long as equipped creature is tapped, it has ...": lost as it untaps, whatever the Equipment does meanwhile, and another as it is tapped
/// again; still the same where nothing but the Equipment's timestamp changed.
#[test]
fn an_ability_with_a_condition_ends_with_it() {
    let mut g = game();
    let (one, other) = (put(&mut g, &BEAR), put(&mut g, &BEAR));
    let strap = put(&mut g, &STRAP);
    attach(&mut g, strap, one);
    g.state.update_obj(one, |o| o.tapped = true);
    let found = finds_after(&mut g, one, |g| {
        cantrip_api::Game::untap(&mut cx(g), one);
        attach(g, strap, other);
        attach(g, strap, one);
        assert!(given(g, one).is_empty());
        cantrip_api::Game::tap(&mut cx(g), one);
    });
    assert_eq!(found, 0);
}

/// What ends with no instruction is seen as it ends: an effect whose duration is over, and a condition only an event or a batch of them
/// tells - the ability had again by the next instruction, or the next event, is another.
#[test]
fn what_ends_by_itself_is_seen_as_it_ends() {
    let mut g = game();
    let bear = put(&mut g, &BEAR);
    g.state.update_obj(bear, |o| (o.owner, o.controller) = (PlayerId(1), PlayerId(1)));
    put(&mut g, &LORD);
    let gain = |g: &mut Game| assert!(cantrip_api::Game::gain_control(&mut cx(g), bear, bear, PlayerId(0), Duration::EndOfTurn));
    gain(&mut g);
    let found = finds_after(&mut g, bear, |g| {
        end_of_turn(g);
        gain(g);
    });
    assert_eq!(found, 0, "control lapsed");

    for batch in [false, true] {
        let mut g = game();
        let bear = put(&mut g, &BEAR);
        put(&mut g, &DAYLIGHT);
        let found = finds_after(&mut g, bear, |g| {
            for active in [PlayerId(1), PlayerId(0)] {
                g.state.update_turn(|t| t.active = active);
                let flip = Event::CoinFlipped { player: PlayerId(0), result: CoinFlip::WonHeads };
                if batch {
                    cx(g).record_batch(&[flip, flip]);
                } else {
                    cx(g).record(flip);
                }
            }
        });
        assert_eq!(found, 0, "batch: {batch}");
    }
}

/// A change told by a batch of events alone, or by an event alone, though nothing else changed: an ability had while the number of coins
/// flipped is even is lost with one and had again with the next. And an effect that ends leaves no event where it only said what
/// something is.
#[test]
fn what_is_lost_with_nothing_but_an_event_or_a_duration_is_seen() {
    let mut g = game();
    let bear = put(&mut g, &BEAR);
    put(&mut g, &EVEN);
    let flip = Event::CoinFlipped { player: PlayerId(0), result: CoinFlip::WonHeads };
    let found = finds_after(&mut g, bear, |g| {
        cx(g).record_batch(&[flip]);
        cx(g).record(flip);
    });
    assert_eq!(found, 0, "a batch");

    let mut g = game();
    let plain = put(&mut g, &AURA);
    put(&mut g, &LORD);
    let animate = |g: &mut Game| cantrip_api::Game::add_effect(&mut cx(g), plain, plain, EffectKind::AddTypes(TypeSet::of(&[CardType::Creature])), Duration::EndOfTurn);
    animate(&mut g);
    let found = finds_after(&mut g, plain, |g| {
        end_of_turn(g);
        animate(g);
    });
    assert_eq!(found, 0, "no creature meanwhile");
}

/// While several changes are one (`GameState::settle_held`), an event among them tells nothing yet.
#[test]
fn what_is_held_as_one_change_is_one_moment() {
    let mut g = game();
    let bear = put(&mut g, &BEAR);
    put(&mut g, &LORD);
    let found = finds_after(&mut g, bear, |g| {
        g.state.settle_held.set(1);
        for player in [PlayerId(1), PlayerId(0)] {
            g.state.update_obj(bear, |o| o.controller = player);
            cx(g).record(Event::CoinFlipped { player, result: CoinFlip::WonHeads });
        }
        g.state.settle_held.set(0);
    });
    assert_eq!(found, 1);
}

/// The list as it was found to be so is asked again once a write of it is undone (CR 734.1), though the board is the one it was found of.
#[test]
fn an_undone_finding_is_found_again() {
    let mut g = game();
    let bear = put(&mut g, &BEAR);
    let lord = put(&mut g, &LORD);
    let by = given(&mut g, bear)[0].0;
    let card = put(&mut g, &BEAR);
    cantrip_api::Game::exile_with(&mut cx(&mut g), &[card], by, false);
    g.state.update_obj(lord, |o| o.controller = PlayerId(1));
    let mark = g.state.mark();
    crate::given::sync(&mut cx(&mut g));
    assert!(g.state.given.iter().all(|g| !g.had));
    g.state.revert(mark);
    assert!(g.state.given.iter().any(|g| g.had));
    crate::given::sync(&mut cx(&mut g));
    assert!(g.state.given.iter().all(|g| !g.had));
}

/// What its own ability gives an object that was used while it was phased out is as it was for what it has as it phases in, and for
/// nothing it has only later.
#[test]
fn what_is_had_after_phasing_in_only_is_another() {
    for active in [PlayerId(0), PlayerId(1)] {
        let mut g = game();
        let own = put(&mut g, &MORNING);
        let by = given(&mut g, own)[0].0;
        let card = put(&mut g, &BEAR);
        phasing::phase_out(&mut cx(&mut g), &[own], None, false);
        cantrip_api::Game::exile_with(&mut cx(&mut g), &[card], by, false);
        g.state.update_turn(|t| t.active = active);
        phasing::untap_step(&mut cx(&mut g), PlayerId(0));
        assert_eq!(given(&mut g, own).is_empty(), active == PlayerId(1));
        g.state.update_turn(|t| t.active = PlayerId(0));
        cx(&mut g).state_changed();
        let now = given(&mut g, own)[0].1;
        assert_eq!(now == by.acquired, active == PlayerId(0), "{now:?}");
    }
}

/// `id`'s options to activate an ability, of the player whose priority it is.
fn activations(g: &mut Game, id: ObjectId) -> Vec<ActionOption> {
    crate::actions::priority_options(&mut cx(g), PlayerId(0)).into_iter().filter(|o| o.source == Some(id) && o.kind == ActionKind::ActivateAbility).collect()
}

/// A limit of a mana ability, its own or the one Locus of Enlightenment's text puts on each it lends itself, is of the ability: one had again
/// the same turn may be activated again (CR 602.5b, 113.2c).
#[test]
fn a_mana_ability_had_again_may_be_activated_again() {
    for locus in [false, true] {
        let mut g = game();
        let (id, granter) = if locus {
            let id = put(&mut g, &LOCUS);
            (id, id)
        } else {
            (put(&mut g, &BEAR), put(&mut g, &LAMP))
        };
        to_priority(&mut g);
        let r = g.pending().cloned().expect("a question");
        let RequestKind::Priority { options } = &r.kind else { panic!("priority") };
        let tap = options.iter().find(|o| o.kind == ActionKind::ActivateAbility && o.source == Some(id)).expect("the mana ability");
        g.answer(r.id, r.player, Answer::Act(Action::of(tap))).expect("a legal answer");
        to_priority(&mut g);
        assert_eq!(g.state.player(PlayerId(0)).pool.get(Mana::G), 1);
        assert!(activations(&mut g, id).is_empty(), "once each turn");
        lose_all(&mut g, granter);
        end_of_turn(&mut g);
        assert_eq!(activations(&mut g, id).len(), 1, "locus: {locus}");
    }
}

/// A permission the copied text gave, used, is that copying's: "once during each of your turns" counts anew as the copy effect shows again.
#[test]
fn a_permission_used_is_the_copying_s() {
    let mut g = game();
    let copy = put(&mut g, &BEAR);
    become_copy_of(&mut g, copy, &PAIRED, Duration::Indefinite);
    let text = g.cards.id_of(&PAIRED);
    let instance = g.state.copy_acquired(copy, text);
    let by = Grant { object: copy, ability: AbilityRef { card: g.cards.id_of(&PAIRED), index: 0 } };
    cx(&mut g).record_by(Event::PaidAlternative { spell: copy, by }, AbilityInstance::new(by.ability, instance).acquisition);
    become_copy_of(&mut g, copy, &BEAR, Duration::EndOfTurn);
    end_of_turn(&mut g);
    assert_ne!(g.state.copy_acquired(copy, text), instance);
}

/// Whatever way a card becomes linked to an ability it is remembered by it: exiled by a replacement effect (CR 607.2b: Valgavoth, Terror
/// Eater's), a merged permanent's component too, linked as it is in exile already, or chosen.
#[test]
fn every_way_of_linking_is_remembered() {
    for way in 0..5 {
        let mut g = game();
        let eater = put(&mut g, &BEAR);
        let text = real(&g, "Valgavoth, Terror Eater");
        become_copy_of(&mut g, eater, text, Duration::Indefinite);
        let theirs = put(&mut g, &BEAR);
        g.state.update_obj(theirs, |o| (o.owner, o.controller) = (PlayerId(1), PlayerId(1)));
        let by = g.cards.linked_to(&g.state, eater);
        match way {
            0 | 1 | 4 => {
                if way != 0 {
                    // The fifth is a token merged with a card: the card alone is exiled.
                    g.state.update_obj(theirs, |o| o.token = way == 4);
                    let (own_face, card) = (g.cards.id_of(&BEAR), g.cards.id_of(&PLAIN));
                    let timestamp = g.state.timestamp();
                    let part = cantrip_state::MergedPart { card, face: card, token: false, commander_id: None, copy: None, on_top: way == 1, timestamp, prior: None, melded: false };
                    g.state.set_merge(theirs, cantrip_state::Merge { own_face, own_token: way == 4, own_commander_id: None, own_face_down: None, parts: vec![part] });
                }
                cantrip_api::Game::destroy_all(&mut cx(&mut g), &[theirs]);
                assert_eq!(Query::exiled_with(&cx(&mut g), by).len(), 1 + usize::from(way == 1));
            }
            2 => {
                let exiled = cantrip_api::Game::exile_all(&mut cx(&mut g), &[theirs]);
                cantrip_api::Game::link_exiled(&mut cx(&mut g), &exiled, by);
                assert_eq!(Query::exiled_with(&cx(&mut g), by).len(), 1);
            }
            _ => {
                cantrip_api::Game::remember_chosen_object(&mut cx(&mut g), by, theirs);
                assert_eq!(g.state.chosen_object(by), Some(theirs));
            }
        }
        become_copy_of(&mut g, eater, &BEAR, Duration::EndOfTurn);
        end_of_turn(&mut g);
        let now = g.cards.linked_to(&g.state, eater);
        assert_ne!(now, by, "way {way}");
        assert!(Query::exiled_with(&cx(&mut g), now).is_empty() && g.state.chosen_object(now).is_none());
    }
}

/// Nothing is kept of an ability nobody has used, nor of a plain mana ability, and what was kept goes with the object that gives it or has it.
#[test]
fn only_what_is_remembered_is_kept() {
    let mut g = game();
    let bear = put(&mut g, &BEAR);
    let lord = put(&mut g, &LORD);
    let lantern = put(&mut g, &LANTERN);
    lose_all(&mut g, lord);
    end_of_turn(&mut g);
    assert!(g.state.given.is_empty());
    let AbilityDef::Activated(plain) = g.cards.ability(AbilityRef::delayed(g.cards.id_of(&LANTERN), 0)) else { unreachable!() };
    assert!(!crate::given::remembered(&cx(&mut g), bear, plain));
    for leaves in [lord, bear] {
        let mut g = g.clone();
        let by = given(&mut g, bear)[0].0;
        let card = put(&mut g, &BEAR);
        cantrip_api::Game::exile_with(&mut cx(&mut g), &[card], by, false);
        assert!(!g.state.given.is_empty());
        cantrip_api::Game::return_to_hand(&mut cx(&mut g), &[leaves]);
        assert!(g.state.given.is_empty(), "{:?}", g.state.given);
    }
    let _ = lantern;
}

/// The position before an ability was lost, gone back to, has it as it was, and losing it from there is told again (CR 734.1).
#[test]
fn going_back_to_before_it_was_lost_has_it_as_it_was() {
    let mut g = game();
    let bear = put(&mut g, &BEAR);
    let lord = put(&mut g, &LORD);
    let by = given(&mut g, bear)[0].0;
    let card = put(&mut g, &BEAR);
    cantrip_api::Game::exile_with(&mut cx(&mut g), &[card], by, false);
    let mark = g.state.mark();
    let mut names = Vec::new();
    for _ in 0..2 {
        lose_all(&mut g, lord);
        end_of_turn(&mut g);
        names.push(given(&mut g, bear)[0].0);
        assert_ne!(names.last(), Some(&by));
        g.state.revert(mark);
        assert_eq!(given(&mut g, bear)[0].0, by);
    }
    assert_eq!(names[0], names[1]);
}

/// What a card entered as a copy of it copies as any permanent does that became a copy: covered by another copy effect for a while, it has
/// the text again as another (Nascent Metamorph's and Crystalline Resonance's rulings of 2020-04-17: "If it stops being a copy of that object
/// and then becomes a copy again later, the link is lost"), each time, and whatever was chosen for it as it entered is undefined (CR 607.5a).
/// What a token was made as is its own (Mirrorweave's ruling: "the original characteristics of that token"), and so are the text a card
/// prints, cast prototyped too (CR 719.3b), and that of a card merged with the copy (CR 702.140e).
#[test]
fn a_text_a_card_entered_with_as_a_copy_is_had_anew() {
    let entered = |g: &mut Game, id: ObjectId, of: &'static CardDef| {
        let values = Copiable::of(g.cards.id_of(of));
        g.state.update_obj(id, |o| o.copy = Some(values));
    };
    let cover = |g: &mut Game, id: ObjectId| {
        become_copy_of(g, id, &BEAR, Duration::EndOfTurn);
        assert!(given(g, id).is_empty());
        end_of_turn(g);
    };
    let mut g = game();
    let (clone, token) = (put(&mut g, &PLAIN), put(&mut g, &PLAIN));
    for id in [clone, token] {
        entered(&mut g, id, &PAIRED);
    }
    g.state.update_obj(token, |o| o.token = true);
    let chosen = put(&mut g, &BEAR);
    let by = g.cards.linked_to(&g.state, clone);
    g.state.update_obj(clone, |o| o.marks.choices = <cantrip_state::Choices as cantrip_state::ChoiceRecord>::entered(by.text, cantrip_state::Entered { object: Some(chosen), ..Default::default() }));
    assert_eq!(g.state.chosen_object(by), Some(chosen));
    let first = given(&mut g, clone)[0].1;
    for _ in 0..2 {
        assert_eq!(finds_after(&mut g, clone, |g| cover(g, clone)), 0);
    }
    let now = given(&mut g, clone)[0].1;
    assert!(now != first && now.by == AcquiredBy::Copy, "{now:?}");
    assert_eq!(g.state.chosen_object(g.cards.linked_to(&g.state, clone)), None);
    assert_eq!(g.state.given.len(), 1);
    assert_eq!(finds_after(&mut g, token, |g| cover(g, token)), 1);
    assert_eq!(finds_after(&mut g, clone, |g| { lose_all(g, clone); end_of_turn(g) }), 1, "it copies it still");
    let prototyped = put(&mut g, &PROTOTYPE);
    entered(&mut g, prototyped, cantrip_api::prototyped_face(&PROTOTYPE).expect("a prototype card"));
    assert_eq!(finds_after(&mut g, prototyped, |g| cover(g, prototyped)), 1);

    // A card merged with the copy prints the pair.
    for copied in [&PAIRED, &BEAR] {
        let mut g = game();
        let clone = put(&mut g, &PLAIN);
        entered(&mut g, clone, copied);
        let other = g.cards.id_of(if std::ptr::eq(copied, &PAIRED) { &BEAR } else { &PAIRED });
        let timestamp = g.state.timestamp();
        let part = cantrip_state::MergedPart { card: other, face: other, token: false, commander_id: None, copy: None, on_top: false, timestamp, prior: g.state.obj(clone).copy, melded: false };
        let own_face = g.cards.id_of(&PLAIN);
        g.state.set_merge(clone, cantrip_state::Merge { own_face, own_token: false, own_commander_id: None, own_face_down: None, parts: vec![part] });
        g.state.rechain_merged(clone);
        assert_eq!(given(&mut g, clone).len(), 2);
        assert_eq!(finds_after(&mut g, clone, |g| cover(g, clone)), usize::from(std::ptr::eq(copied, &BEAR)), "{}", copied.name);
    }
}

/// Each time an ability is lost and had again is another, and each finds what it exiled alone (CR 607.5); what two granters give, or one
/// gives two creatures, ends apart. However often, the list keeps one entry an ability and one for the rest of its text.
#[test]
fn each_time_it_is_had_is_another_and_the_list_grows_no_longer() {
    let mut g = game();
    let bears = [put(&mut g, &BEAR), put(&mut g, &BEAR)];
    let lords = [put(&mut g, &LORD), put(&mut g, &LORD)];
    let exile = |g: &mut Game, by: Linked| {
        let card = put(g, &PLAIN);
        g.state.update_obj(card, |o| o.controller = PlayerId(1));
        cantrip_api::Game::exile_with(&mut cx(g), &[card], by, false);
    };
    let from = |g: &mut Game, id: ObjectId, lord: ObjectId| {
        let links: Vec<Linked> = given(g, id).into_iter().map(|(by, _, _)| by).filter(|by| by.acquired.source == lord).collect();
        assert_eq!(links.len(), 2);
        assert_eq!(links[0], links[1]);
        links[0]
    };
    let mut names = Vec::new();
    for _ in 0..5 {
        for bear in bears {
            let by = from(&mut g, bear, lords[0]);
            assert!(!names.contains(&by));
            names.push(by);
            exile(&mut g, by);
            let other = from(&mut g, bear, lords[1]);
            exile(&mut g, other);
        }
        assert_eq!(g.state.given.len(), 2 * 2 * 3);
        lose_all(&mut g, lords[0]);
        end_of_turn(&mut g);
    }
    for by in names {
        assert_eq!(Query::exiled_with(&cx(&mut g), by).len(), 1);
    }
    for bear in bears {
        let (by, other) = (from(&mut g, bear, lords[0]), from(&mut g, bear, lords[1]));
        assert_eq!(Query::exiled_with(&cx(&mut g), by).len(), 0);
        assert_eq!(Query::exiled_with(&cx(&mut g), other).len(), 5);
    }
}
