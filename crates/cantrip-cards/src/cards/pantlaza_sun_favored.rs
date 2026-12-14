use cantrip_api::*;
use cantrip_mechanics::effects::ask_may;
use cantrip_mechanics::history::done_this_turn;
use cantrip_mechanics::{discover, lands, triggers};
use cantrip_oracle as oracle;

const ASK: Question = Question::new(
    "Discover",
    "discover X, where X is that creature's toughness?",
    "Exile from the top of your library until a nonland card with mana value X or less; cast it free or put it into your hand  ·  only once each turn",
    "Discover",
    "Don't discover",
);

/// "Whenever Pantlaza or another Dinosaur you control enters" (CR 603.6a): the shared trigger, about the permanent that entered
/// (`StackItem::subject`), whose toughness is X. Not at all once its controller has discovered with it this turn (CR 603.2h).
fn pantlaza_or_another_dinosaur_enters(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    triggers::this_or_another_of_subtype_you_control_enters::<{ lands::sub(Subtype::Dinosaur) }>(q, me, event).filter(|_| !done_this_turn(q, me))
}

/// "You may discover X, where X is that creature's toughness. Do this only once each turn." (CR 701.57a, 603.2h, 608.2h): asked
/// only while its controller has not discovered with this ability this turn - a second trigger already on the stack does nothing
/// once the first has - and spent by a yes, not by a no (the ruling: once you decide to discover, it stops triggering that turn).
/// X is the creature's toughness as the ability resolves, or as it last existed on the battlefield if it has left; one that is no
/// longer a creature has none, so X is 0 (CR 208.3), and a toughness below zero is zero (CR 107.1b).
fn may_discover_its_toughness(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Target::Object(creature) = item.subject else { return Ok(()) };
    if g.history().done_by(item) || !ask_may(g, item.controller, item.object, Purpose::Ask(&ASK))? {
        return Ok(());
    }
    g.note_done(item);
    let x = g.chars(creature).toughness.map_or(0, |toughness| toughness.max(0) as u32);
    discover::discover(g, item.controller, x)?;
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        when_asked(EventMask::ZONE_CHANGE, pantlaza_or_another_dinosaur_enters),
        may_discover_its_toughness,
        "Whenever Pantlaza or another Dinosaur you control enters, you may discover X, where X is that creature's toughness. Do this only once each turn.",
    )],
    ..oracle::PANTLAZA_SUN_FAVORED
};
