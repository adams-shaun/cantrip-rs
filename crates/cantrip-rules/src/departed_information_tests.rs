//! What an effect reads of a player who has left the game (CR 800.4i): what was last known of them before they left - the
//! permanents they controlled, their hand, their graveyard - and what they did. Over test cards, in games of three and four.

use crate::{Cx, Game, Setup, ops, settle};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const P1: PlayerId = PlayerId(0);
const P2: PlayerId = PlayerId(1);
const P3: PlayerId = PlayerId(2);
const P4: PlayerId = PlayerId(3);

fn creature(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, c: &Chars) -> bool {
    c.is(CardType::Creature)
}

fn plus_one(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
    c.power = c.power.map(|p| p + 1);
    c.toughness = c.toughness.map(|t| t + 1);
}

static BEAR: CardDef = CardDef {
    name: "Last Known Bear",
    types: TypeSet::of(&[CardType::Creature]),
    subtypes: SubtypeSet::of(&[Subtype::Bear]),
    power: Some(2),
    toughness: Some(2),
    ..CardDef::BLANK
};
/// "Creatures get +1/+1."
static LORD: CardDef = CardDef {
    name: "Last Known Lord",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    statics: &[static_ability(Layer::PtModify, creature, plus_one, "")],
    ..CardDef::BLANK
};

static SPARK: CardDef = CardDef { name: "Last Known Spark", types: TypeSet::of(&[CardType::Instant]), ..CardDef::BLANK };

fn died_while_p3_had_a_creature(q: &dyn Query, _: ObjectId, event: &Event) -> Option<Fired> {
    let Event::ZoneChange { old, from, .. } = *event else { return None };
    (from.is(ZoneKind::Battlefield) && q.obj(old).owner == P2 && q.permanents_of(P3).into_iter().any(|id| q.chars(id).is(CardType::Creature)))
        .then_some(Fired::PLAIN)
        .flatten()
}

fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

static WITNESS: CardDef = CardDef {
    name: "Last Known Witness",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[triggered(when(EventMask::ZONE_CHANGE, died_while_p3_had_a_creature), nothing,
        "Whenever a permanent the second player owns leaves the battlefield, if the third player controls a creature, nothing happens.")],
    ..CardDef::BLANK
};

fn game(players: usize) -> Game {
    let table = Box::leak(Box::new(CardTable::new([&BEAR, &LORD, &SPARK, &WITNESS])));
    let mut g = Game::new(table, &Setup { decks: vec![vec![]; players], ..Default::default() });
    for p in g.state.seats() {
        g.state.update_player(p, |p| (p.life, p.drew_from_empty) = (20, false));
    }
    g.state.frame_push(Frame::new(FrameKind::Resolve { serial: 1 }));
    g
}

fn cx(g: &mut Game) -> Cx<'_> {
    let frame = g.state.agenda.len() - 1;
    Cx { g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: Some(P1), producing: None, reached: None }
}

fn put(g: &mut Game, def: &'static CardDef, owner: PlayerId, zone: Zone) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), owner, zone));
    g.state.zone_push(zone, id);
    g.state.see_statics();
    id
}

fn taken_by(g: &mut Game, id: ObjectId, player: PlayerId) {
    let mut cx = cx(g);
    cantrip_api::Game::add_effect(&mut cx, id, id, EffectKind::Control(player), Duration::Indefinite);
    ops::settle_control(&mut cx);
    assert_eq!(cx.s().obj(id).controller, player);
}

fn loses(cx: &mut Cx, player: PlayerId, reason: LossReason) {
    match reason {
        LossReason::Conceded => ops::concede(cx, player),
        LossReason::Effect => ops::lose_game(cx, player),
        _ => {
            cx.st().update_player(player, |p| p.life = 0);
            settle::state_based_actions(cx).unwrap();
        }
    }
    assert!(!cx.s().in_game(player));
}

/// CR 800.4i, however the player lost: their permanents in battlefield order, each as it was - the Lord that left with them
/// still counted, a permanent of another player's among them with its counters and tapped - then their hand and graveyard.
/// The other player's permanent itself is theirs again, and none of the Lord's doing.
#[test]
fn what_a_player_had_is_known_once_they_have_left() {
    for reason in [LossReason::Conceded, LossReason::Effect, LossReason::Life] {
        let mut g = game(3);
        let stolen = put(&mut g, &BEAR, P1, Zone::BATTLEFIELD);
        let theirs = put(&mut g, &BEAR, P2, Zone::BATTLEFIELD);
        let lord = put(&mut g, &LORD, P3, Zone::BATTLEFIELD);
        let own = put(&mut g, &BEAR, P3, Zone::BATTLEFIELD);
        let hand = [put(&mut g, &BEAR, P3, Zone::hand(P3)), put(&mut g, &LORD, P3, Zone::hand(P3))];
        let buried = [&BEAR, &SPARK, &SPARK].map(|def| put(&mut g, def, P3, Zone::graveyard(P3)));
        taken_by(&mut g, stolen, P3);
        let mut cx = cx(&mut g);
        cantrip_api::Game::add_counters(&mut cx, stolen, CounterKind::PlusOne, 1);
        cantrip_api::Game::tap(&mut cx, stolen);
        assert_eq!(cx.permanents_of(P3), vec![stolen, lord, own]);
        loses(&mut cx, P3, reason);

        let had = cx.permanents_of(P3);
        assert_eq!(had.len(), 3, "{reason:?}");
        assert_eq!(had[1..], [lord, own]);
        assert_eq!(had.iter().map(|&id| cx.chars(id).power).collect::<Vec<_>>(), vec![Some(4), Some(2), Some(3)], "{reason:?}");
        assert!(had.iter().all(|&id| cx.controller(id) == P3 && cx.obj(id).zone.is(ZoneKind::Gone)));
        assert!(cx.obj(had[0]).tapped && cx.obj(had[0]).counters(CounterKind::PlusOne) == 1 && cx.obj(had[0]).owner == P1);
        assert_eq!(cx.hand_of(P3), hand);
        assert_eq!(cx.graveyard_of(P3), buried);
        // What cards count goes by the same.
        use cantrip_mechanics as m;
        assert_eq!((m::lands_you_control(&cx, P3), m::creatures_you_control(&cx, P3), m::cards_in_hand(&cx, P3)), (0, 3, 2));
        assert_eq!((m::creature_cards_in_graveyard(&cx, P3), m::subtype_cards_in_graveyard(&cx, P3, Subtype::Bear)), (1, 1));
        assert_eq!((m::noncreature_nonland_cards_in_graveyard(&cx, P3), m::instant_sorcery_or_adventure_cards_in_graveyard(&cx, P3)), (2, 2));
        assert_eq!((m::card_types_in_graveyard(&cx, P3), m::targets::permanent_cards_in_graveyard(&cx, P3)), (2, 1));
        assert!(m::spell_mastery(&cx, P3));

        // The Bear P3 had taken goes on being P1's, and is what P1 controls now.
        assert_ne!(had[0], stolen);
        assert_eq!(cx.permanents_of(P1), vec![stolen]);
        assert_eq!(cx.chars(stolen).power, Some(3));
        // A player still in the game is read as they are.
        assert_eq!(cx.permanents_of(P2), vec![theirs]);
        cantrip_api::Game::destroy(&mut cx, theirs);
        assert_eq!((cx.permanents_of(P2).len(), cx.graveyard_of(P2).len(), cx.hand_of(P2).len()), (0, 1, 0));
    }
}

/// CR 704.3, 800.4i: a state-based check does everything it does at once, so what the player who loses in it had is what they
/// had before it: the creature of theirs it destroys on the battlefield and not in their graveyard, and another player's Lord
/// that dies in it still adding to what they control.
#[test]
fn what_dies_in_the_check_a_player_loses_in_was_still_theirs() {
    let mut g = game(3);
    let lord = put(&mut g, &LORD, P1, Zone::BATTLEFIELD);
    let (dying, other) = (put(&mut g, &BEAR, P3, Zone::BATTLEFIELD), put(&mut g, &BEAR, P3, Zone::BATTLEFIELD));
    g.state.update_obj(lord, |o| o.damage = 2);
    g.state.update_obj(dying, |o| o.damage = 3);
    let mut cx = cx(&mut g);
    loses(&mut cx, P3, LossReason::Life);
    assert!(cx.obj(lord).became.is_some() && cx.s().battlefield().is_empty());
    assert_eq!(cx.permanents_of(P3), vec![dying, other]);
    assert_eq!(cx.chars(dying).power, Some(3));
    assert_eq!(cx.chars(other).power, Some(3));
    assert!(cx.graveyard_of(P3).is_empty());
}

/// Players who lose together (CR 704.3) each had what they controlled, one of the other's permanents included, which left with
/// its owner and is kept as it was itself; a player who leaves later had what they did then.
#[test]
fn players_who_leave_together_and_apart_each_had_their_own() {
    let mut g = game(4);
    let (p2s, p3s, p1s) = (put(&mut g, &BEAR, P2, Zone::BATTLEFIELD), put(&mut g, &BEAR, P3, Zone::BATTLEFIELD), put(&mut g, &BEAR, P1, Zone::BATTLEFIELD));
    taken_by(&mut g, p2s, P3);
    let mut cx = cx(&mut g);
    cx.st().update_player(P2, |p| p.life = 0);
    loses(&mut cx, P3, LossReason::Life);
    assert!(!cx.s().in_game(P2) && !cx.s().is_over());
    assert_eq!(cx.permanents_of(P3), vec![p2s, p3s]);
    assert_eq!(cx.controller(p2s), P3);
    assert!(cx.permanents_of(P2).is_empty());
    // The game ends with the next one to leave: nothing goes anywhere, and what is P1's is still there.
    ops::concede(&mut cx, P1);
    assert!(cx.s().is_over());
    assert!(matches!(cx.g.log.iter().rev().find_map(|r| match r.event { Event::GameLost { player: P1, had, .. } => Some(had), _ => None }), Some(None)));
    assert_eq!(cx.permanents_of(P1), vec![p1s]);
    assert!(cx.permanents_of(P4).is_empty());
}

/// What a player had can be counted, and nothing done to it (CR 800.4a, 400.7): no verb moves or changes it, or anything that
/// happens says it did; and a choice among it is of nothing, so nobody is asked.
#[test]
fn nothing_can_be_done_to_what_a_player_who_has_left_had() {
    let mut g = game(3);
    let stolen = put(&mut g, &BEAR, P1, Zone::BATTLEFIELD);
    put(&mut g, &BEAR, P3, Zone::BATTLEFIELD);
    let untouched = put(&mut g, &BEAR, P2, Zone::BATTLEFIELD);
    put(&mut g, &BEAR, P3, Zone::graveyard(P3));
    put(&mut g, &BEAR, P3, Zone::hand(P3));
    taken_by(&mut g, stolen, P3);
    let mut cx = cx(&mut g);
    ops::concede(&mut cx, P3);
    let (theirs, hand, buried) = (cx.permanents_of(P3), cx.hand_of(P3).to_vec(), cx.graveyard_of(P3).to_vec());
    let rows: Vec<Obj> = theirs.iter().map(|&id| *cx.obj(id)).collect();
    let events = cx.g.log.len();
    {
        use cantrip_api::Game as _;
        cx.tap_together(&theirs);
        cx.untap_together(&theirs);
        cx.destroy_all(&theirs);
        cx.sacrifice(P3, &theirs);
        cx.return_to_hand(&theirs);
        cx.phase_out(&theirs);
        cx.gain_control_of_all(untouched, &theirs, P2, Duration::Indefinite);
        cx.add_counters_together(&theirs.iter().map(|&id| (id, CounterKind::PlusOne, 1)).collect::<Vec<_>>());
        cx.damage_together(&theirs.iter().map(|&id| (untouched, Target::Object(id), 2)).collect::<Vec<_>>());
        cx.exile_all(&theirs);
        cx.exile_all(&buried);
        cx.put_into_graveyard(&hand);
    }
    assert_eq!(cx.g.log[events..].iter().map(|r| r.event).collect::<Vec<_>>(), vec![]);
    assert_eq!(theirs.iter().map(|&id| *cx.obj(id)).collect::<Vec<_>>(), rows);
    assert_eq!(cx.s().battlefield(), &[stolen, untouched]);

    // "Choose a creature that player controls", of P2 - and of the player who left, in whose place another would choose.
    for asked in [P2, P3] {
        let ask = |cards: Vec<ObjectId>| RequestKind::ChooseCards { source: untouched, purpose: Purpose::Optional, cards, rule: Box::new(Selection::new(Count::Exactly(1))) };
        let answer = cantrip_api::Game::ask(&mut cx, asked, ask(theirs.clone()));
        assert_eq!(answer, Ok(Answer::Cards(Vec::new())));
        assert!(cx.g.state.agenda.last().unwrap().pending.is_none(), "nobody is asked");
    }
}

fn a_spark(q: &dyn Query, choice: &select::Choice, _: u32) -> select::Verdict {
    select::Verdict::each(choice, |card| q.chars(card).is(CardType::Instant))
}

/// CR 800.4a, 800.4i: a choice among what a player who left long ago had and what is still there is judged on what is there, the
/// rest of its rule too: a card that isn't there any more is the only one it could have been, so nobody is asked what no answer fits.
#[test]
fn a_choice_only_what_left_would_have_answered_is_of_nothing() {
    static SPARK_ONLY: &[select::Part] = &[select::part(&(a_spark as select::SelectFn), 0, "instant")];
    let mut g = game(3);
    let bear = put(&mut g, &BEAR, P1, Zone::graveyard(P1));
    let spark = put(&mut g, &SPARK, P3, Zone::graveyard(P3));
    let other = put(&mut g, &SPARK, P1, Zone::graveyard(P1));
    let mut cx = cx(&mut g);
    ops::concede(&mut cx, P3);
    let ask = |cards: Vec<ObjectId>| RequestKind::ChooseCards { source: bear, purpose: Purpose::Optional, cards, rule: Box::new(Selection::of(Count::Exactly(1), SPARK_ONLY)) };
    assert_eq!(cantrip_api::Game::ask(&mut cx, P1, ask(vec![bear, spark])), Ok(Answer::Cards(Vec::new())));
    assert!(cx.g.state.agenda.last().unwrap().pending.is_none(), "nobody is asked");
    assert!(cantrip_api::Game::ask(&mut cx, P1, ask(vec![bear, spark, other])).is_err());
    assert!(cx.g.state.agenda.last().unwrap().pending.is_some(), "one of theirs answers it");
}

/// CR 603.10a, 800.4i: an ability that looks back asks of the game as it was just before its event, in which a player who had
/// already left had what they left with.
#[test]
fn an_ability_that_looks_back_knows_what_a_player_who_had_left_had() {
    for had_a_creature in [true, false] {
        let mut g = game(3);
        let witness = put(&mut g, &WITNESS, P1, Zone::BATTLEFIELD);
        let bear = put(&mut g, &BEAR, P2, Zone::BATTLEFIELD);
        if had_a_creature {
            put(&mut g, &BEAR, P3, Zone::BATTLEFIELD);
        }
        let mut cx = cx(&mut g);
        ops::concede(&mut cx, P3);
        assert!(cx.s().triggers.is_empty());
        cantrip_api::Game::destroy(&mut cx, bear);
        assert_eq!(cx.s().triggers.iter().filter(|t| t.source == witness).count(), usize::from(had_a_creature));
    }
}

/// What a player had can't change any more, so reading it isn't an effect looking at the history, which would keep a loop of
/// passes from being seen as one (`loops`, CR 733).
#[test]
fn what_a_player_had_is_no_look_at_the_history() {
    let mut g = game(3);
    put(&mut g, &BEAR, P3, Zone::BATTLEFIELD);
    let mut cx = cx(&mut g);
    ops::concede(&mut cx, P3);
    cantrip_api::history::take_reads();
    assert_eq!((cx.permanents_of(P3).len(), cx.hand_of(P3).len(), cx.graveyard_of(P3).len()), (1, 0, 0));
    assert_eq!(cantrip_api::history::take_reads(), 0);
}

/// CR 800.4i, its second sentence: the players whose past actions an effect asks about include one who has left; the opponents
/// there are do not (CR 800.4a).
#[test]
fn an_opponent_who_has_left_was_an_opponent() {
    let mut g = game(3);
    ops::concede(&mut cx(&mut g), P2);
    assert_eq!(g.state.opponents_ever(P1).collect::<Vec<_>>(), vec![P2, P3]);
    assert_eq!(g.state.opponents(P1).collect::<Vec<_>>(), vec![P3]);
}
