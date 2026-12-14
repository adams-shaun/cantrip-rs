use cantrip_api::*;
use cantrip_mechanics::{effects, prevention};
use cantrip_oracle as oracle;

/// "For each 1 damage that would be dealt to this creature, if it has a +1/+1 counter on it, remove a +1/+1 counter from it and
/// prevent that 1 damage" (CR 615.1, 615.5): damage from any source, combat or not. How much of it, and the counters, are the
/// engine's to count (`PreventionAmount::CounterForEach`): several sources dealing it damage at once share the counters. Damage
/// that can't be prevented is dealt, but the counters are still removed (the ruling; CR 615.12).
fn dealt_to_it(_: &dyn Query, asker: &Asker, d: &DamageEvent) -> bool {
    d.target == Target::Object(asker.source)
}

pub static CARD: CardDef = CardDef {
    enters: Some(effects::enters_with_x_counters::<{ CounterKind::PlusOne as usize }>),
    preventions: &[PreventionDef {
        hint: "removes a +1/+1 counter for each 1 damage it prevents",
        applies: dealt_to_it,
        amount: PreventionAmount::CounterForEach(CounterKind::PlusOne),
        then: None,
    }],
    abilities: &[
        ability(cost("{R}"), prevention::next_1_damage_to_this_this_turn,
            "{R}: Prevent the next 1 damage that would be dealt to this creature this turn."),
        ability(cost("{R}{R}{R}"), effects::plus_one_counter_on_this,
            "{R}{R}{R}: Put a +1/+1 counter on this creature. Activate only during your upkeep.")
            .condition(cantrip_mechanics::your_upkeep),
    ],
    granted_preventions: &[prevention::ANY_DAMAGE.text("Prevent the next 1 damage that would be dealt to this creature this turn.")],
    ..oracle::ROCK_HYDRA
};
