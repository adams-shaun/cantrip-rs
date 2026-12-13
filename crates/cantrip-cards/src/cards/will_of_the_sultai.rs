use cantrip_api::*;
use cantrip_mechanics::{commander, effects, lands, lands_you_control, targets, trample_until_end_of_turn};
use cantrip_oracle as oracle;

/// "Target player mills three cards. Return all land cards from your graveyard to the battlefield tapped." (CR 701.17a,
/// 608.2b): the milled player is the target, the lands come back from the spell's controller's own graveyard (after the
/// mill, when that player is the controller), all together. The lands come back even when the target player is no longer
/// legal, as the spell still resolves for its other mode's target.
fn mill_and_return_lands(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    effects::target_player_mills::<3>(g, item)?;
    lands::return_all_land_cards_from_graveyard_tapped(g, item.controller)
}

/// "Put X +1/+1 counters on target creature, where X is the number of lands you control. It gains trample until end of
/// turn." (CR 608.2h, 122.1a, 611.2a): X is counted once, as this resolves (after the lands of the first mode have come
/// back); the counters stay, the trample ends with the turn. Nothing happens if the creature is no longer legal (CR
/// 608.2b).
fn counters_and_trample(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(creature) = targets::object(g, item, 0) else { return Ok(()) };
    let x = lands_you_control(g, item.controller) as i32;
    g.add_counters(creature, CounterKind::PlusOne, x);
    trample_until_end_of_turn(g, item.object, creature);
    Ok(())
}

/// "Choose one. If you control a commander as you cast this spell, you may choose both instead." (CR 601.2b, 700.2): one
/// mode, or either or both while the condition holds as the modes are chosen - any player's commander counts (CR
/// 903.3d). Both run in printed order (CR 608.2c), each with its own target in slot 0 (CR 700.2c).
static MODAL: ModalDef = modes(&[
    mode(mill_and_return_lands, "Target player mills three cards. Return all land cards from your graveyard to the battlefield tapped.")
        .targets(&[targets::PLAYER]),
    mode(counters_and_trample, "Put X +1/+1 counters on target creature, where X is the number of lands you control. It gains trample until end of turn.")
        .targets(&[targets::CREATURE]),
])
.up_to_if(commander::you_control_a_commander, 2);

pub static CARD: CardDef = CardDef { spell: Some(SpellDef::MODAL), modal: Some(&MODAL), ..oracle::WILL_OF_THE_SULTAI };
