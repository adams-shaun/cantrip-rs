use cantrip_api::*;
use cantrip_mechanics::mana;
use cantrip_oracle as oracle;

/// "This land enters tapped." (CR 614.1d) is the shared enters_tapped; "Indestructible" is a core keyword (CR 702.12)
/// and an artifact land's types are its type line; "{T}: Add {U} or {R}." one Blue-or-Red tap (CR 605.1a).
pub static CARD: CardDef = CardDef {
    enters: Some(mana::enters_tapped),
    abilities: &[mana_ability(TAP, add_one_of(&[Color::Blue, Color::Red]), "{T}: Add {U} or {R}.")],
    ..oracle::SILVERBLUFF_BRIDGE
};
