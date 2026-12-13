//! Compleated (CR 702.150a), a static ability of some planeswalker cards: "If this permanent would enter with one or more
//! loyalty counters on it and the player who cast it chose to pay life for any part of its cost represented by Phyrexian
//! mana symbols, it instead enters the battlefield with that many loyalty counters minus two for each of those mana
//! symbols." Jace, the Perfected Mind; Vraska, Betrayal's Sting; Nissa, Ascended Animist; Tamiyo, Compleated Sage.
//!
//! A card prints it as `replacements: &[compleated::COMPLEATED]`. It is a replacement effect of the permanent's own entering
//! loyalty counters (CR 614.1c, 614.12): the counters it would enter with are counters put on it (CR 122.6), so it is
//! ordered with the other effects that change how many (CR 616.1: Doubling Season's, by the player it enters under), and
//! applies to the loyalty as those applied first left it (the rulings: other replacement effects apply as normal). The
//! permanent is judged as it would exist on the battlefield (CR 614.12): one entering without its abilities, or as a copy
//! of something without compleated, has none; one entering as a copy of a compleated planeswalker has it.
//!
//! What it reads is the cast's record of the Phyrexian symbols paid with life (`Event::PaidPhyrexianLife`), never the life
//! the caster lost - life paid for anything else while casting it does not count (the rulings) - nor the mana spent. A
//! permanent that was not cast (put onto the battlefield, a token copy of a spell, CR 707.10) has no such record: no player
//! cast it, and it enters with all its loyalty. One that leaves and is cast again is a new object with its own cast's record
//! (CR 400.7).

use cantrip_api::*;

/// How many of the Phyrexian mana symbols in the total cost of `spell` its caster chose to pay life for (CR 107.4f, 601.2b),
/// as the history records with its cast: 0 for a spell paid for with mana alone, for a copy of a spell (not cast, CR
/// 707.10), and for anything that is not a spell that was cast. A spell is cast and resolves in the same turn (the stack
/// is empty before a turn can end, and an effect that ends it exiles the stack, CR 725.1b), so this turn's records hold it.
pub fn phyrexian_symbols_paid_with_life(q: &dyn Query, spell: ObjectId) -> u32 {
    q.history()
        .this_turn()
        .iter()
        .rev()
        .find_map(|r| match r.event {
            Event::PaidPhyrexianLife { spell: s, symbols } if s == spell => Some(symbols),
            _ => None,
        })
        .unwrap_or(0)
}

/// "If this permanent would enter with one or more loyalty counters on it and the player who cast it chose to pay life for
/// any part of its cost represented by Phyrexian mana symbols": this permanent's own entering counters (the spell or card
/// that is becoming it), one or more of them loyalty counters, its cast having paid life for one or more such symbols.
fn applies(q: &dyn Query, asker: &Asker, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::Counters(c)
        if c.entering && c.object == asker.source && c.counts[CounterKind::Loyalty as usize] > 0)
        && phyrexian_symbols_paid_with_life(q, asker.source) > 0
}

/// "... it instead enters the battlefield with that many loyalty counters minus two for each of those mana symbols": none
/// where that would be fewer than none (CR 107.1b). Counters of other kinds are left as they are.
fn two_fewer_for_each(q: &dyn Query, asker: &Asker, proposal: &mut Proposal) {
    // A cost holds no more Phyrexian symbols than a card prints and its kicker adds: within an i32 twice over.
    let fewer = 2 * phyrexian_symbols_paid_with_life(q, asker.source) as i32;
    if let Proposal::Counters(c) = proposal {
        let loyalty = &mut c.counts[CounterKind::Loyalty as usize];
        *loyalty = (*loyalty - fewer).max(0);
    }
}

/// Compleated (CR 702.150a), as a card prints it. A replacement of its own entering counters, which it makes as it is about
/// to enter from wherever it is (CR 614.12): `own_everywhere`, and asked only of its own entry. Its hint is the keyword's
/// words, whose "Phyrexian" is a mana symbol's and no creature type: `by_rule`.
pub const COMPLEATED: ReplacementDef = replacement(
    ReplacementKind::Counters,
    applies,
    two_fewer_for_each,
    "compleated: it enters with two fewer loyalty counters for each Phyrexian mana symbol paid for with life",
)
.own_everywhere()
.by_rule();
