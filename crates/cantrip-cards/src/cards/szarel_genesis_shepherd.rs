use cantrip_api::*;
use cantrip_mechanics::triggers::sacrificed_by;
use cantrip_mechanics::targets;
use cantrip_oracle as oracle;

/// "Whenever you sacrifice another nontoken permanent during your turn" (CR 701.21a, 603.10a, 603.2c): a permanent of Szarel's
/// controller that a sacrifice moved from the battlefield, as it last was there, other than Szarel itself (which, sacrificed
/// alongside others, still sees them), a card and not a token, while its controller is the active player. One trigger for each.
fn you_sacrifice_another_nontoken_permanent_during_your_turn(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    if q.state().turn.active != me.controller {
        return None;
    }
    let sacrificed = sacrificed_by(q, me.controller, event)?;
    if sacrificed == me.source || q.obj(sacrificed).token { None } else { Fired::PLAIN }
}

/// "Put a number of +1/+1 counters equal to Szarel's power on up to one other target creature" (CR 122.1, 608.2h): Szarel's power
/// as it last existed on the battlefield if it has left, no counters for a power below zero (CR 107.1b). Nothing if the target is
/// no longer legal (CR 608.2b).
fn put_counters_equal_to_power(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(creature) = targets::object(g, item, 0) else { return Ok(()) };
    let counters = targets::power_or_last_known(g, item.object).max(0);
    g.add_counters(creature, CounterKind::PlusOne, counters);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    // "You may play lands from your graveyard" (CR 305.1): each still uses a land play (CR 305.2).
    play_rules: &[PlayRule::LandsFromGraveyard],
    abilities: &[triggered(
        when_asked(EventMask::ZONE_CHANGE, you_sacrifice_another_nontoken_permanent_during_your_turn),
        put_counters_equal_to_power,
        "Whenever you sacrifice another nontoken permanent during your turn, put a number of +1/+1 counters equal to Szarel's power on up to one other target creature.",
    )
    .targets(&[targets::OTHER_CREATURE.optional()])],
    ..oracle::SZAREL_GENESIS_SHEPHERD
};
