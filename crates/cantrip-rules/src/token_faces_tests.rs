//! A token's own faces (CR 707.8a), over test cards: a token made as a copy of a double-faced permanent is a double-faced
//! token, entering with the copied face up, each face under the copy's exceptions, and it transforms; a token made as a copy
//! of one face alone is single-faced and does not. The scenarios show the same with Three Steps Ahead and Ardyn, the Usurper.

use crate::ops;
use crate::{Cx, Game, Setup};
use cantrip_api::*;

const YOU: PlayerId = PlayerId(0);

static BEAST: CardDef = CardDef {
    name: "Token Faces Test Beast",
    has_cost: false,
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(4),
    toughness: Some(4),
    ..CardDef::BLANK
};
static VILLAGER: CardDef = CardDef {
    name: "Token Faces Test Villager",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    back: Some(&BEAST),
    ..CardDef::BLANK
};

/// A sorcery front face with a creature back face (Esper Origins' shape).
static RITUAL: CardDef = CardDef {
    name: "Token Faces Test Ritual",
    types: TypeSet::of(&[CardType::Sorcery]),
    back: Some(&BEAST_TWO),
    ..CardDef::BLANK
};
static BEAST_TWO: CardDef = CardDef {
    name: "Token Faces Test Second Beast",
    has_cost: false,
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(5),
    toughness: Some(5),
    ..CardDef::BLANK
};

/// "Enters with a +1/+1 counter on it."
fn with_a_counter(_: &mut dyn cantrip_api::Game, entering: &mut Entering) -> Result<(), Suspend> {
    entering.counters[CounterKind::PlusOne as usize] += 1;
    Ok(())
}

/// A Siege battle front face that enters with a +1/+1 counter, with a creature back face (Belligerent Regisaur's shape,
/// the "enters with" a Braided Net's).
static SIEGE: CardDef = CardDef {
    name: "Token Faces Test Siege",
    types: TypeSet::of(&[CardType::Battle]),
    subtypes: SubtypeSet::of(&[Subtype::Siege]),
    defense: Some(3),
    enters: Some(with_a_counter),
    back: Some(&RAPTOR),
    ..CardDef::BLANK
};
static RAPTOR: CardDef = CardDef {
    name: "Token Faces Test Raptor",
    has_cost: false,
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(3),
    toughness: Some(3),
    ..CardDef::BLANK
};

/// A daybound front face whose back face enters with a +1/+1 counter.
static PUP: CardDef = CardDef {
    name: "Token Faces Test Pup",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Daybound]),
    back: Some(&HOUND),
    ..CardDef::BLANK
};
static HOUND: CardDef = CardDef {
    name: "Token Faces Test Hound",
    has_cost: false,
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(4),
    toughness: Some(4),
    keywords: Keywords::of(&[Keyword::Nightbound]),
    enters: Some(with_a_counter),
    ..CardDef::BLANK
};
static BEAR: CardDef = CardDef {
    name: "Token Faces Test Bear",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..CardDef::BLANK
};

/// A double-faced token of its own (an Incubator, CR 111.10i).
static INCUBATOR: CardDef = CardDef {
    name: "Token Faces Test Incubator",
    types: TypeSet::of(&[CardType::Artifact]),
    subtypes: SubtypeSet::of(&[Subtype::Incubator]),
    back: Some(&PHYREXIAN),
    ..CardDef::BLANK
};
static PHYREXIAN: CardDef = CardDef {
    name: "Token Faces Test Phyrexian",
    has_cost: false,
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    subtypes: SubtypeSet::of(&[Subtype::Phyrexian]),
    power: Some(0),
    toughness: Some(0),
    ..CardDef::BLANK
};

/// A meld pair (CR 713.1a), no double-faced cards (CR 713.1), melding into one combined face.
static ANGEL: CardDef = CardDef {
    name: "Token Faces Test Angel",
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    power: Some(4),
    toughness: Some(3),
    meld: Some(Meld { with: "Token Faces Test Other Angel", into: &COMBINED }),
    ..CardDef::BLANK
};
static OTHER_ANGEL: CardDef = CardDef {
    name: "Token Faces Test Other Angel",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(5),
    toughness: Some(7),
    meld: Some(Meld { with: "Token Faces Test Angel", into: &COMBINED }),
    ..CardDef::BLANK
};
static COMBINED: CardDef = CardDef {
    name: "Token Faces Test Combined Angel",
    has_cost: false,
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(9),
    toughness: Some(10),
    ..CardDef::BLANK
};

fn game() -> (Game, &'static CardTable) {
    let table: &'static CardTable =
        Box::leak(Box::new(CardTable::new([&VILLAGER, &RITUAL, &SIEGE, &PUP, &BEAR, &INCUBATOR, &ANGEL, &OTHER_ANGEL])));
    let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
    game.state.update_turn(|t| {
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    (game, table)
}

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// The copiable values of the Villager transformed - its back face up, a double-faced permanent's - with "except its name
/// is Copycat": the token is the Villager's card back face up, the Beast under the exception, and it transforms to the
/// Villager, still named Copycat. Its definition is the face up, not the front face (`CardTable::current`).
#[test]
fn a_token_copy_of_a_transformed_double_faced_permanent_has_both_faces_under_its_exceptions() {
    let (mut game, table) = game();
    let values = Copiable::of(table.id_of(&BEAST)).from_faces(Some(table.id_of(&VILLAGER)), true).named("Copycat");
    let mut cx = cx(&mut game);
    let token = ops::create_token_copies(&mut cx, values, YOU, 1).expect("nothing is asked")[0];
    let obj = *cx.s().obj(token);
    assert_eq!(obj.card, table.id_of(&VILLAGER));
    assert!(obj.transformed);
    assert_eq!(cx.cards().current(&obj), table.id_of(&BEAST));
    assert_eq!(cx.chars(token).name, "Copycat");
    assert_eq!(cx.chars(token).power, Some(4));
    assert!(ops::turn_over(&mut cx, token).expect("nothing is asked"));
    let obj = *cx.s().obj(token);
    assert_eq!(cx.cards().current(&obj), table.id_of(&VILLAGER));
    assert_eq!(cx.chars(token).name, "Copycat");
    assert_eq!(cx.chars(token).power, Some(1));
}

/// The copiable values of the Villager's front face alone (a Clone's that copied it): a token made as a copy of them is a
/// copy of a single-faced permanent with copied values, so it is no double-faced token (CR 707.8a's example),
/// though its card is the Villager, and does not transform (CR 701.27d).
#[test]
fn a_token_copy_of_one_face_is_single_faced() {
    let (mut game, table) = game();
    let values = Copiable::of(table.id_of(&VILLAGER));
    let mut cx = cx(&mut game);
    let token = ops::create_token_copies(&mut cx, values, YOU, 1).expect("nothing is asked")[0];
    assert!(!cx.double_faced(token));
    assert!(!ops::turn_over(&mut cx, token).expect("nothing is asked"));
    assert!(!cx.s().obj(token).transformed);
    assert_eq!(cx.chars(token).power, Some(1));
    // Nor is a copy of that token.
    let again = cx.copiable_values(token);
    let copy = ops::create_token_copies(&mut cx, again, YOU, 1).expect("nothing is asked")[0];
    assert!(!cx.double_faced(copy));
}

/// A meld card is no double-faced card (CR 713.1), on the battlefield or anywhere else: its copiable values name no front
/// face, and a token made as a copy of it is no double-faced token (CR 707.8a) and can't transform (CR 713.1c).
#[test]
fn a_meld_card_and_a_token_copy_of_it_are_not_double_faced() {
    let (mut game, table) = game();
    let mut cx = cx(&mut game);
    let angel = ops::create_tokens_batch(&mut cx, &[(table.id_of(&ANGEL), YOU)], false, None, &[]).expect("nothing is asked")[0];
    assert!(!cx.double_faced(angel));
    let values = cx.copiable_values(angel);
    assert_eq!(values.faces(), None);
    let token = ops::create_token_copies(&mut cx, values, YOU, 1).expect("nothing is asked")[0];
    assert!(!cx.double_faced(token));
    assert_eq!(cx.chars(token).power, Some(4));
    assert!(!ops::turn_over(&mut cx, token).expect("nothing is asked"));
    assert!(!cx.s().obj(token).transformed);
}

/// Nor is a melded permanent a double-faced permanent (CR 707.8, 713.1): a token made as a copy of it is of the combined
/// face that is up, with that face's characteristics alone, and no double-faced token.
#[test]
fn a_melded_permanent_and_a_token_copy_of_it_are_not_double_faced() {
    let (mut game, table) = game();
    let exile = Zone::exile(YOU);
    let mut put = |def: &'static CardDef| {
        let id = game.state.push_obj(Obj::new(table.id_of(def), YOU, exile));
        game.state.zone_push(exile, id);
        id
    };
    let (angel, other) = (put(&ANGEL), put(&OTHER_ANGEL));
    let mut cx = cx(&mut game);
    let melded = ops::meld(&mut cx, angel, other, YOU).expect("nothing is asked").expect("the pair melds");
    assert!(!cx.double_faced(melded));
    let values = cx.copiable_values(melded);
    assert_eq!(values.faces(), None);
    let token = ops::create_token_copies(&mut cx, values, YOU, 1).expect("nothing is asked")[0];
    assert!(!cx.double_faced(token));
    assert_eq!(cx.s().obj(token).card, table.id_of(&COMBINED));
    assert_eq!(cx.chars(token).name, COMBINED.name);
    assert_eq!(cx.chars(token).power, Some(9));
    assert!(!ops::turn_over(&mut cx, token).expect("nothing is asked"));
}

/// Made at night, a token copy of a transformed double-faced permanent whose front face has no daybound (Kiki-Jiki on
/// Summon: Esper Maduin), with an exception, enters back face up (CR 707.8a): daybound only ever turns an entry over, never
/// back. Its front face is a sorcery, so face up it could not be created at all (CR 111.5).
#[test]
fn a_token_copy_of_a_back_face_made_at_night_with_an_exception_enters_back_face_up() {
    let (mut game, table) = game();
    game.state.update_turn(|t| t.day_night = DayNight::Night);
    let values = Copiable::of(table.id_of(&BEAST_TWO)).from_faces(Some(table.id_of(&RITUAL)), true).with_keyword(Keyword::Haste);
    let mut cx = cx(&mut game);
    let made = ops::create_token_copies(&mut cx, values, YOU, 1).expect("nothing is asked");
    assert_eq!(made.len(), 1);
    assert!(cx.s().obj(made[0]).transformed);
    assert_eq!(cx.chars(made[0]).power, Some(5));
    assert!(cx.chars(made[0]).has(Keyword::Haste));
}

/// A token copy of a transformed double-faced permanent enters as the face that is up (CR 707.8a): the front face's own
/// "enters with" replacement does not apply to it, and it is no battle, so it has no protector and no defense counters.
#[test]
fn a_token_copy_of_a_back_face_has_none_of_its_front_faces_entering() {
    let (mut game, table) = game();
    let values = Copiable::of(table.id_of(&RAPTOR)).from_faces(Some(table.id_of(&SIEGE)), true).named("Copied Raptor");
    let mut cx = cx(&mut game);
    let token = ops::create_token_copies(&mut cx, values, YOU, 1).expect("nothing is asked")[0];
    assert!(cx.s().obj(token).transformed);
    assert!(!cx.chars(token).is(CardType::Battle));
    assert_eq!(cx.s().obj(token).marks.protector, None);
    assert!(!cx.s().obj(token).has_counters());
}

/// A token whose copy values are a copy effect over both faces of a daybound double-faced card (a copy of a daybound
/// Glasspool-Mimic-like card that copied a Bear): it is a Bear, with no daybound, so at night it enters front face up, and
/// none of its back face's entering replacements apply (CR 702.145b, 707.8a).
#[test]
fn a_token_copy_over_a_daybound_card_enters_as_its_copy_at_night() {
    let (mut game, table) = game();
    game.state.update_turn(|t| t.day_night = DayNight::Night);
    let values = Copiable::of(table.id_of(&BEAR)).from_faces(Some(table.id_of(&PUP)), false).over_both_faces();
    let mut cx = cx(&mut game);
    let token = ops::create_token_copies(&mut cx, values, YOU, 1).expect("nothing is asked")[0];
    let obj = *cx.s().obj(token);
    assert_eq!(obj.card, table.id_of(&PUP));
    assert!(!obj.transformed);
    assert!(!obj.has_counters());
    assert_eq!(cx.chars(token).name, BEAR.name);
    // Still double-faced: it transforms, and stays the Bear (CR 707.2).
    assert!(ops::turn_over(&mut cx, token).expect("nothing is asked"));
    assert_eq!(cx.chars(token).name, BEAR.name);
}

/// A token whose copy values are a copy effect over both faces of a card whose front face enters with a counter (a copy
/// of Glasspool Mimic copying a Bear, whose own "may enter as a copy" is no longer its to apply): it enters as the Bear,
/// with none of that face's entering replacements.
#[test]
fn a_token_copy_over_a_double_faced_card_has_none_of_its_cards_entering() {
    let (mut game, table) = game();
    let values = Copiable::of(table.id_of(&BEAR)).from_faces(Some(table.id_of(&SIEGE)), false).over_both_faces();
    let mut cx = cx(&mut game);
    let token = ops::create_token_copies(&mut cx, values, YOU, 1).expect("nothing is asked")[0];
    assert_eq!(cx.s().obj(token).card, table.id_of(&SIEGE));
    assert!(!cx.s().obj(token).has_counters());
    assert_eq!(cx.chars(token).name, BEAR.name);
}

/// A Villager on the battlefield (a card, its back face up if `back_up`), and the power of each face of a token copy of
/// `id`: the face it enters with up, then the other.
fn villager(cx: &mut Cx, back_up: bool) -> ObjectId {
    let mut obj = Obj::new(cx.cards().id_of(&VILLAGER), YOU, Zone::BATTLEFIELD);
    (obj.timestamp, obj.transformed) = (cx.st().timestamp(), back_up);
    let id = cx.st().push_obj(obj);
    cx.st().zone_push(Zone::BATTLEFIELD, id);
    id
}
fn faces_of_a_token_copy(cx: &mut Cx, id: ObjectId) -> (bool, [Option<i32>; 2]) {
    let values = cx.copiable_values(id);
    let token = ops::create_token_copies(cx, values, YOU, 1).expect("nothing is asked")[0];
    assert!(cx.double_faced(token));
    let (back_up, up) = (cx.s().obj(token).transformed, cx.chars(token).power);
    // A copy of the token is the same two faces.
    let again = cx.copiable_values(token);
    let copy = ops::create_token_copies(cx, again, YOU, 1).expect("nothing is asked")[0];
    for id in [token, copy] {
        assert_eq!((cx.s().obj(id).transformed, cx.chars(id).power), (back_up, up));
        assert!(ops::turn_over(cx, id).expect("nothing is asked"));
    }
    assert_eq!(cx.chars(copy).power, cx.chars(token).power);
    (back_up, [up, cx.chars(token).power])
}

/// CR 707.8a: a double-faced permanent that became a copy of one of its own faces (Mirrorweave on a Delver of Secrets beside
/// another) is that face on both of its faces, the copy effect being over each, and so is a token copy of it. Both with the
/// face it copies up on the original and with the other, whichever of them is up on the permanent that copies it.
#[test]
fn a_token_copy_of_a_double_faced_permanent_that_became_a_copy_of_its_own_face_is_that_face_on_both() {
    for copied_back_up in [false, true] {
        for back_up in [false, true] {
            let (mut game, _) = game();
            let cx = &mut cx(&mut game);
            let (original, copier) = (villager(cx, copied_back_up), villager(cx, back_up));
            let values = cx.copiable_values(original);
            ops::become_copy(cx, original, copier, values, Duration::Indefinite);
            let power = if copied_back_up { BEAST.power } else { VILLAGER.power };
            assert_eq!(cx.chars(copier).power, power);
            assert_eq!(faces_of_a_token_copy(cx, copier), (back_up, [power; 2]));
            // It transforms, and stays what it copies (CR 707.2); so does a token made of it then, entering with that face up.
            assert!(ops::turn_over(cx, copier).expect("nothing is asked"));
            assert_eq!(cx.chars(copier).power, power);
            assert_eq!(faces_of_a_token_copy(cx, copier), (!back_up, [power; 2]));
            // The one it copied is only itself.
            let own = if copied_back_up { [BEAST.power, VILLAGER.power] } else { [VILLAGER.power, BEAST.power] };
            assert_eq!(faces_of_a_token_copy(cx, original), (copied_back_up, own));
        }
    }
}

/// The same over a double-faced token with exceptions of its own: its own faces are told from the copy effect over it, which
/// takes their place while it lasts (CR 613.2a, 707.2), and they are its faces again once it ends.
#[test]
fn a_copy_effect_over_a_token_of_the_same_card_is_over_both_its_faces_until_it_ends() {
    let (mut game, table) = game();
    let cx = &mut cx(&mut game);
    let own = Copiable::of(table.id_of(&VILLAGER)).from_faces(Some(table.id_of(&VILLAGER)), false).with_keyword(Keyword::Haste);
    let token = ops::create_token_copies(cx, own, YOU, 1).expect("nothing is asked")[0];
    let original = villager(cx, false);
    let values = cx.copiable_values(original);
    let mark = cx.s().mark();
    ops::become_copy(cx, original, token, values, Duration::EndOfTurn);
    assert!(!cx.chars(token).has(Keyword::Haste));
    assert_eq!(faces_of_a_token_copy(cx, token), (false, [VILLAGER.power; 2]));
    cx.st().effects_retain(|e| !matches!(e.kind, EffectKind::RestoreCopy(_)));
    assert!(cx.chars(token).has(Keyword::Haste));
    assert_eq!(faces_of_a_token_copy(cx, token), (false, [VILLAGER.power, BEAST.power]));
    // Taken back, it is the token it was too.
    cx.st().revert(mark);
    assert!(cx.chars(token).has(Keyword::Haste));
    assert_eq!(faces_of_a_token_copy(cx, token), (false, [VILLAGER.power, BEAST.power]));
}

/// A copy of one that has left the battlefield is of what it last was (CR 608.2h, 707.2): the copy effect over both faces.
#[test]
fn a_token_copy_of_what_a_copy_of_its_own_face_last_was_is_that_face_on_both() {
    let (mut game, _) = game();
    let cx = &mut cx(&mut game);
    let (original, copier) = (villager(cx, false), villager(cx, false));
    let values = cx.copiable_values(original);
    ops::become_copy(cx, original, copier, values, Duration::Indefinite);
    assert!(!cantrip_api::Game::sacrifice(cx, YOU, &[copier]).into_objects().is_empty());
    assert_eq!(faces_of_a_token_copy(cx, copier), (false, [VILLAGER.power; 2]));
}

/// An Incubator token made by an ability whose text was changed (Sleight of Mind on Sunfall) is still double-faced: it
/// transforms into its Phyrexian back face (CR 111.10i, 701.27a).
#[test]
fn a_double_faced_token_made_with_changed_words_transforms() {
    let (mut game, table) = game();
    let words = Words::NONE.changed(Word::Color(Color::White), Word::Color(Color::Blue));
    let mut cx = cx(&mut game);
    let token = ops::create_tokens_worded(&mut cx, &[(table.id_of(&INCUBATOR), YOU)], false, None, &[], words, None, None).expect("nothing is asked")[0];
    assert!(ops::turn_over(&mut cx, token).expect("nothing is asked"));
    assert!(cx.chars(token).is(CardType::Creature));
}

/// CR 707.8a, 205.1a: "except it's a 4/4 black Zombie" applies to each face of a double-faced token. The Incubator's front face is no
/// creature, so it gains no creature type (CR 205.3d) and stays the artifact it is; its back face is an artifact creature still, a
/// Zombie instead of a Phyrexian. A token copy of the token with its back face up is the same two faces.
#[test]
fn a_token_copy_except_its_a_zombie_has_the_creature_type_on_each_face_that_is_a_creature() {
    let (mut game, table) = game();
    let values = Copiable::of(table.id_of(&INCUBATOR))
        .from_faces(Some(table.id_of(&INCUBATOR)), false)
        .creature_typed(SubtypeSet::of(&[Subtype::Zombie]))
        .colored(ColorSet::of(Color::Black))
        .sized(4, 4);
    let mut cx = cx(&mut game);
    let token = ops::create_token_copies(&mut cx, values, YOU, 1).expect("nothing is asked")[0];
    let front = (TypeSet::of(&[CardType::Artifact]), SubtypeSet::of(&[Subtype::Incubator]));
    let back = (TypeSet::of(&[CardType::Artifact, CardType::Creature]), SubtypeSet::of(&[Subtype::Zombie]));
    let face = |cx: &Cx, id| (cx.chars(id).types, cx.chars(id).subtypes);
    assert_eq!(face(&cx, token), front);
    assert!(ops::turn_over(&mut cx, token).expect("nothing is asked"));
    assert_eq!(face(&cx, token), back);
    assert_eq!((cx.chars(token).power, cx.chars(token).colors), (Some(4), ColorSet::of(Color::Black)));
    let again = cx.copiable_values(token);
    let copy = ops::create_token_copies(&mut cx, again, YOU, 1).expect("nothing is asked")[0];
    assert_eq!(face(&cx, copy), back);
    assert!(ops::turn_over(&mut cx, copy).expect("nothing is asked"));
    assert_eq!(face(&cx, copy), front);
}
