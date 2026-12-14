use cantrip_api::*;
use cantrip_mechanics::{effects, targets};
use cantrip_oracle as oracle;

/// "You and target opponent each draw three cards." With the target illegal the spell does not resolve (CR 608.2b), so
/// you draw nothing either (ruling 2021-04-16). Both draw in turn order from the active player (CR 121.2c), who is not
/// always you: a sorcery can be cast on an opponent's turn (Teferi, Time Raveler).
fn effect(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    effects::you_and_target_player_each_draw(g, item, 0, 3);
    Ok(())
}

pub static CARD: CardDef = CardDef { spell: spell(&[targets::OPPONENT], effect), ..oracle::SECRET_RENDEZVOUS };
