use cantrip_api::*;
use cantrip_mechanics::effects::{self, ask_may};
use cantrip_mechanics::{history, top_of_library, triggers};
use cantrip_oracle as oracle;

/// "Whenever you scry or surveil" (CR 701.22d, 701.25d: once the scry or surveil is complete, whatever made its
/// controller do it). "Do this only once each turn" (CR 603.2h, `history::done_this_turn`): once its controller casts a card
/// with it, the ability doesn't trigger again that turn (the ruling). That ability alone: the words refer "only to the ability
/// it is attached to, not other instances of the same ability" (Riveteers Ascendancy's ruling), so another Planetarium, or
/// this one come back as a new object (CR 400.7), has its own.
fn you_scry_or_surveil_not_yet_cast(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    triggers::you_scry_or_surveil(q, me, event).filter(|_| !history::done_this_turn(q, me))
}

/// "Look at the top card of your library. You may cast that card without paying its mana cost. Do this only once each
/// turn." The card is looked at whatever happens next (an empty library shows nothing). It is cast as the ability
/// resolves or not at all (CR 608.2g, the ruling), its targets chosen and its mandatory additional costs paid as for any
/// cast, X being 0 (CR 118.9, 107.3b); a land can't be cast. A trigger already on the stack when a card is cast with
/// another of the same ability looks at the top card and offers no cast: with several on the stack, it is done for only one
/// (Riveteers Ascendancy's ruling). Its source having left the battlefield changes nothing (CR 113.7a). The question is asked
/// whatever the card is: the library is a hidden zone (CR 400.2), and asking only when the card can be cast would tell the
/// other players when it is a land. A yes to a card that can't be cast casts nothing, as a no does.
fn look_and_cast(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let you = item.controller;
    let Some(&top) = top_of_library(g, you, 1).first() else { return Ok(()) };
    g.look_at(you, &[top]);
    if g.history().done_by(item) {
        return Ok(());
    }
    if ask_may(g, you, top, Purpose::CastFree)? && g.cast_during_resolution(top, Some(ManaCost::ZERO))? {
        g.note_done(item);
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        ability(cost("{1}, {T}"), effects::scry_two, "{1}, {T}: Scry 2."),
        triggered(when_asked(EventMask(EventMask::SCRIED.0 | EventMask::SURVEILLED.0), you_scry_or_surveil_not_yet_cast), look_and_cast, "Whenever you scry or surveil, look at the top card of your library. You may cast that card without paying its mana cost. Do this only once each turn. (Look at the card after you scry or surveil.)"),
    ],
    ..oracle::PLANETARIUM_OF_WAN_SHI_TONG
};
