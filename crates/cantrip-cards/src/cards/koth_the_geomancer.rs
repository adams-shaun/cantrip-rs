use cantrip_api::*;
use cantrip_mechanics::effects;
use cantrip_mechanics::triggers::LANDFALL_ABOUT_THAT_LAND;
use cantrip_oracle as oracle;

/// "Koth deals 1 damage to each opponent. If that land is a Mountain, add {R}." The damage is dealt whether or not the
/// land has left; its last known characteristics determine whether it was a Mountain (CR 608.2h), the word read through
/// Koth's own words (CR 612).
fn landfall(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    effects::damage_each_opponent(g, item, 1);
    if let Target::Object(land) = item.subject
        && g.chars(land).has_subtype(g.words(item.object).subtype(Subtype::Mountain))
    {
        g.add_mana(item.controller, Mana::R, 1);
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        LANDFALL_ABOUT_THAT_LAND,
        landfall,
        "Landfall \u{2014} Whenever a land you control enters, Koth deals 1 damage to each opponent. If that land is a Mountain, add {R}.",
    ).produces_mana()],
    ..oracle::KOTH_THE_GEOMANCER
};
