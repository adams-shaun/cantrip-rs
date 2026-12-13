use cantrip_api::*;
use cantrip_mechanics::{bargain, discover, library, select};
use cantrip_oracle as oracle;

/// "Search your library for a card, exile it face down, then shuffle. If this spell was bargained, you may cast the
/// exiled card without paying its mana cost if that spell's mana value is 4 or less. Put the exiled card into your hand
/// if it wasn't cast this way."
///
/// The search names no quality, so a card is found whenever the library has one (CR 701.23b). The searcher looked at it
/// before exiling it face down, and may go on looking (CR 406.3). It is cast face up (CR 406.3a-b) with the mana value
/// asked of the resulting spell, X being zero (CR 118.9, 202.3). Bargained, the "you may cast" is asked whatever the card
/// is: it is hidden from the other players (CR 400.2, 406.3), and asking only when it could be cast would tell them it is
/// a spell of mana value 4 or less. A yes to a card that can't be cast that way (a land, mana value 5 or more, no legal
/// target) casts nothing, and it goes into the hand as after a no.
fn effect(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let you = item.controller;
    let found = library::search(g, you, you, item.object, SearchDestination::ExileFaceDown, select::CARD)?;
    let mut exiled = None;
    if let Some(&card) = found.first() {
        let new = g.exile_face_down(&[card], None);
        g.look_at(you, &new);
        exiled = new.first().copied().filter(|&c| g.obj(c).zone.is(ZoneKind::Exile));
    }
    g.shuffle(you);
    let Some(card) = exiled else { return Ok(()) };
    if bargain::bargained(item) {
        // "If that spell's mana value is 4 or less": the face it is cast as is the spell (CR 709.3b, 716.3b).
        if discover::may_cast_free(g, you, card, 4)? {
            return Ok(());
        }
    }
    if library::is_still_exiled(g, card) {
        g.return_to_hand(&[card]);
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    spell: spell(&[], effect),
    optional_cost: Some(bargain::OPTIONAL_COST),
    labels: bargain::LABELS,
    ..oracle::BESEECH_THE_MIRROR
};
