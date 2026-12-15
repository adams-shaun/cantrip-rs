//! A player leaving a game of three (CR 800.4a), over test cards: their objects leave together, each as it was before any of
//! them left; the effects that gave them control end; then what they still control is exiled.

use crate::{Cx, Game, Setup};
use cantrip_api::*;

fn creature(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, c: &Chars) -> bool {
    c.is(CardType::Creature)
}

fn plus_one(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
    c.power = c.power.map(|p| p + 1);
    c.toughness = c.toughness.map(|t| t + 1);
}

/// "Creatures get +1/+1."
static ANTHEM: CardDef = CardDef {
    name: "Leave Test Anthem",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::PtModify, creature, plus_one, "")],
    ..CardDef::BLANK
};
static BEAR: CardDef = CardDef {
    name: "Leave Test Bear",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..CardDef::BLANK
};

fn enchanted(q: &dyn LayerQuery, source: ObjectId, affected: ObjectId, _: &Chars) -> bool {
    q.state().obj(source).attached_to == Some(affected)
}

/// "You control enchanted creature."
static MIND: CardDef = CardDef {
    name: "Leave Test Mind",
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Aura]),
    enchant: Some(cantrip_mechanics::targets::CREATURE),
    statics: &[control_changing(enchanted, "")],
    ..CardDef::BLANK
};

const P1: PlayerId = PlayerId(0);
const P2: PlayerId = PlayerId(1);
const P3: PlayerId = PlayerId(2);

fn loss_with_a_stolen_creature(q: &dyn Query, _: ObjectId, event: &Event) -> Option<Fired> {
    let Event::GameLost { player, .. } = *event else { return None };
    q.state().battlefield().iter().any(|&id| q.chars(id).name == BEAR.name && q.controller(id) == player)
        .then(|| Fired::about(Target::Player(player))).flatten()
}

fn no_effect(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> { Ok(()) }

static LOSS_WITNESS: CardDef = CardDef {
    name: "Pre-loss control witness", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[triggered(when(EventMask::GAME_OVER, loss_with_a_stolen_creature), no_effect,
        "Whenever a player loses the game, if they controlled a Leave Test Bear just before losing, observe that loss.")],
    ..CardDef::BLANK
};

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

fn put(game: &mut Game, def: &'static CardDef, owner: PlayerId, controller: PlayerId) -> ObjectId {
    let card = game.cards.id_of(def);
    let id = game.state.push_obj(Obj::new(card, owner, Zone::BATTLEFIELD));
    let timestamp = game.state.timestamp();
    game.state.update_obj(id, |o| {
        o.controller = controller;
        o.timestamp = timestamp;
    });
    game.state.zone_push(Zone::BATTLEFIELD, id);
    game.state.see_statics();
    id
}

/// A remaining player's Aura controlled by the leaver exposes both halves of CR
/// 800.4a: the Bear returns before any post-loss query, and the old controller is
/// still visible to a loss ability's look-back (CR 603.10f).
fn loss_settles_control_and_keeps_the_pre_loss_board(reason: LossReason) {
    let table = Box::leak(Box::new(CardTable::new([&MIND, &BEAR, &LOSS_WITNESS])));
    let deck = vec![table.id_of(&BEAR); 10];
    let mut game = Game::new(table, &Setup { decks: vec![deck; 3], ..Default::default() });
    let bear = put(&mut game, &BEAR, P2, P2);
    let mind = put(&mut game, &MIND, P1, P3);
    let witness = put(&mut game, &LOSS_WITNESS, P1, P1);
    put(&mut game, &LOSS_WITNESS, P3, P3);
    game.state.update_obj(mind, |o| o.attached_to = Some(bear));
    let mut cx = cx(&mut game);
    crate::ops::settle_control(&mut cx);
    assert_eq!(cx.s().obj(bear).controller, P3);
    match reason {
        LossReason::Conceded => crate::ops::concede(&mut cx, P3),
        LossReason::Effect => crate::ops::lose_game(&mut cx, P3),
        LossReason::Life => {
            cx.st().update_player(P3, |p| p.life = 0);
            assert!(crate::settle::state_based_actions(&mut cx).unwrap());
        }
        _ => unreachable!(),
    }
    assert!(cx.s().player(P3).lost);
    assert!(!cx.s().player(P1).lost && !cx.s().player(P2).lost);
    assert_eq!(cx.s().obj(bear).controller, P2);
    assert!(cx.s().battlefield().contains(&bear));
    assert!(!cx.s().battlefield().contains(&mind));
    assert!(cx.s().triggers.iter().any(|t| t.source == witness && t.controller == P1 && t.subject == Target::Player(P3)),
        "loss trigger must see the Bear's pre-loss controller for {reason:?}");
    assert!(cx.g.log.iter().any(|r| matches!(r.event, Event::GameLost { player: P3, reason: why, .. } if why == reason)));
    assert!(!cx.s().triggers.iter().any(|t| t.controller == P3), "the leaver's own loss triggers must be removed");
}

#[test]
fn concession_settles_control_and_keeps_pre_loss_trigger_state() {
    loss_settles_control_and_keeps_the_pre_loss_board(LossReason::Conceded);
}

#[test]
fn effect_loss_settles_control_and_keeps_pre_loss_trigger_state() {
    loss_settles_control_and_keeps_the_pre_loss_board(LossReason::Effect);
}

#[test]
fn sba_loss_settles_control_and_keeps_pre_loss_trigger_state() {
    loss_settles_control_and_keeps_the_pre_loss_board(LossReason::Life);
}

#[test]
fn simultaneous_losses_are_recorded_before_control_and_designation_changes() {
    let p4 = PlayerId(3);
    let table = Box::leak(Box::new(CardTable::new([&MIND, &BEAR, &LOSS_WITNESS])));
    let deck = vec![table.id_of(&BEAR); 10];
    let mut game = Game::new(table, &Setup { decks: vec![deck; 4], ..Default::default() });
    let bear = put(&mut game, &BEAR, P2, P2);
    let mind = put(&mut game, &MIND, P1, P3);
    let witness = put(&mut game, &LOSS_WITNESS, P1, P1);
    put(&mut game, &LOSS_WITNESS, P3, P3);
    put(&mut game, &LOSS_WITNESS, p4, p4);
    game.state.update_obj(mind, |o| o.attached_to = Some(bear));
    let mut cx = cx(&mut game);
    crate::ops::settle_control(&mut cx);
    cx.st().update_player(P3, |p| { p.life = 0; p.monarch = true; });
    cx.st().update_player(p4, |p| { p.life = 0; p.initiative = true; });
    let start = cx.g.log.len();
    assert!(crate::settle::state_based_actions(&mut cx).unwrap());
    assert!(cx.s().player(P3).lost && cx.s().player(p4).lost);
    assert!(!cx.s().player(P1).lost && !cx.s().player(P2).lost);
    assert_eq!(cx.s().obj(bear).controller, P2);
    assert!(cx.s().player(P1).monarch && cx.s().player(P1).initiative);
    assert!(cx.s().triggers.iter().any(|t| t.source == witness && t.subject == Target::Player(P3)));
    assert!(!cx.s().triggers.iter().any(|t| t.controller == P3 || t.controller == p4));
    let events = &cx.g.log[start..];
    let losses: Vec<_> = events.iter().enumerate().filter_map(|(i, r)| matches!(r.event, Event::GameLost { .. }).then_some(i)).collect();
    assert_eq!(losses.len(), 2);
    for (i, record) in events.iter().enumerate() {
        if matches!(record.event, Event::ControlChanged { permanent, .. } if permanent == bear)
            || matches!(record.event, Event::BecameMonarch { .. } | Event::TookInitiative { .. }) {
            assert!(i > losses[1], "all losses precede their consequences");
        }
    }
}

#[test]
fn the_last_opponent_leaving_settles_control_and_ends_the_game() {
    let table = Box::leak(Box::new(CardTable::new([&MIND, &BEAR, &LOSS_WITNESS])));
    let deck = vec![table.id_of(&BEAR); 10];
    let mut game = Game::new(table, &Setup { decks: vec![deck; 2], ..Default::default() });
    let bear = put(&mut game, &BEAR, P1, P1);
    let mind = put(&mut game, &MIND, P1, P2);
    put(&mut game, &LOSS_WITNESS, P1, P1);
    game.state.update_obj(mind, |o| o.attached_to = Some(bear));
    let mut cx = cx(&mut game);
    crate::ops::settle_control(&mut cx);
    assert_eq!(cx.s().obj(bear).controller, P2);
    crate::ops::concede(&mut cx, P2);
    assert!(cx.s().is_over());
    assert_eq!(cx.s().obj(bear).controller, P1);
}

/// P3's Anthem is before P3's Bear in the battlefield's list, so leaving one at a time would take the Bear's row with the
/// Anthem gone; together, the Bear's row is the 3/3 it last was. P1's Bear that P3 controls by an effect goes back to P1
/// and stays; P1's other Bear, which P3 controls with no effect to end, is exiled after P3's objects have left, a 2/2 then.
#[test]
fn a_leaving_players_objects_leave_together_and_what_they_still_control_is_exiled_after() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&ANTHEM, &BEAR])));
    let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new(), Vec::new()], ..Default::default() });
    let anthem = put(&mut game, &ANTHEM, P3, P3);
    let own_bear = put(&mut game, &BEAR, P3, P3);
    let stolen = put(&mut game, &BEAR, P1, P1);
    let kept = put(&mut game, &BEAR, P1, P3);
    let mut cx = cx(&mut game);
    cantrip_api::Game::add_effect(&mut cx, anthem, stolen, EffectKind::Control(P3), Duration::Indefinite);
    crate::ops::settle_control(&mut cx);
    assert_eq!(cx.s().obj(stolen).controller, P3);
    assert_eq!(cx.chars(own_bear).power, Some(3));
    cx.st().update_player(P3, |p| p.lost = true);
    crate::ops::leave_game(&mut cx, &[P3], None);
    let s = cx.s();
    assert!(s.obj(anthem).zone.is(ZoneKind::Gone) && s.obj(own_bear).zone.is(ZoneKind::Gone));
    assert_eq!(s.last_known(own_bear).map(|k| (k.power, k.toughness)), Some((Some(3), Some(3))));
    // The effect that gave P3 control ended: P1's Bear is P1's again, still on the battlefield.
    assert!(s.battlefield().contains(&stolen));
    assert_eq!(s.obj(stolen).controller, P1);
    // What P3 still controlled is exiled, as it was once P3's objects had left.
    assert!(!s.battlefield().contains(&kept));
    assert_eq!(s.last_known(kept).map(|k| k.power), Some(Some(2)));
    assert_eq!(s.zone(Zone::exile(P1)).len(), 1);
}

/// CR 800.4a ends every effect that gives the leaving player control, a static ability's too: P3 controls P1's Mind
/// Control-style Aura on P2's Bear, so controls the Bear. As P3 leaves, the Aura no longer gives them the Bear, which goes
/// back to P2 and stays on the battlefield; the Aura, still P3's, is exiled to its owner's exile.
#[test]
fn a_static_control_ability_stops_giving_the_leaving_player_control() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&MIND, &BEAR])));
    let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new(), Vec::new()], ..Default::default() });
    let bear = put(&mut game, &BEAR, P2, P2);
    let mind = put(&mut game, &MIND, P1, P3);
    game.state.update_obj(mind, |o| o.attached_to = Some(bear));
    let mut cx = cx(&mut game);
    crate::ops::settle_control(&mut cx);
    assert_eq!(cx.s().obj(bear).controller, P3);
    cx.st().update_player(P3, |p| p.lost = true);
    crate::ops::leave_game(&mut cx, &[P3], None);
    let s = cx.s();
    assert!(s.battlefield().contains(&bear));
    assert_eq!(s.obj(bear).controller, P2);
    assert!(!s.battlefield().contains(&mind));
    assert_eq!(s.zone(Zone::exile(P1)).len(), 1);
}

/// CR 800.4b: an object doesn't change to the control of a player who has left the game, so an effect that would give them
/// control after they left never begins ("that player gains control of Kain" after a three-player game's Kain dealt them
/// lethal damage). The Bear stays P2's, and `gain_control` says the player did not gain it ("if they do", CR 608.2c).
#[test]
fn a_player_who_has_left_gains_no_control() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&BEAR])));
    let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new(), Vec::new()], ..Default::default() });
    let bear = put(&mut game, &BEAR, P2, P2);
    let mut cx = cx(&mut game);
    cx.st().update_player(P3, |p| p.lost = true);
    crate::ops::leave_game(&mut cx, &[P3], None);
    assert!(!cantrip_api::Game::gain_control(&mut cx, bear, bear, P3, Duration::Indefinite));
    let s = cx.s();
    assert!(s.battlefield().contains(&bear));
    assert_eq!(s.obj(bear).controller, P2);
    assert!(!s.effects.iter().any(|e| e.kind == EffectKind::Control(P3)));
}

/// The other side of it: a player still in the game gains control, and `gain_control` says so.
#[test]
fn a_player_still_in_the_game_gains_control() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&BEAR])));
    let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new(), Vec::new()], ..Default::default() });
    let bear = put(&mut game, &BEAR, P2, P2);
    let mut cx = cx(&mut game);
    assert!(cantrip_api::Game::gain_control(&mut cx, bear, bear, P3, Duration::Indefinite));
    assert_eq!(cx.s().obj(bear).controller, P3);
}

static LEGEND: CardDef = CardDef {
    name: "Leave Test Legend",
    supertypes: Supertypes { basic: false, legendary: true, snow: false, world: false },
    ..BEAR
};

/// CR 704.3, 800.4a: a player losing in a state-based check is not asked the legend rule in that same check. The two
/// same-named legends they control (others own them: two Mind Controls) are exiled as they leave, neither put into a
/// graveyard by the legend rule.
#[test]
fn a_player_losing_in_a_check_is_not_asked_the_legend_rule() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&LEGEND])));
    let mut game = Game::new(table, &Setup { decks: vec![vec![table.id_of(&LEGEND); 10]; 3], ..Default::default() });
    let first = put(&mut game, &LEGEND, P1, P3);
    let second = put(&mut game, &LEGEND, P2, P3);
    let mut cx = cx(&mut game);
    cx.st().update_player(P3, |p| p.life = 0);
    assert!(crate::settle::state_based_actions(&mut cx).unwrap(), "no legend-rule question is asked of the leaver");
    assert!(cx.s().player(P3).lost && !cx.s().player(P1).lost && !cx.s().player(P2).lost);
    assert_eq!((cx.s().zone(Zone::exile(P1)).len(), cx.s().zone(Zone::exile(P2)).len()), (1, 1), "both are exiled as still the leaver's");
    assert!(!cx.s().battlefield().contains(&first) && !cx.s().battlefield().contains(&second));
    assert!(!cx.g.log.iter().any(|r| matches!(r.event, Event::ZoneChange { to, .. } if to.is(ZoneKind::Graveyard))),
        "neither legend is put into a graveyard by a legend rule asked of a player leaving in the same check");
}


/// CR 903.9a, 800.4a: a commander's owner who loses in a state-based check is not asked whether it returns to the
/// command zone in that same check; it leaves the game with them.
#[test]
fn a_player_losing_in_a_check_is_not_asked_to_return_their_commander() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&BEAR])));
    let mut game = Game::new(table, &Setup { decks: vec![vec![table.id_of(&BEAR); 10]; 3], commander: true, ..Default::default() });
    let leader = game.state.push_obj(Obj::new(table.id_of(&BEAR), P3, Zone::graveyard(P3)));
    game.state.zone_push(Zone::graveyard(P3), leader);
    game.state.update_obj(leader, |o| { o.commander = true; o.commander_return_pending = true; });
    let mut cx = cx(&mut game);
    cx.st().update_player(P3, |p| p.life = 0);
    assert!(crate::settle::state_based_actions(&mut cx).unwrap(), "no command-zone question is asked of the leaver");
    assert!(cx.s().player(P3).lost && !cx.s().player(P1).lost && !cx.s().player(P2).lost);
    assert!(cx.s().zone(Zone::COMMAND).is_empty());
    assert!(cx.s().obj(leader).zone.is(ZoneKind::Gone));
}

static SIEGE: CardDef = CardDef {
    name: "Leave Test Siege",
    types: TypeSet::of(&[CardType::Battle]),
    subtypes: SubtypeSet::of(&[Subtype::Siege]),
    defense: Some(5),
    ..CardDef::BLANK
};

/// CR 704.5x, 800.4a: a Siege whose protector can't protect it (here its own controller, after a control change) has a new
/// protector chosen, and a player losing in that same check is not among the choices: with the leaver left out there is
/// one candidate, so its controller is asked nothing.
#[test]
fn a_player_losing_in_a_check_cannot_be_chosen_to_protect_a_battle() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&SIEGE])));
    let mut game = Game::new(table, &Setup { decks: vec![vec![table.id_of(&SIEGE); 10]; 3], ..Default::default() });
    let siege = put(&mut game, &SIEGE, P1, P1);
    game.state.update_obj(siege, |o| o.marks.protector = Some(P1));
    let mut cx = cx(&mut game);
    crate::counters::put(&mut cx, siege, CounterKind::Defense, 5, P1, crate::counters::How::Effect);
    cx.st().update_player(P3, |p| p.life = 0);
    assert!(crate::settle::state_based_actions(&mut cx).unwrap(), "no protector question is asked between P2 and the leaver");
    assert!(cx.s().player(P3).lost && !cx.s().player(P2).lost);
    assert_eq!(cx.s().obj(siege).marks.protector, Some(P2));
}

/// "When this creature leaves the battlefield, ..."
static HOOK: CardDef = CardDef {
    name: "Leave Test Hook",
    abilities: &[triggered(cantrip_mechanics::triggers::THIS_LEAVES, no_effect, "When this creature leaves the battlefield, observe it.")],
    ..BEAR
};

fn permanent_you_control_leaves(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    match *event {
        Event::ZoneChange { old, from, .. } if from.is(ZoneKind::Battlefield) && q.controller(old) == me.controller => Fired::about(Target::Object(old)),
        _ => None,
    }
}

fn permanent_leaves(_: &dyn Query, _: ObjectId, event: &Event) -> Option<Fired> {
    matches!(*event, Event::ZoneChange { from, .. } if from.is(ZoneKind::Battlefield)).then_some(Fired::default())
}

/// "Whenever a permanent you control leaves the battlefield, ..." (CR 603.6c, 603.10a), the permanent as it last was there,
/// under the controller it last had.
static WATCHER: CardDef = CardDef {
    name: "Leave Test Watcher",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[triggered(when_asked(EventMask::ZONE_CHANGE, permanent_you_control_leaves), no_effect,
        "Whenever a permanent you control leaves the battlefield, observe it.")],
    ..CardDef::BLANK
};

/// "Whenever one or more permanents leave the battlefield, ..." (CR 603.2c).
static BATCH_WATCHER: CardDef = CardDef {
    name: "Leave Test Batch Watcher",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[triggered(when(EventMask::ZONE_CHANGE, permanent_leaves), no_effect,
        "Whenever one or more permanents leave the battlefield, observe it.").once_per_batch()],
    ..CardDef::BLANK
};

/// "Whenever a creature dies, ..." (CR 700.4): leaving the game is no death.
static MOURNER: CardDef = CardDef {
    name: "Leave Test Mourner",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[triggered(cantrip_mechanics::triggers::CREATURE_DIES, no_effect, "Whenever a creature dies, observe it.")],
    ..CardDef::BLANK
};

static GEAR: CardDef = CardDef {
    name: "Leave Test Gear",
    types: TypeSet::of(&[CardType::Artifact]),
    subtypes: SubtypeSet::of(&[Subtype::Equipment]),
    ..CardDef::BLANK
};

/// CR 603.6c, 800.4a, 800.4d: P3 concedes a game of three. Each phased-in permanent P3 owns leaves the battlefield as it
/// leaves the game - recorded as a move from the battlefield to no zone, with the Equipment P1 had on one of them falling
/// off in the same event (CR 701.3d) - and the leaves-the-battlefield abilities look back on it (CR 603.10a): the Hook P1
/// controls by an effect triggers for P1, who controlled it as it left, and so does P1's "whenever a permanent you control
/// leaves"; the Hook P3 controlled triggers for P3, who has left, so it is not put on the stack. P1's "whenever a creature
/// dies" sees nothing die, and the "one or more" ability triggers once for them all.
#[test]
fn permanents_leaving_with_their_owner_leave_the_battlefield_and_trigger_what_looks_back_on_that() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&HOOK, &WATCHER, &BATCH_WATCHER, &MOURNER, &GEAR, &ANTHEM])));
    let mut game = Game::new(table, &Setup { decks: vec![vec![table.id_of(&HOOK); 10]; 3], ..Default::default() });
    let watcher = put(&mut game, &WATCHER, P1, P1);
    let batch = put(&mut game, &BATCH_WATCHER, P1, P1);
    let mourner = put(&mut game, &MOURNER, P1, P1);
    let gear = put(&mut game, &GEAR, P1, P1);
    let stolen = put(&mut game, &HOOK, P3, P3);
    let own = put(&mut game, &HOOK, P3, P3);
    let anthem = put(&mut game, &ANTHEM, P3, P3);
    game.state.update_obj(gear, |o| o.attached_to = Some(stolen));
    let mut cx = cx(&mut game);
    cantrip_api::Game::add_effect(&mut cx, watcher, stolen, EffectKind::Control(P1), Duration::Indefinite);
    crate::ops::settle_control(&mut cx);
    assert_eq!(cx.s().obj(stolen).controller, P1);
    let start = cx.g.log.len();
    crate::ops::concede(&mut cx, P3);
    assert!(cx.s().player(P3).lost && !cx.s().is_over());
    let events: Vec<Event> = cx.g.log[start..].iter().map(|r| r.event).collect();
    for id in [stolen, own, anthem] {
        // Its `new` is an object of its own in no zone, as it last was, never the object itself: nothing that finds the
        // move that made an object (`new == x`) takes the departure for it.
        assert!(events.iter().any(|e| matches!(*e, Event::ZoneChange { old, new, from, to, .. }
            if old == id && new != id && from == Zone::BATTLEFIELD && to == Zone::GONE
                && cx.s().obj(new).zone == Zone::GONE && cx.s().last_known(new).is_some())), "{id:?} left the battlefield to no zone");
        assert!(!events.iter().any(|e| matches!(*e, Event::ZoneChange { new, .. } if new == id)), "no record made {id:?} again");
    }
    assert!(events.contains(&Event::Unattached { attachment: gear, from: stolen }), "the Equipment fell off as the Hook left");
    let triggers = |source: ObjectId| cx.s().triggers.iter().filter(|t| t.source == source).copied().collect::<Vec<_>>();
    let stolen_own = triggers(stolen);
    assert_eq!(stolen_own.len(), 1, "the stolen Hook's own leaves ability triggered");
    assert_eq!(stolen_own[0].controller, P1, "controlled by the player who controlled the Hook as it left (CR 603.3a)");
    assert!(triggers(own).is_empty(), "a trigger of the player who left is not put on the stack (CR 800.4d)");
    let watched: Vec<Target> = triggers(watcher).iter().map(|t| t.subject).collect();
    assert_eq!(watched, vec![Target::Object(stolen)], "only the permanent P1 controlled as it left");
    assert_eq!(triggers(batch).len(), 1, "one event, so a \"one or more\" ability triggers once (CR 603.2c)");
    assert!(triggers(mourner).is_empty(), "leaving the game is not dying (CR 700.4)");
    assert!(cx.s().battlefield().contains(&gear) && cx.s().obj(gear).controller == P1);
}

/// CR 704.3, 800.4a, 603.2c: two players losing in one state-based check leave together, so the permanents of theirs that P1
/// controls leave the battlefield in one event - each a trigger of P1's "whenever a permanent you control leaves", and one
/// trigger of its "one or more" ability.
#[test]
fn players_losing_in_one_check_leave_the_battlefield_in_one_event() {
    let p4 = PlayerId(3);
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&BEAR, &WATCHER, &BATCH_WATCHER])));
    let mut game = Game::new(table, &Setup { decks: vec![vec![table.id_of(&BEAR); 10]; 4], ..Default::default() });
    let watcher = put(&mut game, &WATCHER, P1, P1);
    let batch = put(&mut game, &BATCH_WATCHER, P1, P1);
    let third = put(&mut game, &BEAR, P3, P1);
    let fourth = put(&mut game, &BEAR, p4, P1);
    let mut cx = cx(&mut game);
    for bear in [third, fourth] {
        cantrip_api::Game::add_effect(&mut cx, watcher, bear, EffectKind::Control(P1), Duration::Indefinite);
    }
    crate::ops::settle_control(&mut cx);
    cx.st().update_player(P3, |p| p.life = 0);
    cx.st().update_player(p4, |p| p.life = 0);
    assert!(crate::settle::state_based_actions(&mut cx).unwrap());
    assert!(cx.s().player(P3).lost && cx.s().player(p4).lost && !cx.s().is_over());
    let mut watched: Vec<Target> = cx.s().triggers.iter().filter(|t| t.source == watcher).map(|t| t.subject).collect();
    watched.sort_by_key(|t| t.object());
    assert_eq!(watched, vec![Target::Object(third), Target::Object(fourth)]);
    assert_eq!(cx.s().triggers.iter().filter(|t| t.source == batch).count(), 1);
}

/// "Enchant creature", and nothing else.
static CHARM: CardDef = CardDef {
    name: "Leave Test Charm",
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Aura]),
    enchant: Some(cantrip_mechanics::targets::CREATURE),
    ..CardDef::BLANK
};

/// CR 603.6c, 701.3d, 702.26k: P3 concedes a game of three. P3's Aura on P1's creature leaves the battlefield with its owner
/// and becomes unattached from it in the same event, the creature staying with P1; a permanent of P3's that P1 controls by an
/// effect and that is phased out leaves the game too, but not the battlefield as far as any ability goes: no move is recorded
/// for it, so neither its own leaves-the-battlefield ability nor P1's "whenever a permanent you control leaves" triggers.
#[test]
fn an_aura_leaving_with_its_owner_is_unattached_and_a_phased_out_permanent_leaves_no_battlefield() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&HOOK, &CHARM, &BEAR, &WATCHER])));
    let mut game = Game::new(table, &Setup { decks: vec![vec![table.id_of(&BEAR); 10]; 3], ..Default::default() });
    let watcher = put(&mut game, &WATCHER, P1, P1);
    let bear = put(&mut game, &BEAR, P1, P1);
    let charm = put(&mut game, &CHARM, P3, P3);
    let phased = put(&mut game, &HOOK, P3, P3);
    game.state.update_obj(charm, |o| o.attached_to = Some(bear));
    let mut cx = cx(&mut game);
    cantrip_api::Game::add_effect(&mut cx, watcher, phased, EffectKind::Control(P1), Duration::Indefinite);
    crate::ops::settle_control(&mut cx);
    assert_eq!(cx.s().obj(phased).controller, P1);
    crate::phasing::phase_out(&mut cx, &[phased], None, false);
    assert!(cx.s().zone(Zone::PHASED_OUT).contains(&phased));
    let start = cx.g.log.len();
    crate::ops::concede(&mut cx, P3);
    assert!(cx.s().player(P3).lost && !cx.s().is_over());
    let events: Vec<Event> = cx.g.log[start..].iter().map(|r| r.event).collect();
    assert!(events.contains(&Event::Unattached { attachment: charm, from: bear }), "the Aura became unattached as it left");
    assert!(events.iter().any(|e| matches!(*e, Event::ZoneChange { old, from, to, .. }
        if old == charm && from == Zone::BATTLEFIELD && to == Zone::GONE)), "the Aura left the battlefield to no zone");
    assert!(!events.iter().any(|e| matches!(*e, Event::ZoneChange { old, .. } if old == phased)), "no move for the phased-out Hook");
    assert!(cx.s().obj(phased).zone.is(ZoneKind::Gone), "the phased-out Hook left the game with its owner");
    assert!(!cx.s().triggers.iter().any(|t| t.source == phased), "nor did its own leaves ability trigger");
    assert!(!cx.s().triggers.iter().any(|t| t.source == watcher), "nothing P1 controlled left the battlefield");
    assert!(cx.s().battlefield().contains(&bear) && cx.s().obj(bear).controller == P1);
}

/// CR 800.4a, 702.26g, 702.26n: an Aura that phased out with the creature it gives control of holds it only for a player in the
/// game. P1's Bear came onto the battlefield under P3's control, and so did the Mind on it; both are phased out as P3
/// concedes, and what P3 still controls is exiled, the creature with its Aura and not later than it.
#[test]
fn an_aura_phased_out_with_the_creature_it_is_on_holds_it_for_no_player_who_left() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&MIND, &BEAR])));
    let mut game = Game::new(table, &Setup { decks: vec![vec![table.id_of(&BEAR); 10]; 3], ..Default::default() });
    let bear = put(&mut game, &BEAR, P1, P3);
    let mind = put(&mut game, &MIND, P1, P3);
    game.state.update_obj(mind, |o| o.attached_to = Some(bear));
    let mut cx = cx(&mut game);
    crate::ops::settle_control(&mut cx);
    crate::phasing::phase_out(&mut cx, &[bear], None, false);
    assert_eq!(cx.s().zone(Zone::PHASED_OUT).len(), 2, "the Mind phased out with the Bear");
    crate::ops::concede(&mut cx, P3);
    assert!(cx.s().player(P3).lost && !cx.s().is_over());
    assert!(cx.s().zone(Zone::PHASED_OUT).is_empty(), "neither stays phased out under a player who has left");
    assert_eq!(cx.s().zone(Zone::exile(P1)).len(), 2);
}

/// CR 800.4a, 800.4c, 702.26n: as P3 leaves a game of four, an effect that gave them control of P1's phased-out Bear ends, and so
/// does one that gave P4 control of another for as long as P3's Anthem stays. Without them both are P2's, who left before: both
/// are exiled as P3 leaves.
#[test]
fn what_an_effect_ending_as_a_player_leaves_gives_back_to_one_who_left_before_is_exiled() {
    let p4 = PlayerId(3);
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&ANTHEM, &BEAR])));
    let mut game = Game::new(table, &Setup { decks: vec![vec![table.id_of(&BEAR); 10]; 4], ..Default::default() });
    let phased = put(&mut game, &BEAR, P1, P2);
    let lent = put(&mut game, &BEAR, P1, P2);
    let anthem = put(&mut game, &ANTHEM, P3, P3);
    let mut cx = cx(&mut game);
    cantrip_api::Game::add_effect(&mut cx, anthem, phased, EffectKind::Control(P3), Duration::Indefinite);
    cantrip_api::Game::add_effect(&mut cx, anthem, lent, EffectKind::Control(p4), Duration::WhileSourceOnBattlefield);
    crate::ops::settle_control(&mut cx);
    crate::phasing::phase_out(&mut cx, &[phased], None, false);
    crate::ops::concede(&mut cx, P2);
    assert!(cx.s().zone(Zone::PHASED_OUT).contains(&phased), "an effect gives it to P3");
    assert_eq!(cx.s().obj(lent).controller, p4);
    crate::ops::concede(&mut cx, P3);
    assert!(cx.s().zone(Zone::PHASED_OUT).is_empty() && cx.s().battlefield().is_empty());
    assert_eq!(cx.s().zone(Zone::exile(P1)).len(), 2);
}

fn opponent_gains_control_from_you(_: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    match *event {
        Event::ControlChanged { permanent, from, controller } if from == me.controller && controller != me.controller => Fired::about(Target::Object(permanent)),
        _ => None,
    }
}

/// "Whenever an opponent gains control of a permanent from you, ..." (CR 603.10d: it looks back).
static TAKEN_WATCHER: CardDef = CardDef {
    name: "Leave Test Taken Watcher",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[triggered(when_asked(EventMask::CONTROL_CHANGED, opponent_gains_control_from_you), no_effect,
        "Whenever an opponent gains control of a permanent from you, observe it.")],
    ..CardDef::BLANK
};

/// CR 800.4a, 611.2b, 603.10d, 603.2c: P2 controls P3's Watcher, and P1's Bear by an effect of P3's Anthem "for as long as it
/// remains on the battlefield". P3 concedes: the Anthem and the Watcher leave the game with their owner, the effect ends as
/// the Anthem leaves, and the Bear goes back to P1 from P2 in the same event - looked back on as the game was before
/// anything left, so the Watcher, on the battlefield under P2's control then, triggers for P2.
#[test]
fn a_control_effect_its_source_leaving_ends_is_looked_back_on_with_the_departures() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&BEAR, &ANTHEM, &TAKEN_WATCHER])));
    let mut game = Game::new(table, &Setup { decks: vec![vec![table.id_of(&BEAR); 10]; 3], ..Default::default() });
    let bear = put(&mut game, &BEAR, P1, P1);
    let anthem = put(&mut game, &ANTHEM, P3, P2);
    let watcher = put(&mut game, &TAKEN_WATCHER, P3, P2);
    let giver = put(&mut game, &BEAR, P2, P2);
    let mut cx = cx(&mut game);
    for id in [anthem, watcher] {
        cantrip_api::Game::add_effect(&mut cx, giver, id, EffectKind::Control(P2), Duration::Indefinite);
    }
    cantrip_api::Game::add_effect(&mut cx, anthem, bear, EffectKind::Control(P2), Duration::WhileSourceOnBattlefield);
    crate::ops::settle_control(&mut cx);
    assert_eq!(cx.s().obj(bear).controller, P2);
    assert!(cx.s().triggers.iter().all(|t| t.source != watcher));
    crate::ops::concede(&mut cx, P3);
    assert!(cx.s().player(P3).lost && !cx.s().is_over());
    assert_eq!(cx.s().obj(bear).controller, P1);
    let taken: Vec<(PlayerId, Target)> = cx.s().triggers.iter().filter(|t| t.source == watcher).map(|t| (t.controller, t.subject)).collect();
    assert_eq!(taken, vec![(P2, Target::Object(bear))], "the Watcher, leaving with its owner, sees the Bear taken from P2");
}

static ASKED: Question = Question::new("Pay", "pay {cost} for {subject}?", "", "Pay {cost}", "Decline");

/// CR 800.4a, 400.7: a question asked after a player conceded in the same run, listed before they left, offers nothing that
/// left with them and no player who left (`cantrip_state::without_departed`).
#[test]
fn a_question_listed_before_a_concession_offers_nothing_that_left() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&BEAR])));
    let mut game = Game::new(table, &Setup { decks: vec![vec![table.id_of(&BEAR); 10]; 3], ..Default::default() });
    let mine = put(&mut game, &BEAR, P1, P1);
    let theirs = put(&mut game, &BEAR, P3, P3);
    let source = put(&mut game, &BEAR, P1, P1);
    let stolen = put(&mut game, &BEAR, P2, P3);
    crate::ops::concede(&mut cx(&mut game), P3);
    let s = &game.state;
    assert!(cantrip_state::departed(s, theirs) && !cantrip_state::departed(s, mine));
    assert!(!s.battlefield().contains(&stolen) && cantrip_state::departed(s, stolen), "what the leaver controlled is exiled as they leave");
    let cards = |cards: Vec<ObjectId>, rule: Selection| RequestKind::ChooseCards { source, purpose: Purpose::Choose, cards, rule: Box::new(rule) };
    // Exactly two of a list one of which left, for "you may tap two ... If you do": none, unasked (CR 118.3). For an instruction that
    // does what it can (CR 609.3): as many as can be, from what is left, the rule's own list too.
    let rule = Selection { among: Some(vec![mine, theirs]), ..Selection::new(Count::Exactly(2)) };
    assert_eq!(cantrip_state::without_departed(s, cards(vec![mine, theirs], rule.clone()), false).err(), Some(Answer::Cards(Vec::new())));
    let rule = rule.or_fewer();
    let Ok(RequestKind::ChooseCards { cards: left, rule, .. }) = cantrip_state::without_departed(s, cards(vec![mine, theirs], rule), false) else { panic!() };
    assert_eq!((left, rule.among, rule.count), (vec![mine], Some(vec![mine]), Count::AsManyAsCan(2)));
    // Where the rest of the rule leaves fewer though the cards are there ("with different names"), the same.
    let both = put(&mut game, &BEAR, P1, P1);
    let asking = cx(&mut game);
    let rule = Selection { parts: Parts::Static(&[cantrip_mechanics::select::DIFFERENT_NAMES]), ..Selection::new(Count::Exactly(2)) };
    assert_eq!(asking.without_departed(P1, cards(vec![mine, both], rule.clone()), false).err(), Some(Answer::Cards(Vec::new())));
    let Ok(RequestKind::ChooseCards { rule, .. }) = asking.without_departed(P1, cards(vec![mine, both], rule.or_fewer()), false) else { panic!() };
    assert_eq!(rule.count, Count::AsManyAsCan(2));
    let s = &game.state;
    // Exactly one with one left is still exactly one.
    let Ok(RequestKind::ChooseCards { rule, .. }) = cantrip_state::without_departed(s, cards(vec![mine, theirs], Selection::new(Count::Exactly(1))), false) else { panic!() };
    assert_eq!(rule.count, Count::Exactly(1));
    // Nothing left: answered with nothing, unasked.
    assert_eq!(cantrip_state::without_departed(s, cards(vec![theirs], Selection::new(Count::Exactly(1))), false).err(), Some(Answer::Cards(Vec::new())));
    // A target slot that needs more than is left is given up where it may be (CR 601.2c), and takes what there is where not.
    let target = |least| RequestKind::ChooseTarget { source, purpose: Purpose::Targets, candidates: vec![Target::Object(mine), Target::Object(theirs), Target::Player(P3)],
        optional: false, least, count: 3, any_number: false, label: "", slot_player: None, together: None, replacing: None, ability: None };
    assert_eq!(cantrip_state::without_departed(s, target(2), true).err(), Some(Answer::Cancel));
    let Ok(RequestKind::ChooseTarget { candidates, least, count, .. }) = cantrip_state::without_departed(s, target(2), false) else { panic!() };
    assert_eq!((candidates, least, count), (vec![Target::Object(mine)], 1, 1));
    let none = RequestKind::ChooseTarget { source, purpose: Purpose::Choose, candidates: vec![Target::Object(theirs), Target::Player(P3)],
        optional: false, least: 1, count: 1, any_number: false, label: "", slot_player: None, together: None, replacing: None, ability: None };
    assert_eq!(cantrip_state::without_departed(s, none, false).err(), Some(Answer::Targets(Vec::new())));
    // A player who left is no player to choose.
    let player = RequestKind::ChoosePlayer { source, candidates: vec![P2, P3], verb: "", amount: 0, subject: None };
    let Ok(RequestKind::ChoosePlayer { candidates, .. }) = cantrip_state::without_departed(s, player, false) else { panic!() };
    assert_eq!(candidates, vec![P2]);
    // A payment for an object that left is not made; one for an object still here is asked.
    let pay = |subject| RequestKind::UnlessPays { source, subject, total: ManaCost::ZERO, remaining: ManaCost::ZERO, life: 0, life_payable: false,
        question: &ASKED, payment: &ASKED, options: Vec::new(), x: None, x_most: None, times: None, removes: None, parts: Box::default(), x_of_part: false };
    assert_eq!(cantrip_state::without_departed(s, pay(theirs), false).err(), Some(Answer::Pass));
    assert!(cantrip_state::without_departed(s, pay(mine), false).is_ok());
}

/// CR 104.3a, 800.4a: a concession comes at the question it was made at, not earlier. A question to a player who had
/// already left, answered for them unasked, is no question of the run's, so P2's concession at this point waits for the
/// question put to a player still in the game.
#[test]
fn a_concession_waits_for_a_question_put_to_a_player_still_in_the_game() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&BEAR])));
    let mut game = Game::new(table, &Setup { decks: vec![vec![table.id_of(&BEAR); 10]; 4], ..Default::default() });
    let source = put(&mut game, &BEAR, P1, P1);
    let p4 = PlayerId(3);
    crate::ops::concede(&mut cx(&mut game), p4);
    game.state.frame_push(cantrip_state::Frame::new(cantrip_state::FrameKind::Settle));
    let frame = game.state.agenda.len() - 1;
    game.state.update_frame(frame, |f| f.conceded.push((0, 0, P2)));
    let mut cx = Cx { g: &mut game, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
    let pay = RequestKind::UnlessPays { source, subject: source, total: ManaCost::ZERO, remaining: ManaCost::ZERO, life: 0, life_payable: false,
        question: &ASKED, payment: &ASKED, options: Vec::new(), x: None, x_most: None, times: None, removes: None, parts: Box::default(), x_of_part: false };
    assert_eq!(cx.ask_core(p4, pay, false).ok(), Some(Answer::Pass), "a cost of a player who left is not paid, unasked");
    assert!(!cx.s().player(P2).lost, "the concession is not made at a question no one is asked");
    let ask = RequestKind::ChoosePlayer { source, candidates: vec![P2, P3], verb: "", amount: 0, subject: None };
    assert!(cx.ask_core(P1, ask, false).is_err(), "P1 is asked");
    assert!(cx.s().player(P2).lost);
    let Some(Request { kind: RequestKind::ChoosePlayer { candidates, .. }, .. }) = &cx.s().agenda[frame].pending else { panic!() };
    assert_eq!(candidates, &vec![P3], "the player who conceded is no longer a candidate");
}

/// The same for every other kind of question that lists objects or players: each loses what left (CR 800.4a, 400.7), and
/// the lists kept in step with them lose the same entries.
#[test]
fn every_kind_of_question_listed_before_a_concession_loses_what_left() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&BEAR])));
    let mut game = Game::new(table, &Setup { decks: vec![vec![table.id_of(&BEAR); 10]; 3], ..Default::default() });
    let mine = put(&mut game, &BEAR, P1, P1);
    let theirs = put(&mut game, &BEAR, P3, P3);
    let source = put(&mut game, &BEAR, P1, P1);
    crate::ops::concede(&mut cx(&mut game), P3);
    let s = &game.state;
    let filter = |kind: RequestKind| cantrip_state::without_departed(s, kind, false);
    let both = vec![mine, theirs];
    let choice = |objects: Vec<ObjectId>| CostPaymentChoice { label: String::new(), objects, kind: CostPaymentKind::Sacrifice };
    let Ok(RequestKind::ChooseCostPayment { choices, .. }) = filter(RequestKind::ChooseCostPayment { source, choices: vec![choice(vec![mine]), choice(vec![theirs])] }) else { panic!() };
    assert_eq!(choices, vec![choice(vec![mine])]);
    assert_eq!(cantrip_state::without_departed(s, RequestKind::ChooseCostPayment { source, choices: vec![choice(vec![theirs])] }, true).err(), Some(Answer::Cancel));
    assert_eq!(filter(RequestKind::ChooseCostPayment { source, choices: vec![choice(vec![theirs])] }).err(), Some(Answer::Pass));
    let options = vec![ActionOption::on(ActionKind::ActivateAbility, mine, 0), ActionOption::on(ActionKind::ActivateAbility, theirs, 0)];
    let Ok(RequestKind::Priority { options: left }) = filter(RequestKind::Priority { options }) else { panic!() };
    assert_eq!(left.iter().map(|o| o.source).collect::<Vec<_>>(), vec![Some(mine)]);
    let search = RequestKind::SearchLibrary { source, library: both.clone(), rule: Box::new(Selection::new(Count::Exactly(2))), destination: SearchDestination::Hand, zones: ZoneKinds::of(&[ZoneKind::Library]) };
    let Ok(RequestKind::SearchLibrary { library, rule, .. }) = filter(search) else { panic!() };
    assert_eq!((library, rule.count), (vec![mine], Count::AsManyAsCan(2)));
    let divided = |optional| RequestKind::ChooseDividedTargets { source, candidates: vec![Target::Object(theirs), Target::Player(P3)], total: 2, max_targets: 2, optional, trigger: None };
    assert_eq!(cantrip_state::without_departed(s, divided(false), true).err(), Some(Answer::Cancel));
    assert_eq!(cantrip_state::without_departed(s, divided(true), true).err(), Some(Answer::Divided(Vec::new())));
    let divided = RequestKind::ChooseDividedTargets { source, candidates: vec![Target::Object(mine), Target::Player(P3)], total: 2, max_targets: 2, optional: false, trigger: None };
    let Ok(RequestKind::ChooseDividedTargets { candidates, max_targets, .. }) = filter(divided) else { panic!() };
    assert_eq!((candidates, max_targets), (vec![Target::Object(mine)], 1));
    let Ok(RequestKind::ChooseStartingPlayer { candidates }) = filter(RequestKind::ChooseStartingPlayer { candidates: vec![P1, P3] }) else { panic!() };
    assert_eq!(candidates, vec![P1]);
    assert_eq!(filter(RequestKind::ChoosePlayer { source, candidates: vec![P3], verb: "", amount: 0, subject: None }).err(), Some(Answer::Pass));
    // What is paid or done whole or not at all isn't offered once too little is left for it (CR 118.3).
    let cost = |kind: RequestKind| cantrip_state::without_departed(s, kind, true);
    for (cards, worth, left) in [(vec![theirs, mine], vec![5, 2], 2), (vec![mine, theirs], vec![1, 3], 1)] {
        let asked = |least| {
            let rule = Selection { goal: Some(cantrip_state::Goal { least, of: "power", worth: worth.clone() }), ..Selection::new(Count::AnyNumber) };
            RequestKind::ChooseCards { source, purpose: Purpose::Choose, cards: cards.clone(), rule: Box::new(rule) }
        };
        let Ok(RequestKind::ChooseCards { cards, rule, .. }) = cost(asked(left)) else { panic!() };
        assert_eq!((cards, rule.goal.unwrap().worth), (vec![mine], vec![left as i32]));
        assert_eq!((cost(asked(left + 1)).err(), filter(asked(left + 1)).err()), (Some(Answer::Cancel), Some(Answer::Pass)));
    }
    let craft = |n| RequestKind::ChooseCards { source, purpose: Purpose::Craft, cards: both.clone(), rule: Box::new(Selection::new(Count::Exactly(n))) };
    let Ok(RequestKind::ChooseCards { cards, .. }) = cost(craft(1)) else { panic!() };
    assert_eq!(cards, vec![mine]);
    assert_eq!(cost(craft(2)).err(), Some(Answer::Cancel));
    let pool = |object| CounterPool { object, kind: CounterKind::PlusOne, count: 1 };
    let counters = |total, up_to| RequestKind::RemoveCounters { source, pools: vec![pool(mine), pool(theirs)], total, up_to, onto: None };
    let Ok(RequestKind::RemoveCounters { pools, .. }) = cost(counters(1, false)) else { panic!() };
    assert_eq!(pools, vec![pool(mine)]);
    assert_eq!((cost(counters(2, false)).err(), filter(counters(2, false)).err()), (Some(Answer::Cancel), Some(Answer::Pass)));
    assert!(filter(counters(2, true)).is_ok());
    let none = RequestKind::RemoveCounters { source, pools: vec![pool(theirs)], total: 1, up_to: true, onto: None };
    assert_eq!(filter(none).err(), Some(Answer::Counters(Vec::new())));
    let two = RequestKind::choose_cards(source, Purpose::Choose, both.clone(), both.clone(), 2, false, "");
    assert_eq!(cost(two).err(), Some(Answer::Cancel));
    // What each place takes at least follows from the cards left, the places in their order (CR 608.2c, 609.3).
    let place = |min, eligible: &[ObjectId]| Destination { kind: DestinationKind::Hand, min, max: 2, eligible: eligible.to_vec() };
    let places = |cards: &[ObjectId]| RequestKind::DistributeCards { source, cards: cards.to_vec(), destinations: vec![place(1, &both), place(1, &both)], may_shuffle: false };
    let Ok(RequestKind::DistributeCards { cards, destinations, .. }) = filter(places(&both)) else { panic!() };
    assert_eq!((cards, destinations), (vec![mine], vec![place(1, &[mine]), place(0, &[mine])]));
    assert_eq!(filter(places(&[theirs])).err(), Some(Answer::Placements { placements: vec![Vec::new(); 2], shuffle: false }));
}
