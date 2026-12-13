//! Rad counters (CR 122.1i, 729): the instruction that gives them to every player. A player gets them one at a time
//! through `Game::give_rad`; the rules' own triggered ability that mills a player with them is the core's
//! (`cantrip_api::intrinsic::RADIATION`).

use cantrip_api::*;

/// "Each player gets N rad counters" (CR 122.1i, 101.4): every player in the game, in APNAP order, gets them in one
/// simultaneous placement (`Game::give_rad_together`) - not one player after another - so each player's replacement effects
/// apply as for counters put together (CR 616.1) and "whenever a player gets one or more counters" sees one batch (CR
/// 603.2c). The Wise Mothman (one), Screeching Scorchbeast (two), Vault 12: The Necropolis (three), Megaton's Fate (four)
/// and Nuclear Fallout (X) print it.
pub fn each_player_gets(g: &mut dyn Game, n: u32) {
    let gifts: Vec<(PlayerId, u32)> = g.state().apnap().map(|p| (p, n)).collect();
    g.give_rad_together(&gifts);
}
