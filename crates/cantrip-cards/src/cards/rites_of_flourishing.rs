use cantrip_api::*;
use cantrip_mechanics::{effects, triggers};
use cantrip_oracle as oracle;

/// "At the beginning of each player's draw step, that player draws an additional card." (CR 121.1, 504.1, 603.2): the player
/// whose draw step began, whoever controls the enchantment. "Each player may play an additional land on each of their turns"
/// (CR 305.2): every player's own, whoever controls it.
pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        triggers::EACH_PLAYERS_DRAW_STEP,
        effects::that_player_draws_an_additional_card,
        "At the beginning of each player's draw step, that player draws an additional card.",
    )],
    play_rules: &[PlayRule::PlayersExtraLandPlays(1)],
    ..oracle::RITES_OF_FLOURISHING
};
