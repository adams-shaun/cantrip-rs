use cantrip_api::*;
use cantrip_mechanics::effects::ask_may;
use cantrip_mechanics::{mana, targets, triggers};
use cantrip_oracle as oracle;

/// "Target instant or sorcery spell with a single target" (CR 115.1, 205.2a, 601.2c): a spell on the stack with the card type
/// instant or sorcery and exactly one target as it was announced.
fn instant_or_sorcery_spell_with_a_single_target(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    targets::instant_or_sorcery_spell_filter(q, asker, t) && targets::spell_with_a_single_target_filter(q, asker, t)
}

const ASK: Question = Question::new(
    "ChangeTarget",
    "change the target of the spell to this creature?",
    "Chosen as the ability resolves; only if this creature is a legal target for the spell",
    "Change the target",
    "Don't",
);

/// "When this creature enters, you may change the target of target instant or sorcery spell with a single target to this
/// creature." (CR 115.7a): asked as the ability resolves; the target changes only if this creature is still on the battlefield
/// and a legal target for the spell (ruling 2024-06-07), which `change_a_target_to` decides.
fn change_the_target_to_this(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if ask_may(g, item.controller, item.object, Purpose::Ask(&ASK))? {
        g.change_a_target_to(item.target(0), item.object, item.controller)?;
    }
    Ok(())
}

/// Hydroelectric Laboratory, the back face, played as a land (CR 712.9): "As this land enters, you may pay 3 life. If you
/// don't, it enters tapped. {T}: Add {U}."
pub static BACK: CardDef = CardDef {
    abilities: &[mana_ability(TAP, add(Mana::U), "{T}: Add {U}.")],
    enters: Some(mana::enters_tapped_unless_pay_three_life),
    ..oracle::HYDROELECTRIC_LABORATORY
};

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        triggers::THIS_ENTERS,
        change_the_target_to_this,
        "When this creature enters, you may change the target of target instant or sorcery spell with a single target to this creature.",
    )
    .targets(&[target(instant_or_sorcery_spell_with_a_single_target)])],
    back: Some(&BACK),
    ..oracle::HYDROELECTRIC_SPECIMEN
};
