use cantrip_api::*;
use cantrip_mechanics::triggers::YOUR_UPKEEP;
use cantrip_oracle as oracle;

/// "This creature deals 1 damage to each opponent. You gain life equal to the damage dealt this way": the damage is
/// dealt to every opponent at once (CR 120.3), the life gained is what was actually dealt (CR 120.4b, 119.3).
fn drain_each_opponent(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let hits: Vec<_> = g.state().opponents(item.controller)
        .map(|p| (item.object, Target::Player(p), 1u32)).collect();
    let dealt = g.damage_together(&hits).into_iter().sum::<u32>();
    g.gain_life(item.controller, dealt as i32);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        YOUR_UPKEEP,
        drain_each_opponent,
        "At the beginning of your upkeep, this creature deals 1 damage to each opponent. You gain life equal to the damage dealt this way.",
    )],
    ..oracle::CREEPING_BLOODSUCKER
};
