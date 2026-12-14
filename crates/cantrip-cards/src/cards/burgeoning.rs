use cantrip_api::*;
use cantrip_mechanics::{hand, triggers};
use cantrip_oracle as oracle;

/// "You may put a land card from your hand onto the battlefield." (CR 608.2d, 305.4): asked whatever the hand holds, as a hand is
/// hidden (CR 400.2); an accept with no land card there does what declining does. The land is put, not played, so it uses no land
/// play and triggers no other Burgeoning (the 2004-10-04 ruling). "You" is the ability's controller, who controlled this
/// as it triggered, whoever controls it by now (CR 603.3a).
fn may_put_a_land_from_hand(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    hand::may_put_onto_battlefield(g, item.controller, item.object, |chars| chars.is(CardType::Land))?;
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        triggers::AN_OPPONENT_PLAYS_A_LAND,
        may_put_a_land_from_hand,
        "Whenever an opponent plays a land, you may put a land card from your hand onto the battlefield.",
    )],
    ..oracle::BURGEONING
};
