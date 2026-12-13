//! "If {C}{C} was spent to cast it": the intervening "if" of the Elemental Incarnations of Modern Horizons 3 (Vibrance,
//! Wistfulness, Deceit). The mana is counted over the whole payment of the spell (CR 601.2h, 106.1b): mana of that color
//! spent on generic costs and on an evoke cost counts too, and a third mana of the color changes nothing. A permanent that
//! was not cast (put onto the battlefield by an effect, or a copy of a spell, CR 707.10) had nothing spent, and a permanent
//! that copies one has what it was cast with, not what it copies (CR 707.2).

use cantrip_api::*;

/// Whether at least two mana of the kind `M` (a `Mana` as `u8`: `spent::two::<{ Mana::U as u8 }>`) were spent to cast the
/// source of the ability. Read from the object the ability came from, so it still answers when that has left the
/// battlefield (CR 113.7a).
pub fn two<const M: u8>(q: &dyn Query, asker: &Asker) -> bool {
    q.obj(asker.source).spent.get(Mana::ALL[M as usize]) >= 2
}

/// Converge (an ability word, CR 207.2c): "This creature enters with a +1/+1 counter on it for each color of mana spent to cast
/// it", the `enters` replacement (CR 614.1c, 122.6) that puts one counter on it for each color `sunburst::colors_spent` finds. A
/// creature put onto the battlefield without being cast has had no mana spent, so it enters with none. Magmablood Archaic,
/// Wildgrowth Archaic and Rancorous Archaic print it.
pub fn enters_with_a_plus_one_counter_for_each_color_spent(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    let colors = crate::sunburst::colors_spent(g, entering.object) as i32;
    entering.counters[CounterKind::PlusOne as usize] += colors;
    Ok(())
}

/// Opus (an ability word, CR 207.2c): "if five or more mana was spent to cast that spell", where the spell is the one the
/// ability triggered on (`item.subject`). Its mana spent (CR 601.2h) is read from the spell's own object, so it still answers once
/// the spell has been countered or has left the stack (CR 608.2h); a spell cast without paying its mana cost has had none spent.
/// Colorstorm Stallion and Molten-Core Maestro print it.
pub fn five_or_more_mana_spent_on_the_spell(q: &dyn Query, item: &StackItem) -> bool {
    matches!(item.subject, Target::Object(spell) if q.obj(spell).spent.total() >= 5)
}

/// "The amount of mana spent to cast [the spell] was less than its mana value" (CR 601.2h, 202.3): all of the payment, additional
/// costs too, against the mana value with X as chosen (CR 202.3e), so a spell cast for an alternative cost, with a cost reduction
/// or for free has had less spent than its value; a copy was not cast and has had nothing spent (CR 707.10). Read from the spell's own
/// object, so it still answers once the spell has been countered or has left the stack. Tokka & Rahzar, Terrible Twos and Unravel
/// print it.
pub fn less_than_its_mana_value(q: &dyn Query, spell: ObjectId) -> bool {
    q.obj(spell).spent.total() < q.mana_value(spell)
}

/// "If mana from a Treasure was spent to cast [the spell]" (CR 601.2h, 106.3): some of the mana paid for the spell, additional
/// costs too, was produced by a permanent that was a Treasure as it produced it (`History::mana_from_spent_to_cast`): one
/// sacrificed for its mana as it last was on the battlefield (CR 608.2h), one that is something else by now as it was then. A
/// copy was not cast and had nothing spent (CR 707.10), and a spell cast without spending mana has none. Read from the history
/// of the payment, so it still answers once the spell has left the stack. Smaug, Wicked Worm and Mastermind Plum print it as a
/// trigger condition.
pub fn mana_from_a_treasure_spent_to_cast(q: &dyn Query, spell: ObjectId) -> bool {
    q.history().mana_from_spent_to_cast(spell, SourceKind::Treasure) > 0
}

/// "Whenever you cast a spell, if mana from a Treasure was spent to cast it" (CR 603.2, 603.4): a spell its controller cast, paid
/// for in part with mana from a Treasure. The payment is over before the trigger, and nothing changes it afterwards, so the
/// condition asked as it triggers is the one asked as it resolves. Smaug, Wicked Worm and Mastermind Plum print it.
pub fn you_cast_a_spell_with_mana_from_a_treasure(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    match event {
        Event::SpellCast { spell, player, .. } if *player == me.controller && mana_from_a_treasure_spent_to_cast(q, *spell) => Fired::PLAIN,
        _ => None,
    }
}

/// "Mana produced by [this permanent]" is told apart from other mana (CR 106.3): its payer chooses whether to spend it (a
/// `CardDef::mana_told_apart` entry), where a trigger asks `History::cast_using_mana_from` of the spell. Barracks of the Thousand
/// and The Myriad Pools print the question.
pub fn this_permanents_mana_is_told_apart(_: &dyn Query, _: &Asker) -> ManaAsked {
    ManaAsked::OWN
}

/// Mana a source that was `K` (a `SourceKind` as `u8`: `spent::mana_from_is_told_apart::<{ SourceKind::Treasure as u8 }>`) as it
/// produced it is told apart from other mana (CR 106.3): its payer chooses whether to spend it, where a permanent on the
/// battlefield asks of the mana spent on spells whether it came from one (a `CardDef::mana_told_apart` entry). Not asked of the
/// payment for that permanent's own spell (`Asker::spell`), which its ability is not yet there to read. Smaug, Wicked Worm and
/// Mastermind Plum ask it of Treasures, Inga and Esika of creatures.
pub fn mana_from_is_told_apart<const K: u8>(_: &dyn Query, me: &Asker) -> ManaAsked {
    if me.spell { ManaAsked::NOTHING } else { ManaAsked::from(SourceKind::ALL[K as usize]) }
}
