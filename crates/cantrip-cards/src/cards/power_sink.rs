use cantrip_api::*;
use cantrip_mechanics::targets;
use cantrip_oracle as oracle;

/// The controller is remembered before countering changes the spell's zone (CR 400.7, 118.12). The payment is {X} at the X
/// this was cast with (CR 107.3a): a cost that contains {X}.
fn effect(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(spell) = targets::object(g, item, 0) else { return Ok(()) };
    let payer = g.controller(spell);
    let wording = Wording::chosen(&PAY_QUESTION, Target::Object(spell), words);
    let paid = g.may_pay_worded(g.item_asker(item, payer), spell, of_mana(ManaCost::defined_x(item.x as u32)), wording)?;
    if !paid {
        g.counter(spell);
    }
    g.end_sentence();
    if !paid {
        let lands: Vec<ObjectId> = g.state().battlefield().iter().copied().filter(|&id| {
            let chars = g.chars(id);
            g.controller(id) == payer && chars.is(CardType::Land)
                && chars.abilities().any(|a| {
                    g.activated_ability(a).is_some_and(|d| !d.special_action && d.is_mana_ability())
                        || g.triggered_ability(a).is_some_and(|d| d.mana_ability)
                })
        }).collect();
        g.tap_together_by_controllers(&lands);
        g.empty_mana_pool(payer);
    }
    Ok(())
}

/// What declining does as the payment asks, each time (a mana ability may change it while it is paid): a spell that can't be
/// countered stays (CR 101.2), and the rest still happens.
fn words(g: &dyn Game, spell: Target, question: &'static Question) -> &'static Question {
    if g.can_be_countered(spell) { question } else { &PAY_QUESTION_UNCOUNTERABLE }
}

static PAY_QUESTION: Question = Question::new(
    "Countered",
    "pay {cost}?",
    "If you decline, {subject} is countered; tap all lands with mana abilities you control and lose all unspent mana",
    "Pay {cost}",
    "Decline",
);

static PAY_QUESTION_UNCOUNTERABLE: Question = Question::new(
    "Countered",
    "pay {cost}?",
    "If you decline, tap all lands with mana abilities you control and lose all unspent mana; {subject} can't be countered",
    "Pay {cost}",
    "Decline",
);

pub static CARD: CardDef = CardDef { spell: spell(&[targets::SPELL], effect), ..oracle::POWER_SINK };
