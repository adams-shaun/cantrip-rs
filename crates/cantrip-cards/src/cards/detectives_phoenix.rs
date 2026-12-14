use cantrip_api::*;
use cantrip_mechanics::{attach::attached_object, bestow, collect_evidence};
use cantrip_oracle as oracle;

/// Bestow—{R}, Collect evidence 6 (CR 702.103, 701.59): the bestow cost is the card's `bestow_cost`, and the evidence an additional
/// cost of casting it that way.
pub static BESTOWED: CardDef = bestow::bestowed(CardDef {
        additional_cost: Some(collect_evidence::cost(6)),
        ..oracle::DETECTIVES_PHOENIX
});

/// "You may cast this card from your graveyard using its bestow ability."
pub static CARD: CardDef = CardDef {
    statics: &[
        static_ability(Layer::PtModify, attached_object, cantrip_mechanics::statics::plus_pt::<2, 2>, "Enchanted creature gets +2/+2."),
        static_ability(Layer::Ability, attached_object, cantrip_mechanics::statics::have_flying_and_haste, "Enchanted creature has flying and haste."),
    ],
    bestow: Some(&BESTOWED),
    bestow_cost: mana("{R}"),
    bestow_from_graveyard: true,
    ..oracle::DETECTIVES_PHOENIX
};

pub static EXTRA: &[&CardDef] = &[&BESTOWED];
