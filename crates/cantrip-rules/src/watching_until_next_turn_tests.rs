//! "Until your next turn, whenever [that creature] deals combat damage" (CR 603.7b-e, 611.2a, 400.7): a delayed triggered
//! ability watching one object until its controller's next turn begins (`DelayedWhen::WatchingUntilNextTurnOf`), made by
//! `cantrip_mechanics::delayed::until_your_next_turn_watching`. Tamiyo, Field Researcher's +1 and its rulings: it works after
//! Tamiyo has left the battlefield, it can watch creatures you don't control, and two of them dealing combat damage at the
//! same time trigger it twice.
use crate::{Cx, Game, Setup};
use cantrip_api::Game as Rules;
use cantrip_api::*;

const YOU: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);

fn nothing(_: &mut dyn Rules, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

/// The creating ability's source: what Tamiyo is to her +1's delayed ability (CR 603.7e).
static SOURCE: CardDef = CardDef {
    name: "Watching until next turn source",
    types: TypeSet::of(&[CardType::Artifact]),
    delayed: &[triggered(
        cantrip_mechanics::triggers::THIS_DEALS_COMBAT_DAMAGE,
        nothing,
        "Until your next turn, whenever either of those creatures deals combat damage, you draw a card.",
    )
    .once_per_batch()],
    ..CardDef::BLANK
};
static BODY: CardDef = CardDef {
    name: "Watching until next turn creature",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(4),
    ..CardDef::BLANK
};
static SMALL: CardDef = CardDef {
    name: "Watching until next turn small creature",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(1),
    ..CardDef::BLANK
};
static FILLER: CardDef = CardDef { name: "Watching until next turn filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

fn cx(g: &mut Game) -> Cx<'_> {
    Cx { g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: vec![], damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

fn game(seats: usize) -> Game {
    let table = Box::leak(Box::new(CardTable::new([&SOURCE, &BODY, &SMALL, &FILLER])));
    let deck = vec![table.id_of(&FILLER); 20];
    let mut g = Game::new(table, &Setup { decks: vec![deck; seats], ..Default::default() });
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.update_turn(|t| {
        t.number = 10;
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    for p in 0..seats {
        g.state.update_player(PlayerId(p as u8), |s| s.turn_began = if p == 0 { 10 } else { 9 });
    }
    g
}

fn put(g: &mut Game, def: &'static CardDef, controller: PlayerId) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), controller, Zone::BATTLEFIELD));
    let stamp = g.state.timestamp();
    g.state.update_obj(id, |o| o.timestamp = stamp);
    g.state.zone_push(Zone::BATTLEFIELD, id);
    id
}

/// The creating ability resolves for `controller`: one delayed ability for each creature it watches.
fn watch(g: &mut Game, source: ObjectId, controller: PlayerId, watched: &[ObjectId]) {
    let item = crate::actions::stack_item(StackKind::Triggered, source, AbilityRef::delayed(g.state.obj(source).card, 0), controller, &[]);
    for &creature in watched {
        cantrip_mechanics::delayed::until_your_next_turn_watching(&mut cx(g), &item, 0, creature);
    }
}

/// Combat damage dealt at once (CR 510.2): one batch.
fn combat_damage(g: &mut Game, hits: &[(ObjectId, Target, u32)]) {
    cx(g).instruction(|cx| crate::ops::damage_batch(cx, hits, true), |_| true);
}

fn triggers(g: &Game, source: ObjectId) -> Vec<cantrip_state::PendingTrigger> {
    g.state.triggers.iter().copied().filter(|t| t.source == source).collect()
}

/// The turn ends in its cleanup step and the next one begins, its untap step done (CR 502).
fn next_turn(g: &mut Game) {
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.update_turn(|t| t.set_step(Step::Cleanup));
    crate::turn::next_step(g);
    g.run();
}

/// On another player's turn, with its source gone (Tamiyo's ruling), the creature it watches - one an opponent controls (her
/// ruling: "you'll draw a card, not their controller") - deals combat damage to a player and a blocker at once: one trigger
/// (CR 603.2c: it deals combat damage once), from the source as it was, controlled by the player who made it, about that
/// creature. Another creature's combat damage in the same batch triggers nothing.
#[test]
fn it_fires_for_the_watched_creature_on_another_players_turn_with_its_source_gone() {
    let mut g = game(2);
    let source = put(&mut g, &SOURCE, YOU);
    let watched = put(&mut g, &BODY, THEM);
    let other = put(&mut g, &BODY, THEM);
    let blocker = put(&mut g, &BODY, YOU);
    watch(&mut g, source, YOU, &[watched]);
    cx(&mut g).destroy_all(&[source]);
    assert!(g.state.obj(source).became.is_some());
    next_turn(&mut g);
    assert_eq!(g.state.turn.active, THEM);
    assert_eq!(g.state.delayed.len(), 1, "it lasts through the other player's turn");
    assert!(triggers(&g, source).is_empty());
    combat_damage(&mut g, &[(watched, Target::Player(YOU), 1), (watched, Target::Object(blocker), 1), (other, Target::Player(YOU), 2)]);
    let fired = triggers(&g, source);
    assert_eq!(fired.len(), 1, "one creature dealing combat damage to two recipients at once triggers it once");
    assert_eq!(fired[0].controller, YOU);
    assert_eq!(fired[0].subject, Target::Object(watched));
}

/// Another creature's combat damage, and the watched creature's damage that isn't combat damage, trigger nothing.
#[test]
fn it_does_not_fire_for_another_creature() {
    let mut g = game(2);
    let source = put(&mut g, &SOURCE, YOU);
    let watched = put(&mut g, &BODY, YOU);
    let other = put(&mut g, &BODY, YOU);
    watch(&mut g, source, YOU, &[watched]);
    combat_damage(&mut g, &[(other, Target::Player(THEM), 2)]);
    assert!(triggers(&g, source).is_empty());
    crate::ops::damage(&mut cx(&mut g), watched, Target::Player(THEM), 2, false);
    assert!(triggers(&g, source).is_empty());
}

/// "Until your next turn" (CR 611.2a, 603.7b): made on its controller's turn, it is still there through the cleanup step of
/// that turn and the whole of the next player's, and gone as its controller's next turn begins; that turn's combat damage
/// triggers nothing.
#[test]
fn it_ends_as_its_controllers_next_turn_begins() {
    let mut g = game(2);
    let source = put(&mut g, &SOURCE, YOU);
    let watched = put(&mut g, &BODY, YOU);
    watch(&mut g, source, YOU, &[watched]);
    next_turn(&mut g);
    assert_eq!(g.state.turn.active, THEM);
    assert_eq!(g.state.delayed.len(), 1);
    next_turn(&mut g);
    assert_eq!(g.state.turn.active, YOU);
    assert!(g.state.delayed.is_empty(), "it ended as its controller's next turn began");
    assert!(triggers(&g, source).is_empty());
    combat_damage(&mut g, &[(watched, Target::Player(THEM), 2)]);
    assert!(triggers(&g, source).is_empty());
}

/// The creature it watches left the battlefield and came back: a new object it does not watch (CR 400.7, 603.7c).
#[test]
fn it_does_not_fire_for_the_card_after_it_left_and_came_back() {
    let mut g = game(2);
    let source = put(&mut g, &SOURCE, YOU);
    let watched = put(&mut g, &BODY, YOU);
    watch(&mut g, source, YOU, &[watched]);
    let exiled = cx(&mut g).exile_all(&[watched]);
    let back = cx(&mut g).put_onto_battlefield(exiled[0], YOU, false).unwrap();
    assert_ne!(back, watched);
    combat_damage(&mut g, &[(back, Target::Player(THEM), 2)]);
    assert!(triggers(&g, source).is_empty());
}

/// A change of control leaves it the same object (CR 400.7): still watched, the trigger still its creator's.
#[test]
fn it_still_fires_for_the_creature_after_a_change_of_control() {
    let mut g = game(2);
    let source = put(&mut g, &SOURCE, YOU);
    let watched = put(&mut g, &BODY, YOU);
    watch(&mut g, source, YOU, &[watched]);
    cx(&mut g).add_effect(source, watched, EffectKind::Control(THEM), Duration::Indefinite);
    assert_eq!(g.state.obj(watched).controller, THEM);
    combat_damage(&mut g, &[(watched, Target::Player(YOU), 2)]);
    let fired = triggers(&g, source);
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].controller, YOU);
}

/// Both creatures it watches deal combat damage at the same time: it triggers twice (Tamiyo's ruling) - two delayed
/// abilities of one source and one card's ability, made by one resolution, each triggering once for the batch.
#[test]
fn two_watched_creatures_dealing_combat_damage_at_once_trigger_twice() {
    let mut g = game(2);
    let source = put(&mut g, &SOURCE, YOU);
    let first = put(&mut g, &BODY, YOU);
    let second = put(&mut g, &BODY, YOU);
    let blocker = put(&mut g, &BODY, THEM);
    watch(&mut g, source, YOU, &[first, second]);
    combat_damage(&mut g, &[(first, Target::Player(THEM), 1), (first, Target::Object(blocker), 1), (second, Target::Player(THEM), 2)]);
    let mut about: Vec<Target> = triggers(&g, source).iter().map(|t| t.subject).collect();
    about.sort_by_key(|t| t.object());
    assert_eq!(about, vec![Target::Object(first), Target::Object(second)]);
}

/// The same creature watched by two delayed abilities from two resolutions (two activations, Oath of Teferi): each is an
/// ability of its own and triggers (CR 603.7).
#[test]
fn one_creature_watched_twice_triggers_twice() {
    let mut g = game(2);
    let source = put(&mut g, &SOURCE, YOU);
    let watched = put(&mut g, &BODY, YOU);
    watch(&mut g, source, YOU, &[watched]);
    // The second resolution comes later in the game's history.
    cx(&mut g).record(Event::LifeChange { player: YOU, delta: 0 });
    watch(&mut g, source, YOU, &[watched]);
    assert_eq!(g.state.delayed.len(), 2);
    assert_ne!(g.state.delayed[0].since, g.state.delayed[1].since);
    combat_damage(&mut g, &[(watched, Target::Player(THEM), 2)]);
    assert_eq!(triggers(&g, source).len(), 2);
}

/// A creature that deals combat damage and is dealt lethal damage in the same step triggers it: it dealt the damage, and
/// the state-based action that puts it into the graveyard comes after (CR 510.2, 704.3).
#[test]
fn a_creature_that_dies_to_the_same_combat_damage_still_triggers_it() {
    let mut g = game(2);
    let source = put(&mut g, &SOURCE, YOU);
    let watched = put(&mut g, &SMALL, YOU);
    let blocker = put(&mut g, &BODY, THEM);
    watch(&mut g, source, YOU, &[watched]);
    combat_damage(&mut g, &[(watched, Target::Object(blocker), 2), (blocker, Target::Object(watched), 2)]);
    crate::settle::state_based_actions_alone(&mut cx(&mut g)).unwrap();
    assert!(g.state.obj(watched).became.is_some(), "it died");
    assert_eq!(triggers(&g, source).len(), 1);
}

/// A controller who has left the game: it ends as their turn would have begun (CR 800.4m), and another player's waits on.
#[test]
fn a_departed_players_ends_when_their_turn_would_have_begun() {
    let mut g = game(3);
    let source = put(&mut g, &SOURCE, YOU);
    let watched = put(&mut g, &BODY, YOU);
    watch(&mut g, source, THEM, &[watched]);
    watch(&mut g, source, PlayerId(2), &[watched]);
    g.state.update_player(THEM, |p| p.lost = true);
    g.state.update_turn(|t| t.set_step(Step::Cleanup));
    crate::turn::next_step(&mut g);
    assert_eq!(g.state.turn.active, PlayerId(2));
    assert_eq!(g.state.delayed.len(), 1);
    assert_eq!(g.state.delayed[0].when, DelayedWhen::WatchingUntilNextTurnOf(PlayerId(2)));
}
