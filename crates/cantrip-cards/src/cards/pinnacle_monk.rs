use cantrip_api::*;
use cantrip_mechanics::{effects, mana, targets, triggers};
use cantrip_oracle as oracle;

/// Mystic Peak, the back face, played as a land (CR 712.9): "As this land enters, you may pay 3 life. If you don't, it enters
/// tapped. {T}: Add {R}."
pub static BACK: CardDef = CardDef {
    abilities: &[mana_ability(TAP, add(Mana::R), "{T}: Add {R}.")],
    enters: Some(mana::enters_tapped_unless_pay_three_life),
    ..oracle::MYSTIC_PEAK
};

/// "When this creature enters, return target instant or sorcery card from your graveyard to your hand." (CR 603.6a, 115.1; a
/// target that left the graveyard is illegal, CR 608.2b.)
pub static CARD: CardDef = CardDef {
    abilities: &[
        triggers::PROWESS,
        triggered(
            triggers::THIS_ENTERS,
            effects::return_first_target_to_hand,
            "When this creature enters, return target instant or sorcery card from your graveyard to your hand.",
        )
        .targets(&[targets::INSTANT_OR_SORCERY_IN_YOUR_GRAVEYARD]),
    ],
    back: Some(&BACK),
    ..oracle::PINNACLE_MONK
};
