//! Paying costs (CR 601.2g-h, 118): whether one can be paid (`offer`), what the rules forbid a part to take (`bans`), its parts (`parts`), paying them in the order the payer
//! chooses (`executor`), the mana abilities activated meanwhile (`window`), the mana (`mana`), and a cost paid as an effect
//! resolves (`resolution`).

pub(crate) mod bans;
pub(crate) mod executor;
pub(crate) mod mana;
pub(crate) mod offer;
pub(crate) mod parts;
pub(crate) mod resolution;
pub(crate) mod window;
