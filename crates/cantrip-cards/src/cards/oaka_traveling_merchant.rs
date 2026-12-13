use cantrip_api::*;
use cantrip_mechanics::{effects, targets};
use cantrip_oracle as oracle;

/// "{T}, Remove a counter from a nonland permanent you control: Draw a card." A counter of any kind (CR 122.1), on any
/// nonland permanent the player controls, O'aka itself included, chosen as the cost is paid (CR 602.2b, 601.2h). A creature
/// it leaves with 0 toughness or a planeswalker with no loyalty dies to the state-based actions before the ability resolves
/// (CR 704.3, 704.5f, 704.5i); the card is drawn all the same.
pub static CARD: CardDef = CardDef {
    abilities: &[ability(
        cost("{T}").and(remove_counters_among(1, targets::filters::nonland)),
        |g, item| effects::draw(g, item, 1),
        "{T}, Remove a counter from a nonland permanent you control: Draw a card.",
    )],
    ..oracle::OAKA_TRAVELING_MERCHANT
};
