use cantrip_api::*;
use cantrip_mechanics::{countered_unless_paid, targets};
use cantrip_oracle as oracle;

/// The spell's controller may pay either cost; otherwise the spell is countered (CR 118.12a, 701.6a). A spell that can't be
/// countered (CR 101.2) is asked both all the same, in words that say so.
fn counter_unless_paid(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(spell) = targets::object(g, item, 0) else { return Ok(()) };
    let payer = g.controller(spell);
    let black = Wording::chosen(&PAY_BLACK, Target::Object(spell), black_words);
    if !g.may_pay_worded(g.item_asker(item, payer), spell, cost("{B}"), black)?
        && !g.may_pay_worded(g.item_asker(item, payer), spell, cost("{3}"), countered_unless_paid(Target::Object(spell)))?
    {
        g.counter(spell);
    }
    Ok(())
}

/// The {B} question's words as it asks, each time (a mana ability may change them while it is paid): paying saves the spell
/// only while it can be countered (CR 101.2).
fn black_words(g: &dyn Game, spell: Target, question: &'static Question) -> &'static Question {
    if g.can_be_countered(spell) { question } else { &PAY_BLACK_UNCOUNTERABLE }
}

static PAY_BLACK: Question = Question::new(
    "Pay",
    "pay {cost} to save {subject}, or consider paying {3} instead?",
    "",
    "Pay {cost}",
    "Consider {3}",
);

static PAY_BLACK_UNCOUNTERABLE: Question = Question::new(
    "Pay",
    "pay {cost}, or consider paying {3} instead? {subject} can't be countered",
    "",
    "Pay {cost}",
    "Consider {3}",
);

pub static CARD: CardDef = CardDef {
    abilities: &[ability(
        cost("{1}{B}"),
        counter_unless_paid,
        "{1}{B}: Counter target black spell unless that spell's controller pays {B} or {3}.",
    ).targets(&[targets::spell_of_either_color::<{ Color::Black as u8 }, { Color::Black as u8 }>()])],
    ..oracle::THRULL_WIZARD
};
