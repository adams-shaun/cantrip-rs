use cantrip_api::*;
use cantrip_mechanics::{history, triggers};
use cantrip_oracle as oracle;

/// "Whenever an opponent casts their first noncreature spell each turn" (CR 603.2, 601.2i): the spell as it was cast, and
/// the first of that player's this turn, counting those cast before this creature entered (the rulings). The ability is
/// about that player (`StackItem::subject`, "that player").
fn opponents_first_noncreature_spell(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    let Event::SpellCast { spell, player, .. } = event else { return None };
    if q.chars(*spell).is(CardType::Creature) || !history::first_noncreature_spell_this_turn(q, *spell, *player) {
        return None;
    }
    triggers::an_opponent_casts_a_spell(q, me, event)
}

const PAY_OR_DRAW: Question = Question::new("Pay", "pay {cost}, or the ability's controller draws a card?", "", "Pay {cost}", "Don't pay");

/// "Draw a card unless that player pays {X}, where X is this creature's power" (CR 118.12a, 107.3c, 608.2h): X is its power
/// as the ability resolves, or as it last existed on the battlefield, and {0} when that power is negative (CR 107.1b, the
/// rulings: that player may still choose not to pay it, CR 118.5) or when it is no creature and so has none (CR 208.3,
/// 107.2). The cost is {X} at that X, a cost that contains {X}.
fn draw_unless_paid(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(payer) = item.subject.player() else { return Ok(()) };
    let x = g.chars(item.object).power.unwrap_or(0).max(0) as u32;
    if !g.may_pay(g.item_asker(item, payer), item.object, of_mana(ManaCost::defined_x(x)), &PAY_OR_DRAW)? {
        g.draw(item.controller, 1);
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        when_asked(EventMask::SPELL_CAST, opponents_first_noncreature_spell),
        draw_unless_paid,
        "Whenever an opponent casts their first noncreature spell each turn, draw a card unless that player pays {X}, where X is this creature's power.",
    )],
    ..oracle::ESPER_SENTINEL
};
