use cantrip_api::*;
use cantrip_mechanics::{effects, morph, triggers};
use cantrip_oracle as oracle;

pub static CARD: CardDef = CardDef {
    ways: &[morph::way(Cost::mana(mana("{B}")), "Morph {B}")],
    abilities: &[triggered(
        triggers::ANOTHER_NONTOKEN_CREATURE_YOU_CONTROL_DIES,
        |g, item| effects::draw(g, item, 1),
        "Whenever another nontoken creature you control dies, draw a card.",
    )],
    ..oracle::GRIM_HARUSPEX
};
