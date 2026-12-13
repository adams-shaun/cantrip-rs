use cantrip_api::*;
use cantrip_mechanics::{effects, triggers};
use cantrip_mechanics::statics::{attacks_each_combat_if_able, itself};
use cantrip_oracle as oracle;

/// "Whenever an attacking creature you control dies" (CR 700.4, 603.10a): the shared "a creature you control dies"
/// (`triggers::creature_you_control_dies`) of one that was attacking (CR 506.3) as it died. The trigger is about that
/// creature, whose card in the graveyard "that card" finds (CR 400.7e).
fn attacking_creature_you_control_dies(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    triggers::creature_you_control_dies(q, me, event)?;
    match event {
        Event::ZoneChange { old, .. } if q.was_attacking(*old) => Fired::about(Target::Object(*old)),
        _ => None,
    }
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        when_asked(EventMask::ZONE_CHANGE, attacking_creature_you_control_dies),
        effects::return_what_it_became_to_hand,
        "Whenever an attacking creature you control dies, return that card to its owner's hand.",
    )],
    statics: &[static_ability(Layer::Ability, itself, attacks_each_combat_if_able, "Ares attacks each combat if able.")],
    ..oracle::ARES_GOD_OF_WAR
};
