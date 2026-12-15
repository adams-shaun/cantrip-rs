//! Cumulative upkeep [cost] (CR 702.24a): "At the beginning of your upkeep, if this permanent is on the battlefield, put an
//! age counter on this permanent. Then you may pay [cost] for each age counter on it. If you don't, sacrifice it." Aboroth,
//! Firestorm Hellkite, Gallowbraid, Illusionary Forces, Illusionary Wall, Jötun Grunt, Morinfen, Phyrexian Soulgorger,
//! Sheltering Ancient, Uktabi Efreet, Volunteer Reserves, Wall of Shards and Yavimaya Ants print it.
//!
//! A card with cumulative upkeep lists `cumulative_upkeep!(payment, text)` among its `abilities`, `payment` being one
//! [`Payment`]: the cost paid once for each age counter. The whole is paid or none of it (CR 702.24a: "partial payments
//! aren't allowed"): the payer is asked once, before anything is paid, and only if every one of the payments can be made;
//! each choice the cost has (which creature to sacrifice, which opponent gains the life, which creature gets the counter,
//! which graveyard) is made separately for each age counter. Each instance triggers separately, and counts the permanent's
//! age counters as it resolves, not only the ones it put (CR 702.24b).
//!
//! The payments the engine pays as costs are multiplied by the age counters; mana-bearing costs use
//! `may_pay_cumulative_upkeep` so the mana restriction can recognize the keyword cost (CR 106.6). The others are
//! asked and made here in the order the cost says.

use crate::{choose, library, select};
use cantrip_api::*;

#[doc(hidden)]
pub use cantrip_api as api;

/// The cost of a cumulative upkeep ability, paid once for each age counter (CR 702.24a).
#[derive(Clone, Copy)]
pub enum Payment {
    /// "Cumulative upkeep {1}": mana, the cost multiplied by the age counters.
    Mana(ManaCost),
    /// Mana and life paid together for each age counter, as on Infernal Darkness (CR 702.24a).
    ManaAndLife(ManaCost, u8),
    /// "Cumulative upkeep--Pay 1 life.": this much life for each age counter (CR 119.4).
    Life(u8),
    /// "Cumulative upkeep--Sacrifice a creature.": one permanent that passes the filter for each age counter, each a different
    /// one, the permanent itself included (Phyrexian Soulgorger's ruling).
    Sacrifice(ObjectFilter),
    /// "Cumulative upkeep--Put a -1/-1 counter on this creature.": one for each age counter, put on the permanent itself.
    PutMinusOneMinusOneCounterOnThis,
    /// "Cumulative upkeep--Put a +1/+1 counter on a creature an opponent controls.": one for each age counter, each on a
    /// creature chosen separately, not targeted (Sheltering Ancient's rulings).
    PutPlusOnePlusOneCounterOnAnOpposingCreature,
    /// "Cumulative upkeep--An opponent gains 1 life.": this much for each age counter, each to an opponent chosen separately
    /// (Wall of Shards's ruling); a cost that can't be paid while they can't gain life (CR 119.7).
    OpponentGainsLife(u8),
    /// "Cumulative upkeep--Put two cards from a single graveyard on the bottom of their owner's library.": two cards of one
    /// graveyard for each age counter, a graveyard chosen separately for each (Jötun Grunt's ruling).
    TwoCardsFromAGraveyardOnTheBottom,
}

const CUMULATIVE: &str = "Cumulative upkeep: it gets an age counter, and the cost is paid once for each";

/// "Pay [mana and life], or sacrifice it" for a cost the prompt shows whole, its `{cost}` already multiplied.
pub const PAY: Question = Question::new("CumulativeUpkeep", "pay {cost}, or sacrifice {subject}?", CUMULATIVE, "Pay {cost}", "Sacrifice it").no_default();

const SACRIFICE: Question = Question::new(
    "CumulativeUpkeepSacrifice",
    "sacrifice a permanent for each age counter, or sacrifice {subject}?",
    CUMULATIVE,
    "Sacrifice the permanents",
    "Sacrifice it",
)
.no_default();

const COUNTER_ON_THIS: Question = Question::new(
    "CumulativeUpkeepCounters",
    "put a -1/-1 counter on {subject} for each age counter, or sacrifice it?",
    CUMULATIVE,
    "Put the counters",
    "Sacrifice it",
)
.no_default();

const COUNTER_ON_OPPOSING: Question = Question::new(
    "CumulativeUpkeepCounters",
    "put a +1/+1 counter on a creature an opponent controls for each age counter on {source}, or sacrifice it?",
    CUMULATIVE,
    "Put the counters",
    "Sacrifice it",
)
.no_default();

const LIFE_FOR_OPPONENTS: Question = Question::new(
    "CumulativeUpkeepLife",
    "have an opponent gain life for each age counter on {source}, or sacrifice it?",
    CUMULATIVE,
    "Have them gain life",
    "Sacrifice it",
)
.no_default();

const BOTTOM_OF_LIBRARY: Question = Question::new(
    "CumulativeUpkeepLibrary",
    "put two cards from a single graveyard on the bottom of their owner's library for each age counter on {source}, or sacrifice it?",
    CUMULATIVE,
    "Put the cards",
    "Sacrifice it",
)
.no_default();

/// The creatures of the opponents of `payer` that a +1/+1 counter can be put on: a creature one of them controls, except one
/// that can't have counters put on it, since a cost that puts counters on a creature can't be paid while they can't be (CR
/// 101.2, 118.3; Solemnity's ruling).
fn opposing_creatures(g: &dyn Game, payer: PlayerId) -> Vec<ObjectId> {
    let opponents: Vec<PlayerId> = g.state().opponents(payer).collect();
    let creatures = g.state().battlefield().iter().copied();
    creatures
        .filter(|&id| opponents.contains(&g.controller(id)) && g.chars(id).is(CardType::Creature))
        .filter(|&id| !g.counters_banned(id, g.controller(id), CounterKind::PlusOne))
        .collect()
}

/// The cards of `owner`'s graveyard but for those of `chosen`.
fn graveyard_but(g: &dyn Game, owner: PlayerId, chosen: &[ObjectId]) -> Vec<ObjectId> {
    g.state().zone(Zone::graveyard(owner)).iter().copied().filter(|card| !chosen.contains(card)).collect()
}

/// Whether `age` payments of two cards from a single graveyard can all be made: each takes two cards of one graveyard, so a
/// graveyard of k cards gives k / 2 of them.
fn graveyards_cover(g: &dyn Game, age: u32) -> bool {
    g.state().seats().map(|p| g.state().zone(Zone::graveyard(p)).len() as u32 / 2).sum::<u32>() >= age
}

/// `pay` of the cost `of`, if there is one that fits; no payment, otherwise.
fn paid_if<T>(g: &mut dyn Game, of: Option<T>, pay: impl FnOnce(&mut dyn Game, T) -> Result<bool, Suspend>) -> Result<bool, Suspend> {
    of.map(|of| pay(g, of)).transpose().map(|paid| paid.unwrap_or(false))
}

/// Pays `payment` for `age` age counters, if the payer chooses to and can: whether it was paid. All of it or none (CR
/// 702.24a).
fn pay(g: &mut dyn Game, item: &StackItem, payment: Payment, age: u32) -> Result<bool, Suspend> {
    let (payer, this) = (item.controller, item.object);
    let may = |g: &mut dyn Game, question: &'static Question| Ok(matches!(g.ask(payer, RequestKind::May { source: this, purpose: Purpose::Ask(question) })?, Answer::Yes));
    match payment {
        // A total past what a count kept in a byte holds ({X}, hybrid Phyrexian symbols) is not offered (`ManaCost::times`).
        Payment::Mana(mana) => paid_if(g, mana.times(age), |g, total| g.may_pay_cumulative_upkeep(payer, this, this, Cost::mana(total), &PAY)),
        Payment::ManaAndLife(mana, life) => {
            let total = mana.times(age).map(|mana| (mana, u32::from(life) * age));
            paid_if(g, total, |g, (mana, life)| g.may_pay_cumulative_upkeep(payer, this, this, Cost { mana, life, ..Cost::NONE }, &PAY))
        }
        Payment::Life(life) => g.may_pay(payer, this, this, Cost { life: u32::from(life) * age, ..Cost::NONE }, &PAY),
        Payment::Sacrifice(filter) => g.may_pay(payer, this, this, Cost::sacrifice(age, filter), &SACRIFICE),
        Payment::PutMinusOneMinusOneCounterOnThis => g.may_pay(payer, this, this, put_counters(CounterKind::MinusOne, age), &COUNTER_ON_THIS),
        Payment::PutPlusOnePlusOneCounterOnAnOpposingCreature => {
            // Paid zero times, with no age counter on it (Solemnity's ruling), the cost is always payable.
            if (age > 0 && opposing_creatures(g, payer).is_empty()) || !may(g, &COUNTER_ON_OPPOSING)? {
                return Ok(false);
            }
            // Every choice is made, then all of it is paid, or none of it (CR 702.24a). What leaves before then with a player who
            // leaves the game (CR 800.4a) gets no counter, and another creature is chosen.
            let mut placements: Vec<(ObjectId, CounterKind, i32)> = Vec::new();
            while g.state().in_game(payer) {
                let candidates = opposing_creatures(g, payer);
                placements.retain(|(creature, ..)| candidates.contains(creature));
                if placements.len() == age as usize {
                    if g.pay_counter_cost(payer, &placements) {
                        return Ok(true);
                    }
                    continue;
                }
                let purpose = Purpose::PutCounters(CounterKind::PlusOne, 1);
                let Some(creature) = choose::card_from(g, payer, this, purpose, candidates.clone(), candidates)? else { return Ok(false) };
                placements.push((creature, CounterKind::PlusOne, 1));
            }
            Ok(false)
        }
        Payment::OpponentGainsLife(life) => {
            let can = |g: &dyn Game| g.state().opponents(payer).filter(|&p| g.can_gain_life(p)).collect::<Vec<_>>();
            // Paid zero times, with no age counter on it (Solemnity's ruling), the cost is always payable.
            if (age > 0 && can(g).is_empty()) || !may(g, &LIFE_FOR_OPPONENTS)? {
                return Ok(false);
            }
            // As above: an opponent who leaves the game gains none, and another is chosen.
            let mut gains: Vec<PlayerId> = Vec::new();
            while g.state().in_game(payer) {
                let candidates = can(g);
                gains.retain(|opponent| candidates.contains(opponent));
                if gains.len() < age as usize {
                    let chosen = match candidates.as_slice() {
                        [only] => Some(*only),
                        _ => choose::player(g, payer, this, candidates, "GainLife", u32::from(life))?,
                    };
                    let Some(opponent) = chosen else { return Ok(false) };
                    gains.push(opponent);
                    continue;
                }
                let mut paid = false;
                g.one_event(&mut |g| {
                    paid = gains.iter().all(|opponent| can(g).contains(opponent));
                    if paid {
                        g.together(&gains.iter().map(|&player| Together::Life { player, amount: i32::from(life) }).collect::<Vec<_>>());
                    }
                });
                if paid {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        Payment::TwoCardsFromAGraveyardOnTheBottom => {
            if !graveyards_cover(g, age) || !may(g, &BOTTOM_OF_LIBRARY)? {
                return Ok(false);
            }
            // As above: the cards chosen of a player who leaves the game leave with them, and others are chosen.
            let mut parts: Vec<Vec<ObjectId>> = Vec::new();
            let there = |g: &dyn Game, card: ObjectId| g.state().zone(Zone::graveyard(g.obj(card).owner)).contains(&card);
            while g.state().in_game(payer) {
                parts.retain(|part| part.iter().all(|&card| there(g, card)));
                if parts.len() < age as usize {
                    let cards = parts.concat();
                    let owners: Vec<PlayerId> = g.state().seats().filter(|&p| graveyard_but(g, p, &cards).len() >= 2).collect();
                    let owner = match owners.as_slice() {
                        [only] => Some(*only),
                        _ => choose::player(g, payer, this, owners, "PutOnBottom", 2)?,
                    };
                    let Some(owner) = owner else { return Ok(false) };
                    let shown = graveyard_but(g, owner, &cards);
                    let chosen = choose::select(g, payer, this, Purpose::PutOnBottom, shown, select::cards(select::exactly(2)))?;
                    // None, where the graveyard's owner left the game as they were chosen.
                    if !chosen.is_empty() {
                        parts.push(library::ask_library_order(g, owner, this, &chosen, DestinationKind::LibraryBottom)?);
                    }
                    continue;
                }
                // Each part is paid in turn, in the order chosen (CR 702.24a).
                if g.pay_bottom_cost(payer, &parts) {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    }
}

/// The ability's resolution (CR 702.24a): if the permanent is on the battlefield, an age counter is put on it, then its
/// controller pays `payment` for each age counter on it (counted now, CR 702.24b) or sacrifices it.
pub fn resolve(g: &mut dyn Game, item: &StackItem, payment: Payment) -> Result<(), Suspend> {
    let this = item.object;
    if !g.is_on_battlefield(this) || g.obj(this).became.is_some() {
        return Ok(());
    }
    g.add_counters(this, CounterKind::Age, 1);
    g.end_sentence();
    let age = g.obj(this).counters(CounterKind::Age).max(0) as u32;
    if !pay(g, item, payment, age)? {
        g.sacrifice(item.controller, &[this]);
    }
    Ok(())
}

/// The triggered ability of cumulative upkeep, its effect `pay` being the card's `resolve` with its payment. Use
/// `cumulative_upkeep!`.
pub const fn ability(pay: Effect, text: &'static str) -> AbilityDef {
    triggered(crate::triggers::YOUR_UPKEEP, pay, text).keyword_family(KeywordFamily::CumulativeUpkeep)
}

/// Cumulative upkeep [cost] (CR 702.24a): `cumulative_upkeep!(payment, text)`; see the module.
#[macro_export]
macro_rules! cumulative_upkeep {
    ($payment:expr, $text:expr) => {{
        fn pay(g: &mut dyn $crate::cumulative_upkeep::api::Game, item: &$crate::cumulative_upkeep::api::StackItem) -> Result<(), $crate::cumulative_upkeep::api::Suspend> {
            $crate::cumulative_upkeep::resolve(g, item, $payment)
        }
        $crate::cumulative_upkeep::ability(pay, $text)
    }};
}
