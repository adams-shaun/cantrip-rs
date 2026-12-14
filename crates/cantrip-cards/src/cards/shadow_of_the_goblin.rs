use cantrip_api::*;
use cantrip_mechanics::{cast_from_outside_your_hand, discard_chosen, effects, history, triggers};
use cantrip_oracle as oracle;

/// "Discard a card. If you do, draw a card" (CR 701.9, 608.2c): the controller chooses a card of their hand and discards it, an
/// empty hand being asked nothing; the draw follows a card actually discarded.
fn discard_to_draw(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if !discard_chosen(g, item.controller, item.object, 1)?.is_empty() {
        g.draw(item.controller, 1);
    }
    Ok(())
}

/// "Whenever you play a land or cast a spell from anywhere other than your hand" (CR 601.2a, 305.1, 603.2): a land its controller
/// played (`triggers::land_played_by`) from any zone but their hand, or a spell they cast, from anywhere but their own hand
/// (`cast_from_outside_your_hand`) - the graveyard, exile, the top of the library, another player's hand (CR 400.3). A copy of a
/// spell is not cast, so it does not trigger.
fn you_play_a_land_or_cast_a_spell_from_outside_your_hand(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    match event {
        Event::SpellCast { spell, player, .. }
            if *player == me.controller && cast_from_outside_your_hand(q, *spell, me.controller) =>
        {
            Fired::PLAIN
        }
        _ => {
            let land = triggers::land_played_by(me.controller, event)?;
            history::land_played_from(q, land).filter(|&from| from != Zone::hand(me.controller)).and(Fired::PLAIN)
        }
    }
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(
            triggers::YOUR_FIRST_MAIN_PHASE,
            discard_to_draw,
            "Unreliable Visions \u{2014} At the beginning of your first main phase, discard a card. If you do, draw a card.",
        ),
        triggered(
            when_asked(EventMask(EventMask::SPELL_CAST.0 | EventMask::LAND_PLAYED.0), you_play_a_land_or_cast_a_spell_from_outside_your_hand),
            |g, item| {
                effects::damage_each_opponent(g, item, 1);
                Ok(())
            },
            "Undying Vengeance \u{2014} Whenever you play a land or cast a spell from anywhere other than your hand, this enchantment deals 1 damage to each opponent.",
        ),
    ],
    ..oracle::SHADOW_OF_THE_GOBLIN
};
