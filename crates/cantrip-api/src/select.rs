//! Selection rules (docs/engine-design.md, "Selection rules"): which sets of cards answer a choice of cards or a library
//! search. A rule (`Selection`) is plain data in the pending question - a count, and parts that are each a plain function
//! (`SelectFn`) with the one number it takes - and `judge` runs it over the cards chosen so far: whether they are an answer
//! (`Verdict::complete`) and which further cards may be added to them (`Verdict::addable`). The core checks every answer
//! with it, a client asks it what may be picked next (the host's `Check`), and the scenario harness answers through it.
//!
//! **"Addable" means that adding the card does not break the rule - not that a complete answer is still reachable.** Picking
//! only addable cards reaches a complete answer one card at a time only for a rule whose parts are downward-closed: whatever
//! is valid stays addable-from as cards of it are taken away, so every valid answer is reachable by adding its cards in any
//! order. Every part shipped in `cantrip_mechanics::select` is (a quality of each card, `DIFFERENT_NAMES`, a total that only
//! grows). A new part that combines `exactly(n)` with a set rule which is not - one that can leave only cards that are each
//! addable and no complete answer - must keep the property, or the client can dead-end.
//!
//! A selection holding a card that is not a listed candidate is refused by `judge` before any part is run (`complete: false`,
//! nothing addable): parts read the characteristics of the cards they are given.
//!
//! A set rule (`set_part`: "with total mana value X or less", "with different mana values") judges a target slot's targets
//! together too (`TargetSpec::together`): `judge_targets` runs it over the objects among the targets chosen so far, the
//! core checks targets with it as they are chosen, changed and chosen anew (CR 601.2c, 115.7) and as the spell or ability
//! resolves (CR 608.2b), and its `LargestFn` says, exactly and quickly, whether a slot's fewest targets can be chosen
//! together at all (`first_targets`). A quality of each target is the slot's filter's, never a set rule.
//!
//! The ready-made rules and parts new cards use are `cantrip_mechanics::select`; a card with a rule of its own writes a
//! `SelectFn` and makes it a part with `part`.

pub use cantrip_state::{Count, Part, Parts, Selection, Tally};

use crate::Query;
use cantrip_state::{ObjectId, PlayerId, Target};

/// A question's cards, and the ones chosen so far, as a part of its rule judges them.
#[derive(Clone, Copy, Debug)]
pub struct Choice<'a> {
    /// The player choosing.
    pub chooser: PlayerId,
    /// The object whose text asks the question.
    pub source: ObjectId,
    /// Every card of the question, in its order: what `Verdict::addable` is indexed by.
    pub candidates: &'a [ObjectId],
    /// The cards chosen so far, each one of `candidates`.
    pub selected: &'a [ObjectId],
}

/// A set of a question's candidates, by their places in its order: a bit for each.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Bits {
    words: Vec<u64>,
    len: usize,
}

impl Bits {
    /// `len` places, every one of them `on` or none.
    pub fn new(len: usize, on: bool) -> Bits {
        let mut words = vec![if on { u64::MAX } else { 0 }; len.div_ceil(64)];
        if on && len % 64 != 0 {
            if let Some(last) = words.last_mut() {
                *last = (1u64 << (len % 64)) - 1;
            }
        }
        Bits { words, len }
    }

    /// The places `keep` is true of.
    pub fn of(len: usize, mut keep: impl FnMut(usize) -> bool) -> Bits {
        let mut bits = Bits::new(len, false);
        for i in 0..len {
            if keep(i) {
                bits.set(i, true);
            }
        }
        bits
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn get(&self, i: usize) -> bool {
        i < self.len && self.words[i / 64] & (1 << (i % 64)) != 0
    }

    pub fn set(&mut self, i: usize, on: bool) {
        if i < self.len {
            if on {
                self.words[i / 64] |= 1 << (i % 64);
            } else {
                self.words[i / 64] &= !(1 << (i % 64));
            }
        }
    }

    /// Keeps only the places `other` has too.
    pub fn and(&mut self, other: &Bits) {
        for (i, word) in self.words.iter_mut().enumerate() {
            *word &= other.words.get(i).copied().unwrap_or(0);
        }
    }

    /// Whether any place is on.
    pub fn any(&self) -> bool {
        self.words.iter().any(|&w| w != 0)
    }

    /// The places that are on, in order.
    pub fn ones(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.len).filter(|&i| self.get(i))
    }
}

/// What a rule, or one part of it, says of the cards chosen so far.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Verdict {
    /// The cards chosen are an answer: as many as it takes, and each and all of them as it asks.
    pub complete: bool,
    /// The candidates not chosen that may be added to them, by their places among the question's cards. Taking a card back
    /// out is always allowed.
    pub addable: Bits,
}

impl Verdict {
    /// Every candidate addable and the selection complete: what a part that asks nothing says.
    pub fn any(choice: &Choice) -> Verdict {
        Verdict { complete: true, addable: Bits::new(choice.candidates.len(), true) }
    }

    /// A quality each card must have, alone (CR 701.23b's "stated quality"): a candidate is addable when it has it, and the
    /// selection is complete when every card chosen has it.
    pub fn each(choice: &Choice, mut has: impl FnMut(ObjectId) -> bool) -> Verdict {
        let addable = Bits::of(choice.candidates.len(), |i| has(choice.candidates[i]));
        let complete = choice.selected.iter().all(|&c| choice.candidates.iter().position(|&x| x == c).is_some_and(|i| addable.get(i)));
        Verdict { complete, addable }
    }

    /// The candidates addable to it, as objects, in the question's order.
    pub fn addable_cards(&self, choice: &Choice) -> Vec<ObjectId> {
        self.addable.ones().filter_map(|i| choice.candidates.get(i).copied()).collect()
    }
}

/// A part's validator: what it says of `choice` (the question's cards and those chosen so far), given its number. Read
/// the game through `q` and nothing else, so that the same position always gets the same verdict. It must be
/// downward-closed (`Part`): any of the cards of a set it calls complete are a set it calls complete, and a card it calls
/// addable to some cards is addable to any of them.
pub type SelectFn = fn(q: &dyn Query, choice: &Choice, n: u32) -> Verdict;

/// A part made of `judge`, with its number and its words (`Part::words`). Called with the function as a constant
/// reference, `part(&(my_rule as SelectFn), 0, "with ...")`, which the compiler keeps for the whole program. `judge` must be
/// downward-closed (`SelectFn`, `Part`). A rule of the cards together that a target slot asks is a `set_part`.
pub const fn part(judge: &'static SelectFn, n: u32, words: &'static str) -> Part {
    Part::erased(judge, n, words, Tally::Nothing)
}

/// `part`, with what a client keeps count of for the player as the cards are chosen (`Tally`).
pub const fn tallied(judge: &'static SelectFn, n: u32, words: &'static str, tally: Tally) -> Part {
    Part::erased(judge, n, words, tally)
}

/// The validator a part holds.
fn validator(part: &Part) -> SelectFn {
    *part.judge().downcast_ref::<SelectFn>().expect("a selection rule's part holds a SelectFn (cantrip_api::select::part)")
}

/// What `rule` says of `choice`: every part's verdict together, then the count. A card is addable when it is a candidate
/// not yet chosen, `among` lists it, every part allows it and the count has room; the cards chosen are complete when they
/// are distinct candidates `among` lists, every part calls them complete, and they are as many as the count takes - for
/// `Count::AsManyAsCan`, fewer only when nothing could be added.
pub fn judge(q: &dyn Query, rule: &Selection, choice: &Choice) -> Verdict {
    let candidates = choice.candidates;
    let chosen = |c: ObjectId| choice.selected.contains(&c);
    // A card that is not a listed candidate is no part of any answer, and the parts read the characteristics of the cards
    // they are given: none of them is run over it.
    if !choice.selected.iter().all(|&c| candidates.contains(&c) && rule.listed_card(c)) {
        return Verdict { complete: false, addable: Bits::new(candidates.len(), false) };
    }
    let mut addable = Bits::of(candidates.len(), |i| !chosen(candidates[i]) && rule.listed_card(candidates[i]));
    let mut complete = choice.selected.iter().enumerate().all(|(i, c)| !choice.selected[..i].contains(c));
    for part in rule.parts() {
        let verdict = validator(part)(q, choice, part.n);
        addable.and(&verdict.addable);
        complete &= verdict.complete;
    }
    let more = addable.any();
    complete &= rule.count.complete(choice.selected.len(), more);
    if let Some(goal) = &rule.goal {
        complete &= goal.total(candidates, choice.selected) >= i64::from(goal.least);
    }
    if !rule.count.room(choice.selected.len()) {
        addable = Bits::new(candidates.len(), false);
    }
    Verdict { complete, addable }
}

/// Whether `selected` answers a question of `candidates` with `rule`, asked of `chooser` by `source`.
pub fn answers(q: &dyn Query, rule: &Selection, chooser: PlayerId, source: ObjectId, candidates: &[ObjectId], selected: &[ObjectId]) -> bool {
    judge(q, rule, &Choice { chooser, source, candidates, selected }).complete
}

/// An answer reached by adding the first addable card again and again: with `most`, until the count is reached or nothing
/// more may be added (the most the rule allows, in the question's order: the answer of a player who takes the first cards
/// offered); without it, only until the cards are complete (none at all when none is an answer). `None` when adding cards
/// that way reaches no answer.
pub fn first_answer(q: &dyn Query, rule: &Selection, chooser: PlayerId, source: ObjectId, candidates: &[ObjectId], most: bool) -> Option<Vec<ObjectId>> {
    let mut selected: Vec<ObjectId> = Vec::new();
    loop {
        let verdict = judge(q, rule, &Choice { chooser, source, candidates, selected: &selected });
        let next = verdict.addable.ones().next();
        match next {
            Some(i) if most || !verdict.complete => selected.push(candidates[i]),
            _ => return verdict.complete.then_some(selected),
        }
    }
}

/// Whether `rule`, which takes exactly so many cards, has an answer at all: some set of that many `candidates` every part
/// allows. Every part is downward-closed (`Part`), so the sets are built up a card at a time, in the candidates' order, and one
/// that can't reach the number with the cards that may still be added is given up.
pub fn can_answer(q: &dyn Query, rule: &Selection, chooser: PlayerId, source: ObjectId, candidates: &[ObjectId]) -> bool {
    fn from(q: &dyn Query, rule: &Selection, choice: &Choice, at: usize, n: usize) -> bool {
        let verdict = judge(q, rule, choice);
        let chosen = choice.selected.len();
        if chosen == n {
            return verdict.complete;
        }
        let addable: Vec<usize> = verdict.addable.ones().filter(|&i| i >= at).collect();
        chosen + addable.len() >= n
            && addable.into_iter().any(|i| {
                let selected = [choice.selected, &[choice.candidates[i]]].concat();
                from(q, rule, &Choice { selected: &selected, ..*choice }, i + 1, n)
            })
    }
    from(q, rule, &Choice { chooser, source, candidates, selected: &[] }, 0, rule.count.most().unwrap_or(0) as usize)
}

/// Whether `rule` has an answer at all, whatever its count and with its `goal` if it has one: what makes a part of a cost one
/// that can be paid (`pay::Payment::payable`).
pub fn reachable(q: &dyn Query, rule: &Selection, chooser: PlayerId, source: ObjectId, candidates: &[ObjectId]) -> bool {
    rule.goal_reachable()
        && match rule.count {
            // With nothing but a number asked, that many of the cards that may be chosen.
            Count::Exactly(n) if rule.parts.is_empty() => rule.among.as_ref().map_or(candidates.len(), Vec::len) >= n as usize,
            Count::Exactly(_) => can_answer(q, rule, chooser, source, candidates),
            // None, or as many as can be, is an answer.
            Count::UpTo(_) | Count::AnyNumber | Count::AsManyAsCan(_) => true,
        }
}

/// The object a target is, if it is one.
fn object(t: &Target) -> Option<ObjectId> {
    match *t {
        Target::Object(id) => Some(id),
        _ => None,
    }
}

/// What the rule of a target slot's targets together (`TargetSpec::together`, its numbers read by
/// `TargetSpec::together_at`) says of `selected`, the targets chosen so far among `candidates`, chosen by `chooser` for the
/// spell or ability of `source` (CR 601.2c, 115.7, 608.2b): whether every part calls them complete, and which candidates not
/// chosen every part allows to be added (`Verdict::addable`, by their places among `candidates`). The parts are run over the
/// objects among them alone, in their order (`Choice`); a player is no card for them to judge, so one is always addable
/// and counts for nothing. The count is the slot's own (`ChooseTarget::least`, `count`), not judged here.
pub fn judge_targets(q: &dyn Query, parts: &[Part], chooser: PlayerId, source: ObjectId, candidates: &[Target], selected: &[Target]) -> Verdict {
    let objects: Vec<ObjectId> = candidates.iter().filter_map(object).collect();
    let chosen: Vec<ObjectId> = selected.iter().filter_map(object).collect();
    let choice = Choice { chooser, source, candidates: &objects, selected: &chosen };
    let mut allowed = Bits::new(objects.len(), true);
    let mut complete = true;
    for part in parts {
        let verdict = validator(part)(q, &choice, part.n);
        allowed.and(&verdict.addable);
        complete &= verdict.complete;
    }
    let mut at = 0;
    let addable = Bits::of(candidates.len(), |i| {
        let open = !selected.contains(&candidates[i]);
        match candidates[i] {
            Target::Object(_) => {
                at += 1;
                open && allowed.get(at - 1)
            }
            _ => open,
        }
    });
    Verdict { complete, addable }
}

/// Whether `selected`, every one of them a target the slot could take, are complete by the rule of its targets together.
pub fn targets_together(q: &dyn Query, parts: &[Part], chooser: PlayerId, source: ObjectId, selected: &[Target]) -> bool {
    parts.is_empty() || judge_targets(q, parts, chooser, source, selected, selected).complete
}

/// The candidates a target slot whose targets together are judged by `parts` could take at all: each that the rule allows
/// as a target by itself, in their order (CR 601.2c: one it allows with no other is no legal target).
pub fn targets_allowed(q: &dyn Query, parts: &[Part], chooser: PlayerId, source: ObjectId, candidates: Vec<Target>) -> Vec<Target> {
    if parts.is_empty() {
        return candidates;
    }
    let verdict = judge_targets(q, parts, chooser, source, &candidates, &[]);
    candidates.into_iter().enumerate().filter(|&(i, _)| verdict.addable.get(i)).map(|(_, t)| t).collect()
}

/// `n` of `candidates` that `together`, a set rule (`Part::is_set_rule`), calls complete together, in the candidates'
/// order: the answer of a player who takes targets the rules allow, and whether a slot of at least `n` targets has a legal
/// choice at all (CR 601.2c). `None` when no `n` of them are. Exact and polynomial: each part's own `LargestFn` finds one of
/// the largest sets it allows, and, the part being downward-closed, any `n` of those are allowed too. A slot's rule is one
/// part (`TargetSpec::together`): no polynomial search finds a set several set rules all allow in general. Players among the candidates are no cards to the rule and always count.
pub fn first_targets(q: &dyn Query, together: Option<&Part>, chooser: PlayerId, source: ObjectId, candidates: &[Target], n: usize) -> Option<Vec<Target>> {
    if candidates.len() < n {
        return None;
    }
    let kept: Vec<Target> = match together {
        None => candidates.to_vec(),
        Some(part) => {
            let objects: Vec<ObjectId> = candidates.iter().filter_map(object).collect();
            let choice = Choice { chooser, source, candidates: &objects, selected: &[] };
            let largest = largest_of(part)(q, &choice, part.n);
            candidates.iter().copied().filter(|t| object(t).is_none_or(|id| largest.contains(&id))).collect()
        }
    };
    (kept.len() >= n).then(|| kept[..n].to_vec())
}

/// A set rule's search for one of the largest sets it allows (`Part::is_set_rule`): of `choice.candidates`, with nothing
/// chosen, the cards of a largest set the part allows, in their order, given its number. Exact, in time polynomial in the
/// number of cards. Read the game through `q` and nothing else.
pub type LargestFn = fn(q: &dyn Query, choice: &Choice, n: u32) -> Vec<ObjectId>;

/// A rule of the cards together (a set rule): `part`, with its `LargestFn`, so that it can judge a target slot's targets
/// together (`TargetSpec::together`) as well as a choice of cards. Downward-closed, as every part is (`Part`).
pub const fn set_part(judge: &'static SelectFn, largest: &'static LargestFn, n: u32, words: &'static str) -> Part {
    Part::erased_set(judge, largest, n, words, Tally::Nothing)
}

/// `set_part`, with what a client keeps count of for the player as the cards are chosen (`Tally`).
pub const fn set_tallied(judge: &'static SelectFn, largest: &'static LargestFn, n: u32, words: &'static str, tally: Tally) -> Part {
    Part::erased_set(judge, largest, n, words, tally)
}

/// The `LargestFn` a set rule's part holds.
fn largest_of(part: &Part) -> LargestFn {
    *part
        .largest()
        .and_then(|l| l.downcast_ref::<LargestFn>())
        .expect("a target slot's rule is a set rule holding a LargestFn (cantrip_api::select::set_part; TargetSpec::together)")
}

/// For a rule that no two cards share a `key` ("with different mana values"): the first card of each key, in order - as
/// many as there are keys, the most such a rule allows.
pub fn largest_distinct<K: PartialEq>(choice: &Choice, key: impl Fn(ObjectId) -> K) -> Vec<ObjectId> {
    let mut seen: Vec<K> = Vec::new();
    let mut kept = Vec::new();
    for &card in choice.candidates {
        let k = key(card);
        if !seen.contains(&k) {
            seen.push(k);
            kept.push(card);
        }
    }
    kept
}

/// For a rule that the cards' `value`s add up to at most `most` ("with total mana value N or less"): the cards of the
/// smallest values while they fit, back in the question's order - as many as any set within the total holds.
pub fn largest_within(choice: &Choice, value: impl Fn(ObjectId) -> u64, most: u64) -> Vec<ObjectId> {
    let mut by_value: Vec<(u64, usize)> = choice.candidates.iter().enumerate().map(|(i, &c)| (value(c), i)).collect();
    by_value.sort();
    let mut total = 0u64;
    let mut kept: Vec<usize> = Vec::new();
    for (v, i) in by_value {
        if total + v > most {
            break;
        }
        total += v;
        kept.push(i);
    }
    kept.sort();
    kept.into_iter().map(|i| choice.candidates[i]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bit set over more candidates than one word holds keeps every place apart, and "all on" covers exactly its length.
    #[test]
    fn bits_hold_places_past_one_word() {
        let mut bits = Bits::new(70, true);
        assert_eq!(bits.ones().count(), 70);
        bits.set(65, false);
        assert!(!bits.get(65) && bits.get(64) && bits.get(69) && !bits.get(70));
        let mut some = Bits::of(70, |i| i % 2 == 0);
        some.and(&bits);
        assert_eq!(some.ones().count(), 35, "every even place of 70, the one turned off (65) being odd");
        assert!(!Bits::new(3, false).any());
    }

    /// What each count calls complete, and when it has room for one more.
    #[test]
    fn counts_say_how_many_complete_a_selection() {
        assert!(Count::Exactly(2).complete(2, true) && !Count::Exactly(2).complete(1, false));
        assert!(Count::UpTo(2).complete(0, true) && !Count::UpTo(2).room(2));
        assert!(Count::AnyNumber.complete(0, true) && Count::AnyNumber.room(usize::MAX - 1));
        // As many as can be: short of the count only when nothing more could be added.
        assert!(!Count::AsManyAsCan(2).complete(1, true) && Count::AsManyAsCan(2).complete(1, false));
        assert!(!Count::AsManyAsCan(1).complete(0, true) && Count::AsManyAsCan(1).complete(0, false));
    }
}
