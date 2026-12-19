use cantrip_api::*;
use cantrip_mechanics::{history, targets};
use cantrip_oracle as oracle;

/// "Up to one other target artifact or enchantment" (CR 115.3, 601.2c): "other" is part of the second slot's targeting
/// criteria, so the object chosen for the first target is not one of them.
fn other_artifact_or_enchantment(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    (targets::ARTIFACT_OR_ENCHANTMENT.filter)(q, asker, t) && !q.chosen_targets().contains(&t)
}

/// "Exile target artifact or enchantment. If you cast this spell during your main phase, you may exile up to one other
/// target artifact or enchantment" (CR 701.13a, 608.2b, 601.2i): the first target is exiled whatever the step; the second only
/// when its controller cast this spell during their own main phase - the cast record's fact, so a copy never has it, nor does
/// the new controller of a spell taken over on the stack (CR 109.5) - and one was chosen (ruling 2021-03-19: the slot may
/// always be targeted, and the card simply is not exiled otherwise).
fn effect(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(first) = targets::object(g, item, 0) {
        g.exile(first);
    }
    if history::you_cast_it_and_the_fact_held(g, item.object, item.controller)
        && let Some(second) = targets::object(g, item, 1)
    {
        g.exile(second);
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    spell: spell(&[targets::ARTIFACT_OR_ENCHANTMENT, up_to_one(other_artifact_or_enchantment)], effect),
    cast_fact: Some(history::cast_during_your_main_phase),
    ..oracle::RETURN_TO_DUST
};
