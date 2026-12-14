//! A copy effect's exceptions on a Room (CR 707.9b, 709.5). Over test cards: no printed card in the engine copies a Room
//! with "except its name is X" (Superior Spider-Man copies only a creature card), nor copies a Room spell with exceptions.
//! And the token a copy of a Room spell becomes, judged as it enters as the Room it is (CR 614.12, 709.5d).

use crate::actions::stack_item;
use crate::{Cx, Game, Setup, ops};
use cantrip_api::*;

const YOU: PlayerId = PlayerId(0);

static LEFT_DOOR: CardDef = CardDef {
    name: "Copied Left Door",
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Room]),
    cost: ManaCost { symbols: [0, 1, 0, 0, 0, 0], ..ManaCost::ZERO },
    ..CardDef::BLANK
};
static RIGHT_DOOR: CardDef = CardDef { name: "Copied Right Door", cost: ManaCost { symbols: [0, 0, 0, 0, 1, 0], ..ManaCost::ZERO }, ..LEFT_DOOR };
static ROOM: CardDef = CardDef { name: "Copied Left Door // Copied Right Door", split: Some((&LEFT_DOOR, &RIGHT_DOOR)), ..LEFT_DOOR };

/// "Each permanent named Copied Left Door enters tapped, with a +1/+1 counter for each 1 of its mana value."
fn left_door_enters(q: &dyn Query, _: &Asker, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::ZoneChange(z) if z.to.is(ZoneKind::Battlefield) && q.chars(z.object).name == LEFT_DOOR.name)
}

fn tapped_with_its_mana_value(q: &dyn Query, _: &Asker, proposal: &mut Proposal) {
    if let Proposal::ZoneChange(z) = proposal {
        z.tapped = true;
        z.counters[CounterKind::PlusOne as usize] += q.mana_value(z.object) as i32;
    }
}

static PORTER: CardDef = CardDef {
    name: "Copied Porter",
    types: TypeSet::of(&[CardType::Artifact]),
    replacements: &[replacement(ReplacementKind::ZoneChange, left_door_enters, tapped_with_its_mana_value, "")],
    ..CardDef::BLANK
};
/// "Whenever a permanent named Copied Left Door enters, ..."
fn left_door_entered(q: &dyn Query, _: ObjectId, event: &Event) -> Option<Fired> {
    match event {
        Event::ZoneChange { new, to, .. } if to.is(ZoneKind::Battlefield) && q.chars(*new).name == LEFT_DOOR.name => Fired::PLAIN,
        _ => None,
    }
}

static GREETER: CardDef = CardDef {
    name: "Copied Greeter",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[triggered(when(EventMask::ZONE_CHANGE, left_door_entered), |_, _| Ok(()), "")],
    ..CardDef::BLANK
};

fn game() -> (Game, &'static CardTable) {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&LEFT_DOOR, &RIGHT_DOOR, &ROOM, &PORTER, &GREETER])));
    let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
    game.state.update_turn(|t| {
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    (game, table)
}

fn put(game: &mut Game, card: CardId, zone: Zone) -> ObjectId {
    let id = game.state.push_obj(Obj::new(card, YOU, zone));
    let timestamp = game.state.timestamp();
    game.state.update_obj(id, |o| o.timestamp = timestamp);
    game.state.zone_push(zone, id);
    id
}

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// A Room that is a copy "except its name is X" is named X whichever doors are unlocked: the rule that takes a locked
/// door's name away (CR 709.5) takes no name the exception gave (CR 707.9b).
#[test]
fn a_room_copied_with_a_name_keeps_the_name_its_exception_gives() {
    let (mut game, table) = game();
    let room = put(&mut game, table.id_of(&ROOM), Zone::BATTLEFIELD);
    game.state.update_obj(room, |o| {
        o.copy = Some(Copiable::of(table.id_of(&ROOM)).named("Renamed Room"));
        o.marks.doors = DOOR_LEFT;
    });
    let cx = cx(&mut game);
    assert_eq!(cx.chars(room).name, "Renamed Room");
}

/// A copy of a Room spell cast as its left door becomes a token Room with that door unlocked (CR 707.10f, 709.5d), its
/// copiable values the whole card's with the exceptions the spell had (CR 707.9b, 707.10).
#[test]
fn a_copy_of_a_room_spell_keeps_its_exceptions_as_it_becomes_a_token() {
    let (mut game, table) = game();
    let spell = put(&mut game, table.id_of(&ROOM), Zone::STACK);
    game.state.update_obj(spell, |o| {
        o.cast_way = WAY_SPLIT_LEFT;
        o.copy = Some(Copiable::of(table.id_of(&LEFT_DOOR)).named("Renamed Room"));
    });
    game.state.stack_push(stack_item(StackKind::Spell, spell, AbilityRef { card: table.id_of(&LEFT_DOOR), index: u8::MAX }, YOU, &[]));
    let mut cx = cx(&mut game);
    let copy = ops::copy_spell(&mut cx, spell, YOU, false).ok().flatten().expect("the spell is copied");
    let at = cx.s().stack.len() - 1;
    let item = cx.s().stack[at];
    assert_eq!(item.object, copy);
    ops::resolve_copy_as_token(&mut cx, &item, at).ok().expect("nothing is asked");
    let token = *cx.s().zone(Zone::BATTLEFIELD).last().expect("the copy became a token");
    assert!(cx.s().obj(token).token);
    assert_eq!(cx.s().obj(token).marks.doors, DOOR_LEFT);
    assert_eq!(cx.chars(token).card, table.id_of(&ROOM));
    assert_eq!(cx.chars(token).name, "Renamed Room");
}

/// A copy of a Room "except it's red in addition to its other colors" (CR 707.9d) is red and the colors of its unlocked
/// doors' mana costs (CR 709.5): none of a locked door's.
#[test]
fn a_room_copied_with_an_added_color_has_its_unlocked_doors_colors_and_the_added_one() {
    let (mut game, table) = game();
    let room = put(&mut game, table.id_of(&ROOM), Zone::BATTLEFIELD);
    game.state.update_obj(room, |o| o.copy = Some(Copiable::of(table.id_of(&ROOM)).with_color(Color::Red)));
    let blue = ColorSet::of(Color::Blue);
    let green = ColorSet::of(Color::Green);
    let red = ColorSet::of(Color::Red);
    for (doors, others) in [(DOOR_LEFT, blue.0), (DOOR_RIGHT, green.0), (DOOR_LEFT | DOOR_RIGHT, blue.0 | green.0)] {
        game.state.update_obj(room, |o| o.marks.doors = doors);
        let cx = cx(&mut game);
        assert_eq!(cx.chars(room).colors, ColorSet(others | red.0), "doors {doors}");
    }
}

/// The token a copy of the Room spell cast by `way` becomes (CR 707.10f).
fn copied(game: &mut Game, table: &CardTable, way: u8, half: &'static CardDef) -> ObjectId {
    copied_once_or_twice(game, table, way, half, false)
}

/// `copied`, or (`of_a_copy`) the token a copy of that copy becomes, which has the choice of door too (CR 707.10).
fn copied_once_or_twice(game: &mut Game, table: &CardTable, way: u8, half: &'static CardDef, of_a_copy: bool) -> ObjectId {
    let spell = put(game, table.id_of(&ROOM), Zone::STACK);
    game.state.update_obj(spell, |o| {
        o.cast_way = way;
        o.copy = Some(Copiable::of(table.id_of(half)));
    });
    game.state.stack_push(stack_item(StackKind::Spell, spell, AbilityRef { card: table.id_of(half), index: u8::MAX }, YOU, &[]));
    let mut cx = cx(game);
    let copy = ops::copy_spell(&mut cx, spell, YOU, false).ok().flatten().expect("the spell is copied");
    if of_a_copy {
        ops::copy_spell(&mut cx, copy, YOU, false).ok().flatten().expect("the copy is copied");
    }
    let at = cx.s().stack.len() - 1;
    let item = cx.s().stack[at];
    ops::resolve_copy_as_token(&mut cx, &item, at).ok().expect("nothing is asked");
    *cx.s().zone(Zone::BATTLEFIELD).last().expect("the copy became a token")
}

/// The token enters with the cast door unlocked, so what modifies how it enters judges it with that door's name and mana value
/// (CR 709.5d, 614.12): neither a locked Room's, which has none, nor the whole card's.
#[test]
fn the_token_a_copy_of_a_room_spell_becomes_is_judged_as_it_enters_with_the_cast_door_unlocked() {
    let (mut game, table) = game();
    put(&mut game, table.id_of(&PORTER), Zone::BATTLEFIELD);
    let left = copied(&mut game, table, WAY_SPLIT_LEFT, &LEFT_DOOR);
    assert!(game.state.obj(left).tapped);
    assert_eq!(game.state.obj(left).counters(CounterKind::PlusOne), 1);
    let right = copied(&mut game, table, WAY_SPLIT_RIGHT, &RIGHT_DOOR);
    assert_eq!(game.state.obj(right).marks.doors, DOOR_RIGHT);
    assert!(!game.state.obj(right).tapped, "the right door is not the one named");
    let of_a_copy = copied_once_or_twice(&mut game, table, WAY_SPLIT_LEFT, &LEFT_DOOR, true);
    assert_eq!((game.state.obj(of_a_copy).tapped, game.state.obj(of_a_copy).marks.doors), (true, DOOR_LEFT));
}

/// What sees the token enter sees the Room with its door unlocked (CR 603.6a), and the door is unlocked with that entry, once
/// (CR 709.5h).
#[test]
fn the_door_of_that_token_is_unlocked_with_its_entry_and_once() {
    let (mut game, table) = game();
    put(&mut game, table.id_of(&GREETER), Zone::BATTLEFIELD);
    let token = copied(&mut game, table, WAY_SPLIT_LEFT, &LEFT_DOOR);
    let at = |is: &dyn Fn(&Event) -> bool| game.log.iter().enumerate().filter(|(_, r)| is(&r.event)).map(|(k, _)| k).collect::<Vec<_>>();
    let entry = at(&|e| matches!(e, Event::ZoneChange { new, .. } if *new == token));
    let unlocked = at(&|e| matches!(e, Event::DoorUnlocked { permanent, door: DOOR_LEFT, player: YOU } if *permanent == token));
    let entered = at(&|e| matches!(e, Event::Entered { permanent, .. } if *permanent == token));
    assert_eq!((entry.len(), unlocked.len(), entered.len()), (1, 1, 1));
    assert!(entry < unlocked && unlocked < entered, "one move, as a card's is");
    assert_eq!(game.state.triggers.len(), 1, "it entered as Copied Left Door");
}

/// A token an effect creates as a Room - a copy of a Room permanent, whatever is unlocked of that one - was cast as neither half,
/// and enters with both doors locked (CR 709.5d): no name, no mana value, and no door unlocked.
#[test]
fn a_token_created_as_a_room_enters_with_both_doors_locked() {
    let (mut game, table) = game();
    put(&mut game, table.id_of(&PORTER), Zone::BATTLEFIELD);
    let room = put(&mut game, table.id_of(&ROOM), Zone::BATTLEFIELD);
    game.state.update_obj(room, |o| {
        o.cast_way = WAY_SPLIT_LEFT;
        o.marks.doors = DOOR_LEFT;
    });
    let mut cx = cx(&mut game);
    let token = cantrip_api::Game::create_token_copies(&mut cx, room, YOU, 1).ok().expect("nothing is asked")[0];
    assert!(cx.s().obj(token).token);
    assert_eq!(cx.s().obj(token).marks.doors, 0);
    assert_eq!(cx.chars(token).name, "");
    assert!(!cx.s().obj(token).tapped);
    assert!(!cx.g.log.iter().any(|r| matches!(r.event, Event::DoorUnlocked { .. })));
}
