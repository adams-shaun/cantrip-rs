use cantrip_api::*;
use cantrip_mechanics::{attach, statics, targets, triggers};
use cantrip_oracle as oracle;

/// "Enchant creature or Vehicle" (CR 303.4a): a creature, or a Vehicle that is not a creature just now (CR 301.7).
pub static CARD: CardDef = CardDef {
    enchant: Some(targets::CREATURE_OR_VEHICLE),
    abilities: &[triggered(triggers::THIS_ENTERS, attach::untap_enchanted, "When this Aura enters, untap enchanted permanent.")],
    statics: &[
        static_ability(Layer::Ability, attach::attached_object, statics::have_reach, "Enchanted permanent gets +1/+2 and has reach."),
        static_ability(Layer::PtModify, attach::attached_object, statics::plus_pt::<1, 2>, "Enchanted permanent gets +1/+2 and has reach.").continues(),
    ],
    ..oracle::SILKEN_STRENGTH
};
