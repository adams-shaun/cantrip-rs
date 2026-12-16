//! An effect that modifies how a permanent enters can't choose to move an object that enters or leaves any zone at the same
//! time (CR 614.13a), over test cards: a land card put onto the battlefield beside the permanent that asks for a discard, a
//! card or permanent leaving beside the one that exiles or returns one, and a permanent that enters alone from where it chooses.

use crate::ops::{self, Moving};
use crate::{Cx, Game, Setup};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);
const DISCARD: Question = Question::new("Discard", "discard a land card?", "", "Discard", "Don't");

fn land(q: &dyn Query, _: &Asker, card: ObjectId) -> bool {
    q.chars(card).is(CardType::Land)
}

/// "If this would enter, you may discard a land card instead. If you don't, put it into its owner's graveyard." (Mox Diamond)
fn discard_a_land(g: &mut dyn cantrip_api::Game, entering: &mut Entering) -> Result<(), Suspend> {
    if !g.may_pay(g.enters_asker(entering, entering.controller), entering.object, discard(1, land), &DISCARD)? {
        entering.instead = Some(Zone::graveyard(entering.controller));
    }
    Ok(())
}

/// "As this enters, exile a card from your graveyard."
fn exile_a_card(g: &mut dyn cantrip_api::Game, entering: &mut Entering) -> Result<(), Suspend> {
    let cards = g.state().zone(Zone::graveyard(entering.controller)).to_vec();
    let ask = RequestKind::choose_cards(entering.object, Purpose::Exile, cards.clone(), cards, 1, false, "");
    g.ask(entering.controller, ask).map(|_| ())
}

/// "As this enters, you may return a permanent you control to its owner's hand." (Rescuer Sphinx)
fn return_a_permanent(g: &mut dyn cantrip_api::Game, entering: &mut Entering) -> Result<(), Suspend> {
    let cards = g.permanents_of(entering.controller);
    let ask = RequestKind::choose_cards(entering.object, Purpose::ReturnToHand, cards.clone(), cards, 1, true, "");
    g.ask(entering.controller, ask).map(|_| ())
}

static RETURNER: CardDef =
    CardDef { name: "Entering Moves Test Returner", types: TypeSet::of(&[CardType::Artifact]), enters: Some(return_a_permanent), ..CardDef::BLANK };
/// What exiles the cards as it becomes a copy (The Mimeoplasm): a copy replacement, applied before the others (CR 616.1c).
static COPIER: CardDef =
    CardDef { name: "Entering Moves Test Copier", types: TypeSet::of(&[CardType::Artifact]), enters_as_copy: Some(exile_a_card), ..CardDef::BLANK };
/// "As this enters, choose a card in your graveyard." - to copy, to name: it stays where it is.
fn choose_a_card(g: &mut dyn cantrip_api::Game, entering: &mut Entering) -> Result<(), Suspend> {
    let cards = g.state().zone(Zone::graveyard(entering.controller)).to_vec();
    let ask = RequestKind::choose_cards(entering.object, Purpose::CopyAsEnters, cards.clone(), cards, 1, false, "");
    g.ask(entering.controller, ask).map(|_| ())
}
static CHOOSER: CardDef =
    CardDef { name: "Entering Moves Test Chooser", types: TypeSet::of(&[CardType::Artifact]), enters: Some(choose_a_card), ..CardDef::BLANK };
static DIAMOND: CardDef =
    CardDef { name: "Entering Moves Test Diamond", types: TypeSet::of(&[CardType::Artifact]), enters: Some(discard_a_land), ..CardDef::BLANK };
static EXILER: CardDef =
    CardDef { name: "Entering Moves Test Exiler", types: TypeSet::of(&[CardType::Artifact]), enters: Some(exile_a_card), ..CardDef::BLANK };
static LAND: CardDef = CardDef { name: "Entering Moves Test Land", types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&DIAMOND, &EXILER, &RETURNER, &COPIER, &CHOOSER, &LAND])));
    let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
    while !game.state.agenda.is_empty() {
        game.state.frame_remove(0);
    }
    game.state.frame_push(Frame::new(FrameKind::Priority));
    game
}

fn put(game: &mut Game, def: &'static CardDef, zone: Zone) -> ObjectId {
    let id = game.state.push_obj(Obj::new(game.cards.id_of(def), YOU, zone));
    game.state.zone_push(zone, id);
    id
}

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: 0, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// The cards a pending choice lets be chosen.
fn offered(game: &Game) -> Vec<ObjectId> {
    let request = game.pending().expect("a choice is asked").clone();
    crate::first_choices(game, &request)
}

/// The land card enters beside the Diamond, so it is no land card to discard: with no other, nothing is asked and the
/// Diamond goes to the graveyard (CR 118.3). With the land staying in hand, the discard is asked.
#[test]
fn a_land_entering_at_the_same_time_cant_be_discarded_for_what_enters_with_it() {
    let mut game = game();
    let diamond = put(&mut game, &DIAMOND, Zone::hand(YOU));
    let land = put(&mut game, &LAND, Zone::hand(YOU));
    ops::put_onto_battlefield(&mut cx(&mut game), &[(diamond, YOU, false), (land, YOU, false)], ZoneReason::Other).expect("nothing can be paid, so nothing is asked");
    assert!(game.state.obj(game.state.obj(diamond).became.expect("it moved")).zone.is(ZoneKind::Graveyard));
    assert!(game.state.obj(game.state.obj(land).became.expect("it moved")).zone.is(ZoneKind::Battlefield));

    let mut game = self::game();
    let diamond = put(&mut game, &DIAMOND, Zone::hand(YOU));
    put(&mut game, &LAND, Zone::hand(YOU));
    let _ = ops::put_onto_battlefield(&mut cx(&mut game), &[(diamond, YOU, false)], ZoneReason::Other);
    assert!(game.pending().is_some(), "the discard is asked");
}

/// With a second land card in hand the discard is paid, and only that one is offered.
#[test]
fn the_discard_offers_only_the_land_that_stays_in_hand() {
    let mut game = game();
    let entering = put(&mut game, &LAND, Zone::hand(YOU));
    let staying = put(&mut game, &LAND, Zone::hand(YOU));
    game.state.moving_together.borrow_mut().push(entering);
    let source = put(&mut game, &DIAMOND, Zone::hand(YOU));
    let cost = discard(1, land);
    let part = cost.parts.iter().next().expect("a discard");
    let paying = pay::Payment::of(game.ability_asker(source, YOU, 0), None, &part, &[]);
    crate::pay::executor::choose_part(&mut cx(&mut game), None, &paying, &part).map(|_| ()).expect_err("the choice is asked");
    assert_eq!(offered(&game), vec![staying]);
}

/// A card that leaves the graveyard in the same move can't be the one exiled.
#[test]
fn a_card_leaving_at_the_same_time_cant_be_exiled_by_what_enters() {
    let mut game = game();
    let exiler = put(&mut game, &EXILER, Zone::hand(YOU));
    let leaving = put(&mut game, &LAND, Zone::graveyard(YOU));
    let staying = put(&mut game, &LAND, Zone::graveyard(YOU));
    let _ = ops::put_onto_battlefield_along(
        &mut cx(&mut game),
        vec![Moving::to(leaving, Zone::hand(YOU))],
        &[(exiler, YOU, false)],
        ZoneReason::Other,
        &[],
        None,
    );
    assert_eq!(offered(&game), vec![staying]);
}

/// Only a choice of what will change zones is restricted: a card leaving at the same time is still one to copy.
#[test]
fn a_card_leaving_at_the_same_time_can_be_chosen_by_what_moves_nothing() {
    let mut game = game();
    let chooser = put(&mut game, &CHOOSER, Zone::hand(YOU));
    let leaving = put(&mut game, &LAND, Zone::graveyard(YOU));
    let staying = put(&mut game, &LAND, Zone::graveyard(YOU));
    let away = vec![Moving::to(leaving, Zone::hand(YOU))];
    let _ = ops::put_onto_battlefield_along(&mut cx(&mut game), away, &[(chooser, YOU, false)], ZoneReason::Other, &[], None);
    assert_eq!(offered(&game), vec![leaving, staying]);
}

/// A permanent that leaves the battlefield in the same move can't be the one returned to its owner's hand.
#[test]
fn a_permanent_leaving_at_the_same_time_cant_be_returned_by_what_enters() {
    let mut game = game();
    let returner = put(&mut game, &RETURNER, Zone::graveyard(YOU));
    let leaving = put(&mut game, &LAND, Zone::BATTLEFIELD);
    let staying = put(&mut game, &LAND, Zone::BATTLEFIELD);
    let _ = ops::put_onto_battlefield_along(
        &mut cx(&mut game),
        vec![Moving::to(leaving, Zone::graveyard(YOU))],
        &[(returner, YOU, false)],
        ZoneReason::Other,
        &[],
        None,
    );
    assert_eq!(offered(&game), vec![staying]);
}

/// "You can't choose the object that will become that permanent": what enters alone from the graveyard it exiles from is not
/// offered itself (Sutured Ghoul), by a copy replacement either (The Mimeoplasm), however it is put onto the battlefield.
#[test]
fn what_enters_alone_from_a_graveyard_cant_exile_itself() {
    for def in [&EXILER, &COPIER] {
        for transformed_or_counters in [false, true] {
            let mut game = game();
            let entering = put(&mut game, def, Zone::graveyard(YOU));
            let staying = put(&mut game, &LAND, Zone::graveyard(YOU));
            let mut cx = cx(&mut game);
            if transformed_or_counters {
                let _ = ops::put_onto_battlefield_as(&mut cx, entering, YOU, false, false, ZoneReason::Other, &[(CounterKind::PlusOne, 1)]);
            } else {
                let _ = ops::put_onto_battlefield(&mut cx, &[(entering, YOU, false)], ZoneReason::Other);
            }
            assert!(game.state.moving_together.borrow().is_empty());
            assert_eq!(offered(&game), vec![staying], "{}", def.name);
        }
    }
}

/// With no other card there, there is nothing to choose: it enters, and nothing is asked.
#[test]
fn what_enters_alone_with_nothing_else_to_exile_is_asked_nothing() {
    let mut game = game();
    let entering = put(&mut game, &EXILER, Zone::graveyard(YOU));
    ops::put_onto_battlefield(&mut cx(&mut game), &[(entering, YOU, false)], ZoneReason::Other).expect("nothing is asked");
    assert!(game.pending().is_none());
    assert!(game.state.obj(game.state.obj(entering).became.expect("it moved")).zone.is(ZoneKind::Battlefield));
}
