use cantrip_api::*;
use cantrip_mechanics::{library, select};
use cantrip_oracle as oracle;

/// "Search your library for an artifact card with mana value X or less, put it onto the battlefield, then shuffle."
/// X is the value announced as the spell was cast (CR 107.3a); the search of a hidden zone may find nothing (CR 701.23b),
/// and the library is shuffled either way. Improvise is the core's, read from the card's JSON (CR 702.126a).
fn effect(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let rule = select::artifact_cards(select::up_to(1)).with(select::mana_value_at_most(item.x));
    library::find_to_battlefield(g, item.controller, item.object, rule, false)?;
    Ok(())
}

pub static CARD: CardDef = CardDef { spell: spell(&[], effect), ..oracle::WHIR_OF_INVENTION };
