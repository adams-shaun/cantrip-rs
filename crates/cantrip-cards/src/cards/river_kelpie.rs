use cantrip_api::*;
use cantrip_mechanics::{effects, persist, triggers::Which};
use cantrip_oracle as oracle;

/// "Whenever this creature or another permanent enters from a graveyard" (CR 603.6a, 700.7): this creature entering, or any
/// other permanent entering, from a graveyard of any player (a land played from one, a creature put onto the battlefield from
/// one). A spell cast from a graveyard goes onto the stack first and does not trigger it.
fn this_or_another_permanent_enters_from_a_graveyard(_: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    match event {
        Event::ZoneChange { new, from, to, .. }
            if to.is(ZoneKind::Battlefield) && from.is(ZoneKind::Graveyard) && Which::ThisOrAnother.admits(me.source, *new, || true) =>
        {
            Fired::PLAIN
        }
        _ => None,
    }
}

/// "Whenever a player casts a spell from a graveyard" (CR 601.2a, 603.2): any player, from any graveyard; the zone it was cast
/// from is recorded on the spell (`Obj::cast_from`).
fn a_player_casts_a_spell_from_a_graveyard(q: &dyn Query, _: &Asker, event: &Event) -> Option<Fired> {
    match event {
        Event::SpellCast { spell, .. } if q.obj(*spell).cast_from == Some(ZoneKind::Graveyard) => Fired::PLAIN,
        _ => None,
    }
}

/// "Draw a card." (CR 121.1)
fn draw_a_card(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    effects::draw(g, item, 1)
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(
            when_asked(EventMask::ZONE_CHANGE, this_or_another_permanent_enters_from_a_graveyard),
            draw_a_card,
            "Whenever this creature or another permanent enters from a graveyard, draw a card.",
        ),
        triggered(
            when_asked(EventMask::SPELL_CAST, a_player_casts_a_spell_from_a_graveyard),
            draw_a_card,
            "Whenever a player casts a spell from a graveyard, draw a card.",
        ),
        persist::trigger("Persist (When this creature dies, if it had no -1/-1 counters on it, return it to the battlefield under its owner's control with a -1/-1 counter on it.)"),
    ],
    ..oracle::RIVER_KELPIE
};
