//! Whether a cost's parts other than mana could be paid (CR 118.3, 601.2h), as things stand and once the mana abilities activated
//! to pay its mana have been.

use cantrip_api::*;
use cantrip_api::pay::{Act, Payment, PayPart, PayParts, PayRule, Zones};

use crate::{Cx, later_boards as later, static_rules};
use crate::activate::activated;
use crate::cast::as_cast::{AsFace, face_of};
use crate::cast::cost::{add_extra_totals, cost_addition_sources, cost_additions_as, cost_change_sources};
use crate::layers::{live, summoning_sick};
use crate::mana::yields::advised_productions;
use crate::pay::parts::{
    atomic_costs, behold_candidates, behold_types, blight_candidates, can_pay_life_for, choose_candidates,
    counters_among_payable, discard_instructions_payable, graveyard_exiles, group_allows, life_fixed, life_restricted,
    material_candidates, may_sacrifice_for, most_in_one_graveyard, parts_of, payable_life_for, pays_permanents,
    permanent_allowed, secret_type_of, variable_candidates,
    variable_payable,
};
use crate::pay::window::{mana_ability_options_as, ManaWindow};
use crate::permissions::{exile_casts_of, granted_ways_of, own_zone_casts, spell_alternatives_of};

/// Whether the non-mana parts of a spell's cost could be paid (CR 601.2b, 118.3): a cast that cannot be is not offered.
/// The card is judged where it is, before it moves to the stack, so it is not among what its own cost could choose.
pub(crate) fn can_pay_other(cx: &Cx, source: ObjectId, controller: PlayerId, cost: &Cost) -> bool {
    can_pay_other_as(cx, source, controller, cost, Judged::Cast, Some(CostFor::Spell), None)
}

/// Whether the non-mana parts of an activated ability's cost could be paid (CR 602.2b, 118.3): an activation that cannot
/// be is not offered at all. Its source stays where it is as the cost is paid, so it may be what the cost chooses (a
/// permanent that beholds itself, CR 701.4a). `paid` is what the cost is paid for (`activating`): `None` for a cost paid as
/// a spell or ability resolves, judged as an activation's is.
pub(crate) fn can_pay_activation(cx: &Cx, source: ObjectId, controller: PlayerId, cost: &Cost, paid: Option<CostFor>, by: Option<Linked>) -> bool {
    can_pay_other_as(cx, source, controller, cost, Judged::Activation, paid, by)
}

/// What the cost of an ability that isn't a mana ability is paid for, as the static abilities that forbid some payments
/// read it (`CostFor`, `CardDef::cost_bans`): activating it (CR 602.2b). A special action is no activation (CR 116.2), and
/// its cost is paid for nothing they forbid. A mana ability's is `CostFor::ManaAbility`, which its own paths name.
pub(crate) fn activating(def: &ActivatedDef) -> Option<CostFor> {
    (!def.special_action).then_some(CostFor::Ability)
}

/// What a cost is judged for by `can_pay_other_as`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Judged {
    /// A spell's cost, its card about to move to the stack.
    Cast,
    /// An activated ability's, its source staying where it is.
    Activation,
    /// An activated mana ability's, judged while finding what mana abilities could tap (`tappable_for_mana`): a cost of
    /// tapped permanents counts every permanent that passes its filter, tapped or not, rather than asking that question
    /// again of the mana abilities - it can only offer more than can be paid, and an activation that finds too few once
    /// its mana is paid is taken back (`choose_permanents`).
    Nested,
}

/// `paid` is what the cost is paid for, which a static ability may forbid some payments for (`CardDef::cost_bans`).
///
/// The parts the mana abilities activated before the costs are paid could make payable (CR 601.2g-h: a Lotus Petal sacrificed
/// for mana is in the graveyard by the time an escape cost exiles from it) are refused only when those abilities could not
/// change them (`ManaFeed`); otherwise they are left to the payment, which judges them once the mana is paid and takes the
/// cast or activation back if they still can't be (CR 601.2h, 734.1). A mana ability's own cost is judged so too where it
/// includes mana, which the mana abilities pay first (CR 605.3a); one with none, and one judged for what mana abilities
/// could tap (`Judged::Nested`), are judged as they stand.
pub(crate) fn can_pay_other_as(cx: &Cx, source: ObjectId, controller: PlayerId, cost: &Cost, judged: Judged, paid: Option<CostFor>, by: Option<Linked>) -> bool {
    can_pay_other_fed(cx, source, controller, cost, judged, paid, by, true)
}

/// Whether every separately specified permanent component can be paid by a distinct appropriate object.
fn permanent_components_payable(cx: &Cx, source: ObjectId, controller: PlayerId, cost: &Cost, judged: Judged, paid: Option<CostFor>, by: Option<Linked>) -> bool {
    permanent_costs_payable(cx, source, controller, &[cost], judged, paid, by)
}

/// Match all independent runtime costs jointly, retaining every component's own filter and action.
fn permanent_costs_payable(cx: &Cx, source: ObjectId, controller: PlayerId, costs: &[&Cost], judged: Judged, paid: Option<CostFor>, by: Option<Linked>) -> bool {
    let mut components = Vec::new();
    for cost in costs { atomic_costs(cost, &mut components); }
    let source_tapped = costs.iter().any(|c| c.tap);
    let source_moved = costs.iter().any(|c| c.sacrifice_self || c.return_self || c.exile_self);
    let granter_sacrificed = costs.iter().any(|c| c.sacrifice_granter);
    let objects = cx.permanents_of(controller);
    let asker = Asker { instance: None, source, controller, by, spell: false };
    let tappable = if judged == Judged::Nested || !components.iter().any(|c| c.permanents.is_some_and(|p| p.tapped)) {
        Vec::new()
    } else { tappable_for_mana(cx, controller) };
    let mut parts = Vec::new();
    for c in components {
        if let Some(p) = c.permanents {
            if p.count as usize > objects.len() { return false; }
            let mut effective = *c;
            effective.tap |= source_tapped;
            for _ in 0..p.count {
                let eligible: Vec<ObjectId> = objects.iter().copied().filter(|&id| {
                    pays_permanents(cx, &effective, &p, &asker, id, paid)
                    || p.tapped && (judged == Judged::Nested || tappable.contains(&id))
                        && pays_permanents(cx, &effective, &PermanentCost { tapped: false, ..p }, &asker, id, paid)
                }).collect();
                if eligible.is_empty() { return false; }
                parts.push((c.tap_permanents, eligible));
            }
        }
    }
    parts.sort_by_key(|(_, candidates)| candidates.len());
    fn assign(parts: &[(bool, Vec<ObjectId>)], n: usize, tapped: &mut Vec<ObjectId>, gone: &mut Vec<ObjectId>) -> bool {
        if n == parts.len() { return true; }
        for &id in &parts[n].1 {
            let used = if parts[n].0 { &mut *tapped } else { &mut *gone };
            if used.contains(&id) { continue; }
            used.push(id);
            if assign(parts, n + 1, tapped, gone) { return true; }
            if parts[n].0 { tapped.pop(); } else { gone.pop(); }
        }
        false
    }
    let mut gone = Vec::new();
    if source_moved { gone.push(source); }
    if granter_sacrificed && let Some(g) = by { gone.push(g.object); }
    assign(&parts, 0, &mut Vec::new(), &mut gone)
}

/// `can_pay_other_as`, counting what the mana abilities could feed the cost only where `feeds`: not for a cost judged once
/// they have had their chance (a resolution's, as the payer asks to pay it), nor for one whose payment includes no mana, which
/// gives them none (CR 601.2g, 605.3a).
#[allow(clippy::too_many_arguments)]
pub(super) fn can_pay_other_fed(cx: &Cx, source: ObjectId, controller: PlayerId, cost: &Cost, judged: Judged, paid: Option<CostFor>, by: Option<Linked>, feeds: bool) -> bool {
    can_pay_other_known(cx, source, controller, cost, judged, paid, by, feeds, None)
}

/// `can_pay_other_fed` with what the mana abilities could feed the cost already worked out (`mana_feed` of `controller` in
/// this position), for a question asked of many costs in one position: `None` works it out where it is needed.
#[allow(clippy::too_many_arguments)]
pub(crate) fn can_pay_other_known(cx: &Cx, source: ObjectId, controller: PlayerId, cost: &Cost, judged: Judged, paid: Option<CostFor>, by: Option<Linked>, feeds: bool, known: Option<ManaFeed>) -> bool {
    can_pay_other_judged(cx, source, controller, cost, judged, paid, by, feeds, false, known)
        || payable_after_life(cx, source, controller, cost, judged, paid, by, feeds, known)
        || payable_by_then(cx, source, controller, &[cost], judged, paid, feeds, |board| {
            can_pay_other_judged(board, source, controller, cost, judged, paid, by, feeds, false, None)
                || payable_after_life(board, source, controller, cost, judged, paid, by, feeds, None)
        })
}

/// Whether a cost refused as things stand could be paid once the mana abilities activated to pay its mana have been (CR
/// 601.2g), as `pays` says of each board there could be by then (`later::by_then`): what it takes is chosen after them (CR
/// 601.2h, `pay_scheduled_costs`), so a creature to sacrifice may be one that only comes back as Pinnacle Starcage is sacrificed
/// for mana (CR 610.3), or has only become green. `costs` are its parts judged together. A payment that includes no mana gives no
/// such chance (CR 601.2g). Where the boards can't all be told, the payment is left to judge it.
///
/// What emerge sacrifices is chosen with the decision to cast for it (CR 702.119c), before them: it has to be there now.
#[allow(clippy::too_many_arguments)]
fn payable_by_then(cx: &Cx, source: ObjectId, controller: PlayerId, costs: &[&Cost], judged: Judged, paid: Option<CostFor>, feeds: bool, mut pays: impl FnMut(&Cx) -> bool) -> bool {
    if !feeds || cx.g.later_boards == 0 || judged == Judged::Nested {
        return false;
    }
    let parts = || costs.iter().flat_map(|cost| parts_of(cost));
    let chooses = |p: &Cost| p.permanents.is_some() || p.choose.is_some() || p.behold.is_some() || !p.parts.is_empty() || p.blight > 0
        || p.remove_counters_among.is_some() || p.variable.is_some() || p.materials.is_some();
    // An ability's cost is its own here, which a static ability may yet add mana to (CR 601.2f by way of 602.2b).
    let no_mana = judged == Judged::Activation && costs.iter().all(|c| c.mana.is_zero()) && (paid != Some(CostFor::Ability) || cost_change_sources(cx).is_empty());
    if no_mana || !parts().any(chooses) {
        return false;
    }
    if judged == Judged::Cast && costs.iter().any(|c| c.emerge && !permanents_after_mana(c) && !permanent_costs_payable(cx, source, controller, &[c], judged, paid, None)) {
        return false;
    }
    let mut payable = false;
    let told = later::by_then(cx, controller, &mut |board| {
        // A cost its source pays itself is not paid once that is the permanent that left.
        let there = || live(board.s(), source) || !costs.iter().any(|cost| cost.tap || takes_a_permanent(&Cost { permanents: None, ..**cost }));
        payable = there() && pays(board);
        !payable
    });
    payable || !told
}

/// The most `of` comes to on the board as it is (`now`) or any there could be once the mana abilities a payment begins with have
/// been activated (`later::by_then`): how many permanents a cost announced now (CR 601.2b) could take when they are chosen (CR
/// 601.2h). `untold` where the boards can't all be told.
pub(crate) fn most_by_then(cx: &Cx, player: PlayerId, now: u32, untold: u32, of: impl Fn(&Cx) -> u32) -> u32 {
    let mut most = now;
    let told = later::by_then(cx, player, &mut |board| {
        most = most.max(of(board));
        true
    });
    if told { most } else { most.max(untold) }
}

/// `most_by_then` of how many objects a variable part of a cost could take (`variable_candidates`).
pub(crate) fn variable_most(cx: &Cx, source: ObjectId, player: PlayerId, variable: VariableCost, paid: Option<CostFor>, by: Option<Linked>) -> u32 {
    let count = |cx: &Cx| count_u32(variable_candidates(cx, source, player, variable, paid, by).len());
    most_by_then(cx, player, count(cx), permanents_at_most(cx), count)
}

/// More permanents than there could be as a payment goes on: those there are, and all that could come back.
pub(crate) fn permanents_at_most(cx: &Cx) -> u32 {
    let s = cx.s();
    count_u32(s.battlefield().len() + s.zone(Zone::PHASED_OUT).len() + s.seats().map(|p| s.zone(Zone::exile(p)).len()).sum::<usize>())
}

/// Whether the cost could be paid with life or energy paid first (CR 601.2h: its parts are paid in the order the payer
/// chooses, and the mana abilities activated before them may pay life too, CR 601.2g). What a player's life or energy is
/// can change what another part may take - a creature whose power is 13 minus its controller's life (Death's Shadow), one
/// that has flying while they have 30 or more (Serra Ascendant) - so the cost is judged again at every life total the
/// payment could reach: its own life, each Phyrexian symbol paid with life or not (CR 107.4f), and what the mana abilities
/// could pay. Asked only once the cost as it stands is refused, of a cost whose parts choose objects, while a static
/// ability could make any characteristic depend on life; each total is tried on a copy of the game, never the game itself.
#[allow(clippy::too_many_arguments)]
fn payable_after_life(cx: &Cx, source: ObjectId, controller: PlayerId, cost: &Cost, judged: Judged, paid: Option<CostFor>, by: Option<Linked>, feeds: bool, known: Option<ManaFeed>) -> bool {
    if judged == Judged::Nested {
        return false;
    }
    let chooses = parts_of(cost).any(|p| {
        p.permanents.is_some() || p.choose.is_some() || p.behold.is_some() || !p.parts.is_empty() || p.materials.is_some()
            || p.blight > 0 || !p.discard.is_none() || p.discard_at_random > 0 || p.exile_from_hand.is_some() || p.variable.is_some()
            || p.exile_from_graveyard > 0 || p.remove_counters_among.is_some()
    });
    if !chooses {
        return false;
    }
    // A cost of separate parts keeps each part's life and energy with it.
    let (required, energy) = if cost.components.is_empty() {
        (cost.life, cost.energy)
    } else {
        parts_of(cost).fold((0, 0), |(l, e), p| (l + p.life, e + p.energy))
    };
    let mut phyrexian: u64 = u64::from(cost.mana.phyrexian_symbols());
    let mut mana_owed = !cost.mana.is_zero();
    // A spell's other costs are paid with this one, in the order its caster chooses: the life its mana cost's Phyrexian
    // symbols, its additional costs, a chosen one and an optional one may take can be paid first too (CR 601.2f-h).
    let mut elsewhere: u64 = 0;
    // The mana symbols a static ability may let be paid with life rather than mana (CR 601.2h, K'rrik's): its own cost's,
    // and a spell's mana cost's.
    let mut symbols = cost.mana;
    if judged == Judged::Cast {
        let def = cx.card(cx.s().obj(source).card);
        phyrexian += u64::from(def.cost.phyrexian_symbols());
        mana_owed |= !def.cost.is_zero();
        symbols = symbols.plus(&def.cost);
        let life_of = |c: &Cost| -> u64 { if c.components.is_empty() { u64::from(c.life) } else { parts_of(c).map(|p| u64::from(p.life)).sum() } };
        elsewhere += def.additional_cost.as_ref().map_or(0, life_of);
        elsewhere += def.additional_choice.iter().map(|c| life_of(&c.cost)).max().unwrap_or(0);
        elsewhere += def.optional_cost.as_ref().map_or(0, |o| life_of(&o.cost));
    }
    // The mana abilities activated before the costs are paid (CR 601.2g) - of a mana ability's own mana cost too - are
    // looked at only where an ability that pays life could be one: printed on a permanent of the payer's, given by an
    // effect, or a player's own special action taken at mana-ability times (Channel's).
    let pays_life = |a: &AbilityDef| matches!(a, AbilityDef::Activated(d) if d.cost.life > 0 && d.is_mana_ability());
    let life_mana = mana_owed && (feeds || paid == Some(CostFor::ManaAbility)) && (
        cx.s().battlefield().iter().any(|&id| {
            cx.s().obj(id).controller == controller && cx.cards().texts(cx.s(), cx.s().obj(id)).any(|c| cx.card(c).abilities.iter().any(pays_life))
        }) || cx.s().effects.iter().any(|e| matches!(e.kind, EffectKind::AddAbility(_) | EffectKind::PlayerSpecialAction { timing: SpecialActionTiming::ManaAbility, .. })));
    let by_symbols = std::cell::OnceCell::new();
    let by_symbols = || *by_symbols.get_or_init(|| if mana_owed { static_rules::symbol_life(cx, controller).most(&symbols) } else { 0 });
    if required == 0 && energy == 0 && phyrexian == 0 && elsewhere == 0 && !life_mana && by_symbols() == 0 {
        return false;
    }
    // Only a static ability - a characteristic-defining one among them, which functions in every zone (CR 604.3) - can make
    // a characteristic depend on life: on the battlefield, or on a card in the zones a cost takes cards from.
    let has_statics = |id: &ObjectId| cx.cards().texts(cx.s(), cx.s().obj(*id)).any(|c| !cx.card(c).statics.is_empty());
    if !cx.s().battlefield().iter().any(has_statics)
        && !cx.s().zone(Zone::hand(controller)).iter().any(has_statics)
        && !cx.s().zone(Zone::graveyard(controller)).iter().any(has_statics)
    {
        return false;
    }
    let player = *cx.s().player(controller);
    if !can_pay_life_for(cx, controller, required, paid) || player.energy() < energy {
        return false;
    }
    let from_mana = if life_mana { u64::from(known.unwrap_or_else(|| mana_feed(cx, controller)).life) } else { 0 };
    let optional = 2 * phyrexian + from_mana + elsewhere + by_symbols();
    if required == 0 && energy == 0 && optional == 0 {
        return false;
    }
    let most = u64::from(payable_life_for(cx, controller, paid).max(0) as u32);
    let top = (u64::from(required) + optional).min(most) as u32;
    let mut copy = cx.g.hypothetical();
    let mut sim = Cx { g: &mut copy, frame: cx.frame, cursor: cx.cursor, mana_source: cx.mana_source, entering: cx.entering,
        lineage: Vec::new(), damage: None, asked_at: cx.asked_at, doer: cx.doer, producing: None, reached: None };
    for lost in required..=top {
        for energy_paid in [true, false] {
            if !energy_paid && (energy == 0 || lost == 0) {
                continue;
            }
            sim.st().update_player(controller, |p| {
                *p = player;
                p.life -= lost as i32;
                if energy_paid {
                    p.pay_energy(energy);
                }
            });
            // The position differs from the one `known` was worked out in (its life, its energy): worked out again.
            if can_pay_other_judged(&sim, source, controller, cost, judged, paid, by, feeds, true, None) {
                return true;
            }
        }
    }
    false
}

/// Whether `player` could pay `life` life for a cost paid for `paid` when it is paid (CR 119.4, 601.2h), after the mana
/// abilities activated before it (CR 601.2g): payable now, or possibly by then where one of those abilities does more than
/// its listing says (`fed` gives `ManaFeed::opaque`: The Great Henge gains life as it adds mana), which is left to the
/// payment. Asked alike of the life a cost prints (`can_pay_other_judged`) and of the life cost changes add to a total
/// (CR 118.8, 601.2f: War Room's own, Terror of the Peaks's), so neither is refused where the other would be offered.
///
/// Nor is it refused for a ban on paying life or a life total that can't change (CR 119.8) that may be gone by then: where
/// one of those mana abilities may take a permanent off the battlefield (`ManaFeed::leaves`: Phyrexian Altar sacrificing
/// Platinum Emperion), or the cost itself takes one (`takes`), paid first in the order its payer chooses (CR 601.2h), the
/// life total alone is judged - an upper bound, which the payment judges again (`rest_payable`).
pub(crate) fn life_payable_fed(cx: &Cx, player: PlayerId, life: u32, paid: Option<CostFor>, takes: impl FnOnce() -> bool, fed: impl FnOnce() -> ManaFeed) -> bool {
    if can_pay_life_for(cx, player, life, paid) {
        return true;
    }
    if life_fixed(cx, player) {
        return false;
    }
    let feed = fed();
    feed.opaque || i64::from(cx.s().player(player).life) >= i64::from(life) && (feed.leaves || takes())
}

/// `can_pay_other_fed` as the cost stands, its life and energy already paid where `life_paid` (`payable_after_life`).
#[allow(clippy::too_many_arguments)]
fn can_pay_other_judged(cx: &Cx, source: ObjectId, controller: PlayerId, cost: &Cost, judged: Judged, paid: Option<CostFor>, by: Option<Linked>, feeds: bool, life_paid: bool, known: Option<ManaFeed>) -> bool {
    let obj = cx.s().obj(source);
    let feed = std::cell::OnceCell::new();
    if let Some(known) = known {
        let _ = feed.set(known);
    }
    // A mana ability's own cost is fed only where it includes mana: the mana abilities activated to pay that mana come before
    // the rest of it is paid (CR 605.3a, 601.2g-h by way of 602.2b) - The Great Henge's life gain before Standing Stones's
    // "Pay 1 life" - and with no mana to pay there are none (CR 601.2g).
    let fed = || -> ManaFeed {
        if !feeds || judged == Judged::Nested || paid == Some(CostFor::ManaAbility) && cost.mana.is_zero() && cost.mana.x == 0 {
            return ManaFeed::NONE;
        }
        *feed.get_or_init(|| mana_feed(cx, controller))
    };
    // A spell's other costs are paid with this one, in the order its caster chooses (CR 601.2f-h): what its additional
    // cost, a chosen one or an optional one discards may feed this one's exile from the graveyard too.
    let discarded_elsewhere = || -> usize {
        if judged != Judged::Cast {
            return 0;
        }
        let def = cx.card(cx.s().obj(source).card);
        let hand = cx.s().zone(Zone::hand(controller)).iter().filter(|&&c| c != source).count();
        let discards = |c: &Cost| -> usize {
            parts_of(c).map(|p| if p.discard_hand { hand } else { p.discard.count() as usize }).sum::<usize>().min(hand)
        };
        def.additional_cost.as_ref().map_or(0, discards)
            + def.additional_choice.iter().map(|c| discards(&c.cost)).max().unwrap_or(0)
            + def.optional_cost.as_ref().map_or(0, |o| discards(&o.cost))
    };
    // A discard among the cost's parts puts cards into the graveyard that an exile from it, paid after it, may take
    // (CR 601.2h: the parts are paid in the order the payer chooses): as many as it discards.
    let discarded_for_graveyard = || -> usize {
        let mut cost_parts = Vec::new();
        atomic_costs(cost, &mut cost_parts);
        let hand = cx.s().zone(Zone::hand(controller)).iter().filter(|&&c| c != source).count();
        cost_parts.iter().map(|part| {
            let mut n = part.discard.count() as usize;
            match part.variable {
                Some(VariableCost::Measured(MeasuredCost { take: CostTake::Discard, measure: CostMeasure::ManaValue, .. })) => n += 1,
                Some(VariableCost::DiscardOneOrMore(_) | VariableCost::Measured(MeasuredCost { take: CostTake::Discard, .. })) => n = hand,
                _ => {}
            }
            if part.discard_hand { n = hand; }
            if part.discard_self { n += 1; }
            n
        }).sum::<usize>() + discarded_elsewhere()
    };
    // A creature's {T} ability needs it under its controller's control since their turn began, unless it has haste or the
    // ability may be activated as though it had (CR 302.6).
    if cost.tap
        && (obj.tapped
            || summoning_sick(cx.cards(), cx.s(), &cx.g.log, source) && !static_rules::activates_as_though_haste(cx, controller, source))
    {
        return false;
    }
    if let Some(loyalty) = cost.loyalty
        && loyalty < 0
        && loyalty != LOYALTY_MINUS_X
        && obj.counters(CounterKind::Loyalty) < -(loyalty as i32)
    {
        return false;
    }
    // CR 101.2, 118.3: a cost that puts counters on a permanent that can't have them put on it can't be paid (Solemnity's
    // ruling): a loyalty ability's plus, or "put a counter on this" as a cost.
    let banned = |kind| obj.zone.is(ZoneKind::Battlefield) && static_rules::counters_banned(cx, cx.cards(), source, obj.controller, kind);
    if cost.loyalty.is_some_and(|l| l > 0) && banned(CounterKind::Loyalty) {
        return false;
    }
    if cost.put_counters.is_some_and(|(kind, n)| n > 0 && banned(kind)) {
        return false;
    }
    // Energy is paid from the payer's counters (CR 107.14, 118.3): payable only with at least that many. Both are judged
    // again once the mana is paid (`rest_payable`).
    // A cost that takes a permanent - this one, or another part of the same total - may take away what bans its life. Judged
    // here a part at a time, the others are counted as they might be: for a spell, its own costs, those of each way it could be
    // cast by and those another object or a permission gives (`granted_takes`); and any additional cost a static ability
    // applies (`imposed_takes`).
    let takes = || {
        takes_a_permanent(cost)
            || judged == Judged::Cast && {
                let def = cx.card(obj.card);
                spell_takes(cx, controller, source, def) || def.ways.iter().any(|way| takes_a_permanent(&way.cost)) || granted_takes(cx, source, controller)
            }
            // An ability's `cost` is the whole of it, and another ability of its source takes nothing for it (Horizon Canopy's
            // sacrifice, beside "Pay 1 life") - but the total of a cost and a way of paying it chosen beside it keeps no
            // permanents (`add_extra_totals`): each ability of the source with such a choice is read, an upper bound.
            || judged != Judged::Cast
                && (imposed_any(cx)
                    || cx.chars(source).abilities().filter_map(|a| activated(cx, a)).any(|def| !def.cost_choice.is_empty() && activation_takes_a_permanent(def)))
    };
    if !life_paid && (cx.s().player(controller).energy() < cost.energy && !fed().opaque || cost.life > 0 && !life_payable_fed(cx, controller, cost.life, paid, takes, &fed)) {
        return false;
    }
    // CR 101.2, 701.21a: a permanent a static ability says can't be sacrificed for this cost can't pay "sacrifice this".
    if cost.sacrifice_self && obj.zone.is(ZoneKind::Battlefield) && !may_sacrifice_for(cx, controller, source, paid) {
        return false;
    }
    if cost.return_self && !obj.zone.is(ZoneKind::Battlefield) {
        return false;
    }
    if cost.put_self_into_library.is_some()
        && (judged != Judged::Activation
            || !live(cx.s(), source)
            || obj.zone.is(ZoneKind::PhasedOut)
            || cost.sacrifice_self
            || cost.discard_self
            || cost.exile_self
            || cost.return_self)
    {
        return false;
    }
    if let Some(variable) = cost.variable
        && !variable_payable(cx, source, controller, variable, paid)
        && !match variable {
            VariableCost::ExileFromGraveyardWithTypes(_) => fed().graveyard_may_grow(),
            VariableCost::DiscardOneOrMore(_) | VariableCost::Measured(MeasuredCost { take: CostTake::Discard, .. }) => fed().hand_may_grow(),
            _ => false,
        }
    {
        return false;
    }
    // A type chosen in secret is revealed only by the player who chose it (CR 607.2d), and only by the permanent that chose it.
    if cost.reveal_secret_type && !secret_type_of(cx, source, by).is_some_and(|(_, chooser)| chooser == controller) {
        return false;
    }
    if cost.unattach_self && !obj.attached_to.is_some_and(|h| cx.s().obj(h).zone.is(ZoneKind::Battlefield) && cx.s().obj(h).became.is_none()) {
        return false;
    }
    if let Some((kind, n)) = cost.remove_counters
        && obj.counters(kind) < n as i32
    {
        return false;
    }
    if cost.remove_any_counter && !obj.counter_array().iter().any(|&n| n > 0) {
        return false;
    }
    if parts_of(cost).any(|part| !part.discard.is_none() || part.discard_at_random > 0) {
        let instructions: Vec<_> = parts_of(cost).flat_map(|part| part.discard.parts().chain(
            (part.discard_at_random > 0).then_some((part.discard_at_random, None)))).collect();
        let asker = Asker { instance: None, source, controller, by, spell: false };
        let hand: Vec<ObjectId> = cx.s().zone(Zone::hand(controller)).iter().copied().filter(|&c| c != source).collect();
        // A card a mana ability could put into the hand may be any card: it may pay any instruction.
        let count: usize = instructions.iter().map(|&(count, _)| count as usize).sum();
        if !discard_instructions_payable(cx, &asker, &hand, &instructions) && !fed().hand_covers(hand.len(), count) {
            return false;
        }
    }
    if let Some((n, filter)) = cost.exile_from_hand {
        let asker = Asker { instance: None, source, controller, by, spell: false };
        let hand = cx.s().zone(Zone::hand(controller)).iter().filter(|&&c| c != source && filter(cx, &asker, c)).count();
        if hand < n as usize && !fed().hand_covers(hand, n as usize) {
            return false;
        }
    }
    if cost.exile_from_graveyard > 0 {
        let have = most_in_one_graveyard(cx, cost, &graveyard_exiles(cx, controller, source, cost, by));
        if have + discarded_for_graveyard() < cost.exile_from_graveyard as usize && !fed().graveyard_covers(have, cost.exile_from_graveyard as usize) {
            return false;
        }
    }
    if !cost.components.is_empty() && !permanent_components_payable(cx, source, controller, cost, judged, paid, by) {
        return false;
    }
    if let Some(p) = cost.permanents.filter(|_| cost.components.is_empty()) {
        let asker = Asker { instance: None, source, controller, by, spell: false };
        let mut candidates = cx.permanents_of(controller).into_iter().filter(|&id| pays_permanents(cx, cost, &p, &asker, id, paid)).count();
        // Tapped permanents are judged once the mana abilities have been activated (CR 601.2g-h): an untapped one that
        // passes the filter and one of its controller's mana abilities could tap will do.
        if p.tapped && candidates < p.count as usize && judged == Judged::Nested {
            candidates = cx
                .permanents_of(controller)
                .into_iter()
                .filter(|&id| pays_permanents(cx, cost, &PermanentCost { tapped: false, ..p }, &asker, id, paid))
                .count();
        } else if p.tapped && candidates < p.count as usize {
            let tappable = tappable_for_mana(cx, controller);
            candidates += cx
                .permanents_of(controller)
                .into_iter()
                .filter(|&id| !cx.s().obj(id).tapped && (p.filter)(cx, &asker, id) && permanent_allowed(cx, cost, &p, controller, id, paid) && tappable.contains(&id))
                .count();
        }
        if candidates < p.count as usize {
            return false;
        }
        // A rule of the group (CR 601.2h): some of the permanents that could pay are a set it allows.
        if p.together.is_some() {
            let eligible: Vec<ObjectId> = cx.permanents_of(controller).into_iter().filter(|&id| pays_permanents(cx, cost, &p, &asker, id, paid)).collect();
            if !group_allows(cx, source, controller, &p, &eligible) {
                return false;
            }
        }
    }
    let except = if judged == Judged::Cast { Some(source) } else { None };
    if let Some((n, _, _)) = cost.behold {
        let have = behold_candidates(cx, except, controller, cost, source, by);
        let enough = if cost.behold_type { !behold_types(cx, &have, n).is_empty() } else { have.len() >= n as usize };
        if !enough {
            return false;
        }
    }
    // Each independent choice retains its own filter.
    if parts_of(cost).any(|part| part.choose.is_some() && choose_candidates(cx, controller, part, source, by, judged == Judged::Cast).is_empty()) {
        return false;
    }
    // CR 701.68b: a player who controls no creature can't choose to blight.
    if cost.blight > 0 && blight_candidates(cx, controller).is_empty() {
        return false;
    }
    if !counters_among_payable(cx, source, controller, cost) {
        return false;
    }
    if !cost.parts.is_empty() && !parts_payable(cx, &asker_of(source, controller, judged, by), &cost.parts, &fed) {
        return false;
    }
    if let Some(m) = cost.materials {
        let candidates = material_candidates(cx, source, controller, m, by);
        if candidates.len() < m.count as usize || !parts_can_be_matched(cx, source, controller, m, &candidates, by) {
            return false;
        }
    }
    true
}

/// Whether the parts of a cost that are rules of their own (`cantrip_api::pay`) could be paid, by what each says it takes: as the
/// board stands, or, where one takes cards of a graveyard, once the mana abilities activated before it is paid have put more
/// there (CR 601.2g-h, `ManaFeed`).
fn parts_payable(cx: &Cx, asker: &Asker, parts: &PayParts, fed: &dyn Fn() -> ManaFeed) -> bool {
    parts.iter().enumerate().all(|(i, part)| {
        // Two parts of one rule take their objects apart (CR 118.3): judged once, for what they ask between them.
        let alike = |p: &PayPart| std::ptr::eq(p.rule, part.rule);
        if parts.iter().take(i).any(|p| alike(&p)) {
            return true;
        }
        let together: Vec<u32> = parts.iter().filter(alike).map(|p| p.n).collect();
        let payable = |cx: &Cx| payable_between(cx, asker, part.rule, &together);
        if payable(cx) {
            return true;
        }
        if !part.rule.does.from.meets(Zones::GRAVEYARD) || !fed().graveyard_may_grow() {
            return false;
        }
        // Judged with the cards there that the abilities of this board could put there. An ability whose effect is not worked
        // out, and those there are only once another has taken a permanent, leave it to the payment.
        let (here, graveyard, hand) = mana_feed_here(cx, asker.controller);
        if fed().opaque || fed() != counted_feed(&here, &[(&graveyard, &hand)]) {
            return true;
        }
        let cards = graveyard.iter().flat_map(|&(id, _)| cards_of(cx, asker.controller, id)).map(|card| ((card, asker.controller), ZoneKind::Graveyard));
        let mut copy = later::with_cards(cx, cards);
        payable(&Cx { g: &mut copy, frame: cx.frame, cursor: cx.cursor, mana_source: cx.mana_source, entering: cx.entering,
            lineage: Vec::new(), damage: None, asked_at: cx.asked_at, doer: cx.doer, producing: None, reached: None })
    })
}

/// Whether parts of one rule, with the numbers `each`, could all be paid as the board stands: each alone, and, for one that
/// keeps its objects from the others, what they need between them.
fn payable_between(cx: &Cx, asker: &Asker, rule: &'static PayRule, each: &[u32]) -> bool {
    let one = |n: u32| Payment::new(*asker, asker.by, n, &[]);
    if !each.iter().all(|&n| one(n).payable(cx, rule)) {
        return false;
    }
    if each.len() == 1 || !matches!(rule.does.act, Act::Tap | Act::Remove) {
        return true;
    }
    let (mut least, mut count, mut worth, mut from) = (0u64, 0usize, 0u64, Vec::new());
    for take in each.iter().map(|&n| (rule.takes)(cx, &one(n))) {
        if let Some(goal) = &take.rule.goal {
            least += u64::from(goal.least);
            worth = worth.max(goal.worth.iter().map(|&w| w.max(0) as u64).sum());
        }
        if let Count::Exactly(n) = take.rule.count {
            count += n as usize;
        }
        from.extend(take.from);
    }
    from.sort_unstable();
    from.dedup();
    worth >= least && from.len() >= count
}

/// What a cost of `source`'s paid by `controller` is asked as: a spell's, or that of an ability linked as `by`.
fn asker_of(source: ObjectId, controller: PlayerId, judged: Judged, by: Option<Linked>) -> Asker {
    match judged {
        Judged::Cast => Asker::spell(source, controller),
        _ => Asker { instance: None, source, controller, by, spell: false },
    }
}

/// Whether materials named one by one can each be a separate object of the candidates (the Throne of the Grim Captain
/// ruling): a matching of every part to a distinct candidate passing its filter, found by trying each in turn. True for
/// materials of one kind.
pub(super) fn parts_can_be_matched(cx: &Cx, source: ObjectId, controller: PlayerId, m: &Materials, candidates: &[ObjectId], by: Option<Linked>) -> bool {
    m.parts.is_empty() || assign_parts(cx, &Asker { instance: None, source, controller, by, spell: false }, m.parts, candidates, &mut Vec::new())
}

/// Whether `parts` can each take a distinct candidate passing its filter, none of `used` among them.
pub(super) fn assign_parts(cx: &Cx, asker: &Asker, parts: &[MaterialPart], candidates: &[ObjectId], used: &mut Vec<ObjectId>) -> bool {
    let Some((part, rest)) = parts.split_first() else { return true };
    for &c in candidates {
        if !used.contains(&c) && (part.filter)(cx, asker, c) {
            used.push(c);
            let found = assign_parts(cx, asker, rest, candidates, used);
            used.pop();
            if found {
                return true;
            }
        }
    }
    false
}

/// The untapped permanents `player`'s mana abilities could tap as they are activated now (CR 601.2g, 605.3a): each one
/// whose own mana ability has {T} in its cost, and each one a mana ability's "tap an untapped [permanent] you control"
/// could tap.
pub(crate) fn tappable_for_mana(cx: &Cx, player: PlayerId) -> Vec<ObjectId> {
    let mut options = Vec::new();
    mana_ability_options_as(cx, player, ManaWindow::Payment, &mut options, Judged::Nested);
    let mut out = Vec::new();
    for o in &options {
        let Some(source) = o.source else { continue };
        if o.index >= PLAYER_SPECIAL_ACTION {
            continue;
        }
        let Some(def) = cx.chars(source).abilities().nth(o.index as usize).and_then(|a| activated(cx, a)) else { continue };
        if def.cost.tap && !cx.s().obj(source).tapped {
            out.push(source);
        }
        if def.cost.tap_permanents {
            out.extend(o.target_candidates.iter().filter_map(|t| t.object()));
        }
    }
    out
}

/// What the mana abilities a player could activate while paying a cost (CR 601.2g) could add, before the rest of that cost is
/// paid (CR 601.2h), to the zones a cost takes cards from: at most `graveyard` cards put into their graveyard, and at most
/// `hand` into their hand, by what those abilities' costs sacrifice, discard or return (Lotus Petal, Ashnod's Altar; not Lion's
/// Eye Diamond, activated only as an instant, so never while a cost is paid); `opaque` where an ability's own effect does more than its listing says, which may be anything (Gemstone
/// Mine sacrifices itself, The Great Henge gains life). Each is an upper bound: a cost judged against it is offered where it
/// could become payable, and the payment, after the mana abilities, refuses it if it did not.
///
/// So the offer is not exhaustive, and never a guarantee: an `opaque` effect is not worked out ahead of the payment, and a
/// painland's, a Talisman's or Ancient Tomb's damage makes an escape with too few other cards look as payable as Gemstone
/// Mine's last-counter sacrifice truly makes one (issue #3320; `docs/host-protocol.md`). Working one out would mean playing
/// the activation, its costs and every answer it could be given, on a copy of the game at every priority that reaches here;
/// the effect alone (`effect_productions`) is run without its cost, and would read a Mine with one counter as feeding
/// nothing. Never less than the payment could reach: an action that can be paid is always offered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ManaFeed {
    pub(crate) graveyard: u32,
    hand: u32,
    /// The most life those mana abilities could have their controller pay between them (Mana Confluence's "Pay 1 life"):
    /// `u32::MAX` where one of them could be activated again and again.
    life: u32,
    pub(crate) opaque: bool,
    /// Whether one of them has a cost that takes a permanent off the battlefield (Phyrexian Altar's sacrifice,
    /// `takes_a_permanent`), which may take away what stops life being paid (Platinum Emperion).
    leaves: bool,
}

impl ManaFeed {
    /// Nothing a mana ability could do changes a cost: what a cost with no mana payment before it (CR 601.2g) - a mana
    /// ability's that includes no mana - is judged with.
    pub(super) const NONE: ManaFeed = ManaFeed { graveyard: 0, hand: 0, life: 0, opaque: false, leaves: false };

    fn graveyard_may_grow(&self) -> bool {
        self.opaque || self.graveyard > 0
    }

    fn hand_may_grow(&self) -> bool {
        self.opaque || self.hand > 0
    }

    /// Whether `have` cards in the graveyard and what the mana abilities could add could come to `need`.
    fn graveyard_covers(&self, have: usize, need: usize) -> bool {
        self.opaque || self.graveyard > 0 && have + self.graveyard as usize >= need
    }

    /// Whether `have` cards in the hand and what the mana abilities could add could come to `need`.
    fn hand_covers(&self, have: usize, need: usize) -> bool {
        self.opaque || self.hand > 0 && have + self.hand as usize >= need
    }
}

/// What the mana abilities `player` could activate while paying a cost could feed it (`ManaFeed`): each card a cost of theirs
/// could put into `player`'s graveyard or hand counted once - the cards a permanent they control that one sacrifices or
/// returns represents (`cards_represented`), and every card in their hand where one discards.
///
/// With those of the boards that one of them taking a permanent leads to (`later::while_paying`: the Lotus Petal a Pinnacle
/// Starcage sacrificed for mana had exiled, The Great Henge's life): of each board with those passed on the way to it, the most
/// there could be on any, and what may be anything (`opaque`) where not every board could be judged.
pub(crate) fn mana_feed(cx: &Cx, player: PlayerId) -> ManaFeed {
    let (feed, graveyard, hand) = mana_feed_here(cx, player);
    let mut most = counted_feed(&feed, &[(&graveyard, &hand)]);
    if !feed.leaves {
        return most;
    }
    if let Some(found) = later::shared(cx, |shared| shared.feed_of(player)).flatten() {
        return found;
    }
    // The boards on the way to the one asked of, each before those beyond it.
    let mut on = vec![(feed, graveyard, hand)];
    let judged = later::while_paying(cx, player, &mut |board, passed| {
        on.truncate(passed);
        on.push(mana_feed_here(board, player));
        let mut all = ManaFeed::NONE;
        for (feed, ..) in &on {
            all.opaque |= feed.opaque;
            all.leaves |= feed.leaves;
            all.life = all.life.saturating_add(feed.life);
        }
        let lists: Vec<_> = on.iter().map(|(_, graveyard, hand)| (graveyard, hand)).collect();
        let there = counted_feed(&all, &lists);
        most = ManaFeed {
            graveyard: most.graveyard.max(there.graveyard),
            hand: most.hand.max(there.hand),
            life: most.life.max(there.life),
            opaque: most.opaque || there.opaque,
            leaves: true,
        };
        true
    });
    most.opaque |= !judged;
    later::shared(cx, |shared| shared.keep_feed(player, most));
    most
}

/// The objects a cost could put into a zone, each with how many cards it is (`cards_represented`).
type FedCards = Vec<(ObjectId, u32)>;

/// `feed` with the cards of `lists` - those each board passed on the way could put into the graveyard, and into the hand -
/// counted, each once.
fn counted_feed(feed: &ManaFeed, lists: &[(&FedCards, &FedCards)]) -> ManaFeed {
    let once = |mut all: FedCards| {
        all.sort_unstable();
        all.dedup_by_key(|(id, _)| *id);
        all.iter().map(|&(_, cards)| cards).sum()
    };
    let graveyard = once(lists.iter().flat_map(|(graveyard, _)| graveyard.iter().copied()).collect());
    let hand = once(lists.iter().flat_map(|(_, hand)| hand.iter().copied()).collect());
    ManaFeed { graveyard, hand, ..*feed }
}

/// `mana_feed` of the board as it stands, its cards not yet counted: those for the graveyard, and those for the hand.
fn mana_feed_here(cx: &Cx, player: PlayerId) -> (ManaFeed, FedCards, FedCards) {
    let mut options = Vec::new();
    mana_ability_options_as(cx, player, ManaWindow::Payment, &mut options, Judged::Nested);
    if options.is_empty() {
        return (ManaFeed::NONE, Vec::new(), Vec::new());
    }
    // An additional cost a static ability applies to mana abilities (CR 118.8, 605.3a: Brutal Suppression's "Sacrifice a
    // land") takes a permanent too: counted wherever one is applied to anything (`imposed_any`).
    let mut feed = ManaFeed { leaves: imposed_any(cx), ..ManaFeed::NONE };
    let (mut graveyard, mut hand): (Vec<ObjectId>, Vec<ObjectId>) = (Vec::new(), Vec::new());
    let owned_permanents = || cx.permanents_of(player).into_iter();
    for o in &options {
        let Some(source) = o.source else { continue };
        if o.index >= PLAYER_SPECIAL_ACTION {
            // The life-for-mana action is repeatable and offers no other cost or change to zones.
            feed.life = u32::MAX;
            continue;
        }
        let def = if cx.s().obj(source).zone.is(ZoneKind::Battlefield) {
            cx.chars(source).abilities().nth(o.index as usize).and_then(|a| activated(cx, a))
        } else {
            // One that functions from the hand (Elvish Spirit Guide's), numbered among its card's printed abilities.
            match cx.card(cx.s().obj(source).card).abilities.get(o.index as usize) {
                Some(AbilityDef::Activated(a)) => Some(a),
                _ => None,
            }
        };
        let Some(def) = def else {
            feed.opaque = true;
            continue;
        };
        let cost = &def.cost;
        feed.opaque |= def.mana.is_some() || cost.variable.is_some() || cost.discard_at_random > 0;
        feed.leaves |= activation_takes_a_permanent(def);
        if cost.life > 0 {
            // One limited by nothing but life can be activated as often as its controller can pay it (CR 605.3a).
            let repeatable = !cost.tap && !cost.sacrifice_self && cost.permanents.is_none() && cost.remove_counters.is_none();
            feed.life = if repeatable || feed.life == u32::MAX { u32::MAX } else { feed.life + cost.life };
        }
        if cost.sacrifice_self && cx.s().obj(source).zone.is(ZoneKind::Battlefield) {
            graveyard.push(source);
        }
        if cost.return_self && cx.s().obj(source).zone.is(ZoneKind::Battlefield) {
            hand.push(source);
        }
        // The permanents its cost may take: its option's candidates (`mana_ability_options_as`), or for tapped ones, chosen
        // once its own mana is paid, any it controls.
        let takes = |p: &PermanentCost| -> Vec<ObjectId> {
            if p.tapped { owned_permanents().collect() } else { o.target_candidates.iter().filter_map(|t| t.object()).collect() }
        };
        match cost.permanents {
            Some(p) if p.action == PermanentAction::Sacrifice && !cost.tap_permanents => graveyard.extend(takes(&p)),
            Some(p) if p.action == PermanentAction::ReturnToHand => hand.extend(takes(&p)),
            _ => {}
        }
        if cost.discard_hand || !cost.discard.is_none() || cost.discard_at_random > 0 {
            graveyard.extend(cx.s().zone(Zone::hand(player)).iter().copied());
        }
    }
    let counted = |mut list: Vec<ObjectId>| -> FedCards {
        list.sort_unstable();
        list.dedup();
        list.into_iter().map(|id| (id, cards_represented(cx, player, id))).collect()
    };
    (feed, counted(graveyard), counted(hand))
}

/// Whether paying `cost` may take a permanent off the battlefield: its source sacrificed, exiled, returned or put into its
/// library, a permanent that granted it sacrificed or exiled, permanents it names sacrificed, returned or exiled (emerge's
/// and offering's included; not those it only taps), a permanent beheld and exiled, craft's materials; or a part whose
/// payment the card defines (`Cost::variable`), which may be anything.
pub(crate) fn takes_a_permanent(cost: &Cost) -> bool {
    cost.sacrifice_self
        || cost.return_self
        || cost.exile_self
        || cost.put_self_into_library.is_some()
        || cost.sacrifice_granter
        || cost.exile_granter
        || cost.variable.is_some()
        || cost.permanents.is_some() && !cost.tap_permanents
        || cost.behold.is_some() && cost.behold_exile
        || cost.materials.is_some()
        || cost.components.iter().any(takes_a_permanent)
}

/// Whether paying a spell's own costs beside its mana cost, whichever way it is cast, may take a permanent off the
/// battlefield (`takes_a_permanent`): its additional cost (Village Rites' sacrifice), a choice of additional costs (Bone
/// Splinters'), an optional one (casualty, bargain, a kicker that is no mana), or the part of a kicker beside its mana. The
/// cost of the way it is cast by (emerge), of an alternative cost another object gives (web-slinging) and what a permission
/// adds are the cast's, not the card's: its judges pass them (`taking`).
fn spell_takes_a_permanent(def: &CardDef) -> bool {
    def.additional_cost.as_ref().is_some_and(takes_a_permanent)
        || def.additional_choice.iter().any(|c| takes_a_permanent(&c.cost))
        || def.optional_cost.as_ref().is_some_and(|o| takes_a_permanent(&o.cost))
        || def.kicker.and_then(|k| k.extra).as_ref().is_some_and(takes_a_permanent)
}

/// `spell_takes_a_permanent`, or an additional cost a static ability applies to `card` cast as `def` (`imposed_takes`),
/// read on the spell it would be (as `Offer::imposed_payable` reads it). Asked only where it decides something.
pub(crate) fn spell_takes(cx: &Cx, player: PlayerId, card: ObjectId, def: &CardDef) -> bool {
    if spell_takes_a_permanent(def) {
        return true;
    }
    let sources = cost_addition_sources(cx);
    if sources.is_empty() {
        return false;
    }
    match face_of(cx, card, def) {
        Some(face) => imposed_takes(cx, &sources, &AsFace { cx, spell: card, face }, player, Costed::Spell(card)),
        None => imposed_takes(cx, &sources, cx, player, Costed::Spell(card)),
    }
}

/// Whether an additional cost a static ability applies to `costed` (CR 118.8, `CardDef::cost_additions`: Drought's
/// "Sacrifice a Swamp", Brutal Suppression's "Sacrifice a land") may take a permanent off the battlefield, of those the
/// permanents `sources` apply, asked through `q` (`cost_additions_as`).
pub(crate) fn imposed_takes(cx: &Cx, sources: &[ObjectId], q: &dyn Query, player: PlayerId, costed: Costed) -> bool {
    !sources.is_empty() && cost_additions_as(cx, sources, q, player, costed).into_iter().any(|(_, p)| takes_a_permanent(&Cost { permanents: Some(p), ..Cost::NONE }))
}

/// Whether a way of casting `card` that another object gives, or a permission does, may take a permanent with its cost: an
/// alternative cost (web-slinging's tapped creature returned), a way (Scotty, Miracle Worker's permanents returned), what a
/// permission adds (Exploration Broodship's land; a card's own permission from exile or a graveyard). For a part of a spell's
/// cost judged where the way it is cast by is not known: an upper bound. Asked only where it decides something.
fn granted_takes(cx: &Cx, card: ObjectId, player: PlayerId) -> bool {
    let (cards, s, log) = (cx.cards(), cx.s(), &cx.g.log[..]);
    spell_alternatives_of(cards, s, log).iter().any(|a| takes_a_permanent(&a.what.cost.cost()))
        || granted_ways_of(cards, s, log)
            .iter()
            .any(|w| takes_a_permanent(&w.what.additional) || (w.what.cost)(cx, &w.asker(), card, player).is_some_and(|c| takes_a_permanent(&c)))
        || exile_casts_of(cards, s, log).iter().chain(&own_zone_casts(cards, s, log, card, player)).any(|c| takes_a_permanent(&c.what.additional))
}

/// Whether some static ability applies an additional cost of permanents to anything (`cost_addition_sources`): where what
/// is paid for is not known, an upper bound on `imposed_takes`.
pub(crate) fn imposed_any(cx: &Cx) -> bool {
    !cost_addition_sources(cx).is_empty()
}

/// Whether paying an ability's own cost may take a permanent off the battlefield (`takes_a_permanent`): its cost, or one of
/// the ways of paying it chosen as it is activated. An ability granted by another object is read as its own `ActivatedDef`;
/// an alternative to its activation cost (`CardDef::ability_alternatives`) is mana alone and takes nothing.
pub(crate) fn activation_takes_a_permanent(def: &ActivatedDef) -> bool {
    takes_a_permanent(&def.cost) || def.cost_choice.iter().any(|way| takes_a_permanent(&way.cost))
}

/// `activation_takes_a_permanent`, or an additional cost a static ability of one of `sources` applies to it
/// (`imposed_takes`). Asked only where it decides something.
pub(crate) fn activation_takes(cx: &Cx, sources: &[ObjectId], player: PlayerId, costed: Costed, def: &ActivatedDef) -> bool {
    activation_takes_a_permanent(def) || imposed_takes(cx, sources, cx, player, costed)
}

/// The most life `player` could pay for a cost paid for `paid` once the mana abilities' window before it has passed and its
/// other parts are paid (CR 601.2g-h, advice): the life total and the bans as they stand, unless a mana ability they could
/// activate in the window may take a permanent off the battlefield or does more than its listing says (`ManaFeed::leaves`,
/// `opaque`), or the cost itself takes one (`takes`) - which may take away what bans paying life or stops their life total
/// changing (Phyrexian Altar or Mondrak's own sacrifice taking Platinum Emperion), so neither is counted - and unbounded
/// where a mana ability may gain them life (`mana_may_gain_life`), or one that does more than its listing says may once a
/// permanent has left: a card it had exiled returns at once (CR 610.3: the Nissa a Hostage Taker held, for Avid Reclaimer), or
/// what stopped the gain is gone. An upper bound: the payment judges the life. Asked only where what may be paid now may fall
/// short, for the mana abilities it reads.
pub(crate) fn life_by_payment(cx: &Cx, player: PlayerId, paid: Option<CostFor>, takes: &dyn Fn() -> bool) -> i64 {
    if life_fixed(cx, player) {
        return 0;
    }
    let feed = mana_feed(cx, player);
    if life_restricted(cx, player, paid) && !feed.leaves && !feed.opaque && !takes() {
        return 0;
    }
    if feed.opaque && (feed.leaves || mana_may_gain_life(cx, player)) { i64::from(u32::MAX) } else { i64::from(cx.s().player(player).life.max(0)) }
}

/// Whether a mana ability `player` could activate in the window before a cost is paid (CR 601.2g) may gain them life, where none
/// of them takes a permanent off the battlefield (`life_by_payment`). Each one's effect is run as it would resolve now, for
/// every answer it asks (`advised_productions`), and only a run that gains nothing is proof, of nothing: what one gains may be
/// more by then, the life total itself deciding it (Phial of Galadriel's "5 or less life", twice as much). What makes it gain
/// nothing stays while every permanent does: what it asks of the board ("If you control a Nissa planeswalker"), and that the
/// player can't gain life (CR 119.7), which every printed effect says of a permanent's or of a time that outlasts the payment.
fn mana_may_gain_life(cx: &Cx, player: PlayerId) -> bool {
    let mut options = Vec::new();
    mana_ability_options_as(cx, player, ManaWindow::Payment, &mut options, Judged::Nested);
    options.iter().filter(|o| o.index < PLAYER_SPECIAL_ACTION).any(|o| {
        let Some(source) = o.source else { return true };
        let index = o.index as usize;
        if !cx.s().obj(source).zone.is(ZoneKind::Battlefield) {
            // One that functions from the hand (Elvish Spirit Guide's) is a cost and mana alone.
            return !matches!(cx.card(cx.s().obj(source).card).abilities.get(index), Some(AbilityDef::Activated(def)) if def.mana.is_none());
        }
        let chars = cx.chars(source);
        let Some(ability) = chars.abilities().nth(index) else { return true };
        let Some(def) = activated(cx, ability) else { return true };
        def.mana.is_some()
            && (def.cost.variable.is_some()
                || def.cost.total_mana().x > 0
                || advised_productions(cx, source, player, ability, index, cx.link_nth(source, &chars, index)).is_none_or(|e| e.life_gain))
    })
}

/// How many cards an object of `player`'s would put into their graveyard or hand as it leaves (`cards_of`).
pub(crate) fn cards_represented(cx: &Cx, player: PlayerId, id: ObjectId) -> u32 {
    count_u32(cards_of(cx, player, id).count())
}

/// The cards an object of `player`'s would put into their graveyard or hand as it leaves, each as it is printed (CR 400.7): none
/// for a token (a token is no card, CR 108.2b, 111.1), or for a card another player owns, which goes to its owner's zone (CR
/// 400.3), or for what stays in the command zone - an emblem, which is no card (CR 114.5), a dungeon (CR 309.2c); every
/// component of a merged permanent (CR 731.3), so a card mutated onto a token is still one. A component's owner is not kept apart
/// from the permanent's: each nontoken one is given, as an upper bound.
fn cards_of<'c>(cx: &'c Cx, player: PlayerId, id: ObjectId) -> impl Iterator<Item = CardId> + 'c {
    let o = cx.s().obj(id);
    let merge = cx.s().merge_of(id);
    let own = o.owner == player && match merge {
        None => !o.token && (!o.zone.is(ZoneKind::Command) || o.commander),
        Some(merge) => !merge.own_token,
    };
    let parts = merge.into_iter().flat_map(|merge| merge.parts.iter().filter(|p| !p.token).map(|p| p.card));
    own.then_some(o.card).into_iter().chain(parts)
}

/// Whether even emerge's permanents would be chosen once the mana is paid (CR 601.2h), as every other cost's are
/// (`pay_scheduled_costs`): those that must be tapped, and those it taps ("tap an untapped creature you control"), which a mana
/// ability activated while paying (CR 601.2g) may have tapped. What emerge sacrifices is chosen before, with the decision to cast
/// for it (CR 702.119c), and its mana value is part of what determines the total (CR 601.2f).
pub(crate) fn permanents_after_mana(cost: &Cost) -> bool {
    cost.permanents.is_some_and(|p| p.tapped) || cost.tap_permanents || cost.components.iter().any(permanents_after_mana)
}

/// Whether `player` controls permanents enough to pay each additional cost of permanents static abilities would apply to
/// `costed` (advice, CR 118.8, 601.2h), paid for `paid`, as `cost_additions_as` reads them, now or once the mana abilities the
/// payment begins with have been activated (CR 601.2g, `later::by_then`), where it begins with any (`made`: not of a mana ability
/// with no mana in its cost, nor of one looked at for what it could make): an action that could not is not offered. One that
/// passes is judged again as it is paid.
pub(crate) fn imposed_payable(cx: &Cx, sources: &[ObjectId], q: &dyn Query, player: PlayerId, costed: Costed, paid: Option<CostFor>, made: bool) -> bool {
    let added = cost_additions_as(cx, sources, q, player, costed);
    let pays = |cx: &Cx| added.iter().all(|&(by, p)| {
        // What may pay it is the static ability's filter's to say, in its own text.
        let _others = cx.others_text();
        let cost = Cost { permanents: Some(p), ..Cost::NONE };
        let asker = Asker { instance: None, source: by, controller: player, by: None, spell: false };
        cx.permanents_of(player).into_iter().filter(|&id| pays_permanents(cx, &cost, &p, &asker, id, paid)).count() >= p.count as usize
    });
    if added.is_empty() || pays(cx) {
        return true;
    }
    if !made {
        return false;
    }
    let mut payable = false;
    let told = later::by_then(cx, player, &mut |board| {
        payable = pays(board);
        !payable
    });
    payable || !told
}

/// Whether two independent parts of one cost could both be paid (CR 601.2h, 118.3): what they ask together
/// (`add_extra_totals`: the cards, life and the like they take between them, a discard of one feeding a graveyard exile of
/// the other), and their permanents by distinct objects, each by its own filter.
#[allow(clippy::too_many_arguments)]
pub(super) fn can_pay_both(cx: &Cx, source: ObjectId, player: PlayerId, a: &Cost, b: &Cost, judged: Judged, paid: Option<CostFor>, by: Option<Linked>) -> bool {
    let total = add_extra_totals(*a, *b);
    // The aggregate keeps one choice (`add_extra_totals`): the other's is judged on its own.
    let both_choose = a.choose.is_some() && b.choose.is_some();
    can_pay_other_as(cx, source, player, &total, judged, paid, by)
        && (!both_choose || can_pay_other_as(cx, source, player, b, judged, paid, by))
        && permanent_costs_payable(cx, source, player, &[a, b], judged, paid, by)
        // Together on one board there could be once the mana is made, where not as things stand.
        || payable_by_then(cx, source, player, &[a, b], judged, paid, true, |board| {
            let pays = |cost: &Cost| {
                can_pay_other_judged(board, source, player, cost, judged, paid, by, true, false, None) || payable_after_life(board, source, player, cost, judged, paid, by, true, None)
            };
            pays(&total) && (!both_choose || pays(b)) && permanent_costs_payable(board, source, player, &[a, b], judged, paid, by)
        })
}

/// Whether an activation's own cost and the way of paying it chosen beside it could both be paid.
pub(crate) fn can_pay_activation_parts(cx: &Cx, source: ObjectId, player: PlayerId, base: &Cost, chosen: &Cost, paid: Option<CostFor>, by: Option<Linked>) -> bool {
    can_pay_both(cx, source, player, base, chosen, Judged::Activation, paid, by)
}

/// Whether a mana ability's cost `cost` (its own, as changed) could be paid by `player`: with some way of paying it where it
/// names a choice (`ActivatedDef::cost_choice`, CR 602.2b, 605.3a), which `activate_mana_as` asks.
pub(crate) fn mana_ability_payable(cx: &Cx, source: ObjectId, player: PlayerId, def: &ActivatedDef, cost: &Cost, judged: Judged, by: Option<Linked>) -> bool {
    let paid = Some(CostFor::ManaAbility);
    if def.cost_choice.is_empty() {
        return can_pay_other_as(cx, source, player, cost, judged, paid, by);
    }
    def.cost_choice.iter().any(|way| can_pay_both(cx, source, player, cost, &way.cost, judged, paid, by))
}

/// Whether a spell's way of being cast and what a permission adds to it could both be paid.
pub(crate) fn can_pay_cast_parts(cx: &Cx, source: ObjectId, player: PlayerId, way: &Cost, permission: &Cost) -> bool {
    can_pay_both(cx, source, player, way, permission, Judged::Cast, Some(CostFor::Spell), None)
}
