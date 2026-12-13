use cantrip_api::*;
use cantrip_oracle as oracle;

/// "Each player discards all the cards in their hand, then draws that many cards minus one." Every hand goes at once
/// (CR 701.9a, 101.4), nobody choosing; "that many" is what each player discarded by it, wherever a replacement put the
/// cards (madness, CR 702.35a), and a card a replacement kept in a hand is not counted (CR 101.2). A negative number of
/// cards is zero cards: a player who discarded one or none draws none (CR 107.1b). Then each player draws their own
/// number, the active player first (CR 121.2c).
fn each_player_discards_then_draws_that_many_minus_one(g: &mut dyn Game, _: &StackItem) -> Result<(), Suspend> {
    let players: Vec<PlayerId> = g.state().apnap().collect();
    let hands: Vec<ObjectId> = players.iter().flat_map(|&p| g.state().zone(Zone::hand(p)).to_vec()).collect();
    let discarded = g.discard_together(&hands);
    for &p in &players {
        let count = discarded.iter().filter(|&&card| g.obj(card).owner == p).count() as u32;
        g.draw(p, count.saturating_sub(1));
    }
    Ok(())
}

pub static CARD: CardDef = CardDef { spell: spell(&[], each_player_discards_then_draws_that_many_minus_one), ..oracle::DARK_DEAL };
