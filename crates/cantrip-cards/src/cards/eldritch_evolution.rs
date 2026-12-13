use cantrip_api::*;
use cantrip_mechanics::{history, library, select, targets};
use cantrip_oracle as oracle;

/// "Search your library for a creature card with mana value X or less, where X is 2 plus the sacrificed creature's mana value. Put
/// that card onto the battlefield, then shuffle. Exile Eldritch Evolution." (CR 601.2h, 608.2h, 701.23, 701.24, 608.2).
fn search_and_exile(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let x = history::sacrificed_creatures_mana_value(g, item.object) + 2;
    library::find_to_battlefield(g, item.controller, item.object, select::CREATURE_CARD.with(select::mana_value_at_most(x)), false)?;
    g.end_sentence();
    g.exile_all(&[item.object]);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    spell: spell(&[], search_and_exile),
    // "As an additional cost to cast this spell, sacrifice a creature." (CR 118.8, 601.2h)
    additional_cost: Some(sacrifice(1, targets::filters::creature)),
    ..oracle::ELDRITCH_EVOLUTION
};
