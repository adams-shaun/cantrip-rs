//! What a permanent enters with because of what it is - a planeswalker its printed loyalty (CR 306.5b), a battle its printed
//! defense (CR 310.4b), a Saga a lore counter (CR 715.3a) - is an ability of the permanent as it would exist on the battlefield
//! (CR 614.12), never of its card, and so is a battle's protector a battle's (CR 310.9a). Over test cards; scenarios show it
//! with Supper for Spiders, Humility, Blood Moon and Blood Sun.

use crate::ops;
use crate::{Cx, Game, Setup};
use cantrip_api::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

static WALKER: CardDef =
    CardDef { name: "Intrinsic Test Walker", types: TypeSet::of(&[CardType::Planeswalker]), loyalty: Some(4), ..CardDef::BLANK };
static SIEGE: CardDef = CardDef {
    name: "Intrinsic Test Siege",
    types: TypeSet::of(&[CardType::Battle]),
    subtypes: SubtypeSet::of(&[Subtype::Siege]),
    defense: Some(5),
    ..CardDef::BLANK
};
/// A land too, as Urza's Saga is.
static SAGA: CardDef = CardDef {
    name: "Intrinsic Test Saga",
    types: TypeSet::of(&[CardType::Enchantment, CardType::Land]),
    subtypes: SubtypeSet::of(&[Subtype::Saga]),
    abilities: &[chapter(1, nothing, "I \u{2014} Nothing."), chapter(2, nothing, "II \u{2014} Nothing.")],
    ..CardDef::BLANK
};

/// "It's a Food artifact", losing its other types and subtypes (Supper for Spiders).
static AS_FOOD: EntersAs = EntersAs {
    types: Some(TypeSet::of(&[CardType::Artifact])),
    loses_subtypes_of: &[CardType::Artifact],
    subtypes: &[Subtype::Food],
    ..EntersAs::NONE
};

fn another(_: &dyn LayerQuery, source: ObjectId, id: ObjectId, _: &Chars) -> bool {
    id != source
}

/// "Other permanents lose all abilities."
static HUMBLER: CardDef = CardDef {
    name: "Intrinsic Test Humbler",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[loses_all_abilities(another, "")],
    ..CardDef::BLANK
};

fn land(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, c: &Chars) -> bool {
    c.is(CardType::Land)
}

fn be_a_mountain(_: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    chars.set_land_subtypes(SubtypeSet::of(&[Subtype::Mountain]));
}

/// "Lands are Mountains." (Blood Moon's)
static MOON: CardDef = CardDef {
    name: "Intrinsic Test Moon",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[sets_land_subtypes(land, be_a_mountain, "")],
    ..CardDef::BLANK
};

fn saga(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, c: &Chars) -> bool {
    c.has_subtype(Subtype::Saga)
}

fn give_read_ahead(_: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    chars.keywords = chars.keywords.with(Keyword::ReadAhead);
}

/// "Sagas have read ahead."
static READER: CardDef = CardDef {
    name: "Intrinsic Test Reader",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::Ability, saga, give_read_ahead, "")],
    ..CardDef::BLANK
};

fn has_loyalty(q: &dyn LayerQuery, source: ObjectId, id: ObjectId, _: &Chars) -> bool {
    id == source && q.state().obj(id).counters(CounterKind::Loyalty) > 0
}

fn add_creature(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
    c.types = c.types.with(CardType::Creature);
}

fn another_loyalty(_: &mut dyn cantrip_api::Game, entering: &mut Entering) -> Result<(), Suspend> {
    entering.counters[CounterKind::Loyalty as usize] += 1;
    Ok(())
}

/// "As long as it has one or more loyalty counters on it, it's a creature", and it enters with an additional loyalty counter.
static NINJA: CardDef = CardDef {
    name: "Intrinsic Test Ninja",
    statics: &[static_ability(Layer::Type, has_loyalty, add_creature, "")],
    enters: Some(another_loyalty),
    ..WALKER
};

fn creature(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, c: &Chars) -> bool {
    c.is(CardType::Creature)
}

/// "Creatures lose all abilities."
static DRESS_DOWN: CardDef = CardDef { name: "Intrinsic Test Dress Down", statics: &[loses_all_abilities(creature, "")], ..HUMBLER };

fn game(board: &[&'static CardDef]) -> (Game, &'static CardTable) {
    let table: &'static CardTable =
        Box::leak(Box::new(CardTable::new([&WALKER, &SIEGE, &SAGA, &HUMBLER, &MOON, &READER, &NINJA, &DRESS_DOWN])));
    let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
    for def in board {
        put(&mut game, table, def, Zone::BATTLEFIELD);
    }
    (game, table)
}

fn put(game: &mut Game, table: &CardTable, def: &'static CardDef, zone: Zone) -> ObjectId {
    let id = game.state.push_obj(Obj::new(table.id_of(def), P0, zone));
    let timestamp = game.state.timestamp();
    game.state.update_obj(id, |o| o.timestamp = timestamp);
    game.state.zone_push(zone, id);
    game.state.see_statics();
    id
}

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// Its loyalty, defense and lore counters, and its protector.
fn own(cx: &Cx, id: ObjectId) -> (i32, i32, i32, Option<PlayerId>) {
    let o = cx.s().obj(id);
    assert!(o.zone.is(ZoneKind::Battlefield));
    (o.counters(CounterKind::Loyalty), o.counters(CounterKind::Defense), o.counters(CounterKind::Lore), o.marks.protector)
}

/// `def`, put onto the battlefield from your hand beside `board`, as `becomes` says it is.
fn entered(board: &[&'static CardDef], def: &'static CardDef, becomes: Option<&'static EntersAs>) -> (i32, i32, i32, Option<PlayerId>) {
    let (mut game, table) = game(board);
    let card = put(&mut game, table, def, Zone::hand(P0));
    let becomes = becomes.map(|what| Becomes { what, card: table.id_of(def), words: Words::NONE });
    let mut cx = cx(&mut game);
    let new = ops::put_onto_battlefield_along(&mut cx, Vec::new(), &[(card, P0, false)], ZoneReason::Other, &[], becomes).expect("nothing is asked");
    own(&cx, new[0])
}

/// A token made with `values`, beside `board`.
fn token(board: &[&'static CardDef], values: impl Fn(&CardTable) -> Copiable) -> (i32, i32, i32, Option<PlayerId>) {
    let (mut game, table) = game(board);
    let mut cx = cx(&mut game);
    let new = ops::create_token_copies(&mut cx, values(table), P0, 1).expect("nothing is asked");
    own(&cx, new[0])
}

/// The three, each as what it is, and as a Food artifact that has lost its other types, or a copy "except it's a Demon creature"
/// (CR 707.9b, 205.1a): no planeswalker, battle or Saga, so none of the counters, and nobody protects it.
#[test]
fn only_a_planeswalker_a_battle_and_a_saga_enter_with_their_counters() {
    for (def, is) in [(&WALKER, (4, 0, 0, None)), (&SIEGE, (0, 5, 0, Some(P1))), (&SAGA, (0, 0, 1, None))] {
        let demon = |table: &CardTable| Copiable::of(table.id_of(def)).typed(TypeSet::of(&[CardType::Creature]), SubtypeSet::of(&[Subtype::Demon]));
        assert_eq!(entered(&[], def, None), is, "{}", def.name);
        assert_eq!(entered(&[], def, Some(&AS_FOOD)), (0, 0, 0, None), "{} as Food", def.name);
        assert_eq!(token(&[], |table| Copiable::of(table.id_of(def))), is, "a token of {}", def.name);
        assert_eq!(token(&[], demon), (0, 0, 0, None), "a Demon of {}", def.name);
        // Under a static ability that changes nothing of it (the judged path).
        assert_eq!(entered(&[&DRESS_DOWN], def, None), is, "{} judged", def.name);
        assert_eq!(token(&[&DRESS_DOWN], |table| Copiable::of(table.id_of(def))), is, "a token of {} judged", def.name);
    }
}

/// CR 613.1f, 614.12: one that would have lost all its abilities there has none of these. A battle is still a battle, and
/// protected (CR 310.9a is no ability of it). A Saga land whose land types an effect sets has lost its own too (CR 305.7; the
/// Secrets of Strixhaven Update Bulletin: Urza's Saga under Blood Moon enters with none) - and one given read ahead after
/// that has no chapter left, and so no number to choose (CR 715.3b, 715.2d).
#[test]
fn one_that_would_have_lost_all_its_abilities_enters_with_none_of_them() {
    for (def, is) in [(&WALKER, (0, 0, 0, None)), (&SIEGE, (0, 0, 0, Some(P1))), (&SAGA, (0, 0, 0, None))] {
        assert_eq!(entered(&[&HUMBLER], def, None), is, "{}", def.name);
        assert_eq!(token(&[&HUMBLER], |table| Copiable::of(table.id_of(def))), is, "a token of {}", def.name);
    }
    assert_eq!(entered(&[&MOON], &SAGA, None), (0, 0, 0, None));
    assert_eq!(entered(&[&MOON, &READER], &SAGA, None), (0, 0, 0, None));
}

/// CR 616.1e: what it enters with because of what it is can be applied before another replacement: one that is a creature only
/// with loyalty counters on it isn't yet, so "creatures lose all abilities" takes nothing, the additional counter or not.
#[test]
fn its_own_counters_are_judged_before_any_other_counter_is_on_it() {
    assert_eq!(entered(&[&DRESS_DOWN], &NINJA, None), (5, 0, 0, None));
}
