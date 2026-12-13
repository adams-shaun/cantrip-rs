use cantrip_api::*;
use cantrip_mechanics::{effects, select, targets};
use cantrip_oracle as oracle;

const ASK: Question = Question::new("CopySpell", "copy this spell?", "You may choose a new target for the copy", "Copy it", "Don't copy").no_default();

/// "Return target nonland permanent to its owner's hand. Then that permanent's controller may sacrifice a land of their
/// choice. If the player does, they may copy this spell and may choose a new target for that copy." The controller is the
/// one the permanent had as the spell resolves, read before it leaves (CR 608.2h, 400.7): a token, or a permanent whose
/// return was replaced, has one still. Sacrificing is chosen as the spell resolves and may be declined (CR 608.2d); only
/// a player who did so is offered the copy (CR 118.12), and the copy is a second, separate choice (CR 707.10,
/// 707.10c). A target that has become illegal makes the whole spell fizzle (CR 608.2b).
fn effect(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(permanent) = targets::object(g, item, 0) else { return Ok(()) };
    let controller = g.controller(permanent);
    g.return_to_hand(&[permanent]);
    if effects::may_sacrifice(g, controller, item.object, select::LAND_CARD)?.is_empty() {
        return Ok(());
    }
    if effects::ask_may(g, controller, item.object, Purpose::Ask(&ASK))? {
        g.copy_spell(item.object, controller, true)?;
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    spell: spell(&[targets::NONLAND_PERMANENT], effect),
    ..oracle::CHAIN_OF_VAPOR
};
