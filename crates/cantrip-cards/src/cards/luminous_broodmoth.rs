use cantrip_api::*;
use cantrip_mechanics::{effects, triggers};
use cantrip_oracle as oracle;

/// "Whenever a creature you control without flying dies" (CR 700.4, 603.10a): a creature you control dying, this one included,
/// that had no flying as it last was on the battlefield (a creature that lost flying and kept this ability still triggers it
/// for itself). The ability is about that creature (`Fired::about`), whose cards in the graveyard "it" finds.
fn creature_you_control_without_flying_dies(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    triggers::creature_you_control_dies(q, me, event)?;
    match event {
        Event::ZoneChange { old, .. } if !q.chars(*old).has(Keyword::Flying) => Fired::about(Target::Object(*old)),
        _ => None,
    }
}

/// "Return it to the battlefield under its owner's control with a flying counter on it" (CR 110.2a, 400.7, 122.6, 731.3c): each
/// card the creature became in the graveyard (every card of a merged permanent, together), entering with the counter; a token
/// has ceased to exist, so nothing returns.
fn return_it_with_a_flying_counter(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Target::Object(old) = item.subject else { return Ok(()) };
    effects::return_what_it_became(g, old, false, &[(CounterKind::Flying, 1)])?;
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        when_asked(EventMask::ZONE_CHANGE, creature_you_control_without_flying_dies),
        return_it_with_a_flying_counter,
        "Whenever a creature you control without flying dies, return it to the battlefield under its owner's control with a flying counter on it.",
    )],
    ..oracle::LUMINOUS_BROODMOTH
};
