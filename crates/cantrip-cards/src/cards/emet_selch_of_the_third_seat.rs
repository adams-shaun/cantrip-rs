use cantrip_api::*;
use cantrip_mechanics::history::done_this_turn;
use cantrip_mechanics::{cost_reduction, effects, targets, triggers};
use cantrip_oracle as oracle;

/// "Whenever one or more opponents lose life" (CR 603.2c, 119.3), not at all once its controller has done the "do this only
/// once each turn" (CR 603.2h), as Baron Strucker, Hydra Overlord does.
fn opponent_loses_life_unless_done(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    if done_this_turn(q, me) {
        return None;
    }
    triggers::opponent_loses_life(q, me, event)
}

/// "You may cast target instant or sorcery card from your graveyard. If that spell would be put into your graveyard, exile it
/// instead. Do this only once each turn." (CR 603.2h, 608.2g): the limit is spent by the cast, not by the triggering - a "no",
/// or a cast that cannot be completed, leaves the turn unspent, and a triggering that waited while another was done finds it
/// spent.
fn may_cast_exiling_once_each_turn(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if g.history().done_by(item) {
        return Ok(());
    }
    let before = g.history().casts_by(item.controller).count();
    effects::may_cast_first_target_exiling_it_paying_costs(g, item)?;
    if g.history().casts_by(item.controller).count() > before {
        g.note_done(item);
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    cost_changes: &[cost_reduction::spells_you_cast_from_your_graveyard_cost_less::<2>],
    abilities: &[triggered(
        when_asked(EventMask::LIFE_CHANGE, opponent_loses_life_unless_done),
        may_cast_exiling_once_each_turn,
        "Whenever one or more opponents lose life, you may cast target instant or sorcery card from your graveyard. If that spell would be put into your graveyard, exile it instead. Do this only once each turn.",
    )
    .once_per_batch()
    .targets(&[targets::INSTANT_OR_SORCERY_IN_YOUR_GRAVEYARD])],
    ..oracle::EMET_SELCH_OF_THE_THIRD_SEAT
};
