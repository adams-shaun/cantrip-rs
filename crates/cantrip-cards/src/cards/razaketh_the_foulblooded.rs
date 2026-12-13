use cantrip_api::*;
use cantrip_mechanics::{library, targets};
use cantrip_oracle as oracle;

/// "Pay 2 life, Sacrifice another creature: Search your library for a card, put that card into your hand, then shuffle."
/// (CR 602.2, 119.4, 701.21, 701.23): both halves are costs, paid as the ability is activated, with no mana and no {T}, so
/// it is activated at instant speed as often as it can be paid; "another" leaves this creature out of what can be
/// sacrificed. A search for "a card" names no quality, so a card must be found while the library holds one (CR 701.23d), and
/// it is not revealed (CR 701.23e).
// Flying and trample are the core's, read from the card's JSON.
pub static CARD: CardDef = CardDef {
    abilities: &[ability(
        life(2).and(sacrifice(1, targets::filters::another_creature)),
        library::search_for_a_card_to_hand,
        "Pay 2 life, Sacrifice another creature: Search your library for a card, put that card into your hand, then shuffle.",
    )],
    ..oracle::RAZAKETH_THE_FOULBLOODED
};
