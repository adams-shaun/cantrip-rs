use cantrip_api::*;
use cantrip_mechanics::{effects, sacrifice_chosen, targets, triggers, Declined};
use cantrip_oracle as oracle;

/// The caster may sacrifice a land to prevent the spell being countered (CR 118.12, 701.6a). The sacrifice is offered all
/// the same when Mana Vortex can't be countered (CR 101.2) or has already left the stack (countered in response), where not
/// sacrificing counters nothing (CR 118.12a), in words that say so.
fn counter_unless_sacrifice_land(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let wording = Wording::chosen(&PAY_QUESTION, Target::Object(item.object), words);
    if !g.may_pay_worded(g.item_asker(item, item.controller), item.object, sacrifice(1, targets::filters::land), wording)? {
        g.counter(item.object);
    }
    Ok(())
}

/// What not sacrificing does as the payment asks, each time (a mana ability activated while it is paid may change it).
/// Mana Vortex is a spell, never an ability.
fn words(g: &dyn Game, vortex: Target, question: &'static Question) -> &'static Question {
    match Declined::now(g, vortex) {
        Declined::Countered | Declined::AbilityCountered => question,
        Declined::CantBeCountered | Declined::AbilityCantBeCountered => &PAY_QUESTION_UNCOUNTERABLE,
        Declined::NothingLeft => &PAY_QUESTION_NOTHING_LEFT,
    }
}

static PAY_QUESTION: Question = Question::new(
    "Pay",
    "sacrifice a land, or counter {subject}?",
    "",
    "Sacrifice a land",
    "Counter {subject}",
).no_default();

static PAY_QUESTION_UNCOUNTERABLE: Question =
    Question::new("Pay", "sacrifice a land? {subject} can't be countered", "Not sacrificing counters nothing", "Sacrifice a land", "Don't sacrifice")
        .no_default();

static PAY_QUESTION_NOTHING_LEFT: Question =
    Question::new("Pay", "sacrifice a land? There is nothing left to counter", "Not sacrificing counters nothing", "Sacrifice a land", "Don't sacrifice")
        .no_default();

/// The active player sacrifices a land of their choice (CR 701.21a).
fn player_sacrifices_land(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(player) = item.subject.player() else { return Ok(()) };
    sacrifice_chosen(g, player, item.object, 1, |chars| chars.is(CardType::Land))?;
    Ok(())
}

/// This is a state trigger, not an intervening-if condition (CR 603.8).
fn no_lands(q: &dyn Query, _: &Asker) -> bool {
    !q.state().battlefield().iter().any(|&id| q.chars(id).is(CardType::Land))
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(triggers::CAST_THIS_SPELL, counter_unless_sacrifice_land,
            "When you cast this spell, counter it unless you sacrifice a land."),
        triggered(triggers::EACH_PLAYERS_UPKEEP, player_sacrifices_land,
            "At the beginning of each player's upkeep, that player sacrifices a land of their choice."),
        state_triggered(no_lands, effects::sacrifice_self,
            "When there are no lands on the battlefield, sacrifice this enchantment."),
    ],
    ..oracle::MANA_VORTEX
};
