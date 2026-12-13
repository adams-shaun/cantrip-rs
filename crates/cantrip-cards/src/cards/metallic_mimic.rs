use cantrip_api::*;
use cantrip_mechanics::chosen_type::{add_chosen_type, enters_choosing_a_creature_type};
use cantrip_mechanics::statics::itself;
use cantrip_oracle as oracle;

/// "Each other creature you control of the chosen type enters with an additional +1/+1 counter on it" (CR 614.1d, 122.6):
/// another permanent about to enter the battlefield under this permanent's controller that is a creature of the type chosen
/// as the Mimic entered (CR 607.2d), as it would exist there (CR 614.12), card or token alike. A creature entering at the
/// same time as the Mimic sees no Mimic on the battlefield yet, and the Mimic itself is not "other".
fn another_creature_of_the_chosen_type_enters_under_you(q: &dyn Query, asker: &Asker, proposal: &Proposal) -> bool {
    let Some(chosen) = q.state().chosen_subtype(q.linked_to(asker)) else { return false };
    matches!(proposal, Proposal::ZoneChange(z)
        if z.to.is(ZoneKind::Battlefield)
            && z.object != asker.source
            && z.controller == asker.controller
            && q.chars(z.object).is(CardType::Creature)
            && q.chars(z.object).has_subtype(chosen))
}

fn add_a_counter(_: &dyn Query, _: &Asker, proposal: &mut Proposal) {
    if let Proposal::ZoneChange(z) = proposal {
        z.counters[CounterKind::PlusOne as usize] += 1;
    }
}

/// "As this creature enters, choose a creature type." (CR 614.12a) "This creature is the chosen type in addition to its other
/// types." (CR 205.1b, 613.1d)
pub static CARD: CardDef = CardDef {
    enters: Some(enters_choosing_a_creature_type),
    statics: &[static_ability(Layer::Type, itself, add_chosen_type, "This creature is the chosen type in addition to its other types.")],
    replacements: &[replacement(
        ReplacementKind::ZoneChange,
        another_creature_of_the_chosen_type_enters_under_you,
        add_a_counter,
        "enters with an additional +1/+1 counter",
    )],
    ..oracle::METALLIC_MIMIC
};
