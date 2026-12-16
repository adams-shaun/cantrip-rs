//! A choice made as one of several players asked in turn is published as it is made (`Event::Chose`, CR 101.4b), over a test
//! permanent whose abilities have each player choose in turn order inside `Game::choosing_in_turn` and then act together, as
//! "each player sacrifices a creature" does (CR 101.4): the later player's question is asked with the earlier player's
//! choice already in the history, before what was chosen is acted on. A card chosen in a hand is recorded as the object it
//! is, which the other seat may not look at (CR 101.4a: chosen face down). The record is undone with the answer, and the
//! earlier answer can't be changed once a later player is being asked. Outside the turns nothing is published: one player's
//! own choice, and choices made in secret. Every answer is round-tripped by `Game::verify`.

use crate::{Cx, Game, Setup};
use crate::actions::priority_options;
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);

static BEAR: CardDef = CardDef {
    name: "Choice Publication Test Bear",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..CardDef::BLANK
};

/// Each player in turn order chooses `purpose`'s cards among `of` theirs, then they are acted on together by `act`.
fn each_player_chooses(
    g: &mut dyn cantrip_api::Game,
    item: &StackItem,
    purpose: Purpose,
    of: fn(&dyn cantrip_api::Game, PlayerId) -> Vec<ObjectId>,
) -> Result<Vec<(PlayerId, ObjectId)>, Suspend> {
    let mut chosen = Vec::new();
    g.choosing_in_turn(true, &mut |g| {
        for p in g.state().apnap().collect::<Vec<_>>() {
            let cards = of(&*g, p);
            let ask = RequestKind::choose_cards(item.object, purpose, cards.clone(), cards, 1, false, "");
            if let Answer::Cards(cards) = g.ask(p, ask)? {
                chosen.extend(cards.into_iter().map(|c| (p, c)));
            }
        }
        Ok(())
    })?;
    Ok(chosen)
}

fn creatures(g: &dyn cantrip_api::Game, p: PlayerId) -> Vec<ObjectId> {
    g.permanents_of(p).into_iter().filter(|&id| g.chars(id).is(CardType::Creature)).collect()
}

fn hand(g: &dyn cantrip_api::Game, p: PlayerId) -> Vec<ObjectId> {
    g.state().zone(Zone::hand(p)).to_vec()
}

/// "Each player sacrifices a creature of their choice."
fn each_player_sacrifices(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let chosen = each_player_chooses(g, item, Purpose::Sacrifice, creatures)?;
    g.sacrifice_each(&chosen);
    Ok(())
}

/// "Each player discards a card of their choice."
fn each_player_discards(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let chosen: Vec<ObjectId> = each_player_chooses(g, item, Purpose::Discard, hand)?.into_iter().map(|(_, c)| c).collect();
    g.discard_together(&chosen);
    Ok(())
}

/// "Each player may tap this; then it is tapped if anyone said yes." A "you may" each player answers in turn.
fn each_player_may(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let mut any = false;
    g.choosing_in_turn(true, &mut |g| {
        for p in g.state().apnap().collect::<Vec<_>>() {
            any |= matches!(g.ask(p, RequestKind::May { source: item.object, purpose: Purpose::Optional })?, Answer::Yes);
        }
        Ok(())
    })?;
    if any {
        g.tap(item.object);
    }
    Ok(())
}

const PAY: Question = Question::new("Pay", "pay {cost}?", "", "Pay {cost}", "Decline");

/// "Each player may pay {0}." A payment each player is asked in turn.
fn each_player_may_pay(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.choosing_in_turn(true, &mut |g| {
        for p in g.state().apnap().collect::<Vec<_>>() {
            g.may_pay(g.item_asker(item, p), item.object, cost("{0}"), &PAY)?;
        }
        Ok(())
    })
}

/// "Look at the top two cards of your library, then put them back in any order." Where looked-at cards go is not published,
/// even asked among the players' turns.
fn arrange_the_top_two(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let top: Vec<ObjectId> = g.state().zone(Zone::library(item.controller)).iter().take(2).copied().collect();
    let destinations = vec![Destination { kind: DestinationKind::LibraryTop, min: 0, max: u32::MAX, eligible: top.clone() }];
    let ask = RequestKind::DistributeCards { source: item.object, cards: top, destinations, may_shuffle: false };
    g.choosing_in_turn(true, &mut |g| g.ask(item.controller, ask.clone()).map(drop))
}

/// "Secretly choose Human or Goblin." A creature type chosen is not published, even asked among the players' turns (A
/// Killer Among Us chooses one in secret).
fn choose_a_creature_type(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let ask = RequestKind::ChooseSubtype { source: item.object, choices: vec![Subtype::Human, Subtype::Goblin], purpose: WordUse::Chosen };
    g.choosing_in_turn(true, &mut |g| g.ask(item.controller, ask.clone()).map(drop))
}

const PUT_IT_BACK: Question = Question::new("PutOnTop", "put {subject} on top of your library?", "", "Put it back", "Keep it");

/// "You may put [the first card in your hand] on top of your library." A "you may" about a card in a hidden zone is not
/// published, even asked among the players' turns: its answer would say something of the card.
fn may_put_a_hand_card_back(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let card = g.state().zone(Zone::hand(item.controller))[0];
    let ask = RequestKind::May { source: item.object, purpose: Purpose::AskMove(&PUT_IT_BACK, card) };
    g.choosing_in_turn(true, &mut |g| g.ask(item.controller, ask.clone()).map(drop))
}

/// "Sacrifice a creature." One player's own choice as their ability resolves: it shows in what it does, and is not published.
fn you_sacrifice_a_creature(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let cards = creatures(&*g, item.controller);
    let ask = RequestKind::choose_cards(item.object, Purpose::Sacrifice, cards.clone(), cards, 1, false, "");
    if let Answer::Cards(chosen) = g.ask(item.controller, ask)? {
        g.sacrifice(item.controller, &chosen);
    }
    Ok(())
}

/// "Each player secretly chooses a number from 0 to 3. Then those numbers are revealed, and each player loses life equal to
/// the number they chose." A secret choice is asked outside `Game::choosing_in_turn`: no choice is told to anyone, and the
/// numbers come out in what follows (the life lost).
fn each_player_secretly_chooses_a_number(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let mut losses = Vec::new();
    for p in g.state().apnap().collect::<Vec<_>>() {
        if let Answer::Announce(n) = g.ask(p, RequestKind::ChooseNumber { source: item.object, least: 0, most: 3, heading: "Secretly choose a number" })? {
            losses.push((p, n as i32));
        }
    }
    g.lose_life_together(&losses);
    Ok(())
}

const SACRIFICE: u8 = 0;
const DISCARD: u8 = 1;
const MAY: u8 = 2;
const MAY_PAY: u8 = 3;
const ARRANGE: u8 = 4;
const CREATURE_TYPE: u8 = 5;
const MAY_ABOUT_A_HAND_CARD: u8 = 6;
const YOU_SACRIFICE: u8 = 7;
const SECRET_NUMBERS: u8 = 8;

static SOURCE: CardDef = CardDef {
    name: "Choice Publication Test Source",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[
        ability(cost("{0}"), each_player_sacrifices, "{0}: Each player sacrifices a creature of their choice."),
        ability(cost("{0}"), each_player_discards, "{0}: Each player discards a card of their choice."),
        ability(cost("{0}"), each_player_may, "{0}: Each player may tap this."),
        ability(cost("{0}"), each_player_may_pay, "{0}: Each player may pay {0}."),
        ability(cost("{0}"), arrange_the_top_two, "{0}: Look at the top two cards of your library, then put them back in any order."),
        ability(cost("{0}"), choose_a_creature_type, "{0}: Secretly choose Human or Goblin."),
        ability(cost("{0}"), may_put_a_hand_card_back, "{0}: You may put a card from your hand on top of your library."),
        ability(cost("{0}"), you_sacrifice_a_creature, "{0}: Sacrifice a creature."),
        ability(cost("{0}"), each_player_secretly_chooses_a_number, "{0}: Each player secretly chooses a number from 0 to 3. Then those numbers are revealed, and each player loses that much life."),
    ],
    ..CardDef::BLANK
};

fn put(g: &mut Game, def: &'static CardDef, owner: PlayerId, zone: Zone) -> ObjectId {
    let mut obj = Obj::new(g.cards.id_of(def), owner, zone);
    obj.timestamp = g.state.timestamp();
    let id = g.state.push_obj(obj);
    g.state.zone_push(zone, id);
    id
}

/// Two bears each on the battlefield and two in each hand, the source on your battlefield, your main phase.
struct Position {
    g: Game,
    source: ObjectId,
    yours: [ObjectId; 2],
    theirs: [ObjectId; 2],
    your_hand: [ObjectId; 2],
}

fn position() -> Position {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&BEAR, &SOURCE])));
    let mut g = Game::new(table, &Setup { decks: vec![vec![table.id_of(&BEAR); 10], vec![table.id_of(&BEAR); 10]], ..Default::default() });
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.update_turn(|t| {
        t.number = 3;
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    g.state.frame_push(Frame::new(FrameKind::Priority));
    g.verify = true;
    let source = put(&mut g, &SOURCE, YOU, Zone::BATTLEFIELD);
    let yours = [put(&mut g, &BEAR, YOU, Zone::BATTLEFIELD), put(&mut g, &BEAR, YOU, Zone::BATTLEFIELD)];
    let theirs = [put(&mut g, &BEAR, THEM, Zone::BATTLEFIELD), put(&mut g, &BEAR, THEM, Zone::BATTLEFIELD)];
    let your_hand = [put(&mut g, &BEAR, YOU, Zone::hand(YOU)), put(&mut g, &BEAR, YOU, Zone::hand(YOU))];
    put(&mut g, &BEAR, THEM, Zone::hand(THEM));
    put(&mut g, &BEAR, THEM, Zone::hand(THEM));
    Position { g, source, yours, theirs, your_hand }
}

fn cx(g: &mut Game) -> Cx<'_> {
    Cx { g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

fn next(g: &mut Game) -> Request {
    g.run();
    g.pending().cloned().expect("a question")
}

/// Activates `index` of `source` and passes priority until something other than priority or the payment is asked: the
/// first player's question as the ability resolves.
fn activate_and_resolve(g: &mut Game, source: ObjectId, index: u8) -> Request {
    let option = priority_options(&mut cx(g), YOU)
        .into_iter()
        .find(|o| o.kind == ActionKind::ActivateAbility && o.source == Some(source) && o.index == index)
        .expect("offered");
    let r = next(g);
    g.answer(r.id, r.player, Answer::Act(Action::of(&option))).expect("a legal answer");
    loop {
        let r = next(g);
        match &r.kind {
            RequestKind::PayCosts { options, .. } => {
                let pay = options.iter().find(|o| matches!(o.kind, ActionKind::ConfirmCasting | ActionKind::AssignMana)).expect("it costs nothing").clone();
                g.answer(r.id, r.player, Answer::Act(Action::of(&pay))).expect("a legal answer");
            }
            RequestKind::Priority { .. } => g.answer(r.id, r.player, Answer::Pass).expect("a legal answer"),
            _ => return r,
        }
    }
}

/// The choices recorded so far, in order.
fn chose(g: &Game) -> Vec<(PlayerId, ObjectId, ChoiceMade, ChosenTo)> {
    g.log.iter().filter_map(|r| match r.event {
        Event::Chose { player, source, choice, to } => Some((player, source, choice, to)),
        _ => None,
    }).collect()
}

/// The active player's creature is published as they choose it, and the other player is asked knowing it, before anything
/// is sacrificed; both are sacrificed together once the second has chosen.
#[test]
fn the_first_players_creature_is_in_the_history_as_the_second_player_chooses() {
    let Position { mut g, source, yours, theirs, .. } = position();
    let first = activate_and_resolve(&mut g, source, SACRIFICE);
    assert_eq!(first.player, YOU, "the active player chooses first (CR 101.4)");
    assert!(chose(&g).is_empty(), "nothing is chosen yet");
    g.answer(first.id, YOU, Answer::Cards(vec![yours[0]])).expect("a legal answer");

    let second = next(&mut g);
    assert_eq!(second.player, THEM);
    assert!(matches!(second.kind, RequestKind::ChooseCards { purpose: Purpose::Sacrifice, .. }));
    assert_eq!(chose(&g), vec![(YOU, source, ChoiceMade::Object(yours[0]), ChosenTo::Sacrifice)]);
    assert!(g.state.zone(Zone::BATTLEFIELD).contains(&yours[0]), "chosen, not yet sacrificed");

    // The choice is binding: the earlier player's question is answered and gone (CR 101.4).
    assert!(g.answer(first.id, YOU, Answer::Cards(vec![yours[1]])).is_err());

    g.answer(second.id, THEM, Answer::Cards(vec![theirs[1]])).expect("a legal answer");
    assert_eq!(
        chose(&g),
        vec![(YOU, source, ChoiceMade::Object(yours[0]), ChosenTo::Sacrifice), (THEM, source, ChoiceMade::Object(theirs[1]), ChosenTo::Sacrifice)]
    );
    let gone = |id: ObjectId| !g.state.zone(Zone::BATTLEFIELD).contains(&id);
    assert!(gone(yours[0]) && gone(theirs[1]) && !gone(yours[1]) && !gone(theirs[0]));
}

/// A card chosen in a hand is recorded as the object it is, which the other player may not look at: what a seat that does not
/// see it is told is that a card was chosen (CR 101.4a).
#[test]
fn a_card_chosen_in_a_hand_is_one_the_other_seat_may_not_see() {
    let Position { mut g, source, your_hand, .. } = position();
    let first = activate_and_resolve(&mut g, source, DISCARD);
    g.answer(first.id, YOU, Answer::Cards(vec![your_hand[1]])).expect("a legal answer");
    let second = next(&mut g);
    assert_eq!(second.player, THEM);
    assert_eq!(chose(&g), vec![(YOU, source, ChoiceMade::Object(your_hand[1]), ChosenTo::Discard)]);
    assert!(crate::hidden_from(&g.state, THEM, your_hand[1]), "still in a hand the other seat may not look at");
    assert!(!crate::hidden_from(&g.state, YOU, your_hand[1]));
}

/// The record goes with the answer: back up the game tree to before it, it is not there; answered again, it is.
#[test]
fn undoing_the_answer_takes_the_choice_back_out_of_the_history() {
    let Position { mut g, source, yours, .. } = position();
    let first = activate_and_resolve(&mut g, source, SACRIFICE);
    let before = g.at;
    g.answer(first.id, YOU, Answer::Cards(vec![yours[1]])).expect("a legal answer");
    next(&mut g);
    assert_eq!(chose(&g).len(), 1);
    g.goto(before);
    assert!(chose(&g).is_empty());
    assert_eq!(g.pending().map(|r| r.player), Some(YOU));
    g.answer(first.id, YOU, Answer::Cards(vec![yours[0]])).expect("a legal answer");
    next(&mut g);
    assert_eq!(chose(&g), vec![(YOU, source, ChoiceMade::Object(yours[0]), ChosenTo::Sacrifice)]);
}

/// The game tree moving back over the answer and forward again (`Game::goto` undoing to the common ancestor and redoing down,
/// as the AI's search moves through a resolution) gives the same history: the choice is in it once, as it was, with the
/// second player asked again.
#[test]
fn redoing_the_answer_puts_the_same_choice_back() {
    let Position { mut g, source, yours, .. } = position();
    let first = activate_and_resolve(&mut g, source, SACRIFICE);
    let before = g.at;
    g.answer(first.id, YOU, Answer::Cards(vec![yours[1]])).expect("a legal answer");
    let second = next(&mut g);
    let after = g.at;
    let told = chose(&g);
    assert_eq!(told, vec![(YOU, source, ChoiceMade::Object(yours[1]), ChosenTo::Sacrifice)]);
    g.goto(before);
    assert!(chose(&g).is_empty());
    g.goto(after);
    assert_eq!(chose(&g), told);
    assert_eq!(g.pending().map(|r| (r.id, r.player)), Some((second.id, THEM)));
}

/// A "you may" and a payment each player is asked in turn are published as answered, before the next player answers.
#[test]
fn a_you_may_and_a_payment_are_published_as_answered() {
    let Position { mut g, source, .. } = position();
    let first = activate_and_resolve(&mut g, source, MAY);
    g.answer(first.id, YOU, Answer::No).expect("a legal answer");
    let second = next(&mut g);
    assert_eq!(second.player, THEM);
    assert_eq!(chose(&g), vec![(YOU, source, ChoiceMade::May(false), ChosenTo::Choose)]);
    g.answer(second.id, THEM, Answer::No).expect("a legal answer");

    let Position { mut g, source, .. } = position();
    let first = activate_and_resolve(&mut g, source, MAY_PAY);
    assert!(matches!(first.kind, RequestKind::UnlessPays { .. }));
    g.answer(first.id, YOU, Answer::Act(Action::of(&ActionOption::simple(ActionKind::DeclineCost)))).expect("declining");
    let second = next(&mut g);
    assert_eq!(second.player, THEM);
    assert_eq!(chose(&g), vec![(YOU, source, ChoiceMade::Paid(false), ChosenTo::Choose)]);
}

/// What the rules keep hidden is not published, though asked as a spell or ability resolves: where looked-at cards go (an
/// arrangement of a library's top), a creature type (one may be chosen in secret), and the answer to a "you may" about a card
/// in a hidden zone. Each is answered, the ability resolves, and the history holds no choice.
#[test]
fn a_hidden_arrangement_a_creature_type_and_a_you_may_about_a_hidden_card_are_not_published() {
    let Position { mut g, source, .. } = position();
    let r = activate_and_resolve(&mut g, source, ARRANGE);
    let RequestKind::DistributeCards { cards, .. } = &r.kind else { panic!("{:?}", r.kind) };
    let mut order = cards.clone();
    order.reverse();
    g.answer(r.id, YOU, Answer::Placements { placements: vec![order], shuffle: false }).expect("a legal answer");
    g.run();
    assert!(chose(&g).is_empty(), "where looked-at cards go is not published");

    let Position { mut g, source, .. } = position();
    let r = activate_and_resolve(&mut g, source, CREATURE_TYPE);
    assert!(matches!(r.kind, RequestKind::ChooseSubtype { .. }));
    g.answer(r.id, YOU, Answer::Subtype(Subtype::Goblin)).expect("a legal answer");
    g.run();
    assert!(chose(&g).is_empty(), "a creature type chosen is not published");

    let Position { mut g, source, .. } = position();
    let r = activate_and_resolve(&mut g, source, MAY_ABOUT_A_HAND_CARD);
    assert!(matches!(r.kind, RequestKind::May { purpose: Purpose::AskMove(..), .. }));
    g.answer(r.id, YOU, Answer::No).expect("a legal answer");
    g.run();
    assert!(chose(&g).is_empty(), "a \"you may\" about a card in a hand is not published");
}

/// One player's own choice as their ability resolves is announced by nothing but what it does: no choice is published.
#[test]
fn a_single_players_own_choice_is_not_published() {
    let Position { mut g, source, yours, .. } = position();
    let r = activate_and_resolve(&mut g, source, YOU_SACRIFICE);
    assert!(matches!(r.kind, RequestKind::ChooseCards { purpose: Purpose::Sacrifice, .. }));
    g.answer(r.id, YOU, Answer::Cards(vec![yours[1]])).expect("a legal answer");
    g.run();
    assert!(!g.state.zone(Zone::BATTLEFIELD).contains(&yours[1]), "sacrificed");
    assert!(chose(&g).is_empty(), "a single player's own choice is not published");
}

/// Players who each choose a number in secret, in turn, are asked outside `Game::choosing_in_turn`: as the second player
/// chooses nothing of the first's is published, and nothing is afterwards either - the numbers come out in the life lost.
#[test]
fn numbers_chosen_in_secret_in_turn_are_not_published() {
    let Position { mut g, source, .. } = position();
    let (yours, theirs) = (g.state.player(YOU).life, g.state.player(THEM).life);
    let first = activate_and_resolve(&mut g, source, SECRET_NUMBERS);
    assert_eq!(first.player, YOU);
    assert!(matches!(first.kind, RequestKind::ChooseNumber { .. }));
    g.answer(first.id, YOU, Answer::Announce(2)).expect("a legal answer");
    let second = next(&mut g);
    assert_eq!(second.player, THEM);
    assert!(chose(&g).is_empty(), "the first player's number is not told to the second");
    g.answer(second.id, THEM, Answer::Announce(3)).expect("a legal answer");
    g.run();
    assert!(chose(&g).is_empty());
    assert_eq!((g.state.player(YOU).life, g.state.player(THEM).life), (yours - 2, theirs - 3), "revealed in what follows");
}

/// A choice is a record of what the players know, never an event anything triggers on (CR 101.4b is no game action).
#[test]
fn nothing_triggers_on_a_choice() {
    let event = Event::Chose { player: YOU, source: ObjectId(1), choice: ChoiceMade::Nothing, to: ChosenTo::Choose };
    assert_eq!(EventMask::of(&event), EventMask(0));
    assert_eq!(EventMask::of_history(&event), EventMask::CHOSE);
}
