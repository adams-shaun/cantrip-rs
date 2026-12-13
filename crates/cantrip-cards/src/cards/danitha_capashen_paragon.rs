use cantrip_api::*;
use cantrip_mechanics::{cost_reduction, lands};
use cantrip_oracle as oracle;

/// "Aura and Equipment spells you cast cost {1} less to cast." (CR 601.2f, 118.7a): an Aura spell or an Equipment spell, once.
pub static CARD: CardDef = CardDef {
    cost_changes: &[cost_reduction::either_subtype_spells_you_cast::<1, { lands::sub(Subtype::Aura) }, { lands::sub(Subtype::Equipment) }>],
    ..oracle::DANITHA_CAPASHEN_PARAGON
};
