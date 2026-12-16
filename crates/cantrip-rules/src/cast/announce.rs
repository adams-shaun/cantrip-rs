//! What is announced of a spell or an ability before its total cost is locked (CR 601.2b, 601.2f): modes, X, optional and
//! additional costs, how hybrid and Phyrexian symbols are paid, and the order reductions are applied in.

use cantrip_api::*;
use cantrip_state::{XCost, XCosted};

use crate::{Cx, R, static_rules, Stop};
use crate::mana::unsure;
use crate::cast::as_cast::face_of;
use crate::cast::cost::{
    add_extra_totals, apply_deltas, at_least, change_any, cost_change_sources, Deltas, deltas, escalate_cost,
    first_announcement, kicker_total, met_hybrids, modal_cost, order_losses, reach_with_colored, reduced,
    reduced_in_order, reduction_choices, reduction_effects, reduction_reach, room_for, split_reduction, x_total,
};
use crate::cast::payable::{deltas_by_x, pay_with, pay_with_grantors};
use crate::layers;
use crate::mana::available::{Available, available, available_in_public, can_afford_as};
use crate::mana::spending::stands_for;
use crate::pay::mana::{Helpers, Paying, payment_for, spend_any_now, spending_for};
use crate::pay::offer::{can_pay_activation_parts, can_pay_other, ManaFeed, permanents_at_most};
use crate::pay::bans::{life_fixed, payable_life_for};
use crate::targets::{eligible_modes, target_candidates};

/// A modal spell's modes as it is cast (CR 601.2b, 700.2): `range` of them chosen, each adding its cost (spree, escalate)
/// to the total. Returns the chosen modes, which the stack item now holds.
#[allow(clippy::too_many_arguments)]
pub(super) fn cast_modes(
    cx: &mut Cx,
    player: PlayerId,
    spell: ObjectId,
    item: &mut StackItem,
    modal: &'static ModalDef,
    range: (u8, u8),
    cost: &mut Cost,
    extra: &mut Cost,
    any: AnyMana,
) -> R<u32> {
    let mask = choose_modes(cx, player, spell, None, item.ability, modal, range, cost.mana, None, any)?;
    cost.mana = modal_cost(modal, mask, cost.mana).ok_or(Stop::Cancel)?;
    item.modes = mask;
    // CR 702.120a: the rest of the escalate cost (a discard) is an additional cost, chosen and paid with the others.
    let mut escalate = escalate_cost(modal, mask).ok_or(Stop::Cancel)?;
    escalate.mana = ManaCost::ZERO;
    *extra = add_extra_totals(*extra, escalate).ok_or(Stop::Cancel)?;
    Ok(mask)
}

/// Asks for a modal spell's or ability's modes (CR 601.2b, 602.2b, 700.2), as the C# engine's `ChooseModesPrompt`:
/// `range` (at least, at most) of the eligible modes, with the ones whose own cost could be paid beside `base` as advice.
/// Returns the chosen modes as a bit for each. `any`: what mana may pay the cost (CR 609.4b), which what could be paid reads.
/// `acquisition` is how `source` has the ability `ability` being announced, none for the spell `source` (`Asker::targeting`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn choose_modes(cx: &mut Cx, player: PlayerId, source: ObjectId, acquisition: Option<AbilityAcquisition>, ability: AbilityRef, modal: &ModalDef, range: (u8, u8), base: ManaCost, by: Option<Linked>, any: AnyMana) -> R<u32> {
    let (least, max) = range;
    let asker = Asker { instance: acquisition.map(|acquisition| AbilityInstance { ability, acquisition }), source, controller: player, by, spell: acquisition.is_none() };
    let eligible = eligible_modes(cx, &asker, modal);
    let costed = modal.modes.iter().any(|m| m.cost.mana_value() > 0);
    let affordable: Vec<u8> = if costed {
        eligible.iter().copied().filter(|&i| can_afford_as(cx, player, source, &base.plus(&modal.modes[i as usize].cost), any)).collect()
    } else {
        Vec::new()
    };
    // A condition on the modal definition may allow more modes than its printed default.
    let mut most = max.max(modal.most(cx, &asker, 0));
    // An escalate cost whose parts other than mana the player could not pay (a discard: CR 702.120a, 118.3) narrows the range
    // to what they could: judged with what the mana abilities they may activate before the costs are paid could add (CR
    // 601.2g-h, `can_pay_other`: a card Chromatic Sphere draws may be discarded), and refused by the payment if it still can't
    // be. Its mana is not judged here: the total is only determined once the targets are announced (CR 601.2c, 601.2f), and
    // what increases or reduces it may read them, so a count it would refuse here could be paid (Helm of Awakening). The
    // payment refuses mana the player cannot pay, and the cast is taken back (CR 601.2h, 734.1).
    if modal.escalate.is_some() {
        let payable = |cx: &Cx, n: u8| {
            let first_n = (0..usize::from(n)).fold(0u32, |mask, i| modal.with(mask, i));
            escalate_cost(modal, first_n).is_some_and(|escalate| can_pay_other(cx, source, player, &escalate))
        };
        while most > least.max(1) && !payable(cx, most) {
            most -= 1;
        }
    }
    // Which modes have a target left is read again as a player leaves the game at the question (CR 104.3a, 700.2a).
    if cx.concessions_here() {
        cx.still_casting()?;
        return choose_modes(cx, player, source, acquisition, ability, modal, range, base, by, any);
    }
    let ask = RequestKind::ChooseModes {
        source,
        modes: (0..modal.modes.len() as u8).map(|i| Label::Mode(ability, i)).collect(),
        eligible,
        count: least,
        at_most: if most > least { most } else { 0 },
        affordable,
        additional_cost: false,
        repeat: modal.repeat,
        pawprints: modal.pawprint_weights(),
    };
    // Each mode is shown in the words the text announcing it has (`Request::words`, `RequestKind::worded_by`, CR 612.1).
    match cx.ask_core(player, ask, true)? {
        Answer::Modes(chosen) => {
            let modes = chosen.iter().fold(0u32, |mask, &i| modal.with(mask, i as usize));
            cx.emit_by(Event::ModesChosen { player, source, ability, modes }, acquisition.unwrap_or_default());
            Ok(modes)
        }
        _ => Err(Stop::Cancel),
    }
}

/// Announces the nonhybrid equivalent of a cost's monocolored hybrid symbols (CR 601.2b, 118.13a): which {2/W} are paid
/// with {2} rather than {W}, any number of them, before the cost is totalled, so a generic reduction then reduces what was
/// announced as {2} (CR 601.2f, 118.7a). They become that generic mana or their color's symbols in `cost`. The advice is
/// the fewest paid with {2} that leave a cost the player could pay; `any`: what mana may pay it (CR 609.4b).
pub(crate) fn announce_twobrids(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &mut ManaCost, any: AnyMana) -> R<()> {
    announce_twobrids_for(cx, player, source, cost, any, None, None)
}

// A resolving cost's purpose is explicit: neither the source's zone nor its type makes it an activation. `outer`: what mana
// may pay it as the announcement reads it (`can_afford_as`).
fn announcement_affordable(cx: &Cx, player: PlayerId, source: ObjectId, cost: &ManaCost, purpose: Option<Paying>, outer: AnyMana) -> bool {
    match purpose {
        Some(purpose) => {
            let any = static_rules::spend_any_mana_for(cx, player, source, || spending_for(cx, source, purpose));
            available(cx, player).covers_viewed(cost, &payment_for(cx, player, source, purpose), &|cost| any.view(&outer.view(cost)))
        }
        None => can_afford_as(cx, player, source, cost, outer),
    }
}

/// `costed`: what the cost is a cost of, where the cost changes in play apply to it (a spell being cast): the advice judges
/// each announcement by the totals they could make of it (`change_any`, before any target is announced), so a {2/W} a
/// generic reduction would take off as {2} is advised as {2}.
pub(crate) fn announce_twobrids_for(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &mut ManaCost, any: AnyMana, purpose: Option<Paying>, costed: Option<Costed>) -> R<()> {
    let mut symbols: Vec<Color> = Vec::new();
    for (i, &n) in cost.twobrid.iter().enumerate() {
        for _ in 0..n {
            symbols.push(Color::ALL[i]);
        }
    }
    if symbols.is_empty() {
        return Ok(());
    }
    let n = symbols.len();
    let changers = if costed.is_some() { cost_change_sources(cx) } else { Vec::new() };
    let affordable: Vec<u8> = if n <= 8 {
        let mut masks: Vec<u32> = (0u32..1 << n).collect();
        masks.sort_by_key(|m| (m.count_ones(), *m));
        masks
            .into_iter()
            .find(|&mask| {
                let generic: Vec<bool> = (0..n).map(|i| mask & (1 << i) != 0).collect();
                let mut rest = cost.with_twobrids_paid(&generic);
                // Phyrexian symbols are announced next; the advice reads them as their color, a hybrid one as its two.
                for (i, k) in std::mem::take(&mut rest.phyrexian).into_iter().enumerate() {
                    rest.symbols[Color::ALL[i].mana() as usize] += k;
                }
                rest.hybrid_phyrexian_as_mana();
                match costed {
                    Some(costed) => change_any(cx, &changers, player, costed, rest, None, &[], None, &mut |total, least| {
                        announcement_affordable(cx, player, source, &at_least(total, least), purpose, any)
                    }),
                    None => announcement_affordable(cx, player, source, &rest, purpose, any),
                }
            })
            .map(|mask| (0..n as u8).filter(|&i| mask & (1 << i) != 0).collect())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    // A choice of modes holds at most 255 (its indices are a byte), and a cost can hold more of these symbols: past that
    // they are asked about a page at a time, in order, each still the player's choice.
    const PAGE: usize = u8::MAX as usize;
    let mut generic = vec![false; n];
    for start in (0..n).step_by(PAGE) {
        let page = start..n.min(start + PAGE);
        let ask = RequestKind::ChooseModes {
            source,
            modes: symbols[page.clone()].iter().map(|&c| Label::PayGeneric(c)).collect(),
            eligible: (0..page.len() as u8).collect(),
            count: 0,
            at_most: page.len() as u8,
            affordable: if start == 0 { affordable.clone() } else { Vec::new() },
            additional_cost: true,
            repeat: false,
            pawprints: Vec::new(),
        };
        let chosen = match cx.ask_core(player, ask, true)? {
            Answer::Modes(chosen) => chosen,
            _ => return Err(Stop::Cancel),
        };
        for i in chosen {
            generic[page.start + i as usize] = true;
        }
    }
    *cost = cost.with_twobrids_paid(&generic);
    Ok(())
}

/// Splits each hybrid symbol of the reductions that apply to a cost (CR 118.7e): the payer chooses one half of each as the
/// reduction is applied - of {U/R} {U} or {R}, of {2/R} {R} or {2} of generic mana (`Label::ReduceAs`, `Label::ReduceGeneric`,
/// each the second half; unchosen, the first). Asked only where a reduction has such a symbol. The halves, for
/// `split_reduction`.
pub(crate) fn announce_reduction(cx: &mut Cx, player: PlayerId, source: ObjectId, costed: Costed, cost: &ManaCost, targets: &[Target], any: AnyMana) -> R<Vec<bool>> {
    let Deltas { more, less: whole, colored, .. } = deltas(cx, &cost_change_sources(cx), player, costed, None, targets);
    let n = reduction_choices(&whole);
    if n == 0 {
        return Ok(Vec::new());
    }
    let mut modes: Vec<Label> = whole.hybrid.iter().map(|(a, b)| Label::ReduceAs(a, b, b)).collect();
    for (i, &k) in whole.twobrid.iter().enumerate() {
        modes.extend(std::iter::repeat_n(Label::ReduceGeneric(Color::ALL[i]), k as usize));
    }
    // Advice: the fewest second halves that leave a total the player could pay.
    let affordable: Vec<u8> = if n <= 8 {
        let mut masks: Vec<u32> = (0u32..1 << n).collect();
        masks.sort_by_key(|m| (m.count_ones(), *m));
        masks
            .into_iter()
            .find(|&mask| {
                let split: Vec<bool> = (0..n).map(|i| mask & (1 << i) != 0).collect();
                can_afford_as(cx, player, source, &reduced(cost.plus(&more), &split_reduction(&whole, &split), &colored, 0), any)
            })
            .map(|mask| (0..n as u8).filter(|&i| mask & (1 << i) != 0).collect())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let ask = RequestKind::ChooseModes {
        source,
        modes,
        eligible: (0..n as u8).collect(),
        count: 0,
        at_most: n as u8,
        affordable,
        additional_cost: true,
        repeat: false,
        pawprints: Vec::new(),
    };
    let chosen = match cx.ask_core(player, ask, true)? {
        Answer::Modes(chosen) => chosen,
        _ => return Err(Stop::Cancel),
    };
    Ok((0..n as u8).map(|i| chosen.contains(&i)).collect())
}

/// Asks the order the cost reductions are applied in, where the orders lock in different totals (CR 601.2f: "If multiple cost
/// reductions apply, the player may apply them in any order"): only between a reduction of colored mana only and a colored
/// one that takes generic mana for a missing color (`Deltas::ordered`, `order_losses`). Asked once every other choice the total
/// depends on is made - the reductions' hybrid symbols split, the cast's own reductions known (harmonize, a sacrifice or an
/// exile for each, emerge's sacrifice: `off`, the generic mana they take off) - so each option names the total it locks in:
/// the cost changes' total in that order, less `off` (generic reductions commute with every other), with the least it may
/// come to applied (`CostDelta::at_least`). The cheapest is first and the default (`Label::ReductionOrder`); a player may want
/// a dearer one to spend more mana ("for each color of mana spent", converge). `cost` is the total as announced, before the
/// cost changes. The generic mana the order chosen takes off less than the cheapest; 0, asking nothing, where every order
/// locks in the same total.
#[allow(clippy::too_many_arguments)]
pub(super) fn announce_order(cx: &mut Cx, player: PlayerId, source: ObjectId, costed: Costed, cost: &ManaCost, targets: &[Target], split: &[bool], any: AnyMana, off: u32) -> R<u32> {
    let sources = cost_change_sources(cx);
    let d = deltas(cx, &sources, player, costed, None, targets);
    if !d.ordered {
        return Ok(0);
    }
    let effects = reduction_effects(cx, &sources, player, costed, None, targets, None);
    let less = split_reduction(&d.less, split);
    let first = first_announcement(&cost.plus(&d.more), &less, &d.colored);
    // Each total once, by the order that takes the least off it.
    let mut totals: Vec<(ManaCost, u32)> = Vec::new();
    for lost in order_losses(&first, &effects, split) {
        let mut total = reduced_in_order(first, &less, &d.colored, lost, d.discount);
        total.generic = total.generic.saturating_sub(off);
        let total = at_least(total, d.least);
        if !totals.iter().any(|(t, _)| *t == total) {
            totals.push((total, lost));
        }
    }
    if totals.len() < 2 {
        return Ok(0);
    }
    // Advice: the cheapest the player could pay.
    let affordable: Vec<u8> = totals.iter().position(|(t, _)| can_afford_as(cx, player, source, t, any)).map(|i| vec![i as u8]).unwrap_or_default();
    let ask = RequestKind::ChooseModes {
        source,
        modes: totals.iter().map(|&(t, _)| Label::ReductionOrder(t, false)).collect(),
        eligible: (0..totals.len() as u8).collect(),
        count: 1,
        at_most: 1,
        affordable,
        additional_cost: true,
        repeat: false,
        pawprints: Vec::new(),
    };
    match cx.ask_core(player, ask, true)? {
        Answer::Modes(chosen) => Ok(chosen.first().and_then(|&i| totals.get(i as usize)).map_or(0, |&(_, lost)| lost)),
        _ => Err(Stop::Cancel),
    }
}

/// Announces the half each two-color hybrid symbol of a cost is paid with (CR 601.2b), where a reduction meets it
/// (`met_hybrids`): announced as a half the reduction takes, the symbol is reduced to nothing (CR 118.7c); as the other, it
/// is paid with that half and the reduction takes generic mana instead, or nothing where it reduces only colored mana
/// (`CostDelta::less_colored`) - which a player may want, to spend mana of that
/// color ("if {R} was spent to cast this spell"). Each met symbol is announced as a half the reduction takes unless the
/// player chooses its other half (`Label::PayHybridAs`). A symbol no reduction meets is paid either way as the cost is paid,
/// which comes to the same, and is not asked about. Asked once the targets are announced, since a reduction may read
/// them (CR 601.2f): an announcement nothing reads before the total cost is determined is the same then as before them.
/// `any`: what mana may pay the cost (CR 609.4b), which the advice reads.
pub(crate) fn announce_hybrids(cx: &mut Cx, player: PlayerId, source: ObjectId, costed: Costed, cost: &mut ManaCost, targets: &[Target], any: AnyMana) -> R<()> {
    announce_hybrids_as(cx, player, source, costed, cost, targets, any).map(|_| ())
}

/// `announce_hybrids`, saying which symbols were announced as which half: each symbol, and the half it is paid with.
pub(super) fn announce_hybrids_as(cx: &mut Cx, player: PlayerId, source: ObjectId, costed: Costed, cost: &mut ManaCost, targets: &[Target], any: AnyMana) -> R<Vec<((Mana, Mana), Mana)>> {
    /// The most symbols one choice of modes holds (its indices are a byte).
    const PAGE: usize = u8::MAX as usize;
    /// The most symbols the advice tries every choice of: as many as a choice of reductions' is (`announce_reduction`).
    const ADVISED: usize = 8;
    if cost.hybrid.is_empty() {
        return Ok(Vec::new());
    }
    let Deltas { more, less: whole, colored, .. } = deltas(cx, &cost_change_sources(cx), player, costed, None, targets);
    // A reduction by hybrid mana is split after this (CR 118.7e): a cost symbol either half could meet is asked about.
    let less = reduction_reach(&whole);
    // Increases come first (CR 601.2f): a colored one ("{B} more") absorbs a reduction of its type before a hybrid symbol does.
    // Only the cost's own hybrid symbols are announced here: of each kind met, as many as the cost has.
    let reach = reach_with_colored(&less, &colored);
    let with_more = cost.plus(&more);
    let met: Vec<((Mana, Mana), u32, Vec<Mana>)> =
        met_hybrids(&with_more, &reach).into_iter().map(|(pair, _, halves)| (pair, cost.hybrid.count(pair), halves)).filter(|(_, n, _)| *n > 0).collect();
    if met.is_empty() {
        return Ok(Vec::new());
    }
    let mut room: [u32; 6] = std::array::from_fn(|m| room_for(&with_more, &reach, Mana::ALL[m]));
    // More met symbols than one choice holds (a multikicker paid over): of each kind, as many as the reductions could take
    // off of its halves are asked about, and the rest left hybrid, paid with either half as the cost is paid. Symbols of a
    // kind are alike and a reduction meets no more of them than that, so nothing the payer could announce is lost.
    let total: usize = met.iter().map(|(_, n, _)| *n as usize).sum();
    let asked = |(a, b): (Mana, Mana), n: u32| if total > PAGE { n.min(room[a as usize] + room[b as usize]) } else { n };
    let asked: Vec<u32> = met.iter().map(|&(pair, n, _)| asked(pair, n)).collect();
    // Each met symbol asked about: its kind, the half it is announced as unless chosen otherwise, and its other half. That
    // half is one the reductions still have room for after the symbols before it, where it has one: {W/U}{W/U} under {W}{U}
    // less is {W}{U}.
    let mut symbols: Vec<((Mana, Mana), Mana, Mana)> = Vec::new();
    for ((pair, _, halves), &k) in met.iter().zip(&asked) {
        for _ in 0..k {
            let taken = halves.iter().copied().find(|&m| room[m as usize] > 0).unwrap_or(halves[0]);
            room[taken as usize] = room[taken as usize].saturating_sub(1);
            symbols.push((*pair, taken, if taken == pair.0 { pair.1 } else { pair.0 }));
        }
    }
    // What the reductions could take off is a few symbols, never more than a choice holds; were it more, the symbols past
    // it are left hybrid as above.
    symbols.truncate(PAGE);
    let announced = |chosen: &[bool]| {
        let mut out = *cost;
        for (i, &(pair, taken, other)) in symbols.iter().enumerate() {
            out.hybrid.remove(pair);
            let half = if chosen[i] { other } else { taken };
            out.symbols[half as usize] += 1;
        }
        out
    };
    let n = symbols.len();
    let fits = |chosen: &[bool]| can_afford_as(cx, player, source, &reduced(announced(chosen).plus(&more), &less, &colored, 0), any);
    // Advice: the fewest symbols announced as their other half that leave a total the player could pay - every choice
    // tried where there are few, else none of them where that is paid.
    let affordable: Vec<u8> = if n <= ADVISED {
        let mut masks: Vec<u32> = (0u32..1 << n).collect();
        masks.sort_by_key(|m| (m.count_ones(), *m));
        masks
            .into_iter()
            .find(|&mask| fits(&(0..n).map(|i| mask & (1 << i) != 0).collect::<Vec<bool>>()))
            .map(|mask| (0..n as u8).filter(|&i| mask & (1 << i) != 0).collect())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let ask = RequestKind::ChooseModes {
        source,
        modes: symbols.iter().map(|&((a, b), _, other)| Label::PayHybridAs(a, b, other)).collect(),
        eligible: (0..n as u8).collect(),
        count: 0,
        at_most: n as u8,
        affordable,
        additional_cost: true,
        repeat: false,
        pawprints: Vec::new(),
    };
    let chosen = match cx.ask_core(player, ask, true)? {
        Answer::Modes(chosen) => chosen,
        _ => return Err(Stop::Cancel),
    };
    let chosen: Vec<bool> = (0..n as u8).map(|i| chosen.contains(&i)).collect();
    let halves = symbols.iter().zip(&chosen).map(|(&(pair, taken, other), &chose)| (pair, if chose { other } else { taken })).collect();
    *cost = announced(&chosen);
    Ok(halves)
}

/// `on`, the mana cost's share of a total that a rule reaching only it may let other mana pay (`Helpers::mana_cost`), once the
/// total's monocolored hybrid and Phyrexian symbols are announced (CR 601.2b, 118.13a, 107.4f) - `before` the total as it
/// was, `after` as announced - and its hybrid symbols announced as one half (`halves`, `announce_hybrids_as`): each of its
/// symbols announced as its color's is that symbol of `on`'s, and one announced as {2} or as 2 life is none. Where the total
/// had such a symbol beside the mana cost's (an additional cost's, which no printed card has), the mana cost's is taken to
/// be the one announced as its color, which the payer, who chose, could have meant as well: identical symbols are not told
/// apart (CR 107.4).
pub(super) fn on_announced(on: &mut ManaCost, before: &ManaCost, after: &ManaCost, halves: &[((Mana, Mana), Mana)]) {
    for c in 0..5 {
        let m = Color::ALL[c].mana() as usize;
        let twobrid = on.twobrid[c].min(before.twobrid[c] - after.twobrid[c]);
        let phyrexian = on.phyrexian[c].min(before.phyrexian[c] - after.phyrexian[c]);
        let gained = after.symbols[m] - before.symbols[m];
        on.symbols[m] += gained.min(twobrid + phyrexian);
        on.twobrid[c] -= twobrid;
        on.phyrexian[c] -= phyrexian;
    }
    // A hybrid Phyrexian symbol announced as mana is its two-color hybrid symbol of `on`'s (CR 107.4f).
    for i in 0..10 {
        let announced = on.hybrid_phyrexian[i].min(before.hybrid_phyrexian[i] - after.hybrid_phyrexian[i]);
        let pair = ManaCost::hybrid_phyrexian_pair(i);
        let gained = after.hybrid.count(pair).saturating_sub(before.hybrid.count(pair));
        on.hybrid.add(pair, gained.min(u32::from(announced)));
        on.hybrid_phyrexian[i] -= announced;
    }
    for &(pair, half) in halves {
        if on.hybrid.remove(pair) {
            on.symbols[half as usize] += 1;
        }
    }
}

/// Announces which Phyrexian symbols are paid with 2 life (CR 107.4f, 601.2b), as the C# engine's prompt: a choice of
/// up to as many as the life total covers, cheapest first. The symbols not paid with life become colored mana in
/// `cost`, a hybrid Phyrexian one its two-color hybrid symbol, whose color is then chosen as any hybrid symbol's is (as the
/// mana pays it, or announced where a reduction meets it, `announce_hybrids`). Returns the life to pay with the rest of the
/// cost, 2 for each symbol of either kind (what compleated reads, `Event::PaidPhyrexianLife`). `any`: what mana may pay it (CR 609.4b), which
/// the advice of how few to pay with life reads. `paid` is what the cost is paid for (`payable_life_for`).
///
/// A choice of modes holds at most `PAGE` of them (its indices are a byte), and a cost can hold more Phyrexian symbols
/// than that (a cost to attack, Norn's Annex beside other colors' taxes). Then the symbols are
/// asked about a page at a time, in order, each page up to as many as the life left over from the pages before covers:
/// every symbol is still the player's choice.
///
/// The life is only announced here (CR 601.2b: "announces whether they intend to pay 2 life"), and paid with the rest of the
/// cost (601.2h, 119.4), after the mana abilities' window (601.2g) and, in the order the payer chooses, the cost's other
/// parts - either of which may change what may be paid (The Great Henge's life; Phyrexian Altar or the cost's own sacrifice
/// taking Platinum Emperion). So where a window is to come (`window_to_come`) every symbol may be announced for life, and the
/// payment judges it, refusing what is then not allowed and taking the action back; where none is (a cost paid as a spell
/// resolves, with the mana already made) each page offers up to as many as the life left covers. The advice never counts
/// more than that either way.
pub(crate) fn announce_life(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &mut ManaCost, any: AnyMana, paid: Option<CostFor>) -> R<u32> {
    announce_life_for(cx, player, source, cost, any, paid, None, true)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn announce_life_for(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &mut ManaCost, any: AnyMana, paid: Option<CostFor>, purpose: Option<Paying>, window_to_come: bool) -> R<u32> {
    const PAGE: usize = u8::MAX as usize;
    // Each symbol, as the label that pays it with life: the Phyrexian symbols of one color in WUBRG order, then the hybrid
    // ones in the order the rules list them (`HYBRID_PHYREXIAN`).
    let mut symbols: Vec<Label> = Vec::new();
    for (i, &n) in cost.phyrexian.iter().enumerate() {
        for _ in 0..n {
            symbols.push(Label::PayLife(Color::ALL[i]));
        }
    }
    for (&(a, b), &n) in HYBRID_PHYREXIAN.iter().zip(&cost.hybrid_phyrexian) {
        for _ in 0..n {
            symbols.push(Label::PayLifeHybrid(a, b));
        }
    }
    // The cost with the symbols not paid with life as mana (CR 107.4f): a Phyrexian symbol its color's, a hybrid one either
    // of its colors' - the two-color hybrid symbol, paid as any other is.
    let with_colors = |with_life: &[bool]| -> ManaCost {
        let mut rest = *cost;
        rest.phyrexian = [0; 5];
        rest.hybrid_phyrexian = [0; 10];
        for (label, _) in symbols.iter().zip(with_life).filter(|(_, life)| !**life) {
            match *label {
                Label::PayLife(c) => rest.symbols[c.mana() as usize] += 1,
                Label::PayLifeHybrid(a, b) => rest.add_hybrid((a.mana(), b.mana())),
                _ => {}
            }
        }
        rest
    };
    let have = payable_life_for(cx, player, paid).max(0) as u32;
    let mut with_life = vec![false; symbols.len()];
    let mut life = 0u32;
    for start in (0..symbols.len()).step_by(PAGE) {
        let page = start..symbols.len().min(start + PAGE);
        // As many as the life left covers now: what the advice counts, and the most announced where nothing can change it.
        let advised = page.len().min((have.saturating_sub(life) / 2) as usize) as u8;
        // Before a window every symbol may be announced, but not while the life total can't change all the while (`life_fixed`).
        let most = if window_to_come && !life_fixed(cx, player) { page.len() as u8 } else { advised };
        // Without the life for any, every symbol left is paid with its color.
        if most == 0 {
            break;
        }
        // Advice: the fewest symbols of the page that, paid with life, leave a cost the player could pay.
        let affordable = (0..=advised)
            .find(|&k| {
                let mut trial = with_life.clone();
                trial[page.start..page.start + k as usize].fill(true);
                announcement_affordable(cx, player, source, &with_colors(&trial), purpose, any)
            })
            .map(|k| (0..k).collect())
            .unwrap_or_default();
        let ask = RequestKind::ChooseModes {
            source,
            modes: symbols[page.clone()].to_vec(),
            eligible: (0..page.len() as u8).collect(),
            count: 0,
            at_most: most,
            affordable,
            additional_cost: true,
            repeat: false,
            pawprints: Vec::new(),
        };
        let chosen = match cx.ask_core(player, ask, true)? {
            Answer::Modes(chosen) => chosen,
            _ => return Err(Stop::Cancel),
        };
        for i in chosen {
            with_life[page.start + i as usize] = true;
            life += 2;
        }
    }
    *cost = with_colors(&with_life);
    Ok(life)
}

/// The symbols of a cost its payer chose to pay with life rather than their mana, as a static ability lets them (CR 601.2h,
/// `CardDef::life_for_symbols`: K'rrik, Son of Yawgmoth's "For each {B} in a cost, you may pay 2 life rather than pay that
/// mana"), taken out of the mana owed: the symbols, as a cost (a colored one by its type, a hybrid one as itself), the life
/// they come to, and what the cost is paid for (`payable_life_for`). The life is paid with the mana (`pay_mana_used`), and
/// only while the rules still let it be (`static_rules::SymbolLife::life_of`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct SymbolLifePaid {
    pub symbols: ManaCost,
    pub life: u32,
    pub paid: Option<CostFor>,
}

impl SymbolLifePaid {
    pub const NONE: SymbolLifePaid = SymbolLifePaid { symbols: ManaCost::ZERO, life: 0, paid: None };
}

/// `share`, the symbols of a total that are a spell's mana cost's (`Helpers::mana_cost`), no more of each than `owed` still
/// asks: a symbol paid with life rather than mana (`SymbolLifePaid`) is no longer there for mana to pay.
pub(super) fn share_within(mut share: ManaCost, owed: &ManaCost) -> ManaCost {
    for m in 0..6 {
        share.symbols[m] = share.symbols[m].min(owed.symbols[m]);
    }
    let kinds: Vec<((Mana, Mana), u32)> = share.hybrid.kinds().collect();
    for (pair, n) in kinds {
        share.hybrid.remove_n(pair, n.saturating_sub(owed.hybrid.count(pair)));
    }
    share
}

/// Announces which symbols of `total`, the mana a cost asks once it is determined (CR 601.2f, 508.1h, 118.12), its payer pays
/// with life rather than their mana, as a static ability lets them (CR 601.2h, `CardDef::life_for_symbols`: K'rrik, Son of
/// Yawgmoth): each colored symbol of a color such an ability reaches, and each hybrid symbol with such a half - paid so as that
/// half (K'rrik's ruling: "you choose how you'll pay it before you do so. If you choose to pay {B} this way, K'rrik's ability
/// allows you to pay life rather than pay that mana"). Never generic mana, {C}, {S} or {X}, which no such ability reaches,
/// whatever mana may pay them (its ruling). The cost itself, and its mana value, are not changed (its ruling: "It changes
/// only how you may pay those costs"): the symbols chosen are taken out of the mana owed and their life is paid with the
/// mana, once the mana abilities have had their window (`pay_mana_used`, CR 601.2g-h).
///
/// The choice is how the cost is paid (CR 601.2h), asked before the mana abilities' window (CR 601.2g) so that the window
/// asks only for the mana still owed, and auto-mana pays nothing for a symbol paid with life: every way of paying is still
/// the payer's to choose, and a payment the window has since made unpayable - the life gone (a painland's damage), the
/// ability gone with its source (sacrificed for mana) or its source no longer theirs - is refused as the life is paid, and
/// the action taken back (CR 734.1), to be paid another way.
///
/// Asked as the Phyrexian symbols are (`announce_life_for`): a choice of modes, a page at a time. Where the mana abilities'
/// window is still to come (`window_to_come`), every symbol reached may be chosen, whatever may be paid now: an ability
/// activated in it may gain the payer life (The Great Henge) or take away what stops them paying it (Phyrexian Altar
/// sacrificing their Platinum Emperion), and the payment judges the life. Where it is not, each page offers up to as many as
/// the life left could cover; the advice never counts more than that either way. `paid` is what the cost is
/// paid for (`payable_life_for`: no life paid to cast or activate under Yasharn, Implacable Earth); `owed_life`, the life the
/// rest of the cost asks besides. Nothing is asked, and nothing scanned past the battlefield's table lookups, where no
/// static ability reaches a symbol of `total`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn announce_symbol_life(cx: &mut Cx, player: PlayerId, source: ObjectId, total: &mut ManaCost, purpose: Paying, paid: Option<CostFor>, owed_life: u32, window_to_come: bool) -> R<SymbolLifePaid> {
    announce_symbol_life_as(cx, player, source, total, purpose, paid, owed_life, window_to_come, AnyMana::No)
}

/// `announce_symbol_life`, with what mana the permission a spell is cast by lets pay for it (`outer`, CR 609.4b), which the
/// advice of how many symbols are left for mana reads as the payment does.
#[allow(clippy::too_many_arguments)]
pub(super) fn announce_symbol_life_as(cx: &mut Cx, player: PlayerId, source: ObjectId, total: &mut ManaCost, purpose: Paying, paid: Option<CostFor>, owed_life: u32, window_to_come: bool, outer: AnyMana) -> R<SymbolLifePaid> {
    const PAGE: usize = u8::MAX as usize;
    if total.is_zero() {
        return Ok(SymbolLifePaid::NONE);
    }
    let rules = static_rules::symbol_life(cx, player);
    if !rules.reaches(total) {
        return Ok(SymbolLifePaid::NONE);
    }
    // Each symbol a rule reaches, with the life it may be paid with: the colored ones in WUBRG order, then the hybrid ones in
    // the cost's order.
    let mut symbols: Vec<((Mana, Mana), u8)> = Vec::new();
    for m in Mana::ALL {
        if let Some(life) = rules.of(m) {
            symbols.extend(std::iter::repeat_n(((m, m), life), total.symbols[m as usize] as usize));
        }
    }
    for pair in total.hybrid.iter() {
        if let Some(life) = rules.of_symbol(pair) {
            symbols.push((pair, life));
        }
    }
    let have = i64::from(payable_life_for(cx, player, paid)) - i64::from(owed_life);
    // The life is paid after the mana abilities' window (CR 601.2g-h), and an ability activated in it may change what may be
    // paid: gain life (The Great Henge), or take away what stops it being paid (Phyrexian Altar sacrificing Platinum Emperion
    // or Yasharn). So where a window is to come every symbol reached may be chosen, and only the payment judges the life
    // (`pay_mana_used`), refusing what is then not allowed and taking the action back. Where none is (a cost paid as a
    // spell resolves), nothing changes between the choice and the payment: the choice is capped by what may be paid now.
    let uncapped = window_to_come;
    let least = symbols.iter().map(|&(_, life)| life).min().unwrap_or(1).max(1);
    // The most the advice counts paid with life on a page: what may be paid as things stand.
    let advised = |room: i64, len: usize| len.min((room.max(0) / i64::from(least)) as usize) as u8;
    // The cost with the symbols paid with life taken out, for the advice: judged as though nothing paid with life again.
    let base = *total;
    let without = |with_life: &[bool]| -> ManaCost {
        let mut rest = base;
        for (&((a, b), _), _) in symbols.iter().zip(with_life).filter(|(_, life)| **life) {
            if a == b { rest.symbols[a as usize] -= 1; } else { rest.hybrid.remove((a, b)); }
        }
        rest
    };
    let judge = available(cx, player);
    let payment = payment_for(cx, player, source, purpose);
    let any = static_rules::spend_any_mana_for(cx, player, source, || spending_for(cx, source, purpose));
    let mut with_life = vec![false; symbols.len()];
    let mut life = 0u32;
    for start in (0..symbols.len()).step_by(PAGE) {
        let page = start..symbols.len().min(start + PAGE);
        let room = have - i64::from(life);
        let most = if uncapped { page.len() as u8 } else { advised(room, page.len()) };
        if most == 0 {
            break;
        }
        // Advice: the fewest symbols of the page that, paid with life, leave a cost the player could pay with mana - no more
        // than the life that may be paid now covers.
        let affordable = (0..=advised(room, page.len()))
            .find(|&k| {
                let mut trial = with_life.clone();
                trial[page.start..page.start + k as usize].fill(true);
                // Every symbol left paid with mana (`covers_with_mana`), none of them with life again.
                judge.covers_with_mana(&any.max(outer).view(&without(&trial)), &payment)
            })
            .map(|k| (0..k).collect())
            .unwrap_or_default();
        let ask = RequestKind::ChooseModes {
            source,
            modes: symbols[page.clone()].iter().map(|&((a, b), n)| Label::PayLifeFor(a, b, n)).collect(),
            eligible: (0..page.len() as u8).collect(),
            count: 0,
            at_most: most,
            affordable,
            additional_cost: true,
            repeat: false,
            pawprints: Vec::new(),
        };
        let chosen = match cx.ask_core(player, ask, true)? {
            Answer::Modes(chosen) => chosen,
            _ => return Err(Stop::Cancel),
        };
        for i in chosen {
            let at = page.start + i as usize;
            if !with_life[at] {
                with_life[at] = true;
                life += u32::from(symbols[at].1);
            }
        }
        // Symbols asking different amounts of life may together pass what the page allowed: such a choice can't be paid.
        if !uncapped && i64::from(life) > have {
            return Err(Stop::Cancel);
        }
    }
    let mut paid_with = ManaCost::ZERO;
    for (&((a, b), _), _) in symbols.iter().zip(&with_life).filter(|(_, life)| **life) {
        if a == b { paid_with.symbols[a as usize] += 1; } else { paid_with.add_hybrid((a, b)); }
    }
    *total = without(&with_life);
    Ok(SymbolLifePaid { symbols: paid_with, life, paid })
}

/// The optional costs to cast `spell` that its abilities offer (`TriggeredDef::cast_option`), in the order it has them, each
/// with the object that gave it the ability (`layers::ability_givers`; `ObjectId::NONE` for one of its own): two Silverquills
/// give it two instances of casualty, each paid or not on its own (CR 702.153b). The givers are worked out only for a spell
/// that has one.
pub(super) fn cast_options(cx: &Cx, spell: ObjectId) -> Vec<(AbilityRef, ObjectId, OptionalCost)> {
    let chars = cx.chars(spell);
    let offered: Vec<(usize, AbilityRef, OptionalCost)> = (chars.abilities.iter().enumerate())
        .filter_map(|(slot, &a)| a.map(|a| (slot, a)))
        .filter_map(|(slot, a)| match cx.cards().ability(a) {
            AbilityDef::Triggered(t) => t.cast_option.map(|o| (slot, a, o)),
            _ => None,
        })
        .collect();
    if offered.is_empty() {
        return Vec::new();
    }
    let givers = layers::ability_givers(cx.cards(), cx.s(), &cx.g.log, spell);
    offered.into_iter().map(|(slot, a, o)| (a, givers[slot].object, o)).collect()
}

/// The `options` of the cast of `spell` (`Event::SpellCast`): a bit for each optional cost its abilities offer as it becomes
/// cast (CR 601.2i), set where that instance's cost was paid (`paid`, each with its giver, `cast_options`). An instance the
/// spell lost while its costs were paid (Silverquill sacrificed to the casualty it gave) has no bit, and one it gained was
/// not paid, so the instances after it still read their own payments. With them, each paid instance of a cost that may be
/// paid any number of times (CR 702.56a), by its bit, and how many times it was paid (`paid`, one entry for each instance).
pub(super) fn paid_options_now(cx: &Cx, spell: ObjectId, mut paid: Vec<(AbilityRef, ObjectId, u32)>) -> (u32, Vec<(u8, u32)>) {
    if paid.is_empty() {
        return (0, Vec::new());
    }
    let mut options = 0;
    let mut repeated = Vec::new();
    for (place, (ability, giver, optional)) in cast_options(cx, spell).into_iter().enumerate() {
        if let Some(at) = paid.iter().position(|&(a, g, _)| (a, g) == (ability, giver)) {
            let (.., times) = paid.swap_remove(at);
            options |= 1 << place;
            if optional.repeatable {
                repeated.push((place as u8, times));
            }
        }
    }
    (options, repeated)
}

/// Announces whether an optional cost that is not mana is paid (CR 601.2b), as the C# engine asks it: a choice between
/// casting without it and paying it, the second on offer only when it could be paid. Whether it was chosen.
pub(super) fn announce_optional(cx: &mut Cx, player: PlayerId, spell: ObjectId, face: CardId, def: &'static CardDef, optional: &OptionalCost, owed: bool) -> R<bool> {
    // The cost of the permission that lets the spell be cast now is paid, with nothing to announce (CR 601.2b): the cast was
    // offered only for it (`flash_cost_needed`).
    if owed {
        return Ok(true);
    }
    // A spell that must choose more modes when it is paid ("choose both instead") can be cast that way only when that
    // many modes could be chosen (CR 700.2a, 601.2b): paying is not on offer otherwise.
    let asker = Asker { instance: None, source: spell, controller: player, by: None, spell: true };
    let modes_allow = def.modal.is_none_or(|modal| {
        modal.when_paid.is_none_or(|(least, _)| eligible_modes(cx, &asker, modal).len() >= least.max(1) as usize)
    });
    let payable = modes_allow && can_pay_other(cx, spell, player, &optional.cost);
    ask_optional(cx, player, spell, face, def.labels.len(), payable)
}

/// Announces whether the optional cost an ability the spell has offers is paid (CR 601.2b, 702.153b: casualty another object
/// gave it), asked as the printed one is and worded by the labels of the card whose ability it is (`card`).
pub(super) fn announce_cast_option(cx: &mut Cx, player: PlayerId, spell: ObjectId, card: CardId, optional: &OptionalCost) -> R<u32> {
    if optional.repeatable {
        // CR 702.56a: a cost paid any number of times is announced as a number, as a multikicker's is.
        let most = repeatable_payments(optional.cost.mana);
        return announce_repeated(cx, player, spell, optional.cost.mana, most);
    }
    let payable = can_pay_other(cx, spell, player, &optional.cost);
    Ok(u32::from(ask_optional(cx, player, spell, card, cx.card(card).labels.len(), payable)?))
}

/// The most times a cost of mana that may be paid any number of times may be announced as paid (CR 702.56a, 601.2b): no
/// bound play can reach ("any number of times": Grim Monolith untapped by Power Artifact pays it as often as its mana
/// lasts), the payment judging whether the total can be paid (CR 601.2h) and taking the cast back if not. Only so many that
/// each instance's total, with every other instance's (an object has at most `MAX_ABILITIES`) and the spell's own cost,
/// stays a number a cost holds: tens of millions of payments of a {2}{U}, more mana than a game played by hand makes
/// (`docs/known-issues.md`, KI-160).
fn repeatable_payments(one: ManaCost) -> u32 {
    let hybrid = one.hybrid.kinds().map(|(_, n)| n);
    let largest = [one.generic, one.snow].into_iter().chain(one.symbols).chain(one.twobrid).chain(one.phyrexian).chain(hybrid).max().unwrap_or(0);
    u32::MAX / (2 * MAX_ABILITIES as u32) / largest.max(1)
}

/// How many times a cost that may be paid any number of times is paid (CR 702.56a), announced before any target as a
/// multikicker's count is, the total growing by one payment as the count does.
fn announce_repeated(cx: &mut Cx, player: PlayerId, spell: ObjectId, one: ManaCost, most: u32) -> R<u32> {
    if most == 0 {
        return Ok(0);
    }
    let payments = Kicker { cost: one, extra: None, multi: true, waterbend: false };
    announce_x(cx, player, spell, ManaCost::ZERO, Some(payments), None, 0, most, false, 0, "")
}

/// The question of an optional cost: cast without it, or paying it, the second on offer only when it is `payable`. Whether it was
/// chosen.
fn ask_optional(cx: &mut Cx, player: PlayerId, spell: ObjectId, face: CardId, labels: usize, payable: bool) -> R<bool> {
    let ask = RequestKind::ChooseModes {
        source: spell,
        modes: (0..labels.min(2) as u8).map(|i| Label::Card(face, i)).collect(),
        eligible: if payable { vec![0, 1] } else { vec![0] },
        count: 1,
        at_most: 0,
        affordable: Vec::new(),
        additional_cost: true,
        repeat: false,
        pawprints: Vec::new(),
    };
    match cx.ask_core(player, ask, true)? {
        Answer::Modes(chosen) => Ok(chosen.first() == Some(&1)),
        _ => Err(Stop::Cancel),
    }
}

/// Chooses which way of paying an activated ability's cost that names a choice is used (CR 601.2b by way of 602.2b), as
/// `choose_additional` does for a spell's additional cost: only the ways whose parts other than mana can be paid are
/// offered, and a lone one is taken without asking. The way's mana is not judged here, as a mode's is not
/// (`choose_modes`): it joins the total only once that is determined, after the targets, with what increases or reduces
/// it (CR 601.2f), and the payment refuses mana the player cannot pay, taking the activation back (CR 601.2h, 734.1). The
/// ways whose mana could be paid beside `base` - the mana owed so far - are the advice. The whole cost with it; the
/// ability's own cost alone when it names no choice.
/// `asker` is the ability.
pub(crate) fn choose_cost_way(cx: &mut Cx, asker: &Asker, def: &'static ActivatedDef, base: ManaCost, paid: Option<CostFor>, any: AnyMana) -> R<Option<Cost>> {
    let Asker { source, controller: player, instance: Some(AbilityInstance { ability, .. }), .. } = *asker else { return Err(Stop::Cancel) };
    if def.cost_choice.is_empty() {
        return Ok(None);
    }
    let payable: Vec<u8> = (0..def.cost_choice.len() as u8)
        .filter(|&i| can_pay_activation_parts(cx, asker, &def.cost, &def.cost_choice[i as usize].cost, paid))
        .collect();
    let Some(&first) = payable.first() else { return Err(Stop::Cancel) };
    let mut picked = first;
    if payable.len() > 1 {
        let affordable = if def.cost_choice.iter().any(|way| !way.cost.mana.is_zero()) {
            payable.iter().copied().filter(|&i| can_afford_as(cx, player, source, &base.plus(&def.cost_choice[i as usize].cost.mana), any)).collect()
        } else {
            Vec::new()
        };
        let ask = RequestKind::ChooseModes {
            source,
            modes: (0..def.cost_choice.len() as u8).map(|i| Label::AbilityExtra(ability, i)).collect(),
            eligible: payable,
            count: 1,
            at_most: 0,
            affordable,
            additional_cost: true,
            repeat: false,
            pawprints: Vec::new(),
        };
        match cx.ask_core(player, ask, true)? {
            Answer::Modes(chosen) => picked = chosen.first().copied().unwrap_or(first),
            _ => return Err(Stop::Cancel),
        }
    }
    Ok(Some(def.cost_choice[picked as usize].cost))
}

/// Chooses which additional cost is paid (CR 601.2b): only the ones that can be paid are offered, and a lone one is
/// taken without asking, as the C# engine does.
pub(super) fn choose_additional(cx: &mut Cx, player: PlayerId, spell: ObjectId, face: CardId, def: &'static CardDef) -> R<(usize, Cost)> {
    let labels: Vec<Label> = (0..def.additional_choice.len() as u8).map(|i| Label::Extra(face, i)).collect();
    choose_one_additional(cx, player, spell, def.additional_choice, &labels)
}

/// `choose_additional` for any list of ways, each named by its label.
pub(super) fn choose_one_additional(cx: &mut Cx, player: PlayerId, spell: ObjectId, choice: &'static [ExtraCost], labels: &[Label]) -> R<(usize, Cost)> {
    let payable: Vec<u8> = (0..choice.len() as u8)
        .filter(|&i| can_pay_other(cx, spell, player, &choice[i as usize].cost))
        .collect();
    let Some(&first) = payable.first() else { return Err(Stop::Cancel) };
    let mut picked = first;
    if payable.len() > 1 {
        let ask = RequestKind::ChooseModes {
            source: spell,
            modes: labels.to_vec(),
            eligible: payable,
            count: 1,
            at_most: 0,
            affordable: Vec::new(),
            additional_cost: true,
            repeat: false,
            pawprints: Vec::new(),
        };
        match cx.ask_core(player, ask, true)? {
            Answer::Modes(chosen) => picked = chosen.first().copied().unwrap_or(first),
            _ => return Err(Stop::Cancel),
        }
    }
    Ok((picked as usize, choice[picked as usize].cost))
}

/// Announcing X or the number of times a spell is kicked (CR 601.2b), as the C# engine asks it: a pay-costs
/// question that raises and lowers the value until confirmed.
pub(crate) fn announce(cx: &mut Cx, player: PlayerId, spell: ObjectId, paid: &XCost, least: u32, cap: u32) -> R<u32> {
    announce_x(cx, player, spell, paid.base, None, Some(paid), least, cap, false, 0, "")
}

/// What an X paid in mana of an ability or a special action with no targets announced costs at each X (`XCost`): `base`
/// and `base.x` generic mana for each X.
pub(crate) fn untargeted_x(base: ManaCost, costed: XCosted) -> XCost {
    XCost { base, per: u32::from(base.x), kicker: None, less: 0, reduced: 0, off: 0, tapped: None, costed, modes: Some(0), targets: Vec::new(), targets_later: false, mana_cost: ManaCost::ZERO, any: AnyMana::No, exiled: 0, bent: 0, takes: false }
}

/// The most an X paid in mana may be announced as where nothing else bounds it (CR 107.3, 601.2b): no bound play can reach,
/// only so much that the total - `base`, and `per` mana for each X - stays within the announcement's signed controls and
/// leaves the total cost's 32 bits as much room again for whatever raises it later (CR 601.2f). An X past it is more than
/// two billion mana, which no game played by hand makes (`docs/known-issues.md`, KI-164); any X that can't be paid is
/// taken back (CR 601.2h).
pub(crate) fn most_x(base: ManaCost, per: u32) -> u32 {
    (i32::MAX as u32 - base.mana_value()) / per.max(1)
}

/// The most times `player` could pay `more`, the part of a multikicker's cost beside its mana (`Kicker::extra`, Squad--Exile
/// four cards from your graveyard, CR 702.33c, 702.157a), in the game as it stands: what the announcement of how many times
/// is searched up to (CR 601.2b). Each part that takes more with every payment bounds it by what there is for it to take:
/// - cards exiled from a graveyard or a hand, and cards discarded, by the cards `player` owns in the game, wherever they are,
///   `spell` apart: a graveyard and a hand hold only their owner's cards (CR 400.3), and nothing a mana ability does makes a
///   card;
/// - permanents, the counters removed from among permanents, life and energy, by the permanents on the battlefield, the
///   counters on them, the life `player` could pay (CR 119.4) and their energy - only where no mana ability that could be
///   activated before the costs are paid has an effect of its own (`ManaFeed::opaque`), which could make more of them (The
///   Great Henge gains life as it adds mana): the costs of the others only take.
///
/// A part that takes nothing there is a fixed amount of (blight puts its counters on any one creature, CR 701.68a), or that
/// is not paid again with each kick, bounds nothing. `mana` is the bound of the kicks' mana (`most_x`), which applies too, and
/// alone where nothing else does - a kicker whose other parts are all free is paid as often as its mana can be, as any
/// multikicker. Never past what the 32-bit counts of the cost paid that many times hold (`Cost::times`), more than two billion
/// of something, which no game played by hand reaches (as `most_x`, KI-164).
pub(super) fn multikick_most(cx: &Cx, player: PlayerId, spell: ObjectId, more: &Cost, feed: &ManaFeed, mana: u32) -> u32 {
    let cards_needed = [more.parts.exiled_from_graveyard(), more.parts.exiled_from_hand(), more.parts.discards()];
    let counts = [crate::pay::offer::permanent_parts(more).map(|p| p.n).sum(), more.removes_counters_among(), more.life(), more.energy()];
    let mut most = mana;
    if cards_needed.iter().any(|&k| k > 0) {
        let s = cx.s();
        let mut zones: Vec<Zone> = s.seats().flat_map(|p| [Zone::library(p), Zone::hand(p), Zone::graveyard(p), Zone::exile(p)]).collect();
        zones.extend([Zone::BATTLEFIELD, Zone::PHASED_OUT, Zone::STACK, Zone::COMMAND]);
        // Each card of `player`'s, a merged permanent's every nontoken one among them (CR 731.3), as `cards_represented`
        // counts them - an upper bound.
        let cards_of = |id: ObjectId| match s.merge_of(id) {
            Some(merge) => u32::from(!merge.own_token) + count_u32(merge.parts.iter().filter(|p| !p.token).count()),
            None => u32::from(s.obj(id).owner == player && !s.obj(id).token),
        };
        let owned: u32 = zones.into_iter().flat_map(|zone| s.zone(zone).iter().copied()).filter(|&id| id != spell).map(cards_of).sum();
        for k in cards_needed.into_iter().filter(|&k| k > 0) {
            most = most.min(owned / k);
        }
    }
    if !feed.opaque {
        let s = cx.s();
        let there = [
            permanents_at_most(cx),
            s.battlefield().iter().map(|&id| s.obj(id).counter_array().iter().map(|&n| n.max(0) as u32).sum::<u32>()).sum(),
            payable_life_for(cx, player, Some(CostFor::Spell)).max(0) as u32,
            s.player(player).energy(),
        ];
        for (k, there) in counts.into_iter().zip(there) {
            if k > 0 {
                most = most.min(there / k);
            }
        }
    }
    // What the cost paid `most` times counts, each part in 32 bits.
    let largest = cards_needed.into_iter().chain(counts).chain([more.blights()]).max().unwrap_or(0);
    most.min(u32::MAX / largest.max(1))
}

/// The least value X may be announced as (CR 107.3a, 601.2b): 1 for an X that can't be 0 ("X can't be 0"), else 0.
pub(crate) const fn least_x(x_cant_be_zero: bool) -> u32 {
    x_cant_be_zero as u32
}

/// Whether a cost paid for something whose X can't be 0 (CR 107.3a) leaves no X that may be announced: the printed cost
/// has an {X} (`printed_x`), but the cost paid has none (`paid_x`), so X could only be 0 (CR 107.3b for a spell cast
/// without paying its mana cost or for an alternative cost with no {X}; the same for an ability's alternative cost, CR
/// 118.9 by way of 602.2b). Such a cast or activation can't be made (Mind Grind's ruling).
pub(crate) const fn x_only_zero(x_cant_be_zero: bool, printed_x: u8, paid_x: u8) -> bool {
    x_cant_be_zero && printed_x > 0 && paid_x == 0
}

/// An activation cost `cost` with the X its ability's text defines (CR 107.3c, `ActivatedDef::x_defined`) filled in for the
/// targets announced, as `activate` determines it (CR 601.2f by way of 602.2b), and no {X} left to announce; `cost`
/// unchanged for an ability whose X is announced.
pub(crate) fn with_defined_x(cx: &Cx, asker: &Asker, def: &ActivatedDef, x_mana: XMana, cost: ManaCost, targets: &[Target]) -> ManaCost {
    match def.x_defined {
        Some(defined) if cost.x > 0 => {
            let mut total = cost.with_x_mana(x_mana).plus_x(defined(cx, asker, targets) * u32::from(cost.x), x_mana);
            total.x = 0;
            total
        }
        _ => cost,
    }
}

/// What may pay the X of a spell or an ability whose text restricts it as `declared` says (`CardDef::x_mana`,
/// `ActivatedDef::x_mana`: "Spend only black mana on X", CR 107.3, 601.2f-h), read through `words`, the words of that text
/// now (CR 612.1, `XMana::through`): with "black" changed to "green", only green mana pays it. Every place a cost is
/// judged or paid reads a declared restriction through this; `words` is worked out only for one that names a color.
pub(crate) fn x_mana(declared: XMana, words: impl FnOnce() -> Words) -> XMana {
    if declared.color_words { declared.through(&words()) } else { declared }
}

/// What may pay the X of the mana cost or kicker of `spell`, cast as `def` (`x_mana`): read through the spell's own words,
/// which a text change on it as it is cast changes (CR 612.1, 601.2a: Swirl the Mists's "the text of spells").
pub(crate) fn spell_x_mana(cx: &Cx, spell: ObjectId, def: &CardDef) -> XMana {
    x_mana(def.x_mana, || cantrip_api::words(cx.cards(), cx.s(),spell))
}

/// `cost`, the cost of the spell `source` being paid, with what may pay its X as the spell's text says it now (`x_mana`,
/// `Helpers::x_mana`): a static ability's effect applies at any given moment (CR 611.3a), so a text change that began or
/// ended since X was announced - the permanent whose effect changed "black" to "green" sacrificed for mana during the payment
/// (CR 601.2g) - changes which mana pays X (the owner's ruling of 2026-12-05, #3450). What is locked in as the total cost is
/// determined is the amount (CR 601.2f), not this. Nothing for a cost with no X restriction, or one no word of the text names.
pub(crate) fn x_mana_as_paid(cx: &Cx, source: ObjectId, helpers: &Helpers, cost: &mut ManaCost) {
    if helpers.x_mana.color_words && !cost.x_mana.is_any() {
        cost.x_mana = x_mana(helpers.x_mana, || cantrip_api::words(cx.cards(), cx.s(), source));
    }
}

/// Whether the mana a cast's payment spent on X (`Event::SpentOnX`, recorded from `from` in the history) may pay it as the
/// spell's text says now, as the cast is committed (CR 601.2h; the owner's ruling of 2026-12-05, #3450): each unit was spent
/// as the text said then (`x_mana_as_paid`), but a part of the cost paid after it may have changed the text since. A unit
/// spent as though it were another type (CR 609.4b) may pay X as that type where the rule letting it is still in force
/// (`spend_any_now`, a rule for the spell's mana cost, `Helpers::mana_cost_any`), as the payment's view of the cost lets it.
pub(super) fn x_spent_as_the_text_says(cx: &Cx, player: PlayerId, spell: ObjectId, helpers: &Helpers, from: usize) -> bool {
    let types = x_mana(helpers.x_mana, || cantrip_api::words(cx.cards(), cx.s(), spell)).types;
    let how = spend_any_now(cx, player, spell, helpers);
    let on_cost = if helpers.mana_cost.x > 0 { stands_for(helpers.mana_cost_any) } else { 0 };
    cx.g.log[from.min(cx.g.log.len())..].iter().all(|r| match r.event {
        Event::SpentOnX { on, cast: true, mana, .. } if on == spell => (how.types(1 << mana as u8) | on_cost) & types != 0,
        _ => true,
    })
}

/// `cost` as the least it could be announced to come to: each {X} as the least X may be (`least_x`), in generic mana.
/// The `x` symbols are kept, for mana that pays for costs that contain {X} (`spell_x_cost`).
pub(crate) fn at_least_x(cost: ManaCost, x_cant_be_zero: bool) -> ManaCost {
    cost.plus_x(u32::from(cost.x) * least_x(x_cant_be_zero), cost.x_mana)
}

/// `announce`, for an X paid in mana (`paid`: what the total is at each X, a reduction already announced taken off what is
/// shown, the cards a March chose to exile, `XCost::reduced`, CR 601.2b, 601.2f, 118.7a) or not (`None`, the total shown from
/// `base`), saying whether the X is a "−X" loyalty cost's (`RequestKind::PayCosts::loyalty`) and how much generic mana
/// each one announced takes off the total shown (`Cost::less_each`). The value starts at
/// `least` (1 for an X that can't be 0, CR 107.3a), or at the X the reduction pays for where that is more, and never goes
/// below `least`; with no value from `least` to `cap` there is nothing that may be announced, and the spell or ability is
/// taken back (CR 601.2b, 734.1).
#[allow(clippy::too_many_arguments)]
pub(crate) fn announce_x(cx: &mut Cx, player: PlayerId, spell: ObjectId, base: ManaCost, kicker: Option<Kicker>, paid: Option<&XCost>, least: u32, cap: u32, loyalty: bool, less_each: u8, governs: &'static str) -> R<u32> {
    let most: u32 = match kicker {
        Some(Kicker { multi: false, cost, .. }) if cost.x == 0 => 1,
        _ => cap,
    };
    if least > most {
        return Err(Stop::Cancel);
    }
    // The X the reduction pays for: the most X whose generic mana it takes off whole.
    let paid_for = match paid {
        Some(c) if c.kicker.is_none() && c.per > 0 => c.reduced / c.per,
        _ => 0,
    };
    let mut n: u32 = paid_for.clamp(least, most);
    loop {
        let mut total = base;
        match (paid, kicker) {
            // A reduction past the generic mana there is takes it all, never colored mana (CR 118.7a).
            (Some(c), _) => {
                total = x_total(c, n);
                total.generic = total.generic.saturating_sub(c.reduced);
            }
            // A count no total holds (`kicker_total`) shows the cost without it: the cast refuses it as it is confirmed.
            (None, Some(k)) => total = kicker_total(total, k, n).unwrap_or(total),
            // A reduction past the generic mana there is takes it all, so the most it is matters, never the rest (CR 118.7a).
            (None, None) => total.generic = total.generic.saturating_sub(n * u32::from(less_each)),
        }
        let mut options = Vec::new();
        if n < most {
            options.push(ActionOption::simple(ActionKind::IncreaseX));
        }
        if n > least {
            options.push(ActionOption::simple(ActionKind::DecreaseX));
        }
        options.push(ActionOption::simple(ActionKind::ConfirmCasting));
        if crate::takeback::may_take_back(cx.g) {
            options.push(ActionOption::simple(ActionKind::CancelCasting));
        }
        let x_cost = paid.map(|c| Box::new(c.clone()));
        let ask = RequestKind::PayCosts { source: spell, total, remaining: total, options, mana_abilities: false, announcing: true, x: n, most, least, loyalty, attackers: Vec::new(), blockers: None, life: 0, governs, assist: AssistStep::None, x_cost };
        match cx.ask_core(player, ask, true)? {
            // The whole value at once, which the request's `least` and `most` bound (`validate::check`).
            Answer::Announce(value) if (least..=most).contains(&value) => return Ok(value),
            Answer::Act(a) => match a.kind {
                ActionKind::IncreaseX => n += 1,
                ActionKind::DecreaseX => n -= 1,
                ActionKind::ConfirmCasting => return Ok(n),
                _ => return Err(Stop::Cancel),
            },
            _ => return Err(Stop::Cancel),
        }
    }
}

/// More than any X paid in mana (`{X}`, a kicker's {X}, a kicker paid any number of times) of casting `spell` for `base` could
/// be announced as and paid (CR 107.3a, 601.2b, 601.2f-h), `per` the generic mana each X adds: everything that could pay its
/// generic mana together - the mana its caster could make (`Available::most`), and every other player's where it has assist, which
/// alone lets another pay some (CR 702.132a), a {1} for each permanent that could be tapped and each graveyard card that could be exiled in its place (convoke,
/// improvise, waterbend, delve), the power of every creature (harmonize), and what the cost changes could take off it - so no
/// X a payment could complete is above it. None where some mana ability's yield can't be told (`Available::unknown`): then X is
/// not bounded.
#[cold]
#[inline(never)]
pub(crate) fn x_bound(cx: &Cx, player: PlayerId, spell: ObjectId, base: ManaCost, per: u32, targets: &[Target], reduced: u32) -> Option<u32> {
    // Another's hand is hidden (CR 400.2): each card of it may make a mana (`assist_could_pay`).
    let makes = |cx: &Cx, p: PlayerId, a: &Available| Some(a.most()? + if p == player { 0 } else { count_u32(cx.s().zone(Zone::hand(p)).len()) });
    let obj = cx.s().obj(spell);
    let def = cx.card(cx.cards().cast_as(obj));
    let assist = pay_with(cx, &pay_with_grantors(cx), player, spell, def, face_of(cx, spell, def)).assist;
    let mut mana = 0u32;
    for p in cx.s().apnap().filter(|&p| p == player || assist) {
        let a = if p == player { available(cx, p) } else { available_in_public(cx, p, player) };
        mana += makes(cx, p, &a)?;
        // With assist, what a permanent another player takes for their mana may let its caster make more, which is not worked
        // out: X is not bounded.
        if p != player && unsure::may_take(cx, p, &a) {
            return None;
        }
    }
    Some(x_bound_with(cx, player, spell, base, per, targets, reduced, mana))
}

/// `x_bound` where all the mana there could be is `mana`.
#[allow(clippy::too_many_arguments)]
fn x_bound_with(cx: &Cx, player: PlayerId, spell: ObjectId, base: ManaCost, per: u32, targets: &[Target], reduced: u32, mana: u32) -> u32 {
    let tapped = count_u32(cx.s().battlefield().len()) + count_u32(cx.s().zone(Zone::graveyard(player)).len());
    let power: u32 = cx.permanents_of(player).into_iter().filter_map(|id| cx.chars(id).power).map(|p| p.max(0) as u32).sum();
    // What the cost changes could take off a cost as large as all of that and they together (CR 601.2f, 118.7), at whichever X
    // they take the most.
    let obj = cx.s().obj(spell);
    let def = cx.card(cx.cards().cast_as(obj));
    let off = deltas_by_x(cx, &cost_change_sources(cx), player, spell, def, targets)
        .into_iter()
        .map(|(_, d)| {
            let reductions = d.less.mana_value() + d.colored.iter().sum::<u32>() + d.discount;
            let probe = ManaCost { generic: base.generic + mana + tapped + power + reductions, ..base };
            probe.mana_value().saturating_sub(at_least(apply_deltas(&d, probe, &[], &ManaCost::ZERO, 0), d.least).mana_value())
        })
        .max()
        .unwrap_or(0);
    (mana + tapped + power + off + reduced) / per.max(1)
}

/// The most an activation's X may be announced as where it counts targets ("untap X target lands"): no more than the legal
/// targets there are (CR 601.2c, 602.2b).
pub(crate) fn x_target_cap(cx: &Cx, asker: &Asker, def: &ActivatedDef) -> u32 {
    def.targets
        .iter()
        .filter(|spec| spec.min == TargetSpec::COUNTED)
        .map(|spec| cantrip_state::count_u32(target_candidates(cx, asker, spec).len()))
        .min()
        .unwrap_or(u32::MAX)
}

/// What a part that takes something off the total cost (`PayRule::less`) took as its payer announced they would pay its cost
/// (CR 601.2b): the objects, and, where only how many was announced (`Less::fixed`), those that could have paid then. The total is
/// determined knowing them (CR 601.2f), and the part is paid with them (CR 601.2h, `Bill::lessened`).
#[derive(Clone)]
pub(crate) struct Lessened {
    pub origin: CostOrigin,
    /// Its place among its cost's parts (`PayParts::lessening`).
    pub place: usize,
    pub part: pay::PayPart,
    pub objects: Vec<ObjectId>,
    pub could: Vec<ObjectId>,
}

impl Lessened {
    /// The generic mana it takes off the total (`Less::by`), read now: as the total is determined (CR 601.2f), or as X is
    /// advised.
    pub(crate) fn off(&self, cx: &Cx, player: PlayerId, spell: ObjectId) -> u32 {
        let Some(less) = self.part.rule.less else { return 0 };
        if self.objects.is_empty() {
            return 0;
        }
        (less.by)(cx, &pay::Payment::of(Asker::spell(spell, player), None, &self.part, &[]), &self.objects)
    }
}

/// Chooses what the parts of `cost` that take something off the total take (`PayRule::less`), as `player` announces they will
/// pay it (CR 601.2b: emerge's permanent, CR 702.119c; harmonize's creature, 702.180b; the cards a March exiles), before X and
/// the targets, so that the total is determined knowing them (CR 601.2f). Nothing moves yet. A part with nothing it may take
/// asks nothing and takes nothing, but one that must take something can't be paid then, and the cast is taken back (CR 601.2h,
/// 734.1). `settled`: the generic mana the total will have, where nothing announced after this could change it - what a question
/// that shows each object's worth says tapping it takes off (`Purpose::TapToReduce`: its worth but never more than that, CR
/// 118.7a) - or `None`, where it says "up to".
pub(crate) fn announce_less(cx: &mut Cx, player: PlayerId, spell: ObjectId, origin: CostOrigin, cost: &Cost, settled: &mut dyn FnMut(&mut Cx) -> Option<u32>, out: &mut Vec<Lessened>) -> R<()> {
    let asker = Asker::spell(spell, player);
    for (place, part) in cost.parts.lessening() {
        let Some(less) = part.rule.less else { continue };
        let mut taken: Vec<ObjectId> = out.iter().flat_map(|l| l.objects.iter().copied()).collect();
        taken.sort_unstable();
        let paying = pay::Payment::of(asker, None, &part, &taken);
        if !(part.rule.able)(cx, &paying) {
            return Err(Stop::Cancel);
        }
        let take = crate::pay::bans::takes(cx, Some(CostFor::Spell), &paying, part.rule);
        if !cantrip_api::select::reachable(cx, &take.rule, player, spell, &take.from) {
            return Err(Stop::Cancel);
        }
        let could = take.rule.among.clone().unwrap_or_else(|| take.from.clone());
        let objects = if could.is_empty() {
            Vec::new()
        } else if crate::pay::executor::part_kind(part.rule).1 == Purpose::TapToReduce {
            // What each would take off, as the question shows it: exactly, where the total is settled, otherwise up to that.
            let most = settled(cx);
            let worth = |cx: &Cx, c: ObjectId| (less.by)(cx, &paying, &[c]);
            let powers = could.iter().map(|&c| most.map_or(worth(cx, c), |most| worth(cx, c).min(most)) as i32).collect();
            let ask = RequestKind::TapToReduce { source: spell, cards: could.clone(), powers, up_to: most.is_none() };
            match cx.ask_core(player, ask, true)? {
                Answer::Cards(cards) => cards,
                _ => return Err(Stop::Cancel),
            }
        } else {
            crate::pay::executor::choose_part(cx, Some(CostFor::Spell), &paying, &part)?
        };
        out.push(Lessened { origin, place, part, objects, could });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_share_follows_the_mana_cost_s_symbols_as_they_are_announced() {
        // CR 107.4f, 601.2b: {1}{G/P} beside a kicker's {G}: the Phyrexian symbol announced as mana is the share's {G}...
        let mut share = mana("{1}{G/P}");
        on_announced(&mut share, &mana("{1}{G}{G/P}"), &mana("{1}{G}{G}"), &[]);
        assert_eq!(share, mana("{1}{G}"));
        // ...and announced as 2 life, none of it.
        let mut share = mana("{1}{G/P}");
        on_announced(&mut share, &mana("{1}{G}{G/P}"), &mana("{1}{G}"), &[]);
        assert_eq!(share, mana("{1}"));
        // CR 118.13a: {2/W} announced as {2} is none of the share's symbols; as {W}, its {W}.
        let mut share = mana("{2/W}");
        on_announced(&mut share, &mana("{2/W}"), &mana("{2}"), &[]);
        assert_eq!(share, ManaCost::ZERO);
        let mut share = mana("{2/W}");
        on_announced(&mut share, &mana("{2/W}"), &mana("{W}"), &[]);
        assert_eq!(share, mana("{W}"));
        // A hybrid symbol announced as one half (CR 601.2b, a reduction meeting it) is that half's.
        let mut share = mana("{G/W}");
        on_announced(&mut share, &mana("{G/W}"), &mana("{W}"), &[((Mana::G, Mana::W), Mana::W)]);
        assert_eq!(share, mana("{W}"));
    }
}
