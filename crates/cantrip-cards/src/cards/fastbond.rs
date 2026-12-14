use cantrip_api::*;
use cantrip_mechanics::{effects, triggers};
use cantrip_oracle as oracle;

/// "If it wasn't the first land you played this turn" (CR 603.4): the turn's count already includes this land.
fn not_the_first(q: &dyn Query, asker: &Asker) -> bool {
    q.state().player(asker.controller).lands_played > 1
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(triggers::YOU_PLAY_A_LAND, effects::source_deals_one_to_controller, "Whenever you play a land, if it wasn't the first land you played this turn, this enchantment deals 1 damage to you.")
        .condition(not_the_first)],
    play_rules: &[PlayRule::AnyNumberOfLandPlays],
    ..oracle::FASTBOND
};
