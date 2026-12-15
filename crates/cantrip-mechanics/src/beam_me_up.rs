//! Beam me up [cost]: "You may cast this card from your graveyard for [cost] if you also return a creature you control to
//! its owner's hand. Then exile this spell." An alternative cost (CR 118.9) paid from the graveyard, the creature
//! returned as the cost is paid (CR 601.2h, 702.196a-b), and the spell exiled instead of being put anywhere else any time
//! it would leave the stack (CR 702.196a): whether it resolves, is countered or leaves the stack otherwise.
//! Adversary by Algorithm, Energize, Open Communications, Pure Energy and There's Coffee in that Nebula print it.
//!
//! A card with it lists `way(cost, text)` among its `ways`.

use cantrip_api::*;
use cantrip_api::pay::{chosen, PayPart, PayParts, PayRule};

use crate::targets::filters::creature;

/// Beam me up's return (CR 702.196a): a creature you control returned to its owner's hand, as `pay::chosen::RETURN` returns
/// it, and a beaming up to a ban on costs (`CostPayment::BeamUp`): a creature that "can't be beamed up" (Marooned) can't pay
/// it, though it may be returned to hand for any other cost (CR 101.2, 118.3).
pub static BEAM_UP: PayRule = PayRule { banned_as: Some(CostPayment::BeamUp), ..chosen::RETURN };

/// The part of beam me up's cost that returns a creature you control, but `except`, which can't be beamed up for it (Scotty,
/// Miracle Worker's "Scotty can't be beamed up to cast a spell this way").
pub const fn beaming_up(except: Option<ObjectId>) -> Cost {
    Cost { parts: PayParts::of(PayPart { filter: Some(creature), except, ..PayPart::new(&BEAM_UP, 1) }), ..Cost::NONE }
}

/// The alternative cost of beam me up: `cost` and a creature you control returned to its owner's hand, cast from the
/// graveyard and exiled as it leaves the stack. `text` is the way's text ("Beam me up {3}{G}"), which a scenario's
/// `Ability:` matches and the client shows.
pub const fn way(cost: ManaCost, text: &'static str) -> WayDef {
    cantrip_api::way(Cost::mana(cost).and(beaming_up(None)), ZoneKind::Graveyard, text).exile_after()
}
