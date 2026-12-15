use cantrip_api::*;
use cantrip_mechanics::effects::plus_one_counter_on_this;
use cantrip_mechanics::{tokens, triggers};
use cantrip_oracle as oracle;

pub static EXTRA: &[&CardDef] = &[&tokens::INSECT];

/// "Create that many 1/1 green Insect creature tokens": as many as the +1/+1 counters the cost removed (`StackItem::x`).
fn that_many_insects(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    tokens::create(g, item.controller, &tokens::INSECT, u32::from(item.x))?;
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(triggers::YOU_DRAW_A_CARD, plus_one_counter_on_this, "Whenever you draw a card, put a +1/+1 counter on The Astonishing Ant-Man."),
        ability(
            cost("{2}{G}, {T}").and(remove_any_number_of_counters(CounterKind::PlusOne)),
            that_many_insects,
            "{2}{G}, {T}, Remove any number of +1/+1 counters from The Astonishing Ant-Man: Create that many 1/1 green Insect creature tokens.",
        ),
    ],
    ..oracle::THE_ASTONISHING_ANT_MAN
};
