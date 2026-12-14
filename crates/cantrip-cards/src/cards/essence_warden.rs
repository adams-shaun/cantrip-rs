use cantrip_api::*;
use cantrip_mechanics::{effects::gain_one_life, triggers::ANOTHER_CREATURE_ENTERS};
use cantrip_oracle as oracle;

/// "Whenever another creature enters, you gain 1 life." Any player's creature, once for each (CR 603.2c); a creature entering
/// with this one triggers it, since the newcomers are checked too (CR 603.6a), and this creature's own entering does not.
pub static CARD: CardDef = CardDef {
    abilities: &[triggered(ANOTHER_CREATURE_ENTERS, gain_one_life, "Whenever another creature enters, you gain 1 life.")],
    ..oracle::ESSENCE_WARDEN
};
