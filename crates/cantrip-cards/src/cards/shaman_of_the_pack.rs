use cantrip_api::*;
use cantrip_mechanics::triggers::THIS_ENTERS;
use cantrip_mechanics::{permanents_with_subtype_you_control, targets};
use cantrip_oracle as oracle;

/// "When this creature enters, target opponent loses life equal to the number of Elves you control." (CR 119.3, 608.2h): the
/// Elves are counted as the ability resolves, every permanent that is an Elf as the layers give it - a noncreature Elf too,
/// and this creature if it is still on the battlefield - and "you" is the ability's controller (CR 109.5), whoever controls
/// or has left the Shaman by then. The word "Elves" is read through the Shaman's words (CR 612); the trigger on the stack keeps
/// it whatever happens to the Shaman (CR 113.7a). With its target gone nothing happens (CR 608.2b).
fn opponent_loses_life_for_elves(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(opponent) = targets::player(g, item, 0) else { return Ok(()) };
    let elf = g.words(item.object).subtype(Subtype::Elf);
    let elves = permanents_with_subtype_you_control(g, item.controller, elf) as i32;
    g.lose_life(opponent, elves);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        THIS_ENTERS,
        opponent_loses_life_for_elves,
        "When this creature enters, target opponent loses life equal to the number of Elves you control.",
    )
    .targets(&[targets::OPPONENT])],
    ..oracle::SHAMAN_OF_THE_PACK
};
