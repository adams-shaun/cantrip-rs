use cantrip_api::*;
use cantrip_mechanics::{effects, targets};
use cantrip_oracle as oracle;

pub static CARD: CardDef = CardDef {
    abilities: &[
        ability(
            cost("{B}").and(life(1)),
            effects::attached_creature_gets::<2, 2>,
            "{B}, Pay 1 life: Enchanted creature gets +2/+2 until end of turn. Activate no more than three times each turn.",
        )
        .times_each_turn(3),
    ],
    enchant: Some(targets::CREATURE),
    ..oracle::SOUL_KISS
};
