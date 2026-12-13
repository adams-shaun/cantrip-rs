use cantrip_api::*;
use cantrip_mechanics::{delayed, effects};
use cantrip_mechanics::targets;
use cantrip_mechanics::triggers::THIS_ENTERS;
use cantrip_oracle as oracle;

/// Exile target creature an opponent controls until an opponent becomes the monarch (CR 610.3): the exile over, the card
/// returns under its owner's control (CR 610.3c), every card of a merged creature together (CR 731.3c). The wait outlives Palace Jailer:
/// it leaving returns nothing, and the game goes on watching. If an opponent became the monarch after this ability triggered
/// but before it resolved, the duration is over before the exile would begin and the creature does not move (CR 610.3b).
fn exile_until_crowned(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let you = item.controller;
    let entered = g
        .history()
        .all()
        .iter()
        .find(|r| matches!(r.event, Event::ZoneChange { new, to, .. } if new == item.object && to.is(ZoneKind::Battlefield)))
        .map(|r| r.serial);
    if let Some(since) = entered
        && g.history().all().iter().any(|r| r.serial > since && matches!(r.event, Event::BecameMonarch { player } if player != you))
    {
        return Ok(());
    }
    let Some(prey) = targets::object(g, item, 0) else { return Ok(()) };
    let exiled = g.exile_with(&[prey], g.linked(item), false);
    if !exiled.is_empty() {
        let me = g.card_id(&CARD);
        g.delayed_trigger_about(DelayedWhen::UntilEvent, item.object, you, AbilityRef::delayed(me, 0), &exiled);
    }
    Ok(())
}

/// "Until an opponent becomes the monarch": any opponent of the ability's controller (who controlled the Jailer's ability
/// as it resolved, CR 603.7d-e) will do, and becoming it is the whole condition.
fn opponent_became_monarch(_: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    match event {
        Event::BecameMonarch { player } if *player != me.controller => Fired::PLAIN,
        _ => None,
    }
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(THIS_ENTERS, effects::become_monarch, "When this creature enters, you become the monarch."),
        triggered(THIS_ENTERS, exile_until_crowned, "When this creature enters, exile target creature an opponent controls until an opponent becomes the monarch.")
            .targets(&[cantrip_mechanics::targets::CREATURE_AN_OPPONENT_CONTROLS]),
    ],
    delayed: &[triggered(when_asked(EventMask::BECAME_MONARCH, opponent_became_monarch), delayed::return_exiled_to_battlefield, "Exile target creature an opponent controls until an opponent becomes the monarch.")],
    ..oracle::PALACE_JAILER
};
