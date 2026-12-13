use cantrip_api::*;
use cantrip_mechanics::{effects, library, select, targets};
use cantrip_oracle as oracle;

/// II - "Search your library for a Forest card, put it onto the battlefield tapped, then shuffle." (CR 701.23, 701.24,
/// 205.3i): a card with the land type Forest, basic or not, the type read through this Saga's words (CR 612.2); the search
/// may find nothing (CR 701.23b).
fn search_for_a_forest(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    library::find_to_battlefield(g, item.controller, item.object, select::FOREST_CARD, true)?;
    Ok(())
}

pub static CARD: CardDef = CardDef {
    // A Saga's lore counters, its chapter triggers and its sacrifice after the final chapter are the core's (CR 715).
    abilities: &[
        chapter(1, effects::destroy_first_target, "I \u{2014} Destroy target nonland permanent an opponent controls.")
            .targets(&[targets::NONLAND_PERMANENT_AN_OPPONENT_CONTROLS]),
        chapter(2, search_for_a_forest, "II \u{2014} Search your library for a Forest card, put it onto the battlefield tapped, then shuffle."),
        chapter(
            3,
            effects::creatures_you_control_gain_until_end_of_turn::<{ Keywords::of(&[Keyword::Deathtouch]).0 }>,
            "III \u{2014} Creatures you control gain deathtouch until end of turn.",
        ),
    ],
    ..oracle::BINDING_THE_OLD_GODS
};
