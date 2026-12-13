use cantrip_api::*;
use cantrip_mechanics::{exchange, targets};
use cantrip_oracle as oracle;

/// "{T}: Exchange target opponent's life total with this creature's toughness." (CR 701.12g): the shared exchange does
/// nothing if this is no longer on the battlefield, phased out, or no creature, or if the player can't gain or lose the
/// life; and nothing if the target opponent is no longer a legal target (CR 608.2b).
fn exchange_opponents_life_with_toughness(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(opponent) = targets::player(g, item, 0) else { return Ok(()) };
    exchange::life_total_with_value(g, opponent, item.object, exchange::Stat::Toughness);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[ability(
        TAP,
        exchange_opponents_life_with_toughness,
        "{T}: Exchange target opponent's life total with this creature's toughness.",
    )
    .targets(&[targets::OPPONENT])],
    ..oracle::TREE_OF_PERDITION
};
