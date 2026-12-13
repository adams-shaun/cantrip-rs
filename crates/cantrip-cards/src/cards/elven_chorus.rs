use cantrip_api::*;
use cantrip_mechanics::statics;
use cantrip_mechanics::targets::filters::creature;
use cantrip_oracle as oracle;

/// "You may look at the top card of your library any time. You may cast creature spells from the top of your library"
/// (CR 401.5, 601.3), and "Creatures you control have "{T}: Add one mana of any color."" (CR 613.1f, layer 6).
pub static CARD: CardDef = CardDef {
    play_rules: &[PlayRule::LookAtLibraryTop, PlayRule::LibraryTopSpells(creature, None)],
    // "{T}: Add one mana of any color.", the mana ability the creatures are given: the creature is its source (CR 113.7).
    delayed: &[mana_ability(TAP, add_any_color(1), "{T}: Add one mana of any color.")],
    // Each creature's own ability, so its {T} waits out summoning sickness (CR 302.6).
    statics: &[static_ability(
        Layer::Ability,
        statics::your_creatures,
        statics::grant_delayed_ability,
        "Creatures you control have \"{T}: Add one mana of any color.\"",
    )],
    ..oracle::ELVEN_CHORUS
};
