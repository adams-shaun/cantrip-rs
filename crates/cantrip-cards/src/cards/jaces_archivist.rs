use cantrip_api::*;
use cantrip_mechanics::effects;
use cantrip_oracle as oracle;

pub static CARD: CardDef = CardDef {
    abilities: &[ability(
        cost("{U}").and(TAP),
        effects::each_player_discards_hand_then_draws_the_greatest,
        "{U}, {T}: Each player discards their hand, then draws cards equal to the greatest number of cards a player discarded this way.",
    )],
    ..oracle::JACES_ARCHIVIST
};
