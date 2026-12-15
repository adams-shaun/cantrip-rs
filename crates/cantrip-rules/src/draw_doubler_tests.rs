//! Doublers of draws (#3449): K "if you would draw a card, draw two cards instead" effects make one draw 2^K, each its own
//! draw (CR 614.5, 121.2). Every draw that takes a card is made; from a library with no cards in it, once the player has
//! attempted to draw from it (CR 121.4, 704.5b), the draws left that only such effects would replace are more of the same
//! attempt and are not made (`replace::draws_only_repeat_an_attempt_from_an_empty_library`).

use crate::{Cx, Game, Setup};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const ME: PlayerId = PlayerId(0);

fn you_would_draw(_: &dyn Query, asker: &Asker, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::Draw(d) if d.player == asker.controller)
}

fn you_would_draw_from_nothing(q: &dyn Query, asker: &Asker, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::Draw(d) if d.player == asker.controller && q.state().library_top(d.player).is_none())
}

fn instead(_: &dyn Query, _: &Asker, proposal: &mut Proposal) {
    if let Proposal::Draw(d) = proposal {
        d.replaced = true;
    }
}

thread_local! {
    /// How many times the Winner's effect has been applied to a draw, or judged as it would apply (`ReplacementDef::reshape`).
    static WINNER_APPLIED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn instead_counted(q: &dyn Query, asker: &Asker, proposal: &mut Proposal) {
    WINNER_APPLIED.with(|n| n.set(n.get() + 1));
    instead(q, asker, proposal);
}

fn your_opponents_cant_win(_: &dyn Query, asker: &Asker, player: PlayerId) -> bool {
    player != asker.controller
}

fn gain_one(g: &mut dyn cantrip_api::Game, asker: &Asker, _: &[Replaced]) -> Vec<Together> {
    g.gain_life(asker.controller, 1);
    Vec::new()
}

static FILLER: CardDef = CardDef { name: "Filler", types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };
/// "If you would draw a card, draw two cards instead." (Thought Reflection)
static DOUBLER: CardDef = CardDef {
    name: "Doubler",
    types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::Draw, you_would_draw, instead, "draws two cards instead").draws(2)],
    ..CardDef::BLANK
};
/// "If you would draw a card while your library has no cards in it, skip that draw instead." (Living Conundrum)
static SKIPPER: CardDef = CardDef {
    name: "Skipper",
    types: TypeSet::of(&[CardType::Creature]),
    replacements: &[replacement(ReplacementKind::Draw, you_would_draw_from_nothing, instead, "skips that draw instead")],
    ..CardDef::BLANK
};
/// "If you would draw a card while your library has no cards in it, you win the game instead." (Laboratory Maniac)
static WINNER: CardDef = CardDef {
    name: "Winner",
    types: TypeSet::of(&[CardType::Creature]),
    replacements: &[replacement(ReplacementKind::Draw, you_would_draw_from_nothing, instead_counted, "wins the game instead").wins()],
    ..CardDef::BLANK
};
/// "Your opponents can't win the game." (Platinum Angel)
static ANGEL: CardDef = CardDef {
    name: "Angel",
    types: TypeSet::of(&[CardType::Artifact]),
    win_rules: &[your_opponents_cant_win],
    ..CardDef::BLANK
};
/// "If you would draw a card, you gain 1 life instead."
static GAINER: CardDef = CardDef {
    name: "Gainer",
    types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::Draw, you_would_draw, instead, "gains 1 life instead").then(gain_one)],
    ..CardDef::BLANK
};

/// "If an opponent would draw a card, you draw a card instead": draws, but of another player's (Notion Thief's kind).
static THIEF: CardDef = CardDef {
    name: "Thief",
    types: TypeSet::of(&[CardType::Creature]),
    replacements: &[replacement(ReplacementKind::Draw, an_opponent_would_draw, instead, "draws a card instead").draws(1)],
    ..CardDef::BLANK
};

/// "Draw two cards": a spell whose resolution makes the draws.
static DRAW_TWO: CardDef = CardDef {
    name: "Draw Two",
    types: TypeSet::of(&[CardType::Instant]),
    spell: spell(&[], draw_two),
    ..CardDef::BLANK
};

fn draw_two(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.draw(item.controller, 2);
    Ok(())
}

fn an_opponent_would_draw(_: &dyn Query, asker: &Asker, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::Draw(d) if d.player != asker.controller)
}

static MAY_SKIP: Question = Question::new("SkipDraw", "skip that draw?", "", "Skip", "Draw");
/// "If you would draw a card, you may skip that draw instead": a skip, but the player's to take or not (CR 614.1a).
static MAY_SKIPPER: CardDef = CardDef {
    name: "May Skipper",
    types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::Draw, you_would_draw, instead, "may skip that draw instead").optional(&MAY_SKIP)],
    ..CardDef::BLANK
};

static DREDGE: Question = Question::new("Dredge", "dredge 1?", "", "Dredge", "Don't dredge");
/// "Dredge 1" (CR 702.52a-b): "as long as you have at least one card in your library, if you would draw a card, you may
/// instead mill a card" - from its owner's graveyard (the return to hand left out: the card stays to dredge again).
static DREDGER: CardDef = CardDef {
    name: "Dredger",
    types: TypeSet::of(&[CardType::Creature]),
    replacements: &[replacement(ReplacementKind::Draw, you_would_draw_with_a_card_to_mill, instead, "may mill a card instead (dredge 1)")
        .then(mill_one)
        .optional(&DREDGE)
        .in_graveyard()],
    ..CardDef::BLANK
};

fn you_would_draw_with_a_card_to_mill(q: &dyn Query, asker: &Asker, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::Draw(d) if d.player == asker.controller && q.state().library_cards(d.player).next().is_some())
}

fn mill_one(g: &mut dyn cantrip_api::Game, asker: &Asker, _: &[Replaced]) -> Vec<Together> {
    g.mill(asker.controller, 1);
    Vec::new()
}

/// A game whose first player has `doublers` doublers on the battlefield and then each of `others`, seven Fillers in hand
/// and `library` in their library. Every question that orders the effects is answered with the first, which is a
/// doubler while one is left to apply (they come first, by source).
fn game(doublers: usize, others: &[&'static CardDef], library: usize) -> Game {
    game_with(doublers, others, library, &[], 0)
}

/// `game`, with a Dredger in the first player's graveyard.
fn game_dredging(doublers: usize, library: usize) -> Game {
    let mut game = game(doublers, &[], library);
    let id = game.state.push_obj(Obj::new(game.cards.id_of(&DREDGER), ME, Zone::graveyard(ME)));
    game.state.zone_push(Zone::graveyard(ME), id);
    game
}

/// The board of `game_with`, with no frame on the agenda.
fn board(doublers: usize, others: &[&'static CardDef], library: usize, theirs: &[&'static CardDef], their_library: usize) -> Game {
    let table: &'static CardTable =
        Box::leak(Box::new(CardTable::new([&FILLER, &DOUBLER, &SKIPPER, &WINNER, &GAINER, &THIEF, &MAY_SKIPPER, &DREDGER, &DRAW_TWO, &ANGEL, &OTHER_DOUBLER, &OTHER_WINNER])));
    let deck: Vec<CardId> = std::iter::repeat_n(table.id_of(&FILLER), 7 + library).collect();
    let their_deck: Vec<CardId> = std::iter::repeat_n(table.id_of(&FILLER), their_library).collect();
    let mut game = Game::new(table, &Setup { decks: vec![deck, their_deck], ..Default::default() });
    let mine = std::iter::repeat_n(&DOUBLER, doublers).chain(others.iter().copied()).map(|def| (def, ME));
    for (def, controller) in mine.chain(theirs.iter().map(|&def| (def, PlayerId(1)))) {
        let id = game.state.push_obj(Obj::new(table.id_of(def), controller, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, id);
    }
    game.state.see_statics();
    game
}

/// `game`, the second player with each of `theirs` on the battlefield and `their_library` Fillers in their library.
fn game_with(doublers: usize, others: &[&'static CardDef], library: usize, theirs: &[&'static CardDef], their_library: usize) -> Game {
    let mut game = board(doublers, others, library, theirs, their_library);
    game.state.frame_push(Frame::new(FrameKind::Settle));
    let at = game.state.agenda.len() - 1;
    let answers = vec![Answer::Index(0); 2 << doublers.min(16)];
    game.state.update_frame(at, |f| f.answers = answers.into_iter().map(|a| (None, a)).collect());
    game
}

/// Has the first player draw one card: the cards they drew (the history's count, CR 121.1), and how many questions
/// ordering the effects were asked (CR 616.1) - one at each draw met by two or more effects that are not one set of
/// identical effects (RX-12: the doublers, copies of one card, are one option, and alone are not asked about).
fn draw_one(game: &mut Game) -> (usize, usize) {
    let frame = game.state.agenda.len() - 1;
    let mut cx = Cx { g: game, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
    crate::ops::draw_cards(&mut cx, ME, 1);
    assert!(cx.s().agenda[frame].pending.is_none(), "every question was answered");
    let asked = cx.cursor;
    (game.history().drawn(ME), asked)
}

/// CR 614.5, 121.2: eight doublers make one draw 256 draws, each its own: 256 cards drawn, every one recorded as drawn. The
/// doublers are copies of one effect, so none of the 127 draws met by more than one of them asks their order (RX-12).
#[test]
fn eight_doublers_draw_two_hundred_fifty_six_cards() {
    let mut g = game(8, &[], 300);
    assert_eq!(draw_one(&mut g), (256, 0));
    assert_eq!(g.state.zone(Zone::hand(ME)).len(), 7 + 256);
    assert!(!g.state.player(ME).drew_from_empty);
}

/// CR 121.4, 104.3c: 64 draws from a library of ten draw its ten cards and attempt the eleventh, and the player will lose
/// (CR 704.5b). The draws left after that attempt, which only the doublers would replace, attempt it again and are not
/// made. Nothing is asked: the doublers are copies of one effect (RX-12).
#[test]
fn draws_past_the_library_draw_its_cards_and_attempt_once() {
    let mut g = game(6, &[], 10);
    assert_eq!(draw_one(&mut g), (10, 0));
    assert_eq!(g.state.zone(Zone::hand(ME)).len(), 7 + 10);
    assert!(g.state.player(ME).drew_from_empty);
}

/// Thirty doublers (Extravagant Replication's copies of Thought Reflection) make one draw over a billion: from a library of
/// 250 they draw its 250 cards and attempt once more, each draw on the way made and the rest not, and nothing asked.
#[test]
fn thirty_doublers_draw_the_library_and_attempt_once() {
    let mut g = game(30, &[], 250);
    assert_eq!(draw_one(&mut g), (250, 0));
    assert_eq!(g.state.zone(Zone::library(ME)).len(), 0);
    assert!(g.state.player(ME).drew_from_empty);
}

/// From an empty library, sixteen doublers apply once each on the way to the first attempt (unasked: copies of one effect,
/// RX-12), and the 65,519 other draws they would make are not made.
#[test]
fn doublers_from_an_empty_library_attempt_once() {
    let mut g = game(16, &[], 0);
    assert_eq!(draw_one(&mut g), (0, 0));
    assert!(g.state.player(ME).drew_from_empty);
}

/// CR 121.6a, 614.6: an effect that skips a draw from an empty library applies to each draw the doublers make of it until
/// it has replaced it, so no draw is ever attempted, and the player doesn't lose. The skip and a doubler are different
/// effects, so the player orders them at every draw met by both (CR 616.1; identical effects alone are ordered without
/// asking, RX-12, and the doublers left are one option): with the doublers chosen first, the seven draws met by the skip and
/// a doubler ask, and the eight the doublers end in are skipped.
#[test]
fn a_skip_of_each_draw_from_an_empty_library_leaves_no_attempt() {
    let mut g = game(3, &[&SKIPPER], 0);
    assert_eq!(draw_one(&mut g), (0, 7));
    assert!(!g.state.player(ME).drew_from_empty);
}

/// The same with the skip chosen first (the second option: the three doublers are one): it replaces the draw (one
/// question), nothing is attempted and no doubler applies.
#[test]
fn choosing_the_skip_first_ends_the_draw_with_no_attempt() {
    let mut g = game(3, &[&SKIPPER], 0);
    let at = g.state.agenda.len() - 1;
    g.state.update_frame(at, |f| f.answers = vec![(None, Answer::Index(1))]);
    assert_eq!(draw_one(&mut g), (0, 1));
    assert!(!g.state.player(ME).drew_from_empty);
}

/// "If you would draw a card, draw two cards instead" printed on another card (Alhammarret's Archive beside Thought
/// Reflection): the same effect, but not the same card's, so not identical under the owner's ruling.
static OTHER_DOUBLER: CardDef = CardDef {
    name: "Other Doubler",
    types: TypeSet::of(&[CardType::Artifact]),
    replacements: &[replacement(ReplacementKind::Draw, you_would_draw, instead, "draws two cards instead").draws(2)],
    ..CardDef::BLANK
};

/// From an empty library, once the player has attempted to draw from it: copies of one doubler alone are identical, so the
/// draws left that only they would replace are not made, and their order is never asked (RX-12) - the first draw of each
/// doubler's two is made on the way to the attempt, unasked, and the second is not.
#[test]
fn identical_doublers_after_an_attempt_end_the_draws() {
    let mut g = game(3, &[], 0);
    g.state.update_player(ME, |p| p.drew_from_empty = true);
    assert_eq!(draw_one(&mut g), (0, 0));
}

/// Two copies of one doubler and another card's: after the attempt, a draw left that the first copy's draws meet is met by
/// the second copy and the other card's, different effects whose order is the player's (CR 616.1), so it is made and asked
/// (three questions: the first draw, met by the copies as one option and the other card's, and the first copy's two); the
/// draws met by copies of one effect alone, or by one effect, still end.
#[test]
fn different_doublers_after_an_attempt_are_ordered_at_each_draw() {
    let mut g = game(2, &[&OTHER_DOUBLER], 0);
    g.state.update_player(ME, |p| p.drew_from_empty = true);
    assert_eq!(draw_one(&mut g), (0, 3));
}

/// CR 614.11, 104.1: "you win the game instead" of the first draw from an empty library wins it, and the draws the doublers
/// would make after it, in a game that has ended, are not made.
#[test]
fn a_win_instead_of_the_first_draw_from_an_empty_library_ends_the_draws() {
    let mut g = game(16, &[&WINNER], 0);
    assert_eq!(draw_one(&mut g), (0, 16));
    assert!(g.state.is_over());
    assert!(!g.state.player(ME).lost);
}

/// An effect that does more than draw (gaining life instead) sees each of the draws from an empty library: three doublers
/// first, then it, gain 8 life.
#[test]
fn an_effect_that_does_more_than_draw_sees_every_draw_from_an_empty_library() {
    let mut g = game(3, &[&GAINER], 0);
    assert_eq!(draw_one(&mut g), (0, 7));
    assert_eq!(g.state.player(ME).life, 20 + 8);
}

/// CR 614.5, 616.1: an opponent's effect that has them draw instead of the player (Notion Thief's kind) makes draws, but
/// not the player's own: after an attempt from the empty library this resolution, each of the eight draws three doublers
/// make of one still meets it, and the opponent draws eight.
#[test]
fn an_opponents_draw_instead_sees_every_draw_after_an_attempt() {
    let mut g = game_with(3, &[], 0, &[&THIEF], 20);
    g.state.update_player(ME, |p| p.drew_from_empty = true);
    assert_eq!(draw_one(&mut g), (0, 7));
    assert_eq!(g.history().drawn(PlayerId(1)), 8);
}

/// CR 614.1a: a skip the player may take or not is theirs at each draw: with three doublers from an empty library, each
/// of the eight draws they make is put to it (one question each), as are the orders of the seven met by more than one.
#[test]
fn a_skip_the_player_may_decline_is_asked_at_every_draw() {
    let mut g = game(3, &[&MAY_SKIPPER], 0);
    assert_eq!(draw_one(&mut g), (0, 7 + 8));
    assert!(!g.state.player(ME).drew_from_empty);
}

/// CR 702.52b: dredge needs cards in the library to mill, so a dredge card in the graveyard replaces no draw from an empty
/// one: sixteen doublers still apply once each on the way to the first attempt (unasked, RX-12), not 65,535 times.
#[test]
fn a_dredge_card_in_the_graveyard_does_not_keep_the_draws_from_an_empty_library() {
    let mut g = game_dredging(16, 0);
    assert_eq!(draw_one(&mut g), (0, 0));
    assert!(g.state.player(ME).drew_from_empty);
}

/// CR 702.52a, 614.1a: with cards in the library, dredge is offered at each draw: three doublers make one draw eight, each
/// dredged (taken) in place of drawing - eight cards milled, none drawn, seven ordering questions and eight dredges asked.
#[test]
fn dredge_is_offered_at_every_draw_while_the_library_has_cards() {
    let mut g = game_dredging(3, 20);
    assert_eq!(draw_one(&mut g), (0, 7 + 8));
    assert_eq!(g.state.zone(Zone::library(ME)).len(), 20 - 8);
    assert_eq!(g.state.zone(Zone::graveyard(ME)).len(), 1 + 8);
}

const THEM: PlayerId = PlayerId(1);

/// The first player draws one card in a run with no answers given yet, as `Game::run` makes it: the cards each player
/// drew while the run went on, and whether a question waits.
fn draw_one_unanswered(game: &mut Game) -> (usize, usize, bool) {
    let frame = game.state.agenda.len() - 1;
    game.state.update_frame(frame, |f| f.answers.clear());
    let mut cx = Cx { g: game, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
    crate::ops::draw_cards(&mut cx, ME, 1);
    let waiting = cx.s().agenda[frame].pending.is_some();
    (game.history().drawn(ME), game.history().drawn(THEM), waiting)
}

/// #3451: twelve doublers and an opponent's "you draw a card instead" (Notion Thief's kind) meet the first draw, and its
/// controller is asked which applies first (CR 616.1). The run can't stop there; what it goes on to do is thrown away and
/// redone with the answer (`Game::run`), so it makes no more draws - not the 4,096 the doublers make of the draw with the
/// first effect taken each time, each of them the opponent's.
#[test]
fn a_run_past_its_question_makes_no_more_draws() {
    let mut g = board(12, &[], 10, &[&THIEF], 5000);
    g.state.frame_push(Frame::new(FrameKind::Settle));
    assert_eq!(draw_one_unanswered(&mut g), (0, 0, true));
}

/// The same draw in a run with an action under way since before its question (a payment an effect makes, a cast during a
/// resolution): a take-back can wind the run back to where the action began, before the question, so what it does after the
/// question is not certain to be thrown away, and it goes on as before - 64 draws, the opponent's, from six doublers.
#[test]
fn a_run_past_its_question_inside_an_action_begun_before_it_goes_on() {
    let mut g = board(6, &[], 10, &[&THIEF], 100);
    g.state.frame_push(Frame::new(FrameKind::Settle));
    let _ = crate::takeback::action_begins(&mut g);
    assert_eq!(draw_one_unanswered(&mut g), (0, 64, true));
}

/// The same in a frame written in stages, whose run keeps what it did when it stops (`Game::ask_then`): it goes on as before.
#[test]
fn a_staged_run_past_its_question_goes_on() {
    let mut g = board(6, &[], 10, &[&THIEF], 100);
    g.state.frame_push(Frame::new(FrameKind::Settle));
    let at = g.state.agenda.len() - 1;
    g.state.update_frame(at, |f| f.staged = true);
    assert_eq!(draw_one_unanswered(&mut g), (0, 64, true));
}

/// The same in an announcement (a cast or an activation, whose run a take-back winds back to where it began, before the
/// question, `Stop::Cancel`): it goes on as before.
#[test]
fn an_announcement_past_its_question_goes_on() {
    let mut g = board(6, &[], 10, &[&THIEF], 100);
    g.state.frame_push(Frame::new(FrameKind::Act { player: ME }));
    assert_eq!(draw_one_unanswered(&mut g), (0, 64, true));
}

/// A game where the first player's "draw two cards" is about to resolve, over a frame that waits on a question nobody
/// answers, so `Game::run` stops there once the resolution and what follows it are done.
fn resolving(mut game: Game) -> Game {
    let mut stop = Frame::new(FrameKind::Settle);
    let id = game.state.request_id();
    stop.pending = Some(Request { id, player: THEM, kind: RequestKind::May { source: ObjectId::NONE, purpose: Purpose::Band }, may_cancel: false, words: None });
    game.state.frame_push(stop);
    let card = game.cards.id_of(&DRAW_TWO);
    let spell = game.state.push_obj(Obj::new(card, ME, Zone::STACK));
    game.state.zone_push(Zone::STACK, spell);
    game.state.stack_push(crate::actions::stack_item(StackKind::Spell, spell, AbilityRef::spell(card), ME, &[]));
    let serial = game.state.stack.last().expect("the spell").serial;
    game.state.frame_push(Frame::new(FrameKind::Resolve { serial }));
    game
}

/// #3451, CR 616.1: a stop of the work done past a question changes nothing the players see. "Draw two cards" resolves with
/// three doublers and an opponent's "you draw a card instead": every question is put to the player as it was, each answered
/// in turn (an order mixing first, last and middle effects), and the game they lead to is the one the same answers give
/// when each is known as the run reaches its question - the run that never goes past a question, and so never stops early.
#[test]
fn the_questions_and_the_game_after_each_answer_are_those_of_a_run_given_every_answer() {
    let mut asked = resolving(board(3, &[], 10, &[&THIEF], 40));
    asked.run();
    let mut answers: Vec<(Option<PlayerId>, Answer)> = Vec::new();
    while asked.state.agenda.len() > 1 {
        let request = asked.pending().expect("a question").clone();
        let RequestKind::ChooseReplacement { sources, .. } = &request.kind else { panic!("asked {:?}", request.kind) };
        let answer = Answer::Index(((answers.len() * 7 + 3) % sources.len()) as u8);
        answers.push((Some(request.player), answer.clone()));
        asked.answer(request.id, request.player, answer).expect("a legal answer");
    }
    // A question at each draw met by two or more effects: the first draw given to the opponent's at once (one question);
    // the second to a doubler, whose two draws are the opponent's and another doubler's, whose two meet the last doubler and
    // the opponent's, and then the opponent's alone (five).
    assert_eq!(answers.len(), 6);
    assert_eq!((asked.history().drawn(ME), asked.history().drawn(THEM)), (0, 5));
    let mut given = resolving(board(3, &[], 10, &[&THIEF], 40));
    let at = given.state.agenda.len() - 1;
    given.state.update_frame(at, |f| f.answers = answers.clone());
    given.run();
    assert_eq!(given.state.agenda.len(), 1, "every question was answered by the answers given");
    assert!(asked.state == given.state, "the same game");
    let events = |g: &Game| g.log.iter().map(|r| r.event).collect::<Vec<_>>();
    assert_eq!(events(&asked), events(&given));
}

/// The first player is instructed to draw `count` cards (Mathemagics's 2^X, CR 121.2), every question answered with the
/// first: how many times the Winner's effect was applied or judged.
fn draw_many(game: &mut Game, count: u32) -> usize {
    WINNER_APPLIED.with(|n| n.set(0));
    let frame = game.state.agenda.len() - 1;
    let mut cx = Cx { g: game, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
    crate::ops::draw_cards(&mut cx, ME, count);
    assert!(cx.s().agenda[frame].pending.is_none(), "nothing was asked");
    WINNER_APPLIED.with(|n| n.get())
}

/// #3452, CR 104.1, 104.2b: an instruction to draw 2^20 cards from an empty library with "you win the game instead of
/// drawing from an empty library": the first draw is replaced and the player wins; the game has ended at once, and none
/// of the other 1,048,575 draws is made - the effect meets one draw, not all of them.
#[test]
fn a_win_instead_of_the_first_of_many_draws_ends_them() {
    let mut g = game(0, &[&WINNER], 0);
    assert_eq!(draw_many(&mut g, 1 << 20), 1);
    assert_eq!(g.state.outcome, Outcome::Won(ME));
    assert!(!g.state.player(ME).drew_from_empty);
}

/// #3452, CR 614.11, 104.2b and Laboratory Maniac's ruling: under "your opponents can't win the game" each draw from the
/// empty library is still replaced by the win, which doesn't happen, so no draw is attempted (no loss, CR 704.5b) and the
/// game goes on. The draws left are replaced in the same way and change nothing: the effect applies to the first, is
/// judged once more as the second would be made, and the 1,048,574 others are not made.
#[test]
fn a_win_that_cant_happen_instead_of_each_of_many_draws_ends_them_after_the_first() {
    let mut g = game_with(0, &[&WINNER], 0, &[&ANGEL], 0);
    assert_eq!(draw_many(&mut g, 1 << 20), 2);
    assert!(!g.state.is_over());
    assert!(!g.state.player(ME).drew_from_empty);
    assert!(!g.state.player(ME).lost);
}

/// "If you would draw a card while your library has no cards in it, you win the game instead" printed on another card
/// (Jace, Wielder of Mysteries beside Laboratory Maniac): the same effect, but not the same card's.
static OTHER_WINNER: CardDef = CardDef {
    name: "Other Winner",
    types: TypeSet::of(&[CardType::Creature]),
    replacements: &[replacement(ReplacementKind::Draw, you_would_draw_from_nothing, instead, "wins the game instead").wins()],
    ..CardDef::BLANK
};

/// The first player is instructed to draw `count` cards, every question answered with the first: how many questions
/// ordering the effects were asked.
fn questions_drawing(game: &mut Game, count: u32) -> usize {
    questions_answering(game, count, 0)
}

/// `questions_drawing`, every question answered with option `answer`.
fn questions_answering(game: &mut Game, count: u32, answer: u8) -> usize {
    let frame = game.state.agenda.len() - 1;
    game.state.update_frame(frame, |f| f.answers = vec![(None, Answer::Index(answer)); count as usize]);
    let mut cx = Cx { g: game, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
    crate::ops::draw_cards(&mut cx, ME, count);
    assert!(cx.s().agenda[frame].pending.is_none(), "every question was answered");
    cx.cursor
}

/// Under "your opponents can't win the game", two copies of one card's "you win the game instead" (two Laboratory
/// Maniacs) are identical effects: their order is not asked at the first of four draws from the empty library (RX-12), and
/// the draws left, which they would only replace with a win that can't happen, are not made (the owner's ruling).
/// Laboratory Maniac's and Jace, Wielder of Mysteries' are different effects, whose order the player chooses at each draw
/// (CR 616.1): four questions, each draw replaced by the win chosen, which doesn't happen. Neither attempts a draw.
#[test]
fn wins_that_cant_happen_of_one_card_end_the_draws_and_of_two_cards_are_ordered_at_each() {
    let mut copies = game_with(0, &[&WINNER, &WINNER], 0, &[&ANGEL], 0);
    assert_eq!(questions_drawing(&mut copies, 4), 0);
    let mut two_cards = game_with(0, &[&WINNER, &OTHER_WINNER], 0, &[&ANGEL], 0);
    assert_eq!(questions_drawing(&mut two_cards, 4), 4);
    for g in [&copies, &two_cards] {
        assert!(!g.state.is_over());
        assert!(!g.state.player(ME).drew_from_empty);
    }
}

/// The same with three doublers: the win that can't happen and a doubler are different effects, whose order the player
/// chooses at each draw (CR 616.1), the three doublers one option (RX-12). With the win chosen first (the second option) at
/// each of eight draws, each is replaced by it, one question each: nothing is attempted, no doubler applies, and the game
/// goes on.
#[test]
fn a_win_that_cant_happen_and_doublers_are_ordered_at_each_draw() {
    let mut g = game_with(3, &[&WINNER], 0, &[&ANGEL], 0);
    assert_eq!(questions_answering(&mut g, 8, 1), 8);
    assert_eq!(g.history().drawn(ME), 0);
    assert!(!g.state.is_over());
    assert!(!g.state.player(ME).drew_from_empty);
}
