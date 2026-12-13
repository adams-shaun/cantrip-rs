use cantrip_api::*;
use cantrip_mechanics::targets::filters;
use cantrip_mechanics::{effects, enduring};
use cantrip_oracle as oracle;

/// "They're an artifact": what it returns as (`EntersAs`), from the moment it enters (CR 614.12): exactly the card type artifact, so
/// it is no creature (CR 205.1a) and loses its creature types, and stays one for as long as it is that object (CR 611.2a, 613.1d).
static AN_ARTIFACT: EntersAs = EntersAs { types: Some(TypeSet::of(&[CardType::Artifact])), ..EntersAs::NONE };

/// "Return them to the battlefield. They're an artifact": under the control of the player who controls this ability - the one who
/// controlled the creature as it died (CR 603.3a, 603.10a) - since the text names no other (CR 110.2a); a card that has since left
/// the graveyard is another object and returns nothing (CR 400.7). Each card of a merged permanent returns, together (CR 731.3c).
fn return_as_an_artifact(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let cards: Vec<(ObjectId, PlayerId)> = g.found_all_after_move(item.object).into_iter().map(|c| (c, item.controller)).collect();
    if !cards.is_empty() {
        g.put_all_onto_battlefield_becoming(&cards, item, &AN_ARTIFACT, &[])?;
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        ability(
            cost("{1}").and(sacrifice(1, filters::another_creature)),
            // "Draw cards equal to the sacrificed creature's power, then discard a card" (CR 608.2h): its last-known power (the ruling).
            effects::draw_sacrificed_creatures_power_then_discard::<1>,
            "{1}, Sacrifice another creature: Draw cards equal to the sacrificed creature's power, then discard a card.",
        ),
        // "If they were a creature" (CR 603.4, 700.4): an intervening "if" about what it last was on the battlefield, so it does
        // not trigger when it dies as the artifact it has become.
        triggered(
            when(EventMask::ZONE_CHANGE, enduring::dies_as_a_creature),
            return_as_an_artifact,
            "When Tom, Bert, and William die, if they were a creature, return them to the battlefield. They're an artifact.",
        ),
    ],
    ..oracle::TOM_BERT_AND_WILLIAM
};
