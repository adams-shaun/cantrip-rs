use cantrip_api::*;
use cantrip_mechanics::{effects, targets, triggers};
use cantrip_oracle as oracle;

/// "Whenever a creature dies, if it had a -1/-1 counter on it" (CR 700.4, 603.4, 603.10a): any creature, anyone's, as it last was
/// on the battlefield, with at least one -1/-1 counter (the number does not matter, the ruling); checked as it triggers, and the
/// creature's last-known information cannot change before the ability resolves. Each creature is its own event, so creatures
/// dying together trigger it once each, and this permanent leaving in the same event still sees them.
fn creature_with_a_minus_one_counter_dies(q: &dyn Query, source: ObjectId, event: &Event) -> Option<Fired> {
    triggers::creature_dies(q, source, event)?;
    match event {
        Event::ZoneChange { old, .. } if q.obj(*old).counters(CounterKind::MinusOne) > 0 => Fired::PLAIN,
        _ => None,
    }
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        when(EventMask::ZONE_CHANGE, creature_with_a_minus_one_counter_dies),
        effects::minus_one_counters_on_target::<1>,
        "Whenever a creature dies, if it had a -1/-1 counter on it, put a -1/-1 counter on target creature.",
    )
    .targets(&[targets::CREATURE])],
    ..oracle::BLOWFLY_INFESTATION
};
