//! The dungeon card as an object (CR 309): one card in the command zone from the venture that puts it there until it leaves the
//! game, the source of every room ability its venture marker triggers meanwhile (CR 309.2b, 309.4c); when it is completed (CR
//! 309.5b, 309.6, 704.5t); what a room ability that outlasts it reads of it (CR 113.7a, 608.2h); and that the abilities the rules
//! give with no source (CR 726.2, 727.2, 729.1) have no card an effect could color or a player could choose. Over test cards: a
//! dungeon of three rooms in a row, and Painter's Servant's effect naming red.

use crate::settle::state_based_actions_alone;
use crate::{Cx, Game, Setup, designations};
use cantrip_api::intrinsic::{MONARCH_DRAW, RADIATION};
use cantrip_api::*;

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}
static DUNGEON: CardDef = CardDef {
    name: "Undercity",
    has_cost: false,
    types: TypeSet::of(&[CardType::Dungeon]),
    dungeon: &[&[1], &[2], &[]],
    abilities: &[delayed_trigger(nothing, "First."), delayed_trigger(nothing, "Second."), delayed_trigger(nothing, "Last.")],
    ..CardDef::BLANK
};

/// "All cards that aren't on the battlefield, spells, and permanents are [red] in addition to their other colors."
fn every_card(q: &dyn LayerQuery, _: ObjectId, affected: ObjectId, _: &Chars) -> bool {
    !q.state().obj(affected).zone.is(ZoneKind::Gone)
}
fn red(_: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    chars.colors = chars.colors.with(Color::Red);
}
static PAINTER: CardDef = CardDef {
    name: "Dungeon Test Painter",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(3),
    statics: &[static_ability(Layer::Color, every_card, red, "Everything is red.").everywhere()],
    ..CardDef::BLANK
};
static WARDED: CardDef = CardDef {
    name: "Dungeon Test Warded",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    protection: ColorSet::of(Color::Red),
    ..CardDef::BLANK
};
/// "Other creatures you control get +1/+1 as long as you've completed a dungeon."
fn others_once_completed(q: &dyn LayerQuery, source: ObjectId, affected: ObjectId, _: &Chars) -> bool {
    let (me, it) = (q.state().obj(source), q.state().obj(affected));
    source != affected
        && it.zone.is(ZoneKind::Battlefield)
        && it.controller == me.controller
        && q.history().any(EventQuery::kind(EventMask::DUNGEON_COMPLETED).player(me.controller))
}
fn plus_one(_: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    chars.power = chars.power.map(|p| p + 1);
    chars.toughness = chars.toughness.map(|t| t + 1);
}
static PALADIN: CardDef = CardDef {
    name: "Dungeon Test Paladin",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(3),
    toughness: Some(3),
    statics: &[static_ability(Layer::PtModify, others_once_completed, plus_one, "Other creatures you control get +1/+1 as long as you've completed a dungeon.")],
    ..CardDef::BLANK
};
/// "Whenever you complete a dungeon": with how many cards the command zone held as it triggered.
fn you_complete(q: &dyn Query, source: ObjectId, event: &Event) -> Option<Fired> {
    matches!(*event, Event::DungeonCompleted { player } if player == q.state().obj(source).controller)
        .then(|| Fired { subject: Target::None, data: [q.state().zone(Zone::COMMAND).len() as u32, 0] })
}
fn anyone_completes(_: &dyn Query, _: ObjectId, event: &Event) -> Option<Fired> {
    matches!(event, Event::DungeonCompleted { .. }).then_some(Fired { subject: Target::None, data: [0; 2] })
}
static HERALD: CardDef = CardDef {
    name: "Dungeon Test Herald",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    abilities: &[
        triggered(when(EventMask::DUNGEON_COMPLETED, you_complete), nothing, "Whenever you complete a dungeon, do nothing."),
        triggered(when(EventMask::DUNGEON_COMPLETED, anyone_completes), nothing, "Whenever one or more players complete a dungeon, do nothing.").once_per_batch(),
    ],
    ..CardDef::BLANK
};
/// Dungeon Crawler's: "Whenever you complete a dungeon, you may return this card from your graveyard to your hand."
static CRAWLER: CardDef = CardDef {
    name: "Dungeon Test Crawler",
    abilities: &[triggered(when(EventMask::DUNGEON_COMPLETED, you_complete).functions_in(IN_A_GRAVEYARD), nothing, "Whenever you complete a dungeon, do nothing.")],
    ..WARDED
};
static FILLER: CardDef = CardDef { name: "Dungeon Test Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };
static EMBLEM: CardDef = CardDef { name: "Dungeon Test Emblem", has_cost: false, ..CardDef::BLANK };

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

fn game(players: usize) -> Game {
    let table = Box::leak(Box::new(CardTable::new([&DUNGEON, &PAINTER, &WARDED, &PALADIN, &HERALD, &CRAWLER, &FILLER, &EMBLEM])));
    Game::new(table, &Setup { decks: vec![vec![table.id_of(&FILLER); 20]; players], ..Default::default() })
}

fn painter(game: &mut Game) -> ObjectId {
    let id = game.state.push_obj(Obj::new(game.cards.id_of(&PAINTER), B, Zone::BATTLEFIELD));
    game.state.zone_push(Zone::BATTLEFIELD, id);
    game.state.see_statics();
    id
}

fn put(game: &mut Game, card: &'static CardDef, player: PlayerId) -> ObjectId {
    let id = game.state.push_obj(Obj::new(game.cards.id_of(card), player, Zone::BATTLEFIELD));
    game.state.zone_push(Zone::BATTLEFIELD, id);
    game.state.see_statics();
    id
}

/// Takes `player`'s marker to the bottommost room, each room ability it triggered on the way gone.
fn to_the_last_room(game: &mut Game, player: PlayerId) {
    for _ in 0..3 {
        venture(game, player);
    }
    while !game.state.triggers.is_empty() {
        game.state.trigger_remove(0);
    }
}

fn venture(game: &mut Game, player: PlayerId) {
    assert!(designations::venture(&mut cx(game), player).is_ok());
}

fn dungeon(game: &mut Game, player: PlayerId) -> Option<ObjectId> {
    designations::dungeon_of(&cx(game), player)
}

/// The room abilities that have triggered and wait to be put on the stack: each one's source, room and controller.
fn waiting(game: &Game) -> Vec<(ObjectId, u8, PlayerId)> {
    game.state.triggers.iter().map(|t| (t.source, t.ability.index, t.controller)).collect()
}

/// Takes the abilities waiting off the list, as they are put on the stack, and puts them there.
fn put_on_stack(game: &mut Game) {
    for (source, index, controller) in waiting(game) {
        game.state.trigger_remove(0);
        let item = crate::actions::stack_item(StackKind::Triggered, source, AbilityRef { card: game.state.obj(source).card, index }, controller, &[]);
        game.state.stack_push(item);
    }
}

fn completed(game: &Game, player: PlayerId) -> usize {
    game.log.iter().filter(|r| matches!(r.event, Event::DungeonCompleted { player: p } if p == player)).count()
}

/// The state-based actions until none applies: whether any did.
fn check(game: &mut Game) -> bool {
    state_based_actions_alone(&mut cx(game)).is_ok_and(|acted| acted)
}

fn is_red(game: &Game, id: ObjectId) -> bool {
    Query::chars(game, id).colors.has(Color::Red)
}

/// One card in the command zone, its owner's, the source of each room ability, however many rooms the marker moves through (CR
/// 309.2b, 309.4c); each player's is their own (CR 309.3). It is a card there, not an emblem (CR 114.5).
#[test]
fn a_dungeon_is_one_card_in_the_command_zone_and_the_source_of_its_room_abilities() {
    let mut g = game(2);
    assert_eq!(dungeon(&mut g, A), None);
    venture(&mut g, A);
    let mine = dungeon(&mut g, A).expect("A is in a dungeon");
    let objects = g.state.objects.len();
    venture(&mut g, A);
    assert_eq!(waiting(&g), [(mine, 0, A), (mine, 1, A)]);
    assert_eq!((g.state.objects.len(), g.state.player(A).room), (objects, 2), "the same card, the marker on its second room");
    assert_eq!(g.state.zone(Zone::COMMAND), [mine]);
    assert_eq!((g.state.obj(mine).zone, g.state.obj(mine).owner), (Zone::COMMAND, A));
    assert!(!g.cards.is_emblem(g.state.obj(mine)));
    venture(&mut g, B);
    let theirs = dungeon(&mut g, B).expect("B is in a dungeon");
    assert_ne!(mine, theirs);
    assert_eq!(dungeon(&mut g, A), Some(mine));
    assert_eq!((g.state.player(A).room, g.state.player(B).room), (2, 1));
}

/// What an effect makes of cards that aren't on the battlefield it makes of the dungeon card, as it enters the game and while it
/// is there, and no longer (CR 611.3a): its color now is the color of a room ability's source.
#[test]
fn a_dungeon_has_the_color_an_effect_gives_every_card_while_it_gives_it() {
    let mut g = game(2);
    venture(&mut g, A);
    let mine = dungeon(&mut g, A).unwrap();
    assert!(!is_red(&g, mine));
    let servant = painter(&mut g);
    assert!(is_red(&g, mine));
    crate::ops::cease_to_exist(&mut cx(&mut g), Zone::BATTLEFIELD, servant);
    assert!(!is_red(&g, mine));
}

/// CR 309.6, 704.5t: the dungeon stays while a room ability of it has triggered and not left the stack - waiting to be put there,
/// or there, whoever controls it - and a copy of one, which never triggered (CR 707.10), does not keep it. Completed, the card
/// has left the game.
#[test]
fn the_bottommost_room_completes_the_dungeon_once_no_triggered_room_ability_of_it_is_left() {
    let mut g = game(2);
    for _ in 0..3 {
        venture(&mut g, A);
    }
    venture(&mut g, B);
    let mine = dungeon(&mut g, A).unwrap();
    assert!(!check(&mut g), "three of its abilities wait to be put on the stack");
    put_on_stack(&mut g);
    assert!(!check(&mut g), "they are on the stack");
    // The topmost ones leave it, B's among them: the dungeon's first room ability, not the bottommost room's, still keeps it.
    while g.state.stack.len() > 1 {
        g.state.stack_remove(g.state.stack.len() - 1);
        assert!(!check(&mut g));
    }
    assert_eq!((completed(&g, A), dungeon(&mut g, A)), (0, Some(mine)));
    let copy = StackItem { copied: true, serial: 0, ..g.state.stack[0] };
    g.state.stack_remove(0);
    g.state.stack_push(copy);
    assert!(check(&mut g), "only a copy is left");
    assert_eq!((completed(&g, A), completed(&g, B)), (1, 0));
    assert_eq!((dungeon(&mut g, A), g.state.player(A).room), (None, 0));
    assert!(g.state.obj(mine).zone.is(ZoneKind::Gone));
    assert!(dungeon(&mut g, B).is_some(), "B's first room leads on");
    assert!(!check(&mut g), "completed once");
}

/// CR 701.49c, 309.5b: a venture from the bottommost room completes the dungeon and puts another into the command zone - a new
/// object, whose first room triggers - while the first one's abilities stay on the stack with the first as their source, read as
/// it last existed (CR 113.7a, 608.2h): red, though nothing is red any more, so a creature with protection from red is still no
/// legal target of theirs (CR 702.16b, 608.2b), and is one of the second dungeon's.
#[test]
fn a_room_ability_that_outlasts_its_dungeon_reads_it_as_it_last_existed() {
    let mut g = game(2);
    let servant = painter(&mut g);
    for _ in 0..3 {
        venture(&mut g, A);
    }
    let first = dungeon(&mut g, A).unwrap();
    put_on_stack(&mut g);
    venture(&mut g, A);
    let second = dungeon(&mut g, A).unwrap();
    assert_ne!(first, second);
    assert_eq!((waiting(&g), g.state.player(A).room), (vec![(second, 0, A)], 1));
    assert_eq!(g.state.zone(Zone::COMMAND), [second]);
    assert_eq!(completed(&g, A), 1);
    assert!(g.state.stack.iter().all(|i| i.object == first));
    crate::ops::cease_to_exist(&mut cx(&mut g), Zone::BATTLEFIELD, servant);
    assert!(is_red(&g, first), "as it last existed");
    assert!(!is_red(&g, second), "as it is now");
    let warded = g.state.push_obj(Obj::new(g.cards.id_of(&WARDED), B, Zone::BATTLEFIELD));
    g.state.zone_push(Zone::BATTLEFIELD, warded);
    g.state.see_statics();
    assert_eq!([first, second].map(|source| Query::can_target(&g, &Asker::new(source, A), Target::Object(warded))), [false, true]);
    // One that left the game colorless is not colored after.
    let mut g = game(2);
    for _ in 0..4 {
        venture(&mut g, A);
    }
    let first = g.state.triggers[0].source;
    painter(&mut g);
    let second = dungeon(&mut g, A).unwrap();
    assert!(!is_red(&g, first) && is_red(&g, second));
}

/// The state-based actions of one check are one event (CR 704.3): a dungeon completed as the Servant dies is last known as it was
/// with the Servant there.
#[test]
fn a_dungeon_completed_as_the_servant_dies_is_last_known_red() {
    let mut g = game(2);
    let servant = painter(&mut g);
    for _ in 0..3 {
        venture(&mut g, A);
    }
    let mine = dungeon(&mut g, A).unwrap();
    while !g.state.triggers.is_empty() {
        g.state.trigger_remove(0);
    }
    g.state.update_obj(servant, |o| o.damage = 3);
    assert!(check(&mut g));
    assert!(!g.state.battlefield().contains(&servant) && g.state.obj(mine).zone.is(ZoneKind::Gone));
    assert!(is_red(&g, mine));
}

/// The other way round of the same event (CR 704.3): a creature that dies in the check that completes the dungeon was never on the
/// battlefield with the dungeon completed, so it is last known without what "as long as you've completed a dungeon" gives
/// (CR 608.2h; Nadaar, Selfless Paladin), and the completion is in the history after the state the check was judged on.
#[test]
fn a_creature_dying_as_the_dungeon_is_completed_is_last_known_as_it_was_before() {
    let mut g = game(2);
    let paladin = g.state.push_obj(Obj::new(g.cards.id_of(&PALADIN), A, Zone::BATTLEFIELD));
    g.state.zone_push(Zone::BATTLEFIELD, paladin);
    let [dying, staying] = [(); 2].map(|_| {
        let id = g.state.push_obj(Obj::new(g.cards.id_of(&WARDED), A, Zone::BATTLEFIELD));
        g.state.zone_push(Zone::BATTLEFIELD, id);
        id
    });
    g.state.see_statics();
    for _ in 0..3 {
        venture(&mut g, A);
    }
    while !g.state.triggers.is_empty() {
        g.state.trigger_remove(0);
    }
    g.state.update_obj(dying, |o| o.damage = 2);
    assert!(check(&mut g));
    assert_eq!((completed(&g, A), Query::chars(&g, staying).power), (1, Some(3)), "the one that stays gets +1/+1 from now on");
    assert!(!g.state.battlefield().contains(&dying));
    assert_eq!(Query::chars(&g, dying).power, Some(2), "as it last existed");
}

/// Two players complete theirs in one check, at once (CR 704.3): each card is last known as it was before either left, with the
/// Servant that dies in the same check still there.
#[test]
fn two_players_complete_their_dungeons_in_one_check() {
    let mut g = game(2);
    let servant = painter(&mut g);
    for _ in 0..3 {
        venture(&mut g, A);
        venture(&mut g, B);
    }
    let dungeons = [A, B].map(|p| dungeon(&mut g, p).unwrap());
    while !g.state.triggers.is_empty() {
        g.state.trigger_remove(0);
    }
    g.state.update_obj(servant, |o| o.damage = 3);
    assert!(check(&mut g));
    assert_eq!([A, B].map(|p| (completed(&g, p), dungeon(&mut g, p), g.state.player(p).room)), [(1, None, 0); 2]);
    assert!(g.state.zone(Zone::COMMAND).is_empty() && dungeons.iter().all(|&d| is_red(&g, d)));
}

/// "Whenever you complete a dungeon" (CR 309.7) triggers for its controller alone; and players who complete theirs in one check do
/// it in one event (CR 704.3, 603.2c), in two checks in two.
#[test]
fn dungeons_completed_in_one_check_are_one_event() {
    let mut g = game(2);
    let herald = put(&mut g, &HERALD, A);
    to_the_last_room(&mut g, A);
    to_the_last_room(&mut g, B);
    assert!(check(&mut g));
    assert_eq!(waiting(&g), [(herald, 0, A), (herald, 1, A)]);
    let mut g = game(2);
    let herald = put(&mut g, &HERALD, A);
    for p in [B, A] {
        for _ in 0..3 {
            venture(&mut g, p);
        }
        while g.state.triggers.iter().any(|t| t.source != herald) {
            let at = g.state.triggers.iter().position(|t| t.source != herald).unwrap();
            g.state.trigger_remove(at);
        }
        assert!(check(&mut g));
    }
    assert_eq!(waiting(&g), [(herald, 1, A), (herald, 0, A), (herald, 1, A)]);
}

/// What is there just after the event is asked (CR 603.10): a creature that dies in the check that completes the dungeon sees no
/// completion, and a card put into the graveyard by it, with an ability that functions there (Dungeon Crawler), does.
#[test]
fn what_dies_as_the_dungeon_is_completed_sees_it_only_from_the_graveyard() {
    let mut g = game(2);
    let (herald, crawler) = (put(&mut g, &HERALD, A), put(&mut g, &CRAWLER, A));
    to_the_last_room(&mut g, A);
    for id in [herald, crawler] {
        g.state.update_obj(id, |o| o.damage = 2);
    }
    assert!(check(&mut g));
    let buried = g.state.obj(crawler).became.expect("a card in the graveyard");
    assert!(g.state.obj(buried).zone == Zone::graveyard(A) && g.state.obj(herald).became.is_some());
    assert_eq!((completed(&g, A), waiting(&g)), (1, vec![(buried, 0, A)]));
}

/// A player who loses the game in the check that completes their dungeon has completed it - both are actions of one check (CR
/// 704.3) - and another player's permanent sees that. They have left with all they own (CR 800.4a), so nothing of theirs
/// triggers or is there to ask whether they completed one, and what they had is last known as it was before either.
#[test]
fn a_player_who_loses_as_they_complete_a_dungeon_leaves_nothing_that_reads_it() {
    let c = PlayerId(2);
    let mut g = game(3);
    put(&mut g, &PALADIN, B);
    let theirs = put(&mut g, &WARDED, B);
    put(&mut g, &HERALD, B);
    let watching = put(&mut g, &HERALD, A);
    to_the_last_room(&mut g, B);
    let dungeon_card = dungeon(&mut g, B).unwrap();
    g.state.update_player(B, |p| p.life = 0);
    assert!(check(&mut g));
    assert!(!g.is_over() && g.state.player(B).lost);
    assert_eq!((completed(&g, B), g.state.player(B).room, dungeon(&mut g, B)), (1, 0, None));
    assert!(g.state.obj(dungeon_card).zone.is(ZoneKind::Gone));
    assert_eq!(waiting(&g), [(watching, 1, A)]);
    assert_eq!(g.state.battlefield(), [watching]);
    assert!(g.state.zones.iter().flatten().all(|&id| g.state.obj(id).owner != B), "they own nothing in the game");
    assert_eq!(Query::chars(&g, theirs).power, Some(2), "as it last existed");
    assert_eq!([A, c].map(|p| completed(&g, p)), [0, 0]);
    assert!(!check(&mut g));
    // With two players the game is over as they leave it (CR 104.2a).
    let mut g = game(2);
    to_the_last_room(&mut g, B);
    g.state.update_player(B, |p| p.life = 0);
    check(&mut g);
    assert_eq!((g.state.outcome, completed(&g, B)), (Outcome::Won(A), 1));
}

/// CR 701.49c, 309.7: a venture past the bottommost room removes the card, which completes the dungeon, and then puts another into
/// the command zone. What triggers on the completion does so with no dungeon there, before the new one's first room does; "as long
/// as you've completed a dungeon" applies from then on, and did not to the card as it last existed.
#[test]
fn a_venture_past_the_bottommost_room_completes_the_dungeon_before_it_enters_another() {
    let mut g = game(2);
    put(&mut g, &PALADIN, A);
    let (creature, herald) = (put(&mut g, &WARDED, A), put(&mut g, &HERALD, A));
    to_the_last_room(&mut g, A);
    assert_eq!((Query::chars(&g, creature).power, completed(&g, A)), (Some(2), 0));
    venture(&mut g, A);
    let second = dungeon(&mut g, A).unwrap();
    assert_eq!(waiting(&g), [(herald, 0, A), (herald, 1, A), (second, 0, A)]);
    assert_eq!(g.state.triggers[0].data, [0, 0], "the first card was gone and the second not there yet");
    assert_eq!((Query::chars(&g, creature).power, completed(&g, A)), (Some(3), 1));
    assert!(!check(&mut g), "the second dungeon's first room leads on");
}

/// CR 800.4a: the dungeon of a player who leaves the game leaves with them, and completes nothing.
#[test]
fn a_dungeon_leaves_the_game_with_its_owner() {
    let mut g = game(3);
    for _ in 0..3 {
        venture(&mut g, B);
    }
    venture(&mut g, A);
    let (theirs, mine) = (dungeon(&mut g, B).unwrap(), dungeon(&mut g, A).unwrap());
    g.state.update_player(B, |p| p.lost = true);
    crate::ops::leave_game(&mut cx(&mut g), &[B], None);
    check(&mut g);
    assert_eq!((g.state.zone(Zone::COMMAND), g.state.player(B).room), (&[mine][..], 0));
    assert!(g.state.obj(theirs).zone.is(ZoneKind::Gone));
    assert_eq!((completed(&g, B), g.state.player(A).room), (0, 1));
    assert_eq!(waiting(&g), [(mine, 0, A)]);
}

/// The journal takes back a venture, a completion and the next dungeon as it takes back anything else.
#[test]
fn undoing_ventures_gives_back_the_dungeon_and_the_marker() {
    let mut g = game(2);
    for _ in 0..3 {
        venture(&mut g, A);
    }
    let mine = dungeon(&mut g, A).unwrap();
    let mark = g.state.mark();
    let before = (g.state.objects.clone(), g.state.zones.clone(), g.state.triggers.clone());
    venture(&mut g, A);
    assert_ne!(dungeon(&mut g, A), Some(mine));
    g.state.rollback(mark);
    assert_eq!((g.state.objects.clone(), g.state.zones.clone(), g.state.triggers.clone()), before);
    assert_eq!((dungeon(&mut g, A), g.state.player(A).room), (Some(mine), 3));
}

/// The monarch's, the initiative's and rad counters' abilities have no source (CR 726.2, 727.2, 729.1): no effect on cards colors
/// what stands in for it, and no player may choose it as "a source of your choice" (CR 609.7a) - though they may choose a
/// dungeon, a face-up card in the command zone, with no ability of it on the stack, and one that has left whose ability is there.
#[test]
fn an_ability_with_no_source_has_none_to_color_or_to_choose() {
    use cantrip_mechanics::prevention::damage_sources;
    let mut g = game(2);
    let servant = painter(&mut g);
    g.state.update_player(A, |p| p.monarch = true);
    cx(&mut g).emit_batch(&[Event::StepBegan { step: Step::End }], None);
    assert_eq!(g.state.triggers.iter().map(|t| t.ability.index).collect::<Vec<_>>(), [MONARCH_DRAW]);
    crate::counters::put_on_player(&mut cx(&mut g), A, crate::counters::PlayerCounts { rad: 1, ..Default::default() }, A);
    cx(&mut g).emit_batch(&[Event::StepBegan { step: Step::PrecombatMain }], None);
    assert_eq!(g.state.triggers.iter().map(|t| t.ability.index).collect::<Vec<_>>(), [MONARCH_DRAW, RADIATION]);
    cx(&mut g).emit_batch(&[Event::TookInitiative { player: A }], None);
    assert_eq!(g.state.triggers.len(), 3);
    for t in g.state.triggers.clone() {
        assert!(Query::chars(&g, t.source).colors.is_empty(), "{:?}", t.ability);
    }
    put_on_stack(&mut g);
    assert_eq!(damage_sources(&g), [servant], "three abilities on the stack, and no source of any");
    for _ in 0..3 {
        venture(&mut g, A);
    }
    let first = dungeon(&mut g, A).unwrap();
    assert_eq!(damage_sources(&g), [servant, first], "none of its abilities is on the stack yet");
    put_on_stack(&mut g);
    venture(&mut g, A);
    let second = dungeon(&mut g, A).unwrap();
    assert_eq!(damage_sources(&g), [servant, first, second]);
}

/// A dungeon beside an emblem in the command zone: told apart, though neither is a commander. Neither can be put into a graveyard
/// or a hand, as a commander can (CR 309.2c, 114.5).
#[test]
fn a_dungeon_is_told_from_an_emblem() {
    let mut g = game(2);
    venture(&mut g, A);
    let mine = dungeon(&mut g, A).unwrap();
    let def = g.cards.id_of(&EMBLEM);
    let emblem = crate::ops::begin_with_emblem(&mut cx(&mut g), def, A).unwrap();
    assert_eq!(g.state.zone(Zone::COMMAND), [mine, emblem]);
    assert!(g.cards.is_emblem(g.state.obj(emblem)) && !g.cards.is_emblem(g.state.obj(mine)));
    assert_eq!(dungeon(&mut g, A), Some(mine));
    let commander = g.state.push_obj(Obj::new(g.cards.id_of(&PAINTER), A, Zone::COMMAND));
    g.state.update_obj(commander, |o| o.commander = true);
    g.state.zone_push(Zone::COMMAND, commander);
    let counted = [mine, emblem, commander].map(|id| crate::pay::offer::cards_represented(&cx(&mut g), A, id));
    assert_eq!(counted, [(0, 0), (0, 0), (1, 0)]);
}
