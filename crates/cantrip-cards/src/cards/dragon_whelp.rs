use cantrip_api::*;
use cantrip_mechanics::{delayed, effects, history};
use cantrip_oracle as oracle;

/// Each resolution counts the activations of this ability this turn (CR 608.2c, 603.7): of that instance of it (CR 113.2c), a
/// creature that became a copy of a Dragon Whelp again having another.
fn pump_and_schedule(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    effects::this_gets::<1, 0>(g, item)?;
    g.end_sentence();
    let asker = Asker { instance: Some(item.asked()), ..Asker::new(item.object, item.controller) };
    if history::this_ability_activations_this_turn(g, &asker) >= 4 {
        delayed::at_next_end_step(g, item, 0, Target::None);
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[ability(cost("{R}"), pump_and_schedule, "{R}: This creature gets +1/+0 until end of turn. If this ability has been activated four or more times this turn, sacrifice this creature at the beginning of the next end step.")],
    delayed: &[delayed_trigger(effects::sacrifice_self, "If this ability has been activated four or more times this turn, sacrifice this creature at the beginning of the next end step.")],
    ..oracle::DRAGON_WHELP
};
