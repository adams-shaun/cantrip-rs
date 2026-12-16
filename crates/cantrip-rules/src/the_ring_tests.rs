//! The Ring tempts you (CR 701.54): the Ring emblem and its four abilities (CR 701.54c), the Ring-bearer designation and when
//! it ends (CR 701.54a-b), and the events "whenever the Ring tempts you" and "whenever you choose a creature as your
//! Ring-bearer" trigger on (CR 701.54d). No printed card that tempts is built yet, so a test artifact's "{0}: The Ring tempts
//! you" stands in for them.

use crate::{Cx, Game, Setup};
use cantrip_api::Game as Rules;
use cantrip_api::*;
use cantrip_mechanics::the_ring::{self, THE_RING};

const YOU: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);

static FILLER: CardDef = CardDef { name: "Ring test filler", types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };
static TEMPTER: CardDef = CardDef {
    name: "Ring test tempter",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(Cost::NONE, the_ring::the_ring_tempts_you, "{0}: The Ring tempts you.")],
    ..CardDef::BLANK
};
static BEAR: CardDef =
    CardDef { name: "Ring test bear", types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2), ..CardDef::BLANK };
static OGRE: CardDef =
    CardDef { name: "Ring test ogre", types: TypeSet::of(&[CardType::Creature]), power: Some(3), toughness: Some(3), ..CardDef::BLANK };
fn gain_one(g: &mut dyn Rules, item: &StackItem) -> Result<(), Suspend> {
    g.gain_life(item.controller, 1);
    Ok(())
}
fn gain_ten(g: &mut dyn Rules, item: &StackItem) -> Result<(), Suspend> {
    g.gain_life(item.controller, 10);
    Ok(())
}
/// "Whenever the Ring tempts you, you gain 1 life. Whenever you choose a creature as your Ring-bearer, you gain 10 life."
static WATCHER: CardDef = CardDef {
    name: "Ring test watcher",
    types: TypeSet::of(&[CardType::Enchantment]),
    abilities: &[
        triggered(the_ring::RING_TEMPTS_YOU, gain_one, "Whenever the Ring tempts you, you gain 1 life."),
        triggered(the_ring::YOU_CHOOSE_A_RING_BEARER, gain_ten, "Whenever you choose a creature as your Ring-bearer, you gain 10 life."),
    ],
    ..CardDef::BLANK
};
static WALL: CardDef =
    CardDef { name: "Ring test wall", types: TypeSet::of(&[CardType::Creature]), power: Some(0), toughness: Some(4), ..CardDef::BLANK };

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

fn put(game: &mut Game, def: &'static CardDef, controller: PlayerId) -> ObjectId {
    let id = game.state.push_obj(Obj::new(game.cards.id_of(def), controller, Zone::BATTLEFIELD));
    let stamp = game.state.timestamp();
    game.state.update_obj(id, |o| o.timestamp = stamp);
    game.state.zone_push(Zone::BATTLEFIELD, id);
    game.state.see_statics();
    id
}

fn game() -> (Game, ObjectId) {
    let table = Box::leak(Box::new(CardTable::new([&FILLER, &TEMPTER, &BEAR, &OGRE, &WALL, &WATCHER, &THE_RING])));
    let deck = vec![table.id_of(&FILLER); 30];
    let mut game = Game::new(table, &Setup { decks: vec![deck.clone(), deck], ..Default::default() });
    game.verify = true;
    let tempter = put(&mut game, &TEMPTER, YOU);
    (game, tempter)
}

/// Runs the game, answering what comes up the plain way - passing priority, triggers in the order given, the first cards of a
/// discard - until `stop` holds of a question.
fn until(game: &mut Game, stop: impl Fn(&Game, &Request) -> bool) -> Request {
    for _ in 0..400 {
        game.run();
        let request = game.pending().cloned().expect("a question");
        if stop(game, &request) {
            return request;
        }
        let answer = match &request.kind {
            RequestKind::Priority { .. } => Answer::Pass,
            RequestKind::OrderTriggers { sources, .. } => Answer::Order((0..sources.len() as u32).collect()),
            RequestKind::DiscardToHandSize { count, hand } => Answer::Cards(hand.iter().copied().take(*count as usize).collect()),
            RequestKind::ChooseCards { purpose: Purpose::Discard, cards, .. } => Answer::Cards(cards.iter().copied().take(1).collect()),
            RequestKind::DeclareAttackers { .. } => Answer::Attack(Vec::new()),
            RequestKind::DeclareBlockers { .. } => Answer::Block(Vec::new()),
            other => panic!("unexpected question {other:?}"),
        };
        game.answer(request.id, request.player, answer).unwrap();
    }
    panic!("question not reached");
}

fn main_phase_priority(game: &Game, request: &Request) -> bool {
    request.player == YOU
        && matches!(request.kind, RequestKind::Priority { .. })
        && game.state.stack.is_empty()
        && game.state.turn.active == YOU
        && game.state.turn.step() == Step::PrecombatMain
}

/// The Ring tempts you, by the tempter's ability: activated in your main phase and resolved, `bearer` chosen when there is a
/// creature to choose. Whether a creature was asked for.
fn tempt(game: &mut Game, tempter: ObjectId, bearer: Option<ObjectId>) -> bool {
    let request = until(game, main_phase_priority);
    let RequestKind::Priority { options, .. } = &request.kind else { unreachable!() };
    let option = options.iter().find(|o| o.source == Some(tempter) && o.kind == ActionKind::ActivateAbility).expect("the tempter's ability");
    game.answer(request.id, YOU, Answer::Act(Action::of(option))).unwrap();
    let mut asked = false;
    for _ in 0..40 {
        game.run();
        let request = game.pending().cloned().expect("a question");
        match &request.kind {
            RequestKind::ChooseCards { purpose: Purpose::Choose, cards, .. } => {
                assert_eq!(request.player, YOU);
                let chosen = bearer.expect("a creature to choose");
                assert!(cards.contains(&chosen));
                asked = true;
                game.answer(request.id, YOU, Answer::Cards(vec![chosen])).unwrap();
            }
            _ if main_phase_priority(game, &request) => return asked,
            RequestKind::Priority { .. } => game.answer(request.id, request.player, Answer::Pass).unwrap(),
            RequestKind::OrderTriggers { sources, .. } => {
                game.answer(request.id, request.player, Answer::Order((0..sources.len() as u32).collect())).unwrap()
            }
            other => panic!("unexpected question {other:?}"),
        }
    }
    panic!("the temptation never resolved");
}

fn rings(game: &Game, player: PlayerId) -> usize {
    let ring = game.cards.id_of(&THE_RING);
    game.state.zone(Zone::COMMAND).iter().filter(|&&id| game.state.obj(id).card == ring && game.state.obj(id).owner == player).count()
}

fn chosen(game: &Game) -> Vec<ObjectId> {
    game.log.iter().filter_map(|r| match r.event { Event::RingBearerChosen { player: YOU, creature } => Some(creature), _ => None }).collect()
}

fn tempted(game: &Game) -> Vec<Option<ObjectId>> {
    game.log.iter().filter_map(|r| match r.event { Event::RingTempted { player: YOU, bearer } => Some(bearer), _ => None }).collect()
}

#[test]
fn the_ring_tempts_a_player_who_controls_no_creature() {
    let (mut game, tempter) = game();
    assert!(!tempt(&mut game, tempter, None), "nothing to choose, nothing asked");
    assert_eq!(rings(&game, YOU), 1, "the Ring comes with the first temptation (CR 701.54c)");
    assert_eq!(rings(&game, THEM), 0);
    assert_eq!(tempted(&game), vec![None], "tempted all the same (CR 701.54d)");
    assert!(chosen(&game).is_empty());
    assert_eq!(game.ring_bearer(YOU), None);
    tempt(&mut game, tempter, None);
    assert_eq!(rings(&game, YOU), 1, "one Ring however often it tempts");
    assert_eq!(game.history().times_ring_tempted(YOU), 2);
    assert_eq!(game.history().times_ring_tempted(THEM), 0);
}

#[test]
fn the_chosen_creature_becomes_the_legendary_ring_bearer_and_choosing_it_again_is_a_choice() {
    let (mut game, tempter) = game();
    let bear = put(&mut game, &BEAR, YOU);
    let ogre = put(&mut game, &OGRE, YOU);
    assert!(!game.chars(bear).supertypes.legendary);
    assert!(tempt(&mut game, tempter, Some(bear)), "a creature to choose is asked for even when the choice is the player's");
    assert_eq!(game.ring_bearer(YOU), Some(bear));
    assert!(game.chars(bear).supertypes.legendary, "your Ring-bearer is legendary");
    assert!(!game.chars(ogre).supertypes.legendary);
    // The same one again: still the Ring-bearer, and chosen again (CR 701.54a: "it may be the current one").
    tempt(&mut game, tempter, Some(bear));
    assert_eq!(chosen(&game), vec![bear, bear]);
    assert_eq!(tempted(&game), vec![Some(bear), Some(bear)]);
    assert_eq!(game.ring_bearer(YOU), Some(bear));
    // Another one: the first stops being the Ring-bearer.
    tempt(&mut game, tempter, Some(ogre));
    assert_eq!(game.ring_bearer(YOU), Some(ogre));
    assert!(!game.is_ring_bearer(bear));
    assert!(!game.chars(bear).supertypes.legendary);
    assert!(game.chars(ogre).supertypes.legendary);
}

#[test]
fn the_ring_tempts_you_and_choosing_a_ring_bearer_trigger_in_that_order() {
    let (mut game, tempter) = game();
    let bear = put(&mut game, &BEAR, YOU);
    tempt(&mut game, tempter, Some(bear));
    let at = |pred: &dyn Fn(&Event) -> bool| game.log.iter().position(|r| pred(&r.event)).unwrap();
    assert!(at(&|e| matches!(e, Event::RingBearerChosen { .. })) < at(&|e| matches!(e, Event::RingTempted { .. })));
    let event = Event::RingTempted { player: YOU, bearer: Some(bear) };
    let asker = |player| game.ability_asker(tempter, player, 0);
    let tempts = the_ring::RING_TEMPTS_YOU.asked.unwrap();
    assert_eq!(tempts(&game, &asker(YOU), &event), Fired::about(Target::Object(bear)));
    assert_eq!(tempts(&game, &asker(THEM), &event), None);
    assert_eq!(tempts(&game, &asker(YOU), &Event::RingTempted { player: YOU, bearer: None }), Fired::about(Target::None));
    let chooses = the_ring::YOU_CHOOSE_A_RING_BEARER.asked.unwrap();
    assert_eq!(chooses(&game, &asker(YOU), &Event::RingBearerChosen { player: YOU, creature: bear }), Fired::about(Target::Object(bear)));
    assert_eq!(chooses(&game, &asker(THEM), &Event::RingBearerChosen { player: YOU, creature: bear }), None);
}

#[test]
fn abilities_trigger_on_each_temptation_and_each_choice_the_same_creature_again_included() {
    let life = |game: &Game| game.state.player(YOU).life;
    let (mut game, tempter) = game();
    put(&mut game, &WATCHER, YOU);
    tempt(&mut game, tempter, None);
    assert_eq!(life(&game), 21, "tempted with no creature to choose: no choice was made");
    let (mut game, tempter) = self::game();
    put(&mut game, &WATCHER, YOU);
    let bear = put(&mut game, &BEAR, YOU);
    tempt(&mut game, tempter, Some(bear));
    assert_eq!(life(&game), 31);
    tempt(&mut game, tempter, Some(bear));
    assert_eq!(life(&game), 42, "choosing the Ring-bearer it already is is a choice");
}

#[test]
fn another_player_gaining_control_ends_the_designation_for_good() {
    let (mut game, tempter) = game();
    let bear = put(&mut game, &BEAR, YOU);
    tempt(&mut game, tempter, Some(bear));
    assert!(cx(&mut game).gain_control(tempter, bear, THEM, Duration::Indefinite));
    assert!(!game.is_ring_bearer(bear));
    assert_eq!(game.ring_bearer(YOU), None);
    assert_eq!(game.ring_bearer(THEM), None, "not the new controller's Ring-bearer");
    assert!(!game.chars(bear).supertypes.legendary);
    assert!(cx(&mut game).gain_control(tempter, bear, YOU, Duration::Indefinite));
    assert_eq!(game.ring_bearer(YOU), None, "control coming back does not bring the designation back");
}

#[test]
fn leaving_the_battlefield_ends_the_designation() {
    let (mut game, tempter) = game();
    let bear = put(&mut game, &BEAR, YOU);
    tempt(&mut game, tempter, Some(bear));
    let returned = cx(&mut game).return_to_hand(&[bear]);
    assert_eq!(game.ring_bearer(YOU), None);
    assert!(!game.is_ring_bearer(bear), "the creature that left is not the Ring-bearer (CR 701.54e)");
    assert!(returned.iter().all(|&card| !game.is_ring_bearer(card) && !game.state.obj(card).marks.ring_bearer));
}

#[test]
fn a_phased_out_ring_bearer_stops_being_one_as_another_is_chosen() {
    let (mut game, tempter) = game();
    let bear = put(&mut game, &BEAR, YOU);
    let ogre = put(&mut game, &OGRE, YOU);
    tempt(&mut game, tempter, Some(bear));
    cx(&mut game).phase_out(&[bear]);
    assert_eq!(game.ring_bearer(YOU), None, "treated as though it does not exist (CR 702.26b)");
    assert!(game.state.obj(bear).marks.ring_bearer, "but the same object, with its designation");
    tempt(&mut game, tempter, Some(ogre));
    assert!(!game.state.obj(bear).marks.ring_bearer, "it would phase in as a second Ring-bearer otherwise");
    assert_eq!(game.ring_bearer(YOU), Some(ogre));
}

#[test]
fn the_designation_is_not_a_copiable_value() {
    let (mut game, tempter) = game();
    let bear = put(&mut game, &BEAR, YOU);
    let ogre = put(&mut game, &OGRE, YOU);
    tempt(&mut game, tempter, Some(bear));
    // A creature that becomes a copy of the Ring-bearer copies its card's values only (CR 707.2, 701.54b).
    let bears_values = Copiable::of(game.state.obj(bear).card);
    cx(&mut game).become_copy(tempter, ogre, bears_values, Duration::Indefinite);
    assert_eq!(game.chars(ogre).power, Some(2));
    assert!(!game.is_ring_bearer(ogre));
    assert!(!game.chars(ogre).supertypes.legendary, "the legendary supertype is the Ring's effect, not a copiable value");
    // The Ring-bearer becoming a copy of something else stays the Ring-bearer.
    let ogres_values = Copiable::of(game.cards.id_of(&OGRE));
    cx(&mut game).become_copy(tempter, bear, ogres_values, Duration::Indefinite);
    assert_eq!(game.chars(bear).power, Some(3));
    assert_eq!(game.ring_bearer(YOU), Some(bear));
    assert!(game.chars(bear).supertypes.legendary);
}

/// Tempts `times` times choosing `bearer`, then attacks the other player with it and returns the declare blockers question.
fn attack_with_ring_bearer(times: usize, bearer_def: &'static CardDef, blockers: &[&'static CardDef]) -> (Game, ObjectId, Vec<ObjectId>, Request) {
    let (mut game, tempter) = game();
    let bearer = put(&mut game, bearer_def, YOU);
    let blockers: Vec<ObjectId> = blockers.iter().map(|&def| put(&mut game, def, THEM)).collect();
    for _ in 0..times {
        tempt(&mut game, tempter, Some(bearer));
    }
    let request = until(&mut game, |_, r| matches!(r.kind, RequestKind::DeclareAttackers { .. }));
    game.answer(request.id, YOU, Answer::Attack(vec![(bearer, Target::Player(THEM))])).unwrap();
    let request = until(&mut game, |_, r| matches!(r.kind, RequestKind::DeclareBlockers { .. }));
    (game, bearer, blockers, request)
}

#[test]
fn a_creature_with_greater_power_cant_block_your_ring_bearer() {
    let (mut game, bearer, blockers, request) = attack_with_ring_bearer(1, &BEAR, &[&OGRE, &BEAR]);
    assert!(game.answer(request.id, THEM, Answer::Block(vec![(blockers[0], bearer)])).is_err(), "power 3 is greater than 2");
    game.answer(request.id, THEM, Answer::Block(vec![(blockers[1], bearer)])).unwrap();
    assert!(game.is_blocked(bearer), "equal power may block");
}

#[test]
fn the_ring_bearer_loots_as_it_attacks_once_tempted_twice() {
    for times in [1, 2] {
        // A creature that could block, so that the declaration of blockers is asked.
        let (mut game, _, _, request) = attack_with_ring_bearer(times, &BEAR, &[&WALL]);
        let attack_at = game.log.iter().rposition(|r| matches!(r.event, Event::Attacks { .. })).unwrap();
        game.answer(request.id, THEM, Answer::Block(Vec::new())).unwrap();
        until(&mut game, |g, r| g.state.turn.step() == Step::CombatDamage && matches!(r.kind, RequestKind::Priority { .. }));
        let drew = game.log[attack_at..].iter().filter(|r| matches!(r.event, Event::Drew { player: YOU, .. })).count();
        let discarded = game.log[attack_at..].iter().filter(|r| matches!(r.event, Event::Discarded { player: YOU, .. })).count();
        assert_eq!((drew, discarded), if times >= 2 { (1, 1) } else { (0, 0) }, "tempted {times} times");
    }
}

#[test]
fn a_creature_blocking_the_ring_bearer_is_sacrificed_at_end_of_combat_once_tempted_three_times() {
    for times in [2, 3] {
        let (mut game, bearer, blockers, request) = attack_with_ring_bearer(times, &WALL, &[&WALL, &WALL]);
        game.answer(request.id, THEM, Answer::Block(vec![(blockers[0], bearer), (blockers[1], bearer)])).unwrap();
        let blocks_at = game.log.len();
        until(&mut game, |g, r| g.state.turn.step() == Step::CombatDamage && matches!(r.kind, RequestKind::Priority { .. }));
        assert!(blockers.iter().all(|&b| game.is_on_battlefield(b)), "not before end of combat");
        until(&mut game, |g, r| g.state.turn.step() == Step::PostcombatMain && matches!(r.kind, RequestKind::Priority { .. }));
        let sacrificed: Vec<ObjectId> = game.log[blocks_at..]
            .iter()
            .filter_map(|r| match r.event { Event::ZoneChange { old, reason: ZoneReason::Sacrifice, .. } => Some(old), _ => None })
            .collect();
        if times >= 3 {
            // Once for each creature blocking it (CR 509.3d), each sacrificed by its controller.
            assert_eq!(sacrificed.len(), 2, "tempted {times} times: {sacrificed:?}");
            assert!(blockers.iter().all(|&b| !game.is_on_battlefield(b) && sacrificed.contains(&b)));
        } else {
            assert!(sacrificed.is_empty(), "tempted {times} times");
            assert!(blockers.iter().all(|&b| game.is_on_battlefield(b)));
        }
    }
}

#[test]
fn a_blocker_that_changed_hands_is_sacrificed_by_its_controller_at_end_of_combat() {
    let (mut game, bearer, blockers, request) = attack_with_ring_bearer(3, &WALL, &[&WALL]);
    game.answer(request.id, THEM, Answer::Block(vec![(blockers[0], bearer)])).unwrap();
    until(&mut game, |g, r| g.state.turn.step() == Step::CombatDamage && matches!(r.kind, RequestKind::Priority { .. }));
    // The attacking player takes the blocker before end of combat: it is theirs to sacrifice then (CR 701.21a).
    assert!(cx(&mut game).gain_control(bearer, blockers[0], YOU, Duration::Indefinite));
    let from = game.log.len();
    until(&mut game, |g, r| g.state.turn.step() == Step::PostcombatMain && matches!(r.kind, RequestKind::Priority { .. }));
    assert!(game.log[from..].iter().any(|r| matches!(r.event, Event::ZoneChange { old, reason: ZoneReason::Sacrifice, .. } if old == blockers[0])));
    assert!(!game.is_on_battlefield(blockers[0]));
}

#[test]
fn the_ring_bearers_combat_damage_to_a_player_drains_each_opponent_once_tempted_four_times() {
    for times in [3, 4] {
        let (mut game, _, _, request) = attack_with_ring_bearer(times, &BEAR, &[&WALL]);
        game.answer(request.id, THEM, Answer::Block(Vec::new())).unwrap();
        until(&mut game, |g, r| g.state.turn.step() == Step::PostcombatMain && matches!(r.kind, RequestKind::Priority { .. }));
        let life = game.state.player(THEM).life;
        assert_eq!(life, if times >= 4 { 20 - 2 - 3 } else { 20 - 2 }, "tempted {times} times");
    }
}
