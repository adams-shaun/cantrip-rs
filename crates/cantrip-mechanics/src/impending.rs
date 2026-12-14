//! Impending N—[cost] (CR 702.176a): "If you chose to pay this permanent's impending cost, it enters with N time counters on it," "As
//! long as this permanent's impending cost was paid and it has a time counter on it, it's not a creature," and "At the beginning of
//! your end step, if this permanent's impending cost was paid and it has a time counter on it, remove a time counter from it."
//! Overlord of the Balemurk and Overlord of the Mistmoors print it.
//!
//! A card with impending lists `way(cost, text)` as its only alternative cost, `enters::<N>` as its `enters`,
//! `NOT_A_CREATURE` among its `statics` and `REMOVE_A_TIME_COUNTER` among its `abilities`.

use cantrip_api::*;

const TIME: usize = CounterKind::Time as usize;

/// The alternative cost of impending: cast from the hand for `cost` (CR 118.9).
pub const fn way(cost: ManaCost, text: &'static str) -> WayDef {
    cantrip_api::way(Cost::mana(cost), ZoneKind::Hand, text).kind(WayKind::Impending)
}

/// "This permanent's impending cost was paid" (CR 702.176a): never of a permanent that entered as a copy of one that was cast for it
/// (the Overlords' ruling), whatever its own card was cast for.
fn impended(cards: &CardTable, obj: &Obj) -> bool {
    crate::history::cast_by_own_way(cards, obj, WayKind::Impending)
}

/// "If you cast this spell for its impending cost, it enters with `N` time counters" (CR 702.176a, 614.1c): judged on the
/// spell it is entering from, which keeps the way it was cast for.
pub fn enters<const N: i32>(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    if impended(g.card_table(), &g.obj(entering.object)) {
        entering.counters[TIME] += N;
    }
    Ok(())
}

fn impended_with_a_time_counter(cards: &CardTable, obj: &Obj) -> bool {
    obj.counters(CounterKind::Time) > 0 && impended(cards, obj)
}

fn not_a_creature_now(q: &dyn LayerQuery, source: ObjectId, affected: ObjectId, _: &Chars) -> bool {
    source == affected && impended_with_a_time_counter(q.cards(), &q.state().obj(source))
}

/// "It's not a creature" (CR 613.1d): it loses the creature type, and the core takes the creature
/// types with it (CR 205.1a); a noncreature permanent has no power or toughness (CR 208.3).
pub fn not_a_creature(_: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    if !chars.is(CardType::Creature) {
        return;
    }
    chars.types = TypeSet(chars.types.0 & !(1 << CardType::Creature as u8));
    chars.power = None;
    chars.toughness = None;
}

pub const NOT_A_CREATURE: StaticDef = static_ability(Layer::Type, not_a_creature_now, not_a_creature, "As long as this permanent has a time counter on it, it isn't a creature.");

fn your_end_step(q: &dyn Query, source: ObjectId, event: &Event) -> Option<Fired> {
    match event {
        Event::StepBegan { step: Step::End } if q.state().turn.active == q.controller(source) => Fired::PLAIN,
        _ => None,
    }
}

/// Remove a time counter from it, if it is still the permanent that has one.
fn remove_a_time_counter(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let this = item.object;
    if g.is_on_battlefield(this) && g.obj(this).became.is_none() && g.obj(this).counters(CounterKind::Time) > 0 {
        g.remove_counters(this, CounterKind::Time, 1);
    }
    Ok(())
}

/// The intervening "if this permanent's impending cost was paid and it has a time counter on it" (CR 603.4, 702.176a).
fn counter_to_remove(q: &dyn Query, asker: &Asker) -> bool {
    impended_with_a_time_counter(q.card_table(), &q.obj(asker.source))
}

pub const REMOVE_A_TIME_COUNTER: AbilityDef = triggered(when(EventMask::STEP_BEGAN, your_end_step), remove_a_time_counter, "At the beginning of your end step, remove a time counter from it.")
    .condition(counter_to_remove);
