use cantrip_api::*;
use cantrip_mechanics::{effects, targets};
use cantrip_oracle as oracle;

/// "Return target permanent card from your graveyard to your hand. Proliferate." (CR 400.3, 701.34a.) The target is the
/// whole spell: with it no longer legal the spell doesn't resolve, so nothing is proliferated (CR 608.2b). The card is in
/// the hand before the proliferating is asked (CR 608.2c), and the spell's controller chooses what gets counters.
fn effect(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    effects::return_first_target_to_hand(g, item)?;
    g.proliferate(item.controller, item.object)
}

pub static CARD: CardDef = CardDef {
    spell: spell(&[targets::PERMANENT_CARD_IN_YOUR_GRAVEYARD], effect),
    ..oracle::UNNATURAL_RESTORATION
};
