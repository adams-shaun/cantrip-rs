use cantrip_api::*;
use cantrip_mechanics::triggers::THIS_DIES;
use cantrip_mechanics::{delayed, effects, mana, targets};
use cantrip_oracle as oracle;

/// "Choose target creature. You lose 2 life. Until end of turn, that creature gains 'When this creature dies, return it to
/// the battlefield tapped under its owner's control.'" (CR 608.2c, 611.2a): the instructions in order, the granted ability
/// the card's delayed ability number 0, the creature's own until the cleanup step. With its only target illegal the spell
/// does not resolve and no life is lost (CR 608.2b, the ruling of 2020-09-25).
fn lose_two_life_then_that_creature_gains_its_return(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.lose_life(item.controller, 2);
    delayed::first_target_gains_its_delayed_ability_until_end_of_turn(g, item)
}

/// Malakir Mire, the back face, played as a land (CR 712.9): "This land enters tapped. {T}: Add {B}."
pub static BACK: CardDef = CardDef {
    abilities: &[mana_ability(TAP, add(Mana::B), "{T}: Add {B}.")],
    enters: Some(mana::enters_tapped),
    ..oracle::MALAKIR_MIRE
};

pub static CARD: CardDef = CardDef {
    spell: spell(&[targets::CREATURE], lose_two_life_then_that_creature_gains_its_return),
    delayed: &[triggered(THIS_DIES, effects::return_it_tapped, "When this creature dies, return it to the battlefield tapped under its owner's control.")],
    back: Some(&BACK),
    ..oracle::MALAKIR_REBIRTH
};
