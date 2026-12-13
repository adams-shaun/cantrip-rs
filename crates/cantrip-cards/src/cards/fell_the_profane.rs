use cantrip_api::*;
use cantrip_mechanics::{effects, mana, targets};
use cantrip_oracle as oracle;

/// Fell Mire, the back face, played as a land (CR 712.9): "As this land enters, you may pay 3 life. If you don't, it
/// enters tapped. {T}: Add {B}."
pub static BACK: CardDef = CardDef {
    abilities: &[mana_ability(TAP, add(Mana::B), "{T}: Add {B}.")],
    enters: Some(mana::enters_tapped_unless_pay_three_life),
    ..oracle::FELL_MIRE
};

/// "Destroy target creature or planeswalker."
pub static CARD: CardDef = CardDef {
    spell: spell(&[targets::CREATURE_OR_PLANESWALKER], effects::destroy_first_target),
    back: Some(&BACK),
    ..oracle::FELL_THE_PROFANE
};
