use cantrip_api::*;
use cantrip_mechanics::{choose, select, triggers};
use cantrip_oracle as oracle;

/// What the payment asks: what paying leads to, the card chosen once it is paid.
const ASK: Question = Question::new(
    "ReturnToHand",
    "pay {cost} to put a card from among the milled cards into your hand?",
    "The card is chosen once you have paid",
    "Pay {cost}",
    "Don't pay",
);

/// "At the beginning of your first main phase, mill three cards. Then you may pay {1} and 3 life. If you do, put a card
/// from among those cards into your hand." The mill comes first (CR 608.2c, 701.17a), then the payment is offered as the
/// ability resolves (CR 118.12, 119.4), whatever was milled. Paid, one of the milled cards, found where it went (CR 701.17c),
/// is put into its owner's hand - the player's, since they milled it; the card is not optional, and with none milled there
/// is none to put. Paying may make mana by mana abilities (CR 605.3a): a milled card one of them moves by then is a new
/// object (CR 400.7), not one of "those cards", and the core's choice no longer offers it.
fn mill_then_may_pay(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let you = item.controller;
    let milled = g.mill(you, 3);
    if !g.may_pay(g.item_asker(item, you), item.object, cost("{1}").and(life(3)), &ASK)? {
        return Ok(());
    }
    let chosen = choose::select(g, you, item.object, Purpose::PutIntoHand, milled, select::CARD)?;
    g.return_to_hand(&chosen);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        triggers::YOUR_FIRST_MAIN_PHASE,
        mill_then_may_pay,
        "At the beginning of your first main phase, mill three cards. Then you may pay {1} and 3 life. If you do, put a card from among those cards into your hand.",
    )],
    ..oracle::RIPPLES_OF_UNDEATH
};
