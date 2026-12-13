use cantrip_api::*;
use cantrip_mechanics::{attach, targets};
use cantrip_oracle as oracle;

pub static CARD: CardDef = CardDef {
    abilities: &[
        ability(cost("{U}"), attach::tap_enchanted, "{U}: Tap enchanted creature."),
        ability(cost("{U}"), attach::untap_enchanted, "{U}: Untap enchanted creature."),
    ],
    enchant: Some(targets::CREATURE),
    ..oracle::FREED_FROM_THE_REAL
};
