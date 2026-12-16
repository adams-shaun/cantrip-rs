use cantrip_api::*;
use cantrip_mechanics::triggers::YOU_GAIN_LIFE;
use cantrip_oracle as oracle;

const PAY_X: Question = Question::new("Pay", "pay {X}?", "If you do, draw X cards", "Pay {cost}", "Don't pay").no_default();

/// "Whenever you gain life, you may pay {X}, where X is less than or equal to the amount of life you gained. If you do, draw X
/// cards." One trigger for each life gain event of its controller's (CR 119.9, 603.2c), carrying what that event gained
/// (`YOU_GAIN_LIFE`'s `data[0]`). As it resolves, X is the payer's to choose as they pay (CR 107.3f), from 0 up to that amount
/// and no higher; the cost keeps its {X} (`PayX`). Paying is the "if you do" (CR 118.12), X = 0 included (CR 118.5): they
/// draw X cards. Declining draws nothing.
fn pay_x_draw_x(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let you = item.controller;
    let Some(x) = g.may_pay_x(g.item_asker(item, you), item.object, cost("{X}"), PayX::up_to(item.data[0]), &PAY_X)? else { return Ok(()) };
    g.draw(you, x);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        YOU_GAIN_LIFE,
        pay_x_draw_x,
        "Whenever you gain life, you may pay {X}, where X is less than or equal to the amount of life you gained. If you do, draw X cards.",
    )],
    ..oracle::WELL_OF_LOST_DREAMS
};
