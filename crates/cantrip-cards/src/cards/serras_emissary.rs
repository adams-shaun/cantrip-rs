use cantrip_api::*;
use cantrip_mechanics::{choose, protection, statics};
use cantrip_oracle as oracle;

/// "As this creature enters, choose a card type." (CR 614.12a, 607.2d): any card type (ruling 2021-06-18), kept on the
/// permanent as its chosen option for the two protection abilities below.
fn enters(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    choose::option_as_enters(g, entering, &CARD, 0..CardType::WORDS.len() as u8)
}

pub static CARD: CardDef = CardDef {
    enters: Some(enters),
    labels: CardType::WORDS,
    // "You ... have protection from the chosen card type." (CR 702.16a)
    player_protection: &[protection::YOU_HAVE_PROTECTION_FROM_THE_CHOSEN_CARD_TYPE],
    // "... creatures you control have protection from the chosen card type." (CR 702.16a, 613.1f): the Emissary included.
    statics: &[static_ability(
        Layer::Ability,
        statics::your_creatures,
        protection::from_chosen_card_type_apply,
        "You and creatures you control have protection from the chosen card type.",
    )],
    ..oracle::SERRAS_EMISSARY
};
