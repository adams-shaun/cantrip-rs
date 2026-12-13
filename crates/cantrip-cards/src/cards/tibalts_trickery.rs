use cantrip_api::*;
use cantrip_mechanics::{choose, library, same_name, targets};
use cantrip_oracle as oracle;

/// "Counter target spell. Choose 1, 2, or 3 at random. Its controller mills that many cards, then exiles cards from the top of
/// their library until they exile a nonland card with a different name than that spell. They may cast that card without paying
/// its mana cost. Then they put the exiled cards on the bottom of their library in a random order" (CR 701.6, 701.17a,
/// 701.13a, 608.2g, 118.9, 401.4).
///
/// The spell's controller is read as the spell was on the stack, before it is countered: the spell may be one that can't be
/// countered and stays, and a countered one has left. A card has "a different name" only when it shares no name with the spell
/// (CR 201.2c): a split card in the library has both its halves' names, a half on the stack only its own (CR 709.3b, 709.4a),
/// which `same_name` compares, reading a spell that has left the stack as it last was there (CR 608.2h). The number is chosen
/// once, at random, by the game (`choose_at_random`). A spell whose only target has become illegal does nothing at all
/// (CR 608.2b).
fn counter_then_mill_exile_and_cast_free(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(spell) = targets::object(g, item, 0) else { return Ok(()) };
    let victim = g.obj(spell).controller;
    g.counter(spell);
    let count = g.choose_at_random(3) as u32 + 1;
    g.mill(victim, count);
    let (exiled, hit) = library::exile_until_nonland(g, victim, None, &|q, card| !same_name(q, spell, card));
    if let Some(card) = hit {
        choose::may_cast_free_card(g, victim, item.object, card, u32::MAX, Purpose::CastFree)?;
    }
    library::rest_of_exiled_to_bottom_in_random_order(g, &exiled);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    spell: spell(&[targets::SPELL], counter_then_mill_exile_and_cast_free),
    ..oracle::TIBALTS_TRICKERY
};
