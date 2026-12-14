//! A cost paid as a spell or ability resolves (CR 118.12): "may pay", "unless [player] pays".

use cantrip_api::*;

use crate::{Cx, R, static_rules, Stop};
use crate::cast::announce::{announce_life_for, announce_symbol_life, announce_twobrids_for, most_x, SymbolLifePaid};
use crate::cast::payable::bendable;
use crate::layers::live;
use crate::pay::executor::{commit, Deferred, pay_scheduled_costs, PaymentScope};
use crate::pay::mana::{
    Helpers, Paying, pool_announcements_pay, pool_pays, quality_groups, quality_plan, quality_uncovered, spendable,
    symbols_paid_with_life, uncovered, with_as_though,
};
use crate::pay::offer::{can_pay_other_fed, Judged};
use crate::pay::parts::{
    can_pay_life, life_paid, payable_life, resolution_may_cause, rest_payable, source_counter_x_cost,
    variable_candidates,
};
use crate::pay::window::{activate_mana, mana_options_while_paying};

/// A cost paid as a spell or ability resolves (CR 118.12, 608.2d): "[payer] may pay [cost]. If they do", and "unless
/// [payer] pays [cost]" (CR 118.12a), which means the same. It is one payment of the whole cost, its mana and its life
/// together, with whatever else it has - permanents, cards, counters, energy - chosen and paid as an activated ability's
/// are. The payer may activate mana abilities while asked, when the cost has mana in it (CR 605.3a, 118.3c); paying is
/// offered once the pool covers the mana, the life total covers the life (CR 118.3) and every other part can be paid, and
/// the life is judged as it is paid (CR 119.4): a player without that much life, or who can't pay another part (too few
/// permanents to sacrifice, CR 118.3), is not asked at all, and one whose mana
/// ability takes it below that (Mana Confluence's life, a painland's damage) can no longer pay, and is offered only
/// declining. An {X} the text does not define is chosen by the payer as they pay (CR 107.3f), as `may_pay_x` chooses it.
/// The question's words are chosen at every ask (`Wording`). Whether it was paid.
pub fn may_pay(cx: &mut Cx, payer: PlayerId, source: ObjectId, subject: ObjectId, cost: &Cost, question: impl Into<Wording>) -> R<bool> {
    let x = (cost.mana.x > 0).then_some(0);
    Ok(pay_during_resolution(cx, payer, source, subject, cost, question, x, ANY_X, None, resolving(cost))?.is_some())
}

/// What paying `cost` as a spell or ability resolves is (CR 118.12, 106.6): anything else, a cost that contains {X} where its
/// mana or its waterbend has one (CR 107.3; Rosheen Meanderer's ruling: "a cost you're asked to pay as part of the
/// resolution of a spell or ability (such as Condescend)"), whatever X is paid at - the {X} stays on the cost (`PayX`).
fn resolving(cost: &Cost) -> Paying {
    Paying::Other { x_cost: cost.mana.x > 0 || cost.waterbend.x > 0 }
}

/// `may_pay` whose "exile it" (`Cost::exile_self`) exiles `with` together with `source`: every object a merged permanent
/// became (CR 731.3c). None of them pays another part of the cost (CR 118.3), and paying is offered only while each can be
/// exiled. Whether it was paid.
pub fn may_pay_exiling(cx: &mut Cx, payer: PlayerId, source: ObjectId, with: &[ObjectId], cost: &Cost, question: &'static Question) -> R<bool> {
    let x = (cost.mana.x > 0).then_some(0);
    let before = cx.cursor;
    let result = pay_during_resolution_inner(cx, payer, source, source, with, cost, question.into(), x, ANY_X, None, resolving(cost));
    published_payment(cx, payer, source, before, &result);
    if result.is_ok() { cx.judge_if_due(); }
    Ok(result?.is_some())
}

/// The cumulative upkeep keyword's payment (CR 702.24a), distinguishable for restricted mana (CR 106.6).
pub fn may_pay_cumulative_upkeep(cx: &mut Cx, payer: PlayerId, source: ObjectId, subject: ObjectId, cost: &Cost, question: &'static Question) -> R<bool> {
    let x = (cost.mana.x > 0).then_some(0);
    Ok(pay_during_resolution(cx, payer, source, subject, cost, question, x, ANY_X, None, Paying::CumulativeUpkeep)?.is_some())
}

/// `may_pay` for a cost whose variable part's size the payer sets as they pay it (`VariableCost::DiscardOneOrMore`): how many
/// it took, or `None` declined.
pub fn may_pay_counted(cx: &mut Cx, payer: PlayerId, source: ObjectId, subject: ObjectId, cost: &Cost, question: &'static Question) -> R<Option<u32>> {
    pay_during_resolution(cx, payer, source, subject, cost, question, None, ANY_X, None, resolving(cost))
}

/// "You may pay {X}" and "unless [payer] pays {X}" as a spell or ability resolves (CR 118.12, 608.2d), the cost keeping its
/// {X} whatever X is (`PayX`): it is paid as the cost it is, so mana that may be spent only on costs that contain {X} may pay
/// it (Rosheen Meanderer's ruling), and a number of generic mana is never put in its place.
///
/// Where the text leaves X to the payer (`PayX::Chosen`, CR 107.3f), one question (`RequestKind::UnlessPays` with its `x`)
/// raises and lowers X, makes mana (CR 605.3a), and pays {X} once the pool covers it, or declines. Any X may be chosen from 0
/// up (paying {0} is still paying, CR 118.5), no higher than the text's bound where it has one ("X can't be greater than
/// ...": `x_most`, and no raise offered past it). Where the text defines X (`PayX::Is`, CR 107.3c), the X is that number and
/// the payer chooses only whether to pay - as where the bound leaves X nothing to choose. The X paid, or `None` when the payer
/// declined: "if you do" and "when you do" (CR 118.12, 603.12) ask whether it was paid, and "X" afterwards is the X paid.
/// `cost` is the cost with its {X} (and any other mana or life beside it).
pub fn may_pay_x(cx: &mut Cx, payer: PlayerId, source: ObjectId, subject: ObjectId, cost: &Cost, x: PayX, question: impl Into<Wording>) -> R<Option<u32>> {
    let range = match x {
        PayX::Chosen { most } => (0, most),
        PayX::Is(n) => (n, Some(n)),
    };
    pay_during_resolution(cx, payer, source, subject, cost, question, Some(range.0), range, None, resolving(cost))
}

/// "You may pay [mana] up to `most` times" (`ANY_NUMBER_OF_TIMES`: "any number of times") as a spell or ability resolves
/// (CR 118.12, 608.2d): one payment, its number chosen by the payer as they pay it (CR 603.12a: "a choice to pay a cost
/// multiple times"), in one question that raises and lowers it from 1 to `most`, makes mana (CR 605.3a), and pays the
/// mana that many times over once the pool covers it, or declines. How many times it was paid, 0 when the payer declined:
/// "when you pay this cost one or more times" triggers once for any number above 0, given that number (CR 603.12a,
/// `Game::reflexive_trigger_counted`). A number whose cost the mana cost's shape can't hold (`ManaCost::times`) is not
/// offered.
pub fn may_pay_times(cx: &mut Cx, payer: PlayerId, source: ObjectId, subject: ObjectId, mana: ManaCost, most: u32, question: &'static Question) -> R<u32> {
    if most == 0 {
        return Ok(0);
    }
    let cost = Cost { mana, ..Cost::NONE };
    Ok(pay_during_resolution(cx, payer, source, subject, &cost, question, Some(1), ANY_X, Some(most), resolving(&cost))?.unwrap_or(0))
}

/// The range of an X chosen as a resolving payment is paid (`x_range`) where the text says nothing of it: from 0, with no
/// bound but what the payer can pay.
const ANY_X: (u32, Option<u32>) = (0, None);

/// The payment `may_pay`, `may_pay_x` and `may_pay_times` ask: with `x` the X chosen so far for a cost with an {X}, else
/// none (a cost without one has an X of 0). `x_range` is the least X may be and the most, where the text bounds it (`PayX`):
/// a least that is also the most leaves nothing to choose - an X the text defines (CR 107.3c) - and the payer is asked only
/// whether to pay. With `times` (`Some(most)`), `x` is instead how many times the cost's mana is paid, 1 to `most`, and the
/// mana paid is that many times over (`ManaCost::times`). What was paid: the X or the number of times (0 for a cost with
/// neither), or `None` declined.
///
/// Every part of the cost is paid as a cost is (CR 118.3, 118.12): mana abilities may be activated while the payer is asked
/// (CR 605.3a), then the payer chooses what the other parts take - the permanents, cards and counters, tapped permanents
/// judged once the mana is made (CR 601.2g-h) - with the same choices a spell's or an ability's cost asks, and the whole is
/// paid at once. Paying is offered only while every part can be paid now. A choice the payer gives up, or a mana ability
/// whose activation is taken back, is undone and the payer asked again (CR 734.1). Each time it is asked, its words are
/// the ones the payment's `Wording` chooses then: a mana ability may have changed what declining does.
fn pay_during_resolution(
    cx: &mut Cx,
    payer: PlayerId,
    source: ObjectId,
    subject: ObjectId,
    cost: &Cost,
    question: impl Into<Wording>,
    x: Option<u32>,
    x_range: (u32, Option<u32>),
    times: Option<u32>,
    purpose: Paying,
) -> R<Option<u32>> {
    let before = cx.cursor;
    let result = pay_during_resolution_inner(cx, payer, source, subject, &[], cost, question.into(), x, x_range, times, purpose);
    published_payment(cx, payer, source, before, &result);
    // A completed payment procedure, including declining it, is a rules instruction boundary. Any non-event state
    // changes made while paying must be judged before the resolving effect continues (CR 603.8, 601.2g-h, 118.12).
    if result.is_ok() { cx.judge_if_due(); }
    result
}

/// A payment a resolution asked of `payer` as one of several players in turn (`Game::choosing_in_turn`), made or declined,
/// published as the choice it was (`Event::Chose`, CR 101.4b): a player asked after them ("for each player ... unless they
/// pay", Lim-Dûl's Hex) knows whether they did. Only where `payer` was asked (an answer was taken since `before`): one who
/// could not pay chose nothing.
fn published_payment(cx: &mut Cx, payer: PlayerId, source: ObjectId, before: usize, result: &R<Option<u32>>) {
    if let Ok(paid) = result
        && cx.cursor > before
        && cx.publishes_choices_of(payer)
    {
        cx.record_only(Event::Chose { player: payer, source, choice: ChoiceMade::Paid(paid.is_some()), to: ChosenTo::Choose });
    }
}

fn pay_during_resolution_inner(
    cx: &mut Cx,
    payer: PlayerId,
    source: ObjectId,
    subject: ObjectId,
    with: &[ObjectId],
    cost: &Cost,
    wording: Wording,
    mut x: Option<u32>,
    (x_least, x_most): (u32, Option<u32>),
    times: Option<u32>,
    purpose: Paying,
) -> R<Option<u32>> {
    // A part no payment during a resolution can have - a spell's or an activated ability's own - can't be paid, and
    // nothing is asked.
    if !resolution_parts(cost) {
        return Ok(None);
    }
    // Where the least X may be is also the most - an X the text defines (CR 107.3c) - the payer chooses no X, and the
    // question shows none: only whether to pay the cost at it.
    let x_chosen = x.is_some() && (times.is_some() || x_most != Some(x_least));
    // CR 701.67a-b: a waterbend cost is mana paid with the rest, which the payer may tap untapped artifacts and creatures for
    // ({1} each, only for its generic mana, `Helpers::waterbend`): its mana joins the total, and it stays named for the payment.
    let folded;
    let cost = if cost.waterbend.generic > 0 {
        folded = Cost { mana: cost.total_mana(), ..*cost };
        &folded
    } else {
        cost
    };
    // "Pay X life" (CR 119.4) is paid with the X chosen; without an {X} to choose it, X is 0.
    let life_of = |x: Option<u32>| if cost.pay_x_life { cost.life + u32::from(x.unwrap_or(0)) } else { cost.life };
    if !can_pay_life(cx, payer, life_of(x)) {
        return Ok(None);
    }
    // CR 118.13b: how a monocolored hybrid symbol is paid is chosen immediately before the cost is paid. A cost paid a number
    // of times is announced as it is paid, that many times over (`pay_mana`). A Phyrexian symbol is announced as the payer
    // pays (`pay_announced`): a spell's mana cost another player pays (Ice Cave) may have one.
    let announced;
    let cost = if cost.mana.twobrid != [0; 5] && times.is_none() {
        let mut mana = cost.mana;
        announce_twobrids_for(cx, payer, source, &mut mana, AnyMana::No, Some(purpose), None)?;
        announced = Cost { mana, ..*cost };
        &announced
    } else {
        cost
    };
    // The cost paid the number of times chosen so far, changed only to a number the cost's shape holds that many times over
    // (`ManaCost::times`); once, it is the cost itself.
    let mut times_total = cost.mana;
    // A payment refused without a question since the position last changed (`ActionKind::PayCost` below).
    let mut refused = false;
    // Whether the payer has not been asked yet.
    let mut first = true;
    loop {
        // "Collect evidence X" (CR 701.59a, 107.3f) is collect evidence of the X chosen so far.
        let evidence;
        let cost = if cost.collect_evidence_x {
            evidence = Cost { collect_evidence: x.unwrap_or(0), ..*cost };
            &evidence
        } else {
            cost
        };
        // The cost as X now stands: each {X} is X generic mana (CR 107.3f).
        let total = match x {
            Some(_) if times.is_some() => times_total,
            Some(n) => {
                ManaCost { generic: cost.mana.generic + u32::from(n) * u32::from(cost.mana.x), x: 0, ..cost.mana }
            }
            None => cost.mana,
        };
        let life = life_of(x);
        // Once a mana ability has cost the payer the life the payment needs, or what another part takes, there is nothing
        // left to do but decline - or, where X sets the life, lower X.
        let mut options = Vec::new();
        let pool = spendable(cx, payer, source, purpose);
        // Mana spent as though it were mana of any color where a rule lets the payer for this payment (CR 609.4b), as the
        // payment itself asks (`pay_mana_used`, `spending_for`): no spell is cast and no ability activated by it.
        // With it, what each type may be spent as though it were (CR 609.4b, `static_rules::spend_as_though`): then the pool
        // pays as a flow, as it does snow mana.
        let spenders = static_rules::any_mana_spenders(cx);
        let any = static_rules::lets_spend_any_mana(cx, &spenders, &Spending { player: payer, source: Some(source), purpose: SpendingFor::Other });
        let as_though = if spenders.is_empty() { [0; 6] } else { static_rules::spend_as_though(cx, &spenders, payer) };
        // Waterbend's taps pay only its generic component; the remainder still observes snow provenance.
        let bent = bendable(cx, payer, cost.waterbend.generic);
        let judged = ManaCost { generic: total.generic - bent.min(total.generic), ..total };
        let life_room = payable_life(cx, payer) - life_paid(life);
        let flow = judged.snow > 0 || as_though != [0; 6];
        let covers = |judged: &ManaCost, life_room: i32| if flow {
            let groups = with_as_though(quality_groups(cx, payer, source, purpose, &[]), &as_though);
            pool_announcements_pay(judged, life_room, any, &|cost| quality_plan(&groups, cost).is_some())
        } else { pool_pays(&pool, judged, life_room, any) };
        // Some of its symbols paid with life rather than mana, where a static ability lets the payer (CR 601.2h, K'rrik's:
        // `announce_symbol_life` asks which as it is paid), from the life the rest of it leaves.
        let pool_covers = covers(&judged, life_room) || judged.mana_value() > 0 && {
            let rules = static_rules::symbol_life(cx, payer);
            // The life those symbols take is no longer there for the Phyrexian ones: judged with what is left.
            rules.reaches(&judged) && symbols_paid_with_life(&judged, &rules, life_room.max(0) as u64, &mut |rest, used| covers(rest, life_room - used as i32))
        };
        let remaining = if flow {
            let groups = with_as_though(quality_groups(cx, payer, source, purpose, &[]), &as_though);
            let best = std::cell::Cell::new(judged);
            pool_announcements_pay(&judged, life_room, any, &|cost| {
                let left = quality_uncovered(&groups, cost);
                if left.mana_value() < best.get().mana_value() { best.set(left); }
                false // Examine every legal hybrid/Phyrexian announcement for the best pool coverage.
            });
            best.get()
        } else { uncovered(&pool, &any.view(&judged)) };
        let life_payable = can_pay_life(cx, payer, life);
        // Paying is judged exactly, on what is there now: the mana abilities have had their chance by the time the payer
        // asks to pay (CR 605.3a, 601.2g-h). Only the mana abilities themselves are offered on what they could feed the rest of
        // the cost, and only where the payment includes mana, which is what gives them a chance at all.
        let mana_asked = total != ManaCost::ZERO || cost.mana.x > 0;
        // A counter count the fixed removals already exceed offers no X (and `resolution_rest_payable` refuses it).
        let counter_limit = source_counter_x_cost(cx, source, cost);
        let payable = life_payable && resolution_rest_payable(cx, payer, source, with, cost, x.unwrap_or(0), false);
        let may_become = payable || mana_asked && life_payable && resolution_rest_payable(cx, payer, source, with, cost, x.unwrap_or(0), true);
        // CR 118.3: a payer who can't pay the cost - too few permanents to sacrifice, cards to discard, counters to remove,
        // even with what their mana abilities could feed it - is not asked at all, as one without the life is not (above).
        // Once asked, a payment a mana ability has since made unpayable is left to declining.
        if first && !may_become {
            return Ok(None);
        }
        first = false;
        if may_become && mana_asked {
            options = mana_options_while_paying(cx, payer, source, purpose);
        }
        if payable && !refused && (judged == ManaCost::ZERO || pool_covers) {
            options.push(ActionOption::simple(ActionKind::PayCost));
        }
        if let (Some(n), Some(most)) = (x, times) {
            // The number of times: from 1 to `most`, and no more than the cost's shape holds that many times over.
            if n < most && cost.mana.times(u32::from(n) + 1).is_some() {
                options.push(ActionOption::simple(ActionKind::IncreaseX));
            }
            if n > 1 {
                options.push(ActionOption::simple(ActionKind::DecreaseX));
            }
        } else if let Some(n) = x
            && x_chosen
            && (may_become || cost.pay_x_life || cost.variable.is_some())
        {
            // X no higher than the text lets it be ("X can't be greater than ...", `PayX::Chosen`; CR 107.3f), and below
            // that bound no higher than what pays it can reach:
            let more = x_most.is_none_or(|most| n < most) && match counter_limit {
                Some(Some(limit)) => n < limit,
                Some(None) => false,
                // Collect evidence X no further than the graveyard could pay (CR 701.59b), counted as collect evidence is.
                None if cost.collect_evidence_x => resolution_rest_payable(cx, payer, source, with, &Cost { collect_evidence: n + 1, ..*cost }, n + 1, false),
                // X paid in life no further than the life there is to pay it with (CR 119.4), and X paid in mana as far as
                // an X announced for a cast goes (`most_x`): no bound play can reach, the mana abilities activated while
                // paying making what the pool lacks (CR 605.3a).
                None => (!cost.pay_x_life || can_pay_life(cx, payer, life_of(Some(n + 1)))) && n < most_x(cost.mana, u32::from(cost.mana.x)),
            };
            if more {
                options.push(ActionOption::simple(ActionKind::IncreaseX));
            }
            if n > x_least {
                options.push(ActionOption::simple(ActionKind::DecreaseX));
            }
        }
        options.push(ActionOption::simple(ActionKind::DeclineCost));
        // The X the payer is choosing, if they are choosing one: an X the text defines is shown in the cost, not chosen.
        let shown_x = x.filter(|_| x_chosen);
        // A counter count is X's when the X removes counters from the source: the payer reads what X removes, not mana.
        let removes = match cost.variable { Some(VariableCost::RemoveAnyNumberOfCounters(kind)) if shown_x.is_some() => Some(kind), _ => None };
        // A collect evidence X is X's too: the payer reads the evidence X collects, not mana.
        let evidence = cost.collect_evidence_x && shown_x.is_some();
        let shown_most = x_most.filter(|_| x_chosen && times.is_none());
        // The words as they stand now: a mana ability activated since the last ask may have changed what declining does
        // (`Wording`); the payment stays the one it is.
        let question = wording.words(cx);
        let ask = RequestKind::UnlessPays {
            source, subject, total, remaining, life, life_payable, question, payment: wording.question, options,
            x: shown_x, x_most: shown_most, times, removes, evidence,
        };
        let Some(answer) = cx.ask_paying(payer, ask, false)? else { continue };
        let Answer::Act(action) = answer else { return Ok(None) };
        match action.kind {
            ActionKind::ActivateAbility => {
                let from = action.source.expect("source");
                // A mana ability whose activation is taken back (its cost found unpayable once its mana is paid) is undone,
                // and the payer asked again.
                let (mark, log_mark, since) = (cx.s().mark(), cx.g.log.len(), crate::takeback::action_begins(cx.g));
                match activate_mana(cx, payer, from, action.index, action.color, action.color.is_none() && action.mana == Some(Mana::C), &action.targets) {
                    Ok(()) => { crate::takeback::action_over(cx.g, since); cx.judge_if_due(); refused = false; }
                    Err(Stop::Cancel) => { crate::takeback::take_back(cx, mark, log_mark, since); cx.judge_if_due(); }
                    Err(stop) => return Err(stop),
                }
            }
            // A number of times moves only to one the cost's shape holds (the options offer no other).
            ActionKind::IncreaseX | ActionKind::DecreaseX if times.is_some() => {
                refused = false;
                let n = x.unwrap_or(1);
                let to = if action.kind == ActionKind::IncreaseX { n.saturating_add(1) } else { n.saturating_sub(1) };
                if let Some(t) = cost.mana.times(u32::from(to)).filter(|_| to >= 1) {
                    x = Some(to);
                    times_total = t;
                }
            }
            ActionKind::IncreaseX => {
                refused = false;
                x = x.map(|n| n + 1);
            }
            ActionKind::DecreaseX => {
                refused = false;
                x = x.map(|n| n.saturating_sub(1));
            }
            ActionKind::PayCost => {
                let (mark, log_mark, asked, since) = (cx.s().mark(), cx.g.log.len(), cx.cursor, crate::takeback::action_begins(cx.g));
                match pay_announced(cx, payer, source, with, cost, total, life, x.unwrap_or(0), purpose) {
                    // Without an X, what was paid is how many the variable part took (`may_pay_counted`), if it has one.
                    Ok(taken) => {
                        crate::takeback::finished(cx.g, since);
                        return Ok(Some(x.unwrap_or(taken)));
                    }
                    // A choice given up: nothing was paid, and the payer is asked again. A payment the engine refused
                    // without asking the payer anything would be refused again on the same position: paying is not offered
                    // again until something changes (a mana ability, X), so no seat that pays when it can loops.
                    Err(Stop::Cancel) => {
                        refused = cx.cursor == asked;
                        crate::takeback::take_back(cx, mark, log_mark, since);
                        cx.judge_if_due();
                    }
                    Err(stop) => return Err(stop),
                }
            }
            _ => return Ok(None),
        }
    }
}

/// Pays a resolution's cost with `total` its mana and `life` its life: its Phyrexian symbols are announced first, each
/// paid with its color or 2 life, immediately before the cost is paid (CR 118.13b, 107.4f), and the life they take is paid
/// with the rest. A choice of more life than the payer can pay gives the payment up, to be asked again.
fn pay_announced(cx: &mut Cx, payer: PlayerId, source: ObjectId, with: &[ObjectId], cost: &Cost, mut total: ManaCost, mut life: u32, x: u32, purpose: Paying) -> R<u32> {
    if total.has_phyrexian() {
        life += announce_life_for(cx, payer, source, &mut total, AnyMana::No, None, Some(purpose), false)?;
        if !rest_payable(cx, payer, 0, life, None) {
            return Err(Stop::Cancel);
        }
    }
    // CR 601.2h by way of 118.12: the symbols a static ability lets the payer pay with life rather than mana (K'rrik's: "Any
    // time you pay mana, that's a cost"), chosen as the cost is paid - the mana abilities have had their window while the
    // payer was asked (CR 605.3a) - and paid with the mana.
    let symbol_life = announce_symbol_life(cx, payer, source, &mut total, purpose, None, life, false)?;
    pay_resolution_cost(cx, payer, source, with, cost, total, life, x, purpose, symbol_life)
}

/// Chooses what the parts of a resolution's cost other than mana and life take, then pays the whole (CR 118.3, 601.2h):
/// the mana from the pool, the life, and each other part as an activated ability's cost pays it (`activate`). `x` is the
/// X paid, for a "sacrifice X" part. `with`: the other objects its "exile it" exiles with the source (`may_pay_exiling`). How
/// many the variable part took ("discard one or more"), 0 for none.
/// `symbol_life`: the symbols of `total`'s mana announced to be paid with life rather than mana, already taken out of it
/// (`announce_symbol_life`), their life paid with the mana.
#[allow(clippy::too_many_arguments)]
pub(super) fn pay_resolution_cost(cx: &mut Cx, payer: PlayerId, source: ObjectId, with: &[ObjectId], cost: &Cost, total: ManaCost, life: u32, x: u32, purpose: Paying, symbol_life: SymbolLifePaid) -> R<u32> {
    // The payer has already had the 605.3a mana-ability window in UnlessPays. All remaining operations, including
    // individual mana units, may be paid in any order; a failed payment is reversed by the enclosing payment journal.
    let helpers = Helpers { waterbend: cost.waterbend.generic, waterbends: u32::from(cost.waterbend.generic > 0 || cost.waterbend.x > 0), abilities_closed: true, purpose, exiled_with_source: with, life: symbol_life.life, symbol_life, ..Helpers::NONE };
    let extra_life = life - cost.life.min(life);
    let payment = cx.g.log.len() as u32;
    let resolving = if cx.g.mana_interval.is_none() {
        cx.s().agenda.get(cx.frame).and_then(|frame| match frame.kind { cantrip_state::FrameKind::Resolve { serial } => Some(serial), _ => None })
    } else { None };
    cx.record(Event::ResolutionPaymentBegan { payment, source, payer, resolving });
    let mut later = Deferred::default();
    let (_, _, _, _, _, _, variable_paid, _, _) = pay_scheduled_costs(
        cx, payer, source, PaymentScope::Resolution { payment, payer }, cost, &[], &[], &[], &[], &[], &[], &[], None,
        extra_life, 0, total, &helpers, None, u32::from(x), 0, false, &[], &mut later,
    )?;
    // The payment is committed: what it chose from a hidden zone is carried out now.
    commit(cx, &mut later)?;
    // A payer who left the game at a question of it (CR 104.3a) has not paid it (CR 800.4f).
    if !cx.s().in_game(payer) {
        return Err(Stop::Cancel);
    }
    Ok(u32::try_from(variable_paid.unwrap_or(0)).unwrap_or(u32::MAX))
}

/// Whether a cost has only parts a payment during a resolution can have (CR 118.12). A loyalty cost is a loyalty
/// ability's (CR 606.4); "sacrifice the permanent that gives this ability" a granted ability's (CR 201.5a); emerge,
/// tapping a creature for a spell's reduction and craft's materials are a spell's or an activation's own (CR 702.119a,
/// 702.180a, 702.167a); exerting is done as a creature attacks (CR 701.43a). None of these is a cost a resolving spell or
/// ability asks for, so one is never paid. Every field is named, so a new kind of cost part is looked at here.
fn resolution_parts(cost: &Cost) -> bool {
    let Cost {
        components,
        mana: _,
        waterbend,
        life: _,
        energy: _,
        tap: _,
        sacrifice_self: _,
        sacrifice_granter,
        exile_granter,
        tap_granter,
        discard_self: _,
        permanents: _,
        loyalty,
        remove_counters: _,
        put_counters: _,
        remove_any_counter: _,
        remove_counters_among: _,
        exile_self: _,
        discard: _,
        discard_at_random: _,
        pay_x_life: _,
        exile_from_graveyard: _,
        exile_from_graveyard_of: _,
        exile_from_a_graveyard: _,
        exert,
        tap_creatures: _,
        emerge,
        exile_from_hand: _,
        exile_from_hand_for_less: _,
        tap_permanents: _,
        unattach_self: _,
        reveal_secret_type,
        return_self: _,
        put_self_into_library,
        variable: _,
        discard_hand: _,
        collect_evidence: _,
        collect_evidence_x: _,
        exile_symbols: _,
        behold: _,
        behold_exile: _,
        behold_type: _,
        choose,
        blight: _,
        tap_to_reduce,
        materials,
        forage: _,
    } = *cost;
    // A waterbend cost's {X} is announced with a spell's (CR 107.3a), which a payment during a resolution has none of.

    components.iter().all(resolution_parts)
        && waterbend.x == 0
        && choose.is_none()

        && !sacrifice_granter
        && !exile_granter
        && !tap_granter
        && loyalty.is_none()
        && !exert
        && !reveal_secret_type
        && !emerge
        && !tap_to_reduce
        && materials.is_none()
        && put_self_into_library.is_none()
}

/// Whether the parts of a resolution's cost other than mana and life could be paid now (CR 118.3), `x` the X chosen: the
/// parts that name the source ("tap this", "sacrifice this", "discard this card") only while it is where they need it and
/// its payer's, and the rest as an activated ability's cost is judged (`can_pay_activation`). {T} here is no activated
/// ability's, so summoning sickness (CR 302.6) has no say. "Exile it" takes a card from any graveyard: a creature the payer
/// controlled dies into its owner's (CR 404.1, 400.3), and the payer exiles it there.
///
/// `feeds`: whether what the mana abilities could feed the cost counts (`can_pay_other_fed`) - only while the payer may still
/// activate them for its mana. `with`: the other objects "exile it" exiles with the source (`may_pay_exiling`).
fn resolution_rest_payable(cx: &Cx, payer: PlayerId, source: ObjectId, with: &[ObjectId], cost: &Cost, x: u32, feeds: bool) -> bool {
    let obj = cx.s().obj(source);
    let live = live(cx.s(), source);
    let yours_on_battlefield = live && obj.zone.is(ZoneKind::Battlefield) && obj.controller == payer;
    let in_your = |zone: Zone| live && obj.zone == zone;
    if (cost.tap && !(yours_on_battlefield && !obj.tapped))
        || ((cost.sacrifice_self || cost.return_self || cost.unattach_self) && !yours_on_battlefield)
        || (cost.discard_self && !in_your(Zone::hand(payer)))
        || (cost.exile_self && !(yours_on_battlefield || in_your(Zone::hand(payer)) || (live && obj.zone.is(ZoneKind::Graveyard))))
        || ((cost.remove_counters.is_some() || cost.remove_any_counter || cost.put_counters.is_some()) && !live)
    {
        return false;
    }
    // A discard the resolving spell or ability can't cause the payer to make can't pay (CR 101.2, 118.3; Tamiyo, Collector of
    // Tales's ruling), as a sacrifice can't (`may_sacrifice_for`). Discarding an empty hand discards nothing.
    let discards = cost.discard_self
        || !cost.discard.is_none()
        || cost.discard_at_random > 0
        || (cost.discard_hand && !cx.s().zone(Zone::hand(payer)).is_empty())
        || matches!(cost.variable, Some(VariableCost::DiscardOneOrMore(_)));
    if discards && !resolution_may_cause(cx, payer, CauseKind::Discard) {
        return false;
    }
    // "Sacrifice X" takes X of them (CR 107.3f).
    if let Some(variable @ (VariableCost::SacrificeX(_) | VariableCost::SacrificeAnyNumber { .. })) = cost.variable
        && variable_candidates(cx, source, payer, variable, None, None).len() < x as usize
    {
        return false;
    }
    if source_counter_x_cost(cx, source, cost).is_some_and(|limit| limit.is_none_or(|limit| x > limit)) {
        return false;
    }
    let rest = Cost { tap: false, mana: ManaCost::ZERO, ..*cost };
    if with.is_empty() {
        return can_pay_other_fed(cx, source, payer, &rest, Judged::Activation, None, None, feeds) || cost.tap;
    }
    // "Exile it" takes every object it is (CR 731.3c), and an object pays only one part of a cost (CR 118.3): each must be
    // there to exile, and the rest is judged as though they were already gone from their zones, so that no part counts them.
    if !cost.exile_self || !with.iter().all(|&o| is_live(cx, o) && !cx.s().obj(o).zone.is(ZoneKind::PhasedOut)) {
        return false;
    }
    let mut copy = cx.g.hypothetical();
    for &o in with {
        let zone = copy.state.obj(o).zone;
        copy.state.zone_remove(zone, o);
    }
    let sim = Cx { g: &mut copy, frame: cx.frame, cursor: cx.cursor, mana_source: cx.mana_source, entering: cx.entering,
        lineage: Vec::new(), damage: None, asked_at: cx.asked_at, doer: cx.doer, producing: None, reached: None };
    can_pay_other_fed(&sim, source, payer, &rest, Judged::Activation, None, None, feeds) || cost.tap
}

/// Whether an object is somewhere it can be found by its id: still the same object.
#[allow(dead_code)]
fn is_live(cx: &Cx, id: ObjectId) -> bool {
    live(cx.s(), id)
}

#[cfg(test)]
#[path = "../resolution_counter_cost_tests.rs"]
mod resolution_counter_cost_tests;

#[cfg(test)]
#[path = "../resolution_exile_any_tests.rs"]
mod resolution_exile_any_tests;

#[cfg(test)]
#[path = "../collect_evidence_x_tests.rs"]
mod collect_evidence_x_tests;

#[cfg(test)]
#[path = "../resolution_x_tests.rs"]
mod resolution_x_tests;
