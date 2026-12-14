use cantrip_api::*;
use cantrip_mechanics::haste_until_end_of_turn;
use cantrip_oracle as oracle;

/// "Return all artifact cards from your graveyard to the battlefield. They gain haste until end of turn." Every artifact card
/// there as the spell resolves, creature or not, enters at the same moment under the caster's control (CR 110.2a, 603.6a), and
/// "they" are the permanents that did (CR 611.2c).
fn return_all(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let you = item.controller;
    let cards: Vec<(ObjectId, PlayerId)> = g
        .state()
        .zone(Zone::graveyard(you))
        .iter()
        .copied()
        .filter(|&card| g.chars(card).is(CardType::Artifact))
        .map(|card| (card, you))
        .collect();
    let returned = g.put_all_onto_battlefield(&cards)?;
    instruction(g, |g| {
        for id in returned {
            haste_until_end_of_turn(g, item.object, id);
        }
    });
    Ok(())
}

pub static CARD: CardDef = CardDef { spell: spell(&[], return_all), ..oracle::WAKE_THE_PAST };
