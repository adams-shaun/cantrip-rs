use cantrip_api::*;
use cantrip_oracle as oracle;

/// "Whenever a permanent you control enters tapped" (CR 603.6a, 614.12): any permanent, this Amulet and those entering
/// beside it included, under the source's controller's control as it entered. The permanent is judged as it exists
/// immediately after the event (CR 603.10), before anything can tap or untap it, so it is tapped now only if it entered
/// tapped (the 2010-03-01 ruling): one tapped afterwards never triggers it. The entering permanent is the event's subject.
fn permanent_you_control_enters_tapped(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    match event {
        Event::ZoneChange { new, to, .. } if to.is(ZoneKind::Battlefield) && q.controller(*new) == me.controller && q.obj(*new).tapped => {
            Fired::about(Target::Object(*new))
        }
        _ => None,
    }
}

/// "Untap it" (CR 701.26b): the permanent that entered tapped; `untap` does nothing for one that has left the battlefield by
/// now, a new object (CR 400.7).
fn untap_it(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(permanent) = item.subject.object() {
        g.untap(permanent);
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        when_asked(EventMask::ZONE_CHANGE, permanent_you_control_enters_tapped),
        untap_it,
        "Whenever a permanent you control enters tapped, untap it.",
    )],
    ..oracle::AMULET_OF_VIGOR
};
