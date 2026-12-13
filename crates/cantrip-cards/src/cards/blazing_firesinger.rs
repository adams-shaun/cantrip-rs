use cantrip_api::*;
use cantrip_mechanics::prepare;
use cantrip_oracle as oracle;

/// Blazing Firesinger's prepare spell is Seething Song (CR 723.2): the copy cast from exile has that card's
/// characteristics alone (CR 723.3c).
pub static CARD: CardDef = CardDef {
    enters: Some(prepare::enters_prepared),
    prepare: Some(&crate::seething_song::CARD),
    ..oracle::BLAZING_FIRESINGER
};
