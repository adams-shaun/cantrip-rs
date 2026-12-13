use cantrip_api::*;
use cantrip_mechanics::{library, targets};
use cantrip_oracle as oracle;

/// "Target player mills two cards. If two cards that share a color were milled this way, repeat this process." (CR 701.17a,
/// 608.2c): each pass is one simultaneous mill, and any two of the cards milled that share a color repeat it, however many a
/// replacement effect made it (The Water Crystal) and wherever they went (CR 701.17c: Rest in Peace exiles them). Colorless cards
/// share no color (CR 105.2c), and one card milled or none, the library being short, is no two cards. Each pass that repeats
/// left two cards or more in a graveyard or exile, so it ends: one shuffled back into the library instead (Progenitus) is not
/// among the cards `Game::mill` returns.
fn grind(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(who) = item.target(0).player() else { return Ok(()) };
    loop {
        let milled = g.mill(who, 2);
        if !library::two_milled_cards_share(&milled, |a, b| g.chars(a).colors.intersects(g.chars(b).colors)) {
            return Ok(());
        }
    }
}

pub static CARD: CardDef = CardDef {
    abilities: &[ability(cost("{3}, {T}"), grind, "{3}, {T}: Target player mills two cards. If two cards that share a color were milled this way, repeat this process.")
        .targets(&[targets::PLAYER])],
    ..oracle::GRINDSTONE
};
