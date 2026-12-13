use cantrip_api::*;
use cantrip_mechanics::effects::moved_this_way;
use cantrip_mechanics::library::ask_library_order;
use cantrip_mechanics::triggers;
use cantrip_oracle as oracle;

/// "At the beginning of each player's draw step, that player puts the cards in their hand on the bottom of their library in any order,
/// then draws that many cards." (CR 504.1, 603.2, 401.4, 121.2a): that player - the one whose draw step began, whoever controls the
/// Box - orders their whole hand (nobody else is asked, nothing is revealed: CR 401.4, 400.2), the cards move together, and "that many"
/// is how many moved, a commander put into the command zone instead (CR 903.9b) among them (`moved_this_way`): an empty hand draws
/// none (so does a player who left the game, whose cards left with them, CR 800.4a), and a library that had fewer cards than the
/// hand held draws the cards just put there.
fn effect(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(player) = item.subject.player() else { return Ok(()) };
    let hand = g.state().zone(Zone::hand(player)).to_vec();
    let order = ask_library_order(g, player, item.object, &hand, DestinationKind::LibraryBottom)?;
    let moved = moved_this_way(g, &order, |g| {
        g.put_into_library(&order, LibraryPlace::Bottom);
    });
    g.draw(player, moved.len() as u32);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        when(EventMask::STEP_BEGAN, triggers::each_players_draw_step),
        effect,
        "At the beginning of each player's draw step, that player puts the cards in their hand on the bottom of their library in any order, then draws that many cards.",
    )],
    ..oracle::TEFERIS_PUZZLE_BOX
};
