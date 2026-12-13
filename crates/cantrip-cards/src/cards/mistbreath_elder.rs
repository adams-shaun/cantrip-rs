use cantrip_api::*;
use cantrip_mechanics::{choose, effects, select, triggers};
use cantrip_oracle as oracle;

/// "Return another creature you control to its owner's hand. If you do, put a +1/+1 counter on this creature. Otherwise, you may
/// return this creature to its owner's hand." (CR 608.2c, 608.2d): nothing is targeted. As the ability resolves its
/// controller must return one of their other creatures if they control any (ruling 2024-07-26), chosen then (exactly one); the
/// counter comes if they did: "if you do" asks whether the return was begun, whatever became of it (CR 118.12), so a commander its
/// owner puts into the command zone instead (CR 903.9b) counts. Otherwise - no other creature - they may return the Elder itself,
/// a yes-or-no choice (CR 608.2d). Nothing happens to an Elder that has left the battlefield (CR 400.7).
fn return_another_or_maybe_this(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let permanents = g.permanents_of(item.controller);
    let rule = select::another_creature_permanents(select::exactly(1));
    // The rule says whether there is another creature to return; with none, nothing is returned and "otherwise" applies.
    if cantrip_api::select::first_answer(&*g, &rule, item.controller, item.object, &permanents, true).is_some_and(|cards| !cards.is_empty()) {
        let chosen = choose::select(g, item.controller, item.object, Purpose::ReturnToHand, permanents, rule)?;
        g.return_to_hand(&chosen);
        g.add_counters(item.object, CounterKind::PlusOne, 1);
    } else if effects::ask_may(g, item.controller, item.object, Purpose::ReturnToHand)? {
        g.return_to_hand(&[item.object]);
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        triggers::YOUR_UPKEEP,
        return_another_or_maybe_this,
        "At the beginning of your upkeep, return another creature you control to its owner's hand. If you do, put a +1/+1 counter on this creature. Otherwise, you may return this creature to its owner's hand.",
    )],
    ..oracle::MISTBREATH_ELDER
};
