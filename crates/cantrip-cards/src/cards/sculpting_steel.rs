use cantrip_api::*;
use cantrip_oracle as oracle;

/// "You may have this artifact enter as a copy of any artifact on the battlefield" (CR 614.1c, 707.2): whatever is an artifact now may
/// be chosen, an artifact creature or a permanent only an effect makes one (Mycosynth Lattice); the copy has no exception.
fn enter_as_copy(g: &mut dyn Game, entry: &mut Entering) -> Result<(), Suspend> {
    cantrip_mechanics::copy::enter_as_copy(g, entry, |c| c.is(CardType::Artifact), |_, copy| copy)
}

pub static CARD: CardDef = CardDef { enters_as_copy: Some(enter_as_copy), ..oracle::SCULPTING_STEEL };
