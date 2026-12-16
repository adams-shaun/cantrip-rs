use cantrip_api::*;
use cantrip_mechanics::targets;
use cantrip_oracle as oracle;

/// "Counter target spell. At the beginning of your next upkeep, pay {3}{U}{U}. If you don't, you lose the game." The
/// spell counters its target (CR 701.6), then sets up a delayed triggered ability (CR 603.7) for the first upkeep of its
/// controller's turn that has not begun yet - the next turn's, when it resolves during that player's own upkeep (CR 503.1).
/// It is set up whether or not the target could be countered (the ruling: a spell that can't be countered still leaves
/// the payment owed); a spell whose target has become illegal does not resolve at all (CR 608.2b), and sets up nothing.
/// The ability is the card the resolving spell is, so a copy owes its own payment, controlled by the copy's controller
/// (CR 707.10, 603.7d).
fn effect(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    cantrip_mechanics::counter_target(g, item, 0);
    g.delayed_trigger(
        DelayedWhen::Step { step: Step::Upkeep, on_turn_of: Some(item.controller) },
        item.object,
        item.controller,
        AbilityRef::delayed(item.ability.card, 0),
        Target::None,
    );
    Ok(())
}

/// "Pay {3}{U}{U}. If you don't, you lose the game." (CR 118.12, 104.3e): the ability's controller may pay as it resolves,
/// making mana while asked (CR 605.3a); one who declines, or cannot pay, loses. Passing never answers it.
fn pay_or_lose(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    static QUESTION: Question = Question::new("Pay", "pay {cost}?", "If you don't, you lose the game", "Pay {cost}", "Don't pay").no_default();
    if !g.may_pay(g.item_asker(item, item.controller), item.object, cost("{3}{U}{U}"), &QUESTION)? {
        g.lose_game(item.controller);
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    spell: spell(&[targets::SPELL], effect),
    delayed: &[delayed_trigger(pay_or_lose, "At the beginning of your next upkeep, pay {3}{U}{U}. If you don't, you lose the game.")],
    ..oracle::PACT_OF_NEGATION
};
