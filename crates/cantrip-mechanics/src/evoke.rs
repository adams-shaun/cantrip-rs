//! Evoke [cost] (CR 702.74a): "You may cast this spell for its evoke cost. If you do, it's sacrificed when it enters."
//! Endurance, Fury, Grief, Solitude, Subtlety, Vibrance and Wistfulness print it.
//!
//! A card with evoke lists `way(cost, text)` (or `way_exiling_card`, for the pitch cost) as its only alternative cost
//! and `sacrifice_trigger(text)` among its `abilities`; the way is marked `WayKind::Evoke`, which is what `evoked` reads. A
//! permanent that gives spells evoke as they are cast lists `granted(cost, text)` among its `granted_ways`, `GIVEN_SACRIFICE` as
//! its first `delayed` ability, and a `SpellGain` of that ability for the spells that gain it (Ashling, the Limitless).

use crate::history;
use crate::triggers::THIS_ENTERS;
use cantrip_api::*;

/// The alternative cost of evoke: cast from the hand for `cost` (CR 118.9).
pub const fn way(cost: Cost, text: &'static str) -> WayDef {
    cantrip_api::way(cost, ZoneKind::Hand, text).kind(WayKind::Evoke)
}

/// The evoke cost "exile a card of the kind `filter` accepts from your hand".
pub const fn exile_from_hand(filter: ObjectFilter) -> Cost {
    Cost { exile_from_hand: Some((1, filter)), ..Cost::NONE }
}

/// "If its evoke cost was paid" (CR 702.74a).
pub fn evoked(q: &dyn Query, asker: &Asker) -> bool {
    history::cast_by_own_way(q.card_table(), &q.obj(asker.source), WayKind::Evoke)
}

/// "Its controller sacrifices it" (CR 702.74a): whoever controls the permanent as the ability resolves, not necessarily the
/// ability's controller.
fn sacrifice_it(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if g.obj(item.object).became.is_none() {
        g.sacrifice(g.controller(item.object), &[item.object]);
    }
    Ok(())
}

/// "When this enters, if its evoke cost was paid, its controller sacrifices it" (CR 702.74a): `text` names the card.
pub const fn sacrifice_trigger(text: &'static str) -> AbilityDef {
    triggered(THIS_ENTERS, sacrifice_it, text)
        .condition(evoked)
}

/// The evoke cost of evoke a permanent gives spells cast from a hand (CR 702.74a, 118.9): "Elemental permanent spells you cast
/// from your hand gain evoke {4} as you cast them" (Ashling, the Limitless). `cost` is the evoke cost of the card, as the face
/// being cast, or none for one that does not gain it; `text` is the menu row (and a scenario's `Ability:`), "Evoke {4}". This is
/// the alternative cost alone. The spell has evoke whatever it is cast for (CR 610.5), so the triggered ability, `GIVEN_SACRIFICE`,
/// is given by the granting card's `SpellGain` and not by the way (`GrantedWay::gains`).
pub const fn granted(cost: GrantedCost, text: &'static str) -> GrantedWay {
    GrantedWay { text, cost, from: ZoneKind::Hand, kind: WayKind::Evoke, ..GrantedWay::CAST }
}

/// "When this permanent enters, if its evoke cost was paid" of evoke a permanent gave (CR 702.74a, 603.6a): its own evoke cost,
/// the one the same permanent gave with it (CR 607.5), which the spell's cast names (`Cast::granted_by`) - not an evoke cost the
/// card prints, nor another's it was given. The cost was paid or it was not, so it is asked once, as it triggers: an answer read
/// from the ability the permanent has (`Query::ability_giver`) as it resolves would be lost with the ability, which the trigger
/// on the stack does not depend on (CR 113.7a).
fn its_given_evoke_was_paid(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    let entered = matches!(event, Event::ZoneChange { new, to, .. } if *new == me.source && to.is(ZoneKind::Battlefield));
    if !entered {
        return None;
    }
    let cast = history::cast_of(q, me.source)?;
    let its_own = cast.granted_by().is_some_and(|by| q.ability_giver(me) == Some(by.object));
    if its_own && history::way_kind_of(q, cast) == Some(WayKind::Evoke) { Fired::PLAIN } else { None }
}

/// The triggered ability of evoke a permanent gave a spell as it was cast (CR 702.74a): the first `delayed` ability of the card
/// that gives it (`granted`). The permanent the spell becomes has it as it enters, whether or not what gave it is still there
/// (CR 400.7a-b; Ashling's ruling of 2025-11-17).
pub const GIVEN_SACRIFICE: AbilityDef =
    triggered(when_asked(EventMask::ZONE_CHANGE, its_given_evoke_was_paid), sacrifice_it, "When this permanent enters, if its evoke cost was paid, its controller sacrifices it.");
