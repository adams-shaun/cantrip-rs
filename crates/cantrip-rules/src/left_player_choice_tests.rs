//! A choice asked of a player who has left the game (CR 800.4f-h), over a test card: a cost is not paid (800.4f); a choice
//! an object asks is made by another player its controller chooses, another opponent where an opponent was to choose
//! (800.4g); which replacement effect applies first is chosen by the next player in turn order (800.4h); and the player's
//! own game actions end with them (800.4a). Both for a run that replays its answers
//! (`Cx::ask_core`) and for one written in stages (`ask_then`).

use crate::{Cx, Game, Setup};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);

static TRINKET: CardDef = CardDef { name: "Left Choice Test Trinket", types: TypeSet::of(&[CardType::Artifact]), ..CardDef::BLANK };

/// A game of `players` in which A controls a Trinket, B has left, and a frame is running: the game, the Trinket and the frame.
fn game(players: usize) -> (Game, ObjectId, usize) {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&TRINKET])));
    let mut g = Game::new(table, &Setup { decks: vec![Vec::new(); players], ..Default::default() });
    let trinket = g.state.push_obj(Obj::new(table.id_of(&TRINKET), A, Zone::BATTLEFIELD));
    g.state.zone_push(Zone::BATTLEFIELD, trinket);
    g.state.update_player(B, |p| p.lost = true);
    g.state.frame_push(Frame::new(FrameKind::Settle));
    let at = g.state.agenda.len() - 1;
    (g, trinket, at)
}

fn cx(game: &mut Game, frame: usize) -> Cx<'_> {
    Cx { g: game, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// "Choose a card": what the Trinket asks.
fn choose(trinket: ObjectId) -> RequestKind {
    RequestKind::choose_cards(trinket, Purpose::Vote, vec![trinket], vec![trinket], 1, false, "")
}

fn pending(g: &Game, at: usize) -> (PlayerId, RequestKind) {
    let r = g.state.agenda[at].pending.clone().expect("a question");
    (r.player, r.kind)
}

/// CR 800.4f: a cost the player who left would pay, or choose whether to pay, is not paid.
#[test]
fn a_cost_asked_of_a_player_who_left_is_not_paid() {
    let (mut g, trinket, at) = game(3);
    let pays = Selection { pays: Some("Exile Trinket and craft materials".into()), ..Selection::new(Count::Exactly(1)) };
    let craft = RequestKind::ChooseCards { source: trinket, purpose: Purpose::Craft, cards: vec![trinket], rule: Box::new(pays) };
    assert_eq!(cx(&mut g, at).ask_core(B, craft, false).ok(), Some(Answer::Pass));
    assert!(g.state.agenda[at].pending.is_none(), "someone was asked to pay it");
}

/// CR 800.4g, three players: the Trinket's controller A chooses another opponent to make B's choice, and C is the only
/// one, so C is asked.
#[test]
fn an_objects_choice_of_a_player_who_left_is_made_by_the_only_other_opponent() {
    let (mut g, trinket, at) = game(3);
    assert!(cx(&mut g, at).ask_core(B, choose(trinket), false).is_err());
    assert_eq!(pending(&g, at), (C, choose(trinket)));
}

/// CR 800.4g, four players: A chooses which of the other opponents, C or D, makes B's choice; then D is asked.
#[test]
fn an_objects_choice_of_a_player_who_left_is_made_by_the_opponent_its_controller_chooses() {
    let (mut g, trinket, at) = game(4);
    assert!(cx(&mut g, at).ask_core(B, choose(trinket), false).is_err());
    let (asked, kind) = pending(&g, at);
    assert_eq!(asked, A, "the controller does not choose");
    assert!(matches!(kind, RequestKind::ChoosePlayer { ref candidates, .. } if *candidates == vec![C, D]), "{kind:?}");
    // The run is replayed with A's answer.
    g.state.update_frame(at, |f| {
        f.pending = None;
        f.answers = vec![(Some(A), Answer::Player(D))];
    });
    assert!(cx(&mut g, at).ask_core(B, choose(trinket), false).is_err());
    assert_eq!(pending(&g, at), (D, choose(trinket)));
}

/// CR 800.4h: which replacement effect applies first to an event still to happen, a choice a rule asks of the player who
/// left, is made by the next player in turn order.
#[test]
fn a_rules_choice_of_a_player_who_left_is_made_by_the_next_player_in_turn_order() {
    let (mut g, trinket, at) = game(3);
    let which = RequestKind::ChooseReplacement {
        subject: None,
        life: Some(-1),
        sources: vec![trinket, trinket],
        hints: vec!["".into(), "".into()],
        hint_words: Vec::new(),
        damage: None,
        turn: false,
        counters: Vec::new(),
        draw: false,
        mana: false,
    };
    assert!(cx(&mut g, at).ask_core(B, which.clone(), false).is_err());
    assert_eq!(pending(&g, at), (C, which));
}

/// The player's own game actions end with them (CR 800.4a, 800.4d, 800.4j): the order of their triggers is asked of no one,
/// and a rule procedure asking through `ask_rule` is told they have gone.
#[test]
fn a_players_own_game_action_is_asked_of_no_one_once_they_have_left() {
    let (mut g, trinket, at) = game(3);
    let order = RequestKind::OrderTriggers { sources: vec![trinket, trinket], abilities: Vec::new() };
    assert_eq!(cx(&mut g, at).ask_core(B, order.clone(), false).ok(), Some(Answer::Pass));
    assert!(g.state.agenda[at].pending.is_none(), "someone else was asked");
    assert_eq!(cx(&mut g, at).ask_rule(B, order).ok(), Some(None));
    assert!(g.state.agenda[at].pending.is_none(), "someone else was asked");
}

/// A run written in stages asks the player who left (Duress's `ask_then`): with four players the controller chooses who makes
/// it, and the question then goes to them, continuing at the stage it would have; a cost is not paid, and the run goes on.
#[test]
fn a_staged_question_of_a_player_who_left_follows_the_same_rules() {
    let (mut g, trinket, at) = game(4);
    let _ = cantrip_api::Game::ask_then(&mut cx(&mut g, at), 7, B, choose(trinket));
    let request = g.state.agenda[at].pending.clone().expect("a question");
    assert_eq!(request.player, A, "the controller does not choose");
    g.answer(request.id, A, Answer::Player(C)).unwrap();
    assert_eq!(pending(&g, at), (C, choose(trinket)));
    assert_eq!(g.state.agenda[at].next_stage, 7, "the question does not continue where it would have");

    let (mut g, trinket, at) = game(3);
    let pays = Selection { pays: Some("Exile Trinket and craft materials".into()), ..Selection::new(Count::Exactly(1)) };
    let craft = RequestKind::ChooseCards { source: trinket, purpose: Purpose::Craft, cards: vec![trinket], rule: Box::new(pays) };
    let _ = cantrip_api::Game::ask_then(&mut cx(&mut g, at), 5, B, craft);
    let f = &g.state.agenda[at];
    assert!(f.pending.is_none() && f.stage == 5 && f.answers == vec![(None, Answer::Pass)], "the cost was not left unpaid");
}

/// RX-4: a question a player who left was asked is still a choice for the loop watch, both the controller's choice of who
/// makes it (CR 800.4g) and the question then put to that player, so a run of passes through it is no loop of passes.
#[test]
fn a_staged_question_of_a_player_who_left_ends_a_run_of_passes() {
    let (mut g, trinket, at) = game(4);
    let may = RequestKind::May { source: trinket, purpose: Purpose::Optional };
    g.state.loop_key_entry(1);
    let _ = cantrip_api::Game::ask_then(&mut cx(&mut g, at), 7, B, may.clone());
    assert!(g.state.loop_keys.is_empty(), "the controller's choice of who makes it is a choice, and ends the run");
    g.state.loop_key_entry(2);
    let request = g.state.agenda[at].pending.clone().expect("a question");
    g.answer(request.id, A, Answer::Player(C)).unwrap();
    assert_eq!(pending(&g, at), (C, may));
    assert!(g.state.loop_keys.is_empty(), "the question put to the player chosen is a choice, and ends the run");
}

/// CR 800.4g-h: the Trinket's controller left too. 800.4g has its controller choose who makes the choice, a choice a rule asks of a
/// player who has left, so the next player in turn order after them makes it: of B's choice in a game of four, and of A's own.
#[test]
fn the_next_player_chooses_who_makes_the_choice_of_an_object_whose_controller_left() {
    for asked in [A, B] {
        let (mut g, trinket, at) = game(4);
        g.state.update_player(A, |p| p.lost = true);
        assert!(cx(&mut g, at).ask_core(asked, choose(trinket), false).is_err());
        let (chooser, kind) = pending(&g, at);
        assert_eq!(chooser, C, "asked {asked:?}");
        assert!(matches!(kind, RequestKind::ChoosePlayer { ref candidates, .. } if *candidates == vec![C, D]), "{kind:?}");
    }
}

/// CR 800.4h: the next player is counted from the player the rule asks, who is the object's controller, not from the player the
/// object asked: D controls the Trinket and left, so it is A, not C, who chooses who makes B's choice.
#[test]
fn the_next_player_is_counted_from_the_controller_who_left() {
    let (mut g, trinket, at) = game(4);
    g.state.update_obj(trinket, |o| o.controller = D);
    g.state.update_player(D, |p| p.lost = true);
    assert!(cx(&mut g, at).ask_core(B, choose(trinket), false).is_err());
    let (chooser, kind) = pending(&g, at);
    assert_eq!(chooser, A);
    assert!(matches!(kind, RequestKind::ChoosePlayer { ref candidates, .. } if *candidates == vec![A, C]), "{kind:?}");
}

/// CR 800.4g, 113.8: the object a resolution's choice is for is the spell or ability resolving, A's here, whoever controls what the
/// question shows: its source, D's by now, or a card of D's it is about, in a library or in exile.
#[test]
fn the_controller_who_chooses_is_the_resolving_abilitys_and_not_that_of_what_the_question_shows() {
    for zone in [Zone::BATTLEFIELD, Zone::library(D), Zone::exile(D)] {
        let (mut g, trinket, _) = game(4);
        let shown = g.state.push_obj(Obj::new(g.cards.id_of(&TRINKET), D, zone));
        g.state.zone_push(zone, shown);
        g.state.stack_push(crate::actions::stack_item(StackKind::Activated, trinket, AbilityRef { card: g.cards.id_of(&TRINKET), index: 0 }, A, &[]));
        let serial = g.state.stack[0].serial;
        g.state.frame_push(Frame::new(FrameKind::Resolve { serial }));
        let at = g.state.agenda.len() - 1;
        assert!(cx(&mut g, at).ask_core(B, choose(shown), false).is_err());
        let (chooser, kind) = pending(&g, at);
        assert_eq!(chooser, A, "{zone:?}");
        assert!(matches!(kind, RequestKind::ChoosePlayer { ref candidates, .. } if *candidates == vec![C, D]), "{kind:?}");
    }
}

/// "Choose a card" of C's, which stays when A leaves: what A's Trinket asks.
fn choose_of_cs(g: &mut Game, trinket: ObjectId) -> RequestKind {
    let card = g.state.push_obj(Obj::new(g.cards.id_of(&TRINKET), C, Zone::BATTLEFIELD));
    g.state.zone_push(Zone::BATTLEFIELD, card);
    RequestKind::choose_cards(trinket, Purpose::Vote, vec![card], vec![card], 1, false, "")
}

/// CR 104.3a, 800.4g-h: the Trinket's controller A concedes as they are asked who makes B's choice. Who does is picked anew, by the
/// next player in turn order, C; the player C picks, D, makes the choice B was to make. Of a run replayed from its start, and one
/// written in stages.
#[test]
fn the_controller_conceding_as_they_pick_who_chooses_leaves_the_pick_to_the_next_player() {
    for staged in [false, true] {
        let (mut g, trinket, at) = game(4);
        let choice = choose_of_cs(&mut g, trinket);
        let ask = |g: &mut Game| {
            if staged {
                let _ = cantrip_api::Game::ask_then(&mut cx(g, at), 7, B, choice.clone());
            } else {
                let _ = cx(g, at).ask_core(B, choice.clone(), false);
            }
        };
        ask(&mut g);
        assert_eq!(pending(&g, at).0, A);
        if staged {
            g.concede(A);
        } else {
            g.state.update_frame(at, |f| {
                f.pending = None;
                f.conceded.push((0, 0, A));
            });
            ask(&mut g);
        }
        let (asked, kind) = pending(&g, at);
        assert!(matches!(kind, RequestKind::ChoosePlayer { ref candidates, .. } if *candidates == vec![C, D]), "{kind:?}");
        assert_eq!(asked, C, "staged: {staged}");
        if staged {
            let request = g.state.agenda[at].pending.clone().expect("a question");
            g.answer(request.id, C, Answer::Player(D)).unwrap();
        } else {
            g.state.update_frame(at, |f| {
                f.pending = None;
                f.answers = vec![(Some(C), Answer::Player(D))];
            });
            ask(&mut g);
        }
        assert_eq!(pending(&g, at), (D, choice), "staged: {staged}");
    }
}

/// A procedure that asks anew once a player has left (`Cx::ask_anew`) is told so where they leave at the question who makes the
/// choice, and that question is not put.
#[test]
fn a_concession_at_the_question_who_chooses_is_told_to_who_asks_anew() {
    let (mut g, trinket, at) = game(4);
    let choice = choose_of_cs(&mut g, trinket);
    g.state.update_frame(at, |f| f.conceded.push((0, 0, A)));
    assert_eq!(cx(&mut g, at).ask_anew(B, choice, false).ok(), Some(None));
    assert!(g.state.agenda[at].pending.is_none());
}

/// CR 800.4a, 800.4g: nobody picks who makes a choice with nothing left to choose, in a run written in stages either: what there was
/// to choose among left with B, and the run goes on at its next stage with nothing chosen.
#[test]
fn nobody_is_asked_who_makes_a_staged_choice_of_nothing() {
    let (mut g, trinket, at) = game(4);
    let gone = g.state.push_obj(Obj::new(g.cards.id_of(&TRINKET), B, Zone::GONE));
    let choice = RequestKind::choose_cards(trinket, Purpose::Vote, vec![gone], vec![gone], 1, false, "");
    let _ = cantrip_api::Game::ask_then(&mut cx(&mut g, at), 7, B, choice);
    let f = &g.state.agenda[at];
    assert!(f.pending.is_none() && f.stage == 7, "someone was asked");
    assert_eq!(f.answers, vec![(None, Answer::Cards(Vec::new()))]);
}

/// CR 118.3, 601.2h: a cost that can no longer be paid once a player has left (D, with the one card it takes) is given up, also
/// where its player could not have given it up themselves (`takeback::may_take_back`): what they were doing can't be done.
#[test]
fn a_cost_no_longer_payable_is_given_up_though_its_player_may_not_cancel() {
    for required in [false, true] {
        let (mut g, trinket, at) = game(4);
        let theirs = g.state.push_obj(Obj::new(g.cards.id_of(&TRINKET), D, Zone::BATTLEFIELD));
        g.state.zone_push(Zone::BATTLEFIELD, theirs);
        g.state.update_frame(at, |f| f.conceded.push((0, 0, D)));
        crate::takeback::require(&mut g, required);
        let cost = RequestKind::choose_cards(trinket, Purpose::Sacrifice, vec![theirs], vec![theirs], 1, false, "");
        assert_eq!(cx(&mut g, at).ask_core(A, cost, true).ok(), Some(Answer::Cancel), "required: {required}");
    }
}
