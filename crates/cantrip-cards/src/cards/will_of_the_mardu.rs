use cantrip_api::*;
use cantrip_mechanics::{commander, creatures_you_control, effects, mobilize, targets, tokens};
use cantrip_oracle as oracle;

/// "Create a number of 1/1 red Warrior creature tokens equal to the number of creatures target player controls" (CR 111.1,
/// 608.2h): the creatures that player controls as this resolves, read through the layers, the tokens made together and
/// under the spell's controller. Nothing happens if the player is no longer a legal target (CR 608.2b).
fn create_warriors(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(player) = targets::player(g, item, 0) else { return Ok(()) };
    let count = creatures_you_control(g, player) as u32;
    tokens::create(g, item.controller, &mobilize::WARRIOR, count)?;
    Ok(())
}

/// "Choose one. If you control a commander as you cast this spell, you may choose both instead." (CR 601.2b, 700.2): one
/// mode, or either or both while the condition holds as the modes are chosen. Both run in printed order (CR 608.2c), each
/// with its own target in slot 0 (CR 700.2c).
static MODAL: ModalDef = modes(&[
    mode(create_warriors, "Create a number of 1/1 red Warrior creature tokens equal to the number of creatures target player controls.")
        .targets(&[targets::PLAYER]),
    mode(effects::damage_first_target_by_creatures_you_control, "Will of the Mardu deals damage to target creature equal to the number of creatures you control.")
        .targets(&[targets::CREATURE]),
])
.up_to_if(commander::you_control_a_commander, 2);

pub static CARD: CardDef = CardDef { spell: Some(SpellDef::MODAL), modal: Some(&MODAL), ..oracle::WILL_OF_THE_MARDU };

pub static EXTRA: &[&CardDef] = &[&mobilize::WARRIOR];
