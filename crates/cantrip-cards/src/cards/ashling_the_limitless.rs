use cantrip_api::*;
use cantrip_mechanics::{cast_from_your_hand, copy, delayed, evoke, targets, triggers};
use cantrip_oracle as oracle;

/// "Elemental permanent spells you cast": a permanent card (CR 110.4a) with the creature type Elemental, read through the words of
/// this card's text (CR 612), as the face being cast - a card cast face down has no creature type.
fn elemental_permanent(q: &dyn Query, asker: &Asker, card: ObjectId) -> bool {
    let chars = q.chars(card);
    targets::is_permanent_card(&chars) && chars.has_subtype(q.words(asker.source).subtype(Subtype::Elemental))
}

/// "Elemental permanent spells you cast from your hand gain evoke {4} as you cast them" (CR 702.74a, 610.5): the spell, on the stack,
/// is cast by this card's controller from their hand (`cast_from_your_hand`), whatever it is cast for.
fn gains_evoke(q: &dyn Query, asker: &Asker, spell: ObjectId, caster: PlayerId) -> bool {
    caster == asker.controller && cast_from_your_hand(q, spell, caster) && elemental_permanent(q, asker, spell)
}

/// The evoke cost {4} (CR 702.74a, 118.9) of such a card in the hand of this card's controller, cast by them.
fn evoke_cost(q: &dyn Query, asker: &Asker, card: ObjectId, caster: PlayerId) -> Option<Cost> {
    (caster == asker.controller && elemental_permanent(q, asker, card)).then(|| Cost::mana(mana("{4}")))
}

/// "Whenever you sacrifice a nontoken Elemental" (CR 701.21a, 603.10a): a permanent of yours a sacrifice moved from the battlefield,
/// read as it last was there (this creature sacrificed with others sees them), that was no token. The trigger is about it. One
/// for each, however many are sacrificed together (CR 603.2c).
fn you_sacrifice_a_nontoken_elemental(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    let sacrificed = triggers::sacrificed_by(q, me.controller, event)?;
    let elemental = q.chars(sacrificed).has_subtype(q.words(me.source).subtype(Subtype::Elemental));
    if elemental && !q.obj(sacrificed).token { Fired::about(Target::Object(sacrificed)) } else { None }
}

/// "Create a token that's a copy of it. The token gains haste until end of turn. At the beginning of your next end step, sacrifice it
/// unless you pay {W}{U}{B}{R}{G}" (CR 707.2, 111.1, 603.7): the copiable values of the sacrificed permanent as it last existed on the
/// battlefield (CR 608.2h) - a copy of what it copied, with {X} 0 - and the delayed ability about the token, for the end step of the
/// controller of this ability.
fn copy_it(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(sacrificed) = item.subject.object() else { return Ok(()) };
    let values = g.copiable_values(sacrificed);
    let tokens = copy::create_token_copy_with_haste(g, item, values, Duration::EndOfTurn)?;
    delayed::at_your_next_end_step_about(g, item, 1, &tokens);
    Ok(())
}

/// "Sacrifice it unless you pay {W}{U}{B}{R}{G}" (CR 118.12a, 701.21a): this ability's controller pays or sacrifices the token, which
/// they can't if another player controls it by now (`delayed::sacrifice_created`). The question is asked whether the token is still
/// there or not. Where more than one was created (Anointed Procession), one payment is for all of them, and the question says so.
fn sacrifice_unless_pay(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    static IT: Question = Question::new("Pay", "pay {cost}?", "If you don't, sacrifice {subject} if you control it", "Pay {cost}", "Don't pay").no_default();
    static EACH: Question =
        Question::new("Pay", "pay {cost}?", "If you don't, sacrifice each {subject} token created with it that you control", "Pay {cost}", "Don't pay").no_default();
    let (token, question) = match *g.event_objects(item) {
        [] => return Ok(()),
        [token] => (token, &IT),
        [token, ..] => (token, &EACH),
    };
    if !g.may_pay(g.item_asker(item, item.controller), token, cost("{W}{U}{B}{R}{G}"), question)? {
        delayed::sacrifice_created(g, item)?;
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    granted_ways: &[evoke::granted(evoke_cost, "Evoke {4}")],
    spell_gains: &[SpellGain { gains: gains_evoke, ability: 0 }],
    abilities: &[triggered(
        when_asked(EventMask::ZONE_CHANGE, you_sacrifice_a_nontoken_elemental),
        copy_it,
        "Whenever you sacrifice a nontoken Elemental, create a token that's a copy of it. The token gains haste until end of turn. At the beginning of your next end step, sacrifice it unless you pay {W}{U}{B}{R}{G}.",
    )],
    delayed: &[
        evoke::GIVEN_SACRIFICE,
        delayed_trigger(sacrifice_unless_pay, "At the beginning of your next end step, sacrifice it unless you pay {W}{U}{B}{R}{G}."),
    ],
    ..oracle::ASHLING_THE_LIMITLESS
};
