//! A card cast transformed as an effect resolves (CR 608.2g, 712.8a) is judged as its back face alone, a "cast this spell
//! only ..." restriction of that face among it (CR 601.3), over test cards: no printed double-faced card in the engine has
//! a back face with such a restriction.

use crate::actions::stack_item;
use crate::cast::ways::could_cast_transformed_during_resolution;
use crate::{Cx, Game, Setup};
use cantrip_api::*;

const YOU: PlayerId = PlayerId(0);

/// "Cast this spell only if you have more than 10 life."
fn more_than_ten_life(q: &dyn Query, asker: &Asker) -> bool {
    q.state().player(asker.controller).life > 10
}

/// The back face: no mana cost of its own (CR 712.8c-d), and a restriction on when it may be cast.
static BACK: CardDef = CardDef {
    name: "Transformed Cast Test Back",
    has_cost: false,
    types: TypeSet::of(&[CardType::Sorcery]),
    cast_only_if: Some(more_than_ten_life),
    ..CardDef::BLANK
};
static FRONT: CardDef = CardDef {
    name: "Transformed Cast Test Front",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    back: Some(&BACK),
    ..CardDef::BLANK
};
/// What resolves and would cast it.
static CASTER: CardDef = CardDef { name: "Transformed Cast Test Caster", types: TypeSet::of(&[CardType::Sorcery]), ..CardDef::BLANK };

/// Your precombat main phase: the double-faced card in your exile, and a spell of yours resolving on the stack.
fn game() -> (Game, ObjectId) {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FRONT, &BACK, &CASTER])));
    let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
    let card = game.state.push_obj(Obj::new(table.id_of(&FRONT), YOU, Zone::exile(YOU)));
    game.state.zone_push(Zone::exile(YOU), card);
    let caster = game.state.push_obj(Obj::new(table.id_of(&CASTER), YOU, Zone::STACK));
    game.state.zone_push(Zone::STACK, caster);
    let item = stack_item(StackKind::Spell, caster, AbilityRef { card: table.id_of(&CASTER), index: 0 }, YOU, &[]);
    game.state.stack_push(item);
    // It is resolving: its frame names it (`Cx::resolving`).
    let serial = game.state.stack.last().expect("the caster").serial;
    game.state.frame_push(cantrip_state::Frame::new(cantrip_state::FrameKind::Resolve { serial }));
    game.state.update_turn(|t| {
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    (game, card)
}

fn cx(game: &mut Game) -> Cx<'_> {
    let frame = game.state.agenda.len() - 1;
    Cx { g: game, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

#[test]
fn a_back_face_cast_transformed_is_held_to_its_own_cast_only_restriction() {
    let (mut game, card) = game();
    assert!(could_cast_transformed_during_resolution(&mut cx(&mut game), card), "at 20 life the back face may be cast");
    game.state.update_player(YOU, |p| p.life = 5);
    assert!(!could_cast_transformed_during_resolution(&mut cx(&mut game), card), "at 5 life its restriction forbids the cast");
}

/// "Spells with mana value 3 or greater can't be cast" (as Gaddock Teeg's, for every spell).
fn below_three(q: &dyn Query, _: &Asker, _: PlayerId, spell: ObjectId) -> bool {
    q.mana_value(spell) < 3
}
static WARDEN: CardDef = CardDef { name: "Transformed Cast Test Warden", types: TypeSet::of(&[CardType::Enchantment]), spell_rules: &[below_three], ..CardDef::BLANK };
/// The back face of a front face of mana value 4: a creature with no mana cost of its own.
static HEAVY_BACK: CardDef = CardDef {
    name: "Transformed Cast Test Colossus",
    has_cost: false,
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(6),
    toughness: Some(6),
    ..CardDef::BLANK
};
static HEAVY_FRONT: CardDef = CardDef {
    name: "Transformed Cast Test Squire",
    cost: ManaCost { generic: 4, ..ManaCost::ZERO },
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    back: Some(&HEAVY_BACK),
    ..CardDef::BLANK
};

/// The Squire in your exile, a spell of yours resolving, and the Warden on the battlefield if `warden`.
fn squire_game(warden: bool) -> (Game, ObjectId) {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&HEAVY_FRONT, &HEAVY_BACK, &WARDEN, &CASTER])));
    let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
    let card = game.state.push_obj(Obj::new(table.id_of(&HEAVY_FRONT), YOU, Zone::exile(YOU)));
    game.state.zone_push(Zone::exile(YOU), card);
    if warden {
        let warden = game.state.push_obj(Obj::new(table.id_of(&WARDEN), PlayerId(1), Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, warden);
    }
    let caster = game.state.push_obj(Obj::new(table.id_of(&CASTER), YOU, Zone::STACK));
    game.state.zone_push(Zone::STACK, caster);
    game.state.stack_push(stack_item(StackKind::Spell, caster, AbilityRef { card: table.id_of(&CASTER), index: 0 }, YOU, &[]));
    let serial = game.state.stack.last().expect("the caster").serial;
    game.state.frame_push(cantrip_state::Frame::new(cantrip_state::FrameKind::Resolve { serial }));
    game.state.update_turn(|t| {
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    (game, card)
}

/// CR 601.3e, 712.6b, 202.3b: the card cast transformed is judged before the cast as the spell it would be - its back face,
/// with its front face's mana value, 4 - which the Warden forbids, so the cast is not offered at all and the card stays in exile.
#[test]
fn a_back_face_cast_transformed_is_judged_by_its_front_faces_mana_value_before_the_cast() {
    let (mut game, card) = squire_game(true);
    assert!(!could_cast_transformed_during_resolution(&mut cx(&mut game), card), "the cast is offered under the Warden");
    let cast = crate::cast::cast_transformed_during_resolution(&mut cx(&mut game), card).ok();
    assert_eq!(cast, Some(false), "the spell of mana value 4 was cast");
    assert!(game.state.obj(card).zone.is(ZoneKind::Exile), "the card left exile");
    assert_eq!(game.state.stack.len(), 1);
}

/// CR 712.6b, 601.2i: without the Warden it is cast, and its cast is recorded with its front face's mana value, 4, on the stack
/// too (CR 601.6: the check once its proposal is complete reads the same).
#[test]
fn a_back_face_cast_transformed_is_recorded_with_its_front_faces_mana_value() {
    let (mut game, card) = squire_game(false);
    assert_eq!(crate::cast::cast_transformed_during_resolution(&mut cx(&mut game), card).ok(), Some(true));
    let spell = game.state.stack.last().expect("the spell").object;
    assert_eq!(cantrip_api::Query::mana_value(&game, spell), 4);
    let recorded: Vec<u32> = game.log.iter().filter_map(|r| match r.event {
        Event::Cast(c) if c.spell == spell => Some(c.value(&game)),
        _ => None,
    }).collect();
    assert_eq!(recorded, [4]);
}

fn creature(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if q.is_on_battlefield(id) && q.chars(id).is(CardType::Creature))
}
/// A creature with an Aura for its back face (the disturb cards' shape).
static SPIRIT: CardDef = CardDef {
    name: "Transformed Cast Test Spirit",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    back: Some(&SHROUD),
    ..CardDef::BLANK
};
static SHROUD: CardDef = CardDef {
    name: "Transformed Cast Test Shroud",
    has_cost: false,
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Aura]),
    enchant: Some(target(creature)),
    ..CardDef::BLANK
};

/// The face that is up is what enters, an Aura here though the front face is none: the token a copy of a spell with that face up
/// becomes is attached to what the spell targeted (CR 707.10f-g, 608.3c).
#[test]
fn the_token_of_a_spell_copy_whose_back_face_is_an_aura_enters_attached() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&HEAVY_FRONT, &SPIRIT])));
    let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
    let mut put = |def: &'static CardDef, zone: Zone| {
        let id = game.state.push_obj(Obj::new(table.id_of(def), YOU, zone));
        game.state.zone_push(zone, id);
        id
    };
    let host = put(&HEAVY_FRONT, Zone::BATTLEFIELD);
    let spell = put(&SPIRIT, Zone::STACK);
    game.state.update_obj(spell, |o| o.transformed = true);
    game.state.stack_push(stack_item(StackKind::Spell, spell, AbilityRef { card: table.id_of(&SHROUD), index: u8::MAX }, YOU, &[Target::Object(host)]));
    game.state.frame_push(cantrip_state::Frame::new(cantrip_state::FrameKind::Priority));
    let cx = &mut cx(&mut game);
    let copy = crate::ops::copy_spell(cx, spell, YOU, false).ok().flatten().expect("the spell is copied");
    let at = cx.s().stack.iter().position(|i| i.object == copy).expect("the copy is on the stack");
    let item = cx.s().stack[at];
    crate::ops::resolve_copy_as_token(cx, &item, at).expect("the copy resolves");
    let token = *cx.s().battlefield().iter().find(|&&id| cx.s().obj(id).token).expect("the copy became a token");
    assert_eq!(cx.chars(token).name, SHROUD.name);
    assert_eq!(cx.s().obj(token).attached_to, Some(host));
}

/// CR 712.8a, 712.6a: judged as the spell it would be, its back face up, the card is put back as it was, its front face's alone.
#[test]
fn a_card_judged_as_cast_transformed_is_its_front_face_again() {
    let (mut game, card) = squire_game(false);
    assert!(could_cast_transformed_during_resolution(&mut cx(&mut game), card));
    let obj = game.state.obj(card);
    assert!(!obj.transformed && obj.copy.is_none());
    assert_eq!(cantrip_api::Query::chars(&game, card).name, HEAVY_FRONT.name);
}

/// CR 707.10g: a copy of a double-faced permanent spell cast transformed is one too, its back face up, with the mana value of the
/// front face it has (CR 202.3b, 712.6b), and the token it becomes is double-faced, its back face up (CR 712.10), and transforms.
/// Exceptions (CR 707.9b) are on both of its faces, as on both faces of a copy of that copy.
#[test]
fn a_copy_of_a_spell_cast_transformed_is_double_faced_and_so_is_its_token() {
    for (named, twice) in [(None, false), (Some("Copycat"), false), (Some("Copycat"), true)] {
        let (mut game, card) = squire_game(false);
        assert_eq!(crate::cast::cast_transformed_during_resolution(&mut cx(&mut game), card).ok(), Some(true));
        let spell = game.state.stack.last().expect("the spell").object;
        let cx = &mut cx(&mut game);
        let values = cantrip_api::Query::copiable_values(cx, spell);
        assert_eq!((values.faces(), values.back_up()), (Some(cx.cards().id_of(&HEAVY_FRONT)), true));
        let mut copy = match named {
            Some(name) => crate::ops::copy_spell_as(cx, spell, YOU, false, Some(values.named(name))),
            None => crate::ops::copy_spell(cx, spell, YOU, false),
        }.ok().flatten().expect("the spell is copied");
        if twice {
            copy = crate::ops::copy_spell(cx, copy, YOU, false).ok().flatten().expect("the copy is copied");
            let again = cantrip_api::Query::copiable_values(cx, copy);
            copy = crate::ops::copy_spell_as(cx, copy, YOU, false, Some(again)).ok().flatten().expect("and again");
        }
        let name = |face: &CardDef| named.unwrap_or(face.name);
        assert_eq!((cx.chars(copy).name, cx.chars(copy).power), (name(&HEAVY_BACK), Some(6)));
        assert_eq!(cantrip_api::Query::mana_value(cx, copy), 4);
        let at = cx.s().stack.iter().position(|i| i.object == copy).expect("the copy is on the stack");
        let item = cx.s().stack[at];
        crate::ops::resolve_copy_as_token(cx, &item, at).expect("the copy resolves");
        let token = *cx.s().battlefield().iter().find(|&&id| cx.s().obj(id).token).expect("the copy became a token");
        assert!(cantrip_api::Query::double_faced(cx, token) && cx.s().obj(token).transformed);
        assert_eq!((cx.chars(token).name, cx.chars(token).power), (name(&HEAVY_BACK), Some(6)));
        assert!(crate::ops::turn_over(cx, token).expect("nothing is asked"));
        assert_eq!((cx.chars(token).name, cx.chars(token).power), (name(&HEAVY_FRONT), Some(1)));
    }
}
