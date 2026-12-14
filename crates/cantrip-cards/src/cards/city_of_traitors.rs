use cantrip_api::*;
use cantrip_mechanics::{effects, triggers};
use cantrip_oracle as oracle;

/// "When you play another land" (CR 305.1, 603.2): a land its controller played, other than this one, whose own play doesn't
/// trigger it (the 2004-10-04 ruling).
fn you_play_another_land(_: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    triggers::land_played_by(me.controller, event).filter(|&land| land != me.source).and(Fired::PLAIN)
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        mana_ability(TAP, add_n(Mana::C, 2), "{T}: Add {C}{C}."),
        triggered(when_asked(EventMask::LAND_PLAYED, you_play_another_land), effects::sacrifice_self, "When you play another land, sacrifice this land."),
    ],
    ..oracle::CITY_OF_TRAITORS
};
