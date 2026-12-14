//! Dash [cost] (CR 702.109a): "You may cast this card from your hand for its dash cost. If you do, it gains haste, and
//! it's returned from the battlefield to its owner's hand at the beginning of the next end step." Death Greeter's
//! Champion and Ragavan, Nimble Pilferer print it.
//!
//! A card with dash lists `way(cost, text)` as its only alternative cost, `RIDERS` as its `end_step_riders`, `RETURN`
//! among its `delayed` abilities as the first, and `HASTE` among its `statics`: the way casts it, and the core creates
//! the delayed ability without the stack as the permanent the spell becomes is put onto the battlefield (CR 608.3g,
//! 603.7a), about that permanent, for the player who controlled the spell as it resolved (CR 603.7d) - and so for the
//! token a copy of the spell becomes, which has the dash cost paid too (CR 707.10). A spell countered creates none.

use cantrip_api::*;

/// The alternative cost of dash: cast from the hand for `cost` (CR 118.9). It is the card's first way, as `RIDERS` pairs it.
pub const fn way(cost: ManaCost, text: &'static str) -> WayDef {
    cantrip_api::way(Cost::mana(cost), ZoneKind::Hand, text).kind(WayKind::Dash)
}

/// Dash's delayed ability is the card's first and its way the first: the end-step rider pairs them.
pub const RIDERS: &[(u8, u8)] = &[(1, 0)];

fn dashed(view: &dyn LayerQuery, source: ObjectId, affected: ObjectId, _: &Chars) -> bool {
    affected == source && crate::history::cast_by_own_way(view.cards(), &view.state().obj(source), WayKind::Dash)
}

/// "If this permanent's dash cost was paid, it has haste", read on every pass.
pub const HASTE: StaticDef = static_ability(Layer::Ability, dashed, crate::statics::have_haste, "As long as this permanent's dash cost was paid, it has haste.");

/// Return it to its owner's hand: the permanent the dashed spell became (CR 702.109a, 608.3g), if it is still there.
fn return_to_hand(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Target::Object(spell) = item.subject else { return Ok(()) };
    // Only the permanent the spell became, one move on: once that permanent leaves, what it becomes is a new object
    // (CR 400.7) the ability no longer finds, even back on the battlefield.
    let Some(now) = g.obj(spell).became else { return Ok(()) };
    if g.obj(now).zone.is(ZoneKind::Battlefield) {
        g.return_to_hand(&[now]);
    }
    Ok(())
}

pub const RETURN: AbilityDef = delayed_trigger(return_to_hand, "Return it to its owner's hand.");
