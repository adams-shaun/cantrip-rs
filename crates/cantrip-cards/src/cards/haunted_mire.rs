use cantrip_api::*;
use cantrip_mechanics::mana;
use cantrip_oracle as oracle;

/// "This land enters tapped." (CR 614.1d): the shared tapped entry. Its mana abilities come from its land types (CR 305.6).
pub static CARD: CardDef = CardDef { enters: Some(mana::enters_tapped), ..oracle::HAUNTED_MIRE };
