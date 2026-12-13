use cantrip_api::*;
use cantrip_mechanics::effects;
use cantrip_mechanics::triggers::YOUR_UPKEEP;
use cantrip_oracle as oracle;

/// "Each player draws a card and loses 1 life." (CR 121.1, 119.3, 101.4): every player draws in turn order from the active
/// player, then every player loses the life together as one event, replaced in turn order (ruling 2019-10-04: the life is lost
/// after each player has drawn).
fn each_player_draws_a_card_and_loses_1_life(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    effects::each_player_draws_a_card(g, item)?;
    let losses: Vec<(PlayerId, i32)> = g.state().apnap().map(|player| (player, 1)).collect();
    g.lose_life_together(&losses);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        YOUR_UPKEEP,
        each_player_draws_a_card_and_loses_1_life,
        "At the beginning of your upkeep, each player draws a card and loses 1 life.",
    )],
    ..oracle::STORMFIST_CRUSADER
};
