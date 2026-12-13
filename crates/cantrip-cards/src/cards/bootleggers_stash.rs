use cantrip_api::*;
use cantrip_mechanics::statics;
use cantrip_mechanics::tokens;
use cantrip_oracle as oracle;

pub static CARD: CardDef = CardDef {
    // The ability the lands are given: the land is its source (CR 113.7), and the player who activates it creates the Treasure (CR 113.8).
    delayed: &[ability(TAP, tokens::create_a_treasure, "{T}: Create a Treasure token.")],
    // "Lands you control have ..." (CR 613.1f, layer 6).
    statics: &[static_ability(
        Layer::Ability,
        statics::your_lands,
        statics::grant_delayed_ability,
        "Lands you control have \"{T}: Create a Treasure token.\"",
    )],
    ..oracle::BOOTLEGGERS_STASH
};

pub static EXTRA: &[&CardDef] = &[&tokens::TREASURE];
