use cantrip_api::*;
use cantrip_mechanics::{counter_unless_wording, targets, COUNTERED_AND_EXILED_UNLESS_PAID};
use cantrip_oracle as oracle;

/// "Counter target spell unless its controller pays {X}. If that spell is countered this way, exile it instead of putting
/// it into its owner's graveyard" (CR 118.12, 107.3a): X is the value chosen as this was cast, paid as the {X} it is
/// (`ManaCost::defined_x`), and the payment is asked even when it is {0} (CR 118.5).
fn effect(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(spell) = targets::object(g, item, 0) else { return Ok(()) };
    let payer = g.controller(spell);
    let wording = counter_unless_wording(Target::Object(spell), &COUNTERED_AND_EXILED_UNLESS_PAID);
    if !g.may_pay_worded(g.item_asker(item, payer), spell, of_mana(ManaCost::defined_x(item.x as u32)), wording)? {
        g.counter_to(spell, CounterTo::Exile);
    }
    Ok(())
}

pub static CARD: CardDef = CardDef { spell: spell(&[targets::SPELL], effect), ..oracle::SYNCOPATE };
