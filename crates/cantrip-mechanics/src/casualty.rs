//! Casualty N (CR 702.153a): "As an additional cost to cast this spell, you may sacrifice a creature with power N or
//! greater," and "When you cast this spell, if a casualty cost was paid for it, copy it. If the spell has any targets, you
//! may choose new targets for the copy." Paying it follows the rules for additional costs (CR 601.2b, 601.2f-h). Casualty X
//! (Ob Nixilis, the Adversary) is the same with X announced as the spell is cast (CR 107.3a, 601.2b): the spell's X, which
//! the copy copies (CR 707.10). Ob Nixilis, the Adversary (casualty X), Illicit Shipment (casualty 3) and Rob the Archives
//! (casualty 1) print it.
//!
//! A card with casualty gives `optional::<N>()` or `X` as its `optional_cost`, two labels for the announcement ("cast
//! without casualty", then paying it) as its `labels`, and `trigger(text)` among its `abilities`. A copy made with
//! exceptions ("the copy isn't legendary and has starting loyalty X") is `trigger_with(text, effect)`, its effect the card's
//! own copy, made with `Game::copy_spell_as` and the X announced, `x(q, item)`.
//!
//! Casualty a spell has from another object (Silverquill, the Disputant: "Each instant and sorcery spell you cast has casualty
//! 1") is `granted::<N>(text)`: the giving card lists it first among its `delayed` abilities, grants it with
//! `statics::grant_delayed_ability`, and gives the two labels for the announcement as its `labels`. The core offers its cost
//! beside the spell's own (`paid_as_it_is_cast`) and each instance is paid and copies on its own (CR 702.153b), with a creature
//! of its own. Casualty X beside a kicker (the spell's X and the times it is kicked announced apart, CR 601.2b) is not built:
//! one announcement is either the kicks or the X.

use cantrip_api::*;

/// A creature with power N or greater (CR 702.153a), read as the cost is paid (CR 601.2h).
fn creature_with_power_at_least<const N: u8>(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    let chars = q.chars(id);
    chars.is(CardType::Creature) && chars.power.is_some_and(|p| p >= i32::from(N))
}

fn creature(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Creature)
}

/// Casualty N's additional cost: "you may sacrifice a creature with power N or greater".
pub const fn optional<const N: u8>() -> OptionalCost {
    OptionalCost::new(Cost::sacrifice(1, creature_with_power_at_least::<N>))
}

/// Casualty X's "sacrifice a creature with power X or greater" (CR 702.153a): one creature the caster controls whose power is X
/// or greater as it is sacrificed (CR 601.2h). X is the spell's (CR 107.3i), announced once the intention to pay is (CR
/// 601.2b), and the power is read only as the cost is paid, after the mana abilities activated while paying (CR 601.2g) and
/// the parts paid before it, which may have changed any power: X may be announced as anything while a creature that could
/// pay is there (`PayRule::most`), and with none of power X or greater as it is paid, the cast is taken back (CR 734.1).
/// Each of the caster's creatures is shown, those of power X or greater chosen from. None a ban forbids (the core's, from
/// `does`).
static SACRIFICE_POWER_X: pay::PayRule = pay::PayRule {
    does: pay::Does::new(pay::Act::Remove, pay::Zones::BATTLEFIELD, pay::Zones::GRAVEYARD),
    takes: |q, p| pay::Take { from: pay::chosen::permanents(q, p), rule: p.exactly(1).with(crate::select::power_at_least(p.n)), slots: Vec::new() },
    pay: |g, p, chosen| Ok(g.pay_with_permanents(p.payer(), PermanentAction::Sacrifice, chosen, None).then(|| chosen.to_vec())),
    words: |_, p| format!("Sacrifice a permanent with power {} or greater", p.n),
    governs: "the least power of the creature you sacrifice",
    most: Some(|_, _, eligible| (!eligible.is_empty()).then_some(i32::MAX as u32)),
    ..pay::PayRule::NOTHING
};

/// Casualty X's additional cost: "you may sacrifice a creature with power X or greater", X announced once the intention to
/// pay it is (CR 601.2b, `SACRIFICE_POWER_X`).
pub const X: OptionalCost = OptionalCost::new(measured(&SACRIFICE_POWER_X, creature));

/// "When you cast this spell, if a casualty cost was paid for it" (CR 603.4): it functions on the stack, and a cast without
/// the cost paid triggers nothing.
fn casualty_paid(q: &dyn Query, source: ObjectId, event: &Event) -> Option<Fired> {
    match event {
        Event::SpellCast { spell, .. } if *spell == source && q.obj(source).paid > 0 => Some(Fired { subject: Target::None, data: [0, 0] }),
        _ => None,
    }
}

/// "Copy it. If the spell has any targets, you may choose new targets for the copy" (CR 707.10, 707.10c). A copy of a
/// permanent spell becomes a token as it resolves (CR 707.10f).
fn copy_it(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.copy_spell(item.object, item.controller, true)?;
    Ok(())
}

/// The casualty trigger; `text` is the card's own reminder text.
pub const fn trigger(text: &'static str) -> AbilityDef {
    trigger_with(text, copy_it)
}

/// Casualty N as another object gives it to a spell (CR 702.153a-b): the cost to cast it and the trigger that copies it when
/// that cost was paid, an instance of its own. `text` is the giving card's reminder text.
pub const fn granted<const N: u8>(text: &'static str) -> AbilityDef {
    paid_as_it_is_cast(optional::<N>(), copy_it, text)
}

/// The casualty trigger whose copy the card makes itself, with the exceptions it prints (CR 707.9b): Ob Nixilis, the
/// Adversary's "The copy isn't legendary and has starting loyalty X" copies with `Game::copy_spell_as`.
pub const fn trigger_with(text: &'static str, copy: Effect) -> AbilityDef {
    triggered(when_this_spell_is_cast(casualty_paid), copy, text)
}

/// The X announced for the spell whose casualty trigger this is (CR 107.3a): the spell's, on the stack or as it last was
/// there once it has left (CR 608.2h), as the copy copies it (CR 707.10).
pub fn x(q: &dyn Query, item: &StackItem) -> u32 {
    let s = q.state();
    s.stack.iter().find(|i| i.kind == StackKind::Spell && i.object == item.object).or_else(|| s.left_stack(item.object)).map_or(0, |spell| spell.x)
}
