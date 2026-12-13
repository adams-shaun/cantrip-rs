use cantrip_api::*;
use cantrip_mechanics::triggers::{LANDFALL, YOUR_END_STEP};
use cantrip_mechanics::{effects, top_of_library};
use cantrip_oracle as oracle;

/// "Exile the top card of your library. You may play that card for as long as it remains exiled" (CR 406.3, 607.2a, 611.2b, 305.2a):
/// the card is exiled face up and linked to this enchantment's text for its end step ability to find; its controller may play
/// it - a land as a land play too - while it stays in exile, whatever becomes of the enchantment (ruling 2020-09-25).
fn exile_top_card_play_it(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let top = top_of_library(g, item.controller, 1);
    for card in g.exile_with(&top, g.linked(item), false) {
        g.allow_play(card, item.controller, PlayGrant { lands: true, expiry: Expiry::Never, ..PlayGrant::CAST });
    }
    Ok(())
}

/// The intervening "if there are cards exiled with this enchantment" (CR 603.4), checked as it triggers and as it resolves.
fn cards_exiled_with_this(q: &dyn Query, asker: &Asker) -> bool {
    !q.exiled_with(q.linked_to(asker)).is_empty()
}

/// "Put them into their owner's graveyard, then this enchantment deals that much damage to each opponent" (CR 608.2c, 120.3a):
/// every card still exiled with this enchantment goes to its owner's graveyard together, and the damage is the number of cards
/// moved, one a replacement exiled again instead among them (`effects::moved_this_way`; the 2020-09-25 ruling, "2 life for each card
/// put into its owner's graveyard", is about the doubled loss of Two-Headed Giant). A card already played is no longer linked.
fn put_them_into_graveyards_then_damage(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let exiled = g.exiled_with(g.linked(item));
    let moved = effects::moved_this_way(g, &exiled, |g| {
        g.put_into_graveyard(&exiled);
    });
    effects::damage_each_opponent(g, item, moved.len() as u32);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(
            LANDFALL,
            exile_top_card_play_it,
            "Landfall — Whenever a land you control enters, exile the top card of your library. You may play that card for as long as it remains exiled.",
        ),
        triggered(
            YOUR_END_STEP,
            put_them_into_graveyards_then_damage,
            "At the beginning of your end step, if there are cards exiled with this enchantment, put them into their owner's graveyard, then this enchantment deals that much damage to each opponent.",
        )
        .condition(cards_exiled_with_this),
    ],
    ..oracle::VALAKUT_EXPLORATION
};
