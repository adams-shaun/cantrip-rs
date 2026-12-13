//! An effect that modifies how a permanent enters can't choose to move an object that enters or leaves any zone at the same
//! time (CR 614.13a), over test cards: a land card put onto the battlefield beside the permanent that asks for a discard, and
//! a card leaving a graveyard beside the one that exiles from it.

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
    if !g.may_pay(entering.controller, entering.object, entering.object, discard(1, land), &DISCARD)? {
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

static DIAMOND: CardDef =
    CardDef { name: "Entering Moves Test Diamond", types: TypeSet::of(&[CardType::Artifact]), enters: Some(discard_a_land), ..CardDef::BLANK };
static EXILER: CardDef =
    CardDef { name: "Entering Moves Test Exiler", types: TypeSet::of(&[CardType::Artifact]), enters: Some(exile_a_card), ..CardDef::BLANK };
static LAND: CardDef = CardDef { name: "Entering Moves Test Land", types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&DIAMOND, &EXILER, &LAND])));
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
    crate::actions::choose_discards(&mut cx(&mut game), YOU, source, &discard(1, land), None).map(|_| ()).expect_err("the choice is asked");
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
