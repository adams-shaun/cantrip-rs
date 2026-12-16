use cantrip_api::*;
use cantrip_mechanics::tokens;
use cantrip_mechanics::triggers::AN_OPPONENT_DRAWS_A_CARD;
use cantrip_oracle as oracle;

const PAY: Question = Question::new("Pay", "pay {cost}, or the ability's controller creates a Treasure token?", "", "Pay {cost}", "Don't pay");

/// "That player may pay {2}. If the player doesn't, you create a Treasure token." The player who drew is the trigger's
/// subject (CR 603.2); the cost is paid as the ability resolves, and "if the player doesn't" asks only whether it was
/// paid (CR 118.12). A player who has left the game pays nothing (CR 800.4f), so a Treasure is made.
fn pay_or_treasure(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(player) = item.subject.player() else { return Ok(()) };
    if !g.may_pay(g.item_asker(item, player), item.object, cost("{2}"), &PAY)? {
        tokens::create_a_treasure(g, item)?;
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(AN_OPPONENT_DRAWS_A_CARD, pay_or_treasure,
            "Whenever an opponent draws a card, that player may pay {2}. If the player doesn't, you create a Treasure token."),
    ],
    ..oracle::SMOTHERING_TITHE
};
