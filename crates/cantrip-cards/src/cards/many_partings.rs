use cantrip_api::*;
use cantrip_mechanics::{lands, tokens};
use cantrip_oracle as oracle;

/// "Search your library for a basic land card, reveal it, put it into your hand, then shuffle. Create a Food token."
/// (CR 701.23, 111.10b): the search may find nothing (CR 701.23b) and the Food is made all the same.
fn fetch_and_food(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    lands::search_basic_land_to_hand(g, item.controller, item.object)?;
    tokens::create_a_food_token(g, item)
}

pub static CARD: CardDef = CardDef { spell: spell(&[], fetch_and_food), ..oracle::MANY_PARTINGS };

pub static EXTRA: &[&CardDef] = &[&tokens::FOOD];
