use cantrip_api::*;
use cantrip_mechanics::lands::{chosen_color, enters_tapped_choosing_a_color_other_than};
use cantrip_oracle as oracle;

/// "{G} or one mana of the chosen color" (CR 106.5, 607.2d): green, a symbol and no color word (CR 612.2), and the color chosen as
/// it entered, if one was.
fn green_or_the_chosen_color(q: &dyn Query, asker: &Asker) -> ColorSet {
    chosen_color(q, asker).with(Color::Green)
}

pub static CARD: CardDef = CardDef {
    enters: Some(enters_tapped_choosing_a_color_other_than::<{ Color::Green as u8 }>),
    // One ability, one mana of either color (CR 605.1a).
    abilities: &[mana_ability(TAP, add_any_color(1), "{T}: Add {G} or one mana of the chosen color.").colors_from(green_or_the_chosen_color)],
    ..oracle::THRIVING_GROVE
};
