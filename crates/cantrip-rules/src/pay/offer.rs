//! Whether a cost's parts other than mana could be paid (CR 118.3, 601.2h), as things stand and once the mana abilities activated
//! to pay its mana have been.

use cantrip_api::*;
use cantrip_api::pay::{Act, Payment, PayPart, PayParts, Take, What, Zones};

use crate::{Cx, static_rules};
use crate::mana::unsure;
use crate::pay::bans;
use crate::activate::activated;
use crate::cast::as_cast::{AsFace, face_of};
use crate::cast::cost::{add_extra_totals, cost_addition_sources, cost_additions_as, cost_change_sources};
use crate::layers::{live, summoning_sick};
use crate::mana::yields::advised_productions;
use crate::pay::bans::{can_pay_life_for, life_fixed, life_restricted, payable_life_for};
use crate::pay::window::{mana_ability_options_as, ManaWindow};
use crate::permissions::{exile_casts_of, granted_ways_of, own_zone_casts, spell_alternatives_of};

/// Whether the non-mana parts of a spell's cost could be paid (CR 601.2b, 118.3): a cast that cannot be is not offered.
/// The card is judged where it is, before it moves to the stack, so it is not among what its own cost could choose.
pub(crate) fn can_pay_other(cx: &Cx, source: ObjectId, controller: PlayerId, cost: &Cost) -> bool {
    can_pay_other_as(cx, &Asker::spell(source, controller), cost, Judged::Cast, Some(CostFor::Spell))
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
///
/// `asker` is the spell or ability whose cost it is, its controller the player who would pay.
pub(crate) fn can_pay_other_as(cx: &Cx, asker: &Asker, cost: &Cost, judged: Judged, paid: Option<CostFor>) -> bool {
    can_pay_other_fed(cx, asker, cost, judged, paid, true)
}

/// Whether the parts of `costs` that take permanents chosen (`Does::chooses_permanents`) could all be paid at once (CR 118.3,
/// 601.2h), each by its own filter and rule of the group: each permanent tapped by one part at most and taken away by one at
/// most, the source not where another part takes it away, nor the permanent that gave the ability. A part that takes tapped
/// permanents counts the untapped ones a mana ability could tap first (CR 601.2g), and every one where the cost judged is a
/// mana ability's while mana abilities are being looked at (`Judged::Nested`).
fn permanent_costs_payable(cx: &Cx, asker: &Asker, costs: &[&Cost], judged: Judged, paid: Option<CostFor>) -> bool {
    let Asker { source, controller, .. } = *asker;
    let source_tapped = costs.iter().any(|c| c.taps());
    let source_moved = costs.iter().any(|c| c.sacrifices_self() || c.returns_self() || c.exiles_self());
    // The permanent that gave the ability, where a part takes it away, pays nothing else (CR 118.3).
    let granter_taken = costs.iter().any(|c| c.parts.iter().any(|p| p.rule.does.what == What::Giver && p.rule.does.act == Act::Remove));
    let objects = cx.permanents_of(controller);
    let tappable = if judged == Judged::Nested || !costs.iter().any(|c| permanent_parts(c).any(|p| p.rule.does.tapped)) {
        Vec::new()
    } else { tappable_for_mana(cx, controller) };
    let mut parts = Vec::new();
    for &c in costs {
        let effective = source_tapped || c.taps();
        // One whose X is yet to be announced takes the least X may be ("one or more", `PayRule::least`).
        for p in permanent_parts(c).map(|p| if p.x { PayPart { n: p.rule.least, x: false, ..p } } else { p }).filter(|p| p.n > 0) {
            if p.n as usize > objects.len() { return false; }
            let eligible: Vec<ObjectId> = objects.iter().copied().filter(|&id| {
                pays_permanents(cx, effective, &p, asker, id, paid)
                || p.rule.does.tapped && (judged == Judged::Nested || tappable.contains(&id))
                    && permanent_allowed(cx, effective, &p, asker, id, paid)
            }).collect();
            if eligible.is_empty() { return false; }
            // A rule of the group (CR 601.2h): some of the permanents that could pay are a set it allows.
            if !group_allows(cx, source, controller, &p, &eligible) { return false; }
            for _ in 1..p.n { parts.push((p.rule.does.act == Act::Tap, eligible.clone())); }
            parts.push((p.rule.does.act == Act::Tap, eligible));
        }
    }
    if parts.is_empty() { return true; }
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
    if granter_taken && let Some(g) = giver_of(asker) { gone.push(g); }
    assign(&parts, 0, &mut Vec::new(), &mut gone)
}

/// `can_pay_other_as`, counting what the mana abilities could feed the cost only where `feeds`: not for a cost judged once
/// they have had their chance (a resolution's, as the payer asks to pay it), nor for one whose payment includes no mana, which
/// gives them none (CR 601.2g, 605.3a).
/// Whether the parts of `cost` other than mana could be paid as the board stands (CR 118.3), each judged once with what there
/// is now: the naive guess's (`advice::looks_payable`), with nothing the mana abilities might do first.
pub(crate) fn can_pay_other_now(cx: &Cx, asker: &Asker, cost: &Cost, judged: Judged, paid: Option<CostFor>) -> bool {
    can_pay_other_judged(cx, asker, cost, judged, paid, false, false, None)
}

pub(super) fn can_pay_other_fed(cx: &Cx, asker: &Asker, cost: &Cost, judged: Judged, paid: Option<CostFor>, feeds: bool) -> bool {
    can_pay_other_known(cx, asker, cost, judged, paid, feeds, None)
}

/// `can_pay_other_fed` with what the mana abilities could feed the cost already worked out (`mana_feed` of `controller` in
/// this position), for a question asked of many costs in one position: `None` works it out where it is needed.
pub(crate) fn can_pay_other_known(cx: &Cx, asker: &Asker, cost: &Cost, judged: Judged, paid: Option<CostFor>, feeds: bool, known: Option<ManaFeed>) -> bool {
    can_pay_other_judged(cx, asker, cost, judged, paid, feeds, false, known)
        || payable_after_life(cx, asker, cost, judged, paid, feeds, known)
        || payable_by_then(cx, asker, &[cost], judged, paid, feeds)
}

/// Whether a cost refused as things stand may yet be paid once the mana abilities activated to pay its mana have been (CR
/// 601.2g): what it takes is chosen after them (CR 601.2h, `pay_scheduled_costs`), so a creature to sacrifice may be one that
/// only comes back as Pinnacle Starcage is sacrificed for mana (CR 610.3), or has only become green. No board after them is
/// made: where they could change what the cost hangs on (`unsure::may_change_by_then`), the payment is left to judge it.
/// `costs` are its parts judged together. A payment that includes no mana gives no such chance (CR 601.2g).
///
/// What a part that takes something off the total takes (`PayRule::less`: emerge's sacrifice) is chosen with the decision to pay
/// its cost (CR 601.2b, 702.119c), before them: it has to be there now.
fn payable_by_then(cx: &Cx, asker: &Asker, costs: &[&Cost], judged: Judged, paid: Option<CostFor>, feeds: bool) -> bool {
    let controller = asker.controller;
    if !feeds || judged == Judged::Nested {
        return false;
    }
    let parts = || costs.iter().copied();
    let chooses = |p: &Cost| p.parts.chooses_permanents() || !p.parts.asks_nothing();
    // An ability's cost is its own here, which a static ability may yet add mana to (CR 601.2f by way of 602.2b).
    let no_mana = judged == Judged::Activation && costs.iter().all(|c| c.mana.is_zero()) && (paid != Some(CostFor::Ability) || cost_change_sources(cx).is_empty());
    if no_mana || !parts().any(chooses) {
        return false;
    }
    let now = |c: &Cost| Cost { parts: c.parts.retain(|p| p.rule.less.is_some()), ..Cost::NONE };
    if judged == Judged::Cast && costs.iter().any(|c| c.parts.lessens() && !permanent_costs_payable(cx, asker, &[&now(c)], judged, paid)) {
        return false;
    }
    unsure::may_change_by_then(cx, controller)
}

/// The most a count comes to on the board as it is (`now`), or once the mana abilities a payment begins with have been
/// activated: how many permanents a cost announced now (CR 601.2b) could take when they are chosen (CR 601.2h). No board after
/// them is made: where they could change it (`unsure::may_change_by_then`), it is `untold`, a bound no board passes.
pub(crate) fn most_by_then(cx: &Cx, player: PlayerId, now: u32, untold: u32) -> u32 {
    if unsure::may_change_by_then(cx, player) { now.max(untold) } else { now }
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
fn payable_after_life(cx: &Cx, asker: &Asker, cost: &Cost, judged: Judged, paid: Option<CostFor>, feeds: bool, known: Option<ManaFeed>) -> bool {
    let (source, controller) = (asker.source, asker.controller);
    if judged == Judged::Nested {
        return false;
    }
    let chooses = cost.parts.chooses_permanents() || !cost.parts.asks_nothing();
    if !chooses {
        return false;
    }
    let (required, energy) = (cost.life(), cost.energy());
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
        let life_of = |c: &Cost| -> u64 { u64::from(c.life()) };
        elsewhere += def.additional_cost.as_ref().map_or(0, life_of);
        elsewhere += def.additional_choice.iter().map(|c| life_of(&c.cost)).max().unwrap_or(0);
        elsewhere += def.optional_cost.as_ref().map_or(0, |o| life_of(&o.cost));
    }
    // The mana abilities activated before the costs are paid (CR 601.2g) - of a mana ability's own mana cost too - are
    // looked at only where an ability that pays life could be one: printed on a permanent of the payer's, given by an
    // effect, or a player's own special action taken at mana-ability times (Channel's).
    let pays_life = |a: &AbilityDef| matches!(a, AbilityDef::Activated(d) if d.cost.life() > 0 && d.is_mana_ability());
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
            if can_pay_other_judged(&sim, asker, cost, judged, paid, feeds, true, None) {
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
fn can_pay_other_judged(cx: &Cx, asker: &Asker, cost: &Cost, judged: Judged, paid: Option<CostFor>, feeds: bool, life_paid: bool, known: Option<ManaFeed>) -> bool {
    let Asker { source, controller, .. } = *asker;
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
            (if c.parts.discards_hand() { hand } else { c.parts.chosen_discards() as usize }).min(hand)
        };
        def.additional_cost.as_ref().map_or(0, discards)
            + def.additional_choice.iter().map(|c| discards(&c.cost)).max().unwrap_or(0)
            + def.optional_cost.as_ref().map_or(0, |o| discards(&o.cost))
    };
    // A discard among the cost's parts puts cards into the graveyard that an exile from it, paid after it, may take
    // (CR 601.2h: the parts are paid in the order the payer chooses): as many as it discards.
    let discarded_for_graveyard = || -> usize {
        let hand = cx.s().zone(Zone::hand(controller)).iter().filter(|&&c| c != source).count();
        let mut n = cost.parts.chosen_discards() as usize;
        // As many as the payer chooses ("discard one or more"): the whole hand at most.
        if cost.parts.iter().any(|p| p.rule.does.discards() && p.rule.does.what == What::Chosen && !p.rule.does.counts && !p.x) {
            n = hand;
        }
        if cost.parts.discards_hand() { n = hand; }
        if cost.discards_self() { n += 1; }
        n + discarded_elsewhere()
    };
    // A creature's {T} ability needs it under its controller's control since their turn began, unless it has haste or the
    // ability may be activated as though it had (CR 302.6).
    if cost.taps()
        && (obj.tapped
            || summoning_sick(cx.cards(), cx.s(), &cx.g.log, source) && !static_rules::activates_as_though_haste(cx, controller, source))
    {
        return false;
    }
    // A loyalty cost's minus with too few counters, and counters put on its source where they can't be (CR 101.2, 118.3:
    // Solemnity's ruling), are parts, judged with the others (`parts_payable`).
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
    if !life_paid && (cx.s().player(controller).energy() < cost.energy() && !fed().opaque || cost.life() > 0 && !life_payable_fed(cx, controller, cost.life(), paid, takes, &fed)) {
        return false;
    }
    // "Sacrifice this", "return this", "unattach this" and the rest that take the source are parts, judged with the others
    // (`parts_payable`): a permanent a static ability says can't be sacrificed for this cost can't pay "sacrifice this" (CR
    // 101.2, 701.21a, `bans`). One that puts the source into its library can't be paid with another that moves it.
    if cost.puts_self_into_library()
        && (judged != Judged::Activation
            || cost.sacrifices_self()
            || cost.discards_self()
            || cost.exiles_self()
            || cost.returns_self())
    {
        return false;
    }
    // The parts that take permanents chosen are judged together, each permanent paying one of them (CR 118.3).
    if cost.parts.chooses_permanents() && !permanent_costs_payable(cx, asker, &[cost], judged, paid) {
        return false;
    }
    // {T} alone was judged above, the parts that take permanents chosen with each other (`permanent_costs_payable`), and life
    // and energy, which the mana abilities may feed, as the cost's total of each.
    let others = cost.parts.retain(|p| !p.rule.does.chooses_permanents() && p.rule.does.draws.is_none());
    if !others.is_at_most_source_tap() && !parts_payable(cx, asker, &others, paid, &fed, &discarded_for_graveyard) {
        return false;
    }
    true
}

/// Whether the parts of a cost that are rules of their own (`cantrip_api::pay`) could be paid, by what each says it takes: as the
/// board stands, or, where one takes cards of a graveyard, once the mana abilities activated before it is paid have put more
/// there (CR 601.2g-h, `ManaFeed`): a choice the rules refuse where it can't be paid ("you can't choose to collect evidence",
/// CR 701.59a) is asked this.
///
/// `discarded`: how many cards the cost's discards put into the graveyard, which a part that exiles from it, paid after them,
/// may take (CR 601.2h: the parts are paid in the order the payer chooses).
fn parts_payable(cx: &Cx, asker: &Asker, parts: &PayParts, paid: Option<CostFor>, fed: &dyn Fn() -> ManaFeed, discarded: &dyn Fn() -> usize) -> bool {
    parts.iter().enumerate().all(|(i, part)| {
        // What pays for mana (a waterbend cost's part, `PayRule::for_mana`) is paid with the mana, and asks nothing of its own:
        // what it may take is any number of objects, none included (CR 701.67b).
        if part.rule.for_mana.is_some() {
            return true;
        }
        // One whose X measures what it takes ("Sacrifice a creature with mana value X") is announced with the activation (CR 107.3a,
        // 601.2b by way of 602.2b): payable where some X is (`PayRule::most`), a count's X = 0 always; one of a hand where a mana
        // ability could put a card there.
        if part.measures_x() {
            let one = Payment::of(*asker, None, &part, &[]).given_by(giver_of(asker));
            return measured_most_now(cx, paid, &one, part.rule).is_some() || part.rule.does.from.meets(Zones::HAND) && fed().hand_may_grow();
        }
        // Two parts of one rule take their objects apart (CR 118.3), and so do two that take objects of one zone away: judged
        // once, for what they ask between them.
        if parts.iter().take(i).any(|p| alike(&p, &part) && !p.measures_x()) {
            return true;
        }
        let together: Vec<PayPart> = parts.iter().filter(|p| alike(p, &part) && !p.measures_x()).collect();
        let payable = |cx: &Cx| payable_between(cx, asker, paid, &together);
        if payable(cx) {
            return true;
        }
        // A card a mana ability could put into the hand may be any card, and pay any of them.
        if part.rule.does.from.meets(Zones::HAND) && fed().hand_may_grow() {
            let have = cx.s().zone(Zone::hand(asker.controller)).iter().filter(|&&c| c != asker.source).count();
            return fed().hand_covers(have, together.iter().map(|p| p.n as usize).sum());
        }
        if !part.rule.does.from.meets(Zones::GRAVEYARD) {
            return false;
        }
        // The cards a discard puts there may pay one that takes so many cards (`Does::counts`), whatever they are; as may those a
        // mana ability's cost could. Not one whose number is a total the cards add up to (collect evidence's mana value).
        let need: usize = together.iter().map(|p| p.n as usize).sum();
        if part.rule.does.counts && part.rule.does.moves(Zones::GRAVEYARD, Zones::EXILE) {
            let one = |p: &PayPart| Payment::of(*asker, None, p, &[]).given_by(giver_of(asker));
            let mut have: Vec<ObjectId> = together.iter().flat_map(|p| { let t = bans::takes(cx, paid, &one(p), p.rule); t.rule.among.unwrap_or(t.from) }).collect();
            have.sort_unstable();
            have.dedup();
            if have.len() + discarded() >= need {
                return true;
            }
        }
        if !fed().graveyard_may_grow() {
            return false;
        }
        // Judged on one copy of the position with the cards there that the costs of this board's mana abilities could put there
        // besides, in whatever order they are activated: no board after an activation is made. An ability whose effect is not
        // worked out, and cards there only once a permanent's leaving gives more, leave it to the payment.
        let (here, graveyard, hand) = mana_feed_here(cx, asker.controller);
        if fed().opaque || fed() != counted_feed(&here, &[(&graveyard, &hand)]) {
            return true;
        }
        let mut copy = crate::advice::advice_game(cx.g);
        let zone = Zone::graveyard(asker.controller);
        for card in graveyard.iter().flat_map(|&(id, _)| cards_of(cx, asker.controller, id)) {
            let id = copy.state.push_obj(cantrip_state::Obj::new(card, asker.controller, zone));
            copy.state.zone_push(zone, id);
        }
        payable(&Cx { g: &mut copy, frame: cx.frame, cursor: cx.cursor, mana_source: cx.mana_source, entering: cx.entering,
            lineage: Vec::new(), damage: None, asked_at: cx.asked_at, doer: cx.doer, producing: None, reached: None })
    })
}

/// Whether two parts take their objects apart from each other's, to be judged together (`parts_payable`): two of one rule and
/// kind, or two that take objects of the same zones away that their payer chooses or the core takes at random ("discard a
/// card" and "discard a card at random"). Not one that takes every object it may ("discard your hand"): it takes what the
/// others leave, paid after them.
fn alike(a: &PayPart, b: &PayPart) -> bool {
    let pooled = |p: &PayPart| {
        let does = &p.rule.does;
        (does.act == Act::Remove && matches!(does.what, What::Chosen | What::Random) && !does.chooses_permanents()).then_some(does.from)
    };
    match (pooled(a), pooled(b)) {
        (Some(x), Some(y)) => x == y,
        (None, None) => std::ptr::eq(a.rule, b.rule) && a.kind == b.kind,
        _ => false,
    }
}

/// Whether parts that take their objects apart (`alike`), `each` with its rule, number and kind, could all be paid as the board
/// stands for a cost paid for `paid`: each alone, and, for those that keep their objects from the others, what they need between
/// them - each object paying one of them (CR 118.3), matched to them where each takes a number of objects it names; neither with
/// what the rules forbid it to take (`bans`).
fn payable_between(cx: &Cx, asker: &Asker, paid: Option<CostFor>, each: &[PayPart]) -> bool {
    let one = |part: &PayPart| Payment::of(*asker, None, part, &[]).given_by(giver_of(asker));
    if !each.iter().all(|p| bans::payable(cx, paid, &one(p), p.rule)) {
        return false;
    }
    if each.len() == 1 || !matches!(each[0].rule.does.act, Act::Tap | Act::Remove) {
        return true;
    }
    let takes: Vec<Take> = each.iter().map(|p| bans::takes(cx, paid, &one(p), p.rule)).collect();
    // Each a number of the objects it may take: one slot for each, matched to the objects (`slots_filled`).
    if takes.iter().all(|t| t.rule.goal.is_none() && matches!(t.rule.count, Count::Exactly(_))) {
        let slots: Vec<&[ObjectId]> = takes.iter().flat_map(|t| {
            let Count::Exactly(n) = t.rule.count else { unreachable!() };
            std::iter::repeat_n(t.rule.among.as_deref().unwrap_or(&t.from), n as usize)
        }).collect();
        return slots_filled(&slots);
    }
    let (mut least, mut count, mut worth, mut from) = (0u64, 0usize, 0u64, Vec::new());
    for take in takes {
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

/// Whether each of `slots` can be given an object of its own among those it lists, no object given to two (CR 118.3): a
/// matching of the slots into the objects, found by augmenting paths.
pub(super) fn slots_filled(slots: &[&[ObjectId]]) -> bool {
    fn augment(slot: usize, slots: &[&[ObjectId]], taken_by: &mut Vec<(ObjectId, usize)>, seen: &mut Vec<ObjectId>) -> bool {
        for &object in slots[slot] {
            if seen.contains(&object) {
                continue;
            }
            seen.push(object);
            let holder = taken_by.iter().position(|&(o, _)| o == object);
            if holder.is_none_or(|at| augment(taken_by[at].1, slots, taken_by, seen)) {
                match taken_by.iter().position(|&(o, _)| o == object) {
                    Some(at) => taken_by[at].1 = slot,
                    None => taken_by.push((object, slot)),
                }
                return true;
            }
        }
        false
    }
    let mut taken_by = Vec::new();
    (0..slots.len()).all(|slot| augment(slot, slots, &mut taken_by, &mut Vec::new()))
}

/// The permanent that gave the ability `asker` asks as, where one did (CR 201.5a, `AbilityAcquisition::granter`): what a part
/// given it takes (`Payment::giver`).
fn giver_of(asker: &Asker) -> Option<ObjectId> {
    asker.instance.map(|i| i.acquisition.granter).filter(|&g| g != ObjectId::NONE)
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
        if def.cost.taps() && !cx.s().obj(source).tapped {
            out.push(source);
        }
        if def.cost.parts.chooses_permanents_to(Act::Tap) {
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

    /// Whether `have` cards in the hand and what the mana abilities could add could come to `need`.
    fn hand_covers(&self, have: usize, need: usize) -> bool {
        self.opaque || self.hand > 0 && have + self.hand as usize >= need
    }
}

/// What the mana abilities `player` could activate while paying a cost could feed it (`ManaFeed`): each card a cost of theirs
/// could put into `player`'s graveyard or hand counted once - the cards a permanent they control that one sacrifices or
/// returns represents (`cards_represented`), and every card in their hand where one discards.
///
/// Where one of them could take a permanent whose leaving gives something back (`unsure::may_free_while_paying`: the Lotus Petal
/// a Pinnacle Starcage sacrificed for mana had exiled, The Great Henge's life), what they could feed it by then is not worked
/// out: it may be anything (`opaque`). No board after them is made.
pub(crate) fn mana_feed(cx: &Cx, player: PlayerId) -> ManaFeed {
    let (feed, graveyard, hand) = mana_feed_here(cx, player);
    let mut most = counted_feed(&feed, &[(&graveyard, &hand)]);
    if feed.leaves && unsure::may_free_while_paying(cx, player) {
        most.opaque = true;
    }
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
        feed.opaque |= def.mana.is_some() || cost.parts.taking_from(Zones::HAND).any(|p| p.rule.does.what == What::Random);
        feed.leaves |= activation_takes_a_permanent(def);
        if cost.life() > 0 {
            // One limited by nothing but life can be activated as often as its controller can pay it (CR 605.3a).
            let repeatable = !cost.taps() && !cost.sacrifices_self() && !cost.parts.chooses_permanents() && cost.removes_counters().is_none();
            feed.life = if repeatable || feed.life == u32::MAX { u32::MAX } else { feed.life + cost.life() };
        }
        if cost.sacrifices_self() && cx.s().obj(source).zone.is(ZoneKind::Battlefield) {
            graveyard.push(source);
        }
        if cost.returns_self() && cx.s().obj(source).zone.is(ZoneKind::Battlefield) {
            hand.push(source);
        }
        // The permanents its cost may take: its option's candidates (`mana_ability_options_as`), or for tapped ones, chosen
        // once its own mana is paid, any it controls.
        // Where it has more than one such part, its option names the first's alone: any it controls.
        let several = permanent_parts(cost).nth(1).is_some();
        let takes = |p: &PayPart| -> Vec<ObjectId> {
            if p.rule.does.tapped || several { owned_permanents().collect() } else { o.target_candidates.iter().filter_map(|t| t.object()).collect() }
        };
        for p in permanent_parts(cost) {
            if p.rule.does.sacrifices() {
                graveyard.extend(takes(&p));
            } else if p.rule.does.act == Act::Remove && p.rule.does.to == Zones::HAND {
                hand.extend(takes(&p));
            }
        }
        if cost.parts.discards_hand() || cost.parts.discards() > 0 {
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
/// and offering's included; not those it only taps), a permanent beheld and exiled or one of craft's materials (a part that
/// takes it from there).
pub(crate) fn takes_a_permanent(cost: &Cost) -> bool {
    cost.parts.iter().any(|p| p.rule.does.act == Act::Remove && p.rule.does.from.meets(Zones::BATTLEFIELD))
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
    !sources.is_empty() && cost_additions_as(cx, sources, q, player, costed).into_iter().any(|(_, cost)| takes_a_permanent(&cost))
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
            && (def.cost.parts.has_x()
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

/// Whether `player` controls permanents enough to pay each additional cost of permanents static abilities would apply to
/// `costed` (advice, CR 118.8, 601.2h), paid for `paid`, as `cost_additions_as` reads them, now or once the mana abilities the
/// payment begins with have been activated (CR 601.2g), where it begins with any (`made`: not of a mana ability
/// with no mana in its cost, nor of one looked at for what it could make): an action that could not is not offered. One that
/// passes is judged again as it is paid.
pub(crate) fn imposed_payable(cx: &Cx, sources: &[ObjectId], q: &dyn Query, player: PlayerId, costed: Costed, paid: Option<CostFor>, made: bool) -> bool {
    let added = cost_additions_as(cx, sources, q, player, costed);
    let pays = |cx: &Cx| added.iter().all(|(by, cost)| {
        // What may pay it is the static ability's filter's to say, in its own text.
        let _others = cx.others_text();
        let asker = Asker { instance: None, source: *by, controller: player, by: None, spell: false };
        permanent_parts(cost).all(|p| cx.permanents_of(player).into_iter().filter(|&id| pays_permanents(cx, cost.taps(), &p, &asker, id, paid)).count() >= p.n as usize)
    });
    if added.is_empty() || pays(cx) {
        return true;
    }
    if !made {
        return false;
    }
    // No board after them is made: where they could change what the cost hangs on, the payment is left to judge it.
    unsure::may_change_by_then(cx, player)
}

/// Whether two independent parts of one cost could both be paid (CR 601.2h, 118.3): what they ask together
/// (`add_extra_totals`: the cards, life and the like they take between them, a discard of one feeding a graveyard exile of
/// the other), and their permanents by distinct objects, each by its own filter.
pub(super) fn can_pay_both(cx: &Cx, asker: &Asker, a: &Cost, b: &Cost, judged: Judged, paid: Option<CostFor>) -> bool {
    // Two that can't be held as one total can't be paid (`add_extra_totals`).
    let Some(total) = add_extra_totals(*a, *b) else { return false };
    can_pay_other_as(cx, asker, &total, judged, paid)
        && permanent_costs_payable(cx, asker, &[a, b], judged, paid)
        // Together on one board there could be once the mana is made, where not as things stand.
        || payable_by_then(cx, asker, &[a, b], judged, paid, true)
}

/// Whether an activation's own cost and the way of paying it chosen beside it could both be paid.
pub(crate) fn can_pay_activation_parts(cx: &Cx, asker: &Asker, base: &Cost, chosen: &Cost, paid: Option<CostFor>) -> bool {
    can_pay_both(cx, asker, base, chosen, Judged::Activation, paid)
}

/// Whether a mana ability's cost `cost` (its own, as changed) could be paid by `player`: with some way of paying it where it
/// names a choice (`ActivatedDef::cost_choice`, CR 602.2b, 605.3a), which `activate_mana_as` asks.
pub(crate) fn mana_ability_payable(cx: &Cx, asker: &Asker, def: &ActivatedDef, cost: &Cost, judged: Judged) -> bool {
    let paid = Some(CostFor::ManaAbility);
    if def.cost_choice.is_empty() {
        return can_pay_other_as(cx, asker, cost, judged, paid);
    }
    def.cost_choice.iter().any(|way| can_pay_both(cx, asker, cost, &way.cost, judged, paid))
}

/// The largest X a source-counter payment can take (CR 118.3), shared by Tetravus's resolving payment and the
/// storage lands' activations. Fixed removals consume their counters first; repeated variable parts share X.
/// A departed incarnation or phased-out source supplies no counters. No mana-X picker limit applies to this count.
/// `None` when the fixed removals alone take more counters than the source has: no X at all is payable (CR 118.3).
pub(crate) fn source_counter_x_limit(cx: &Cx, source: ObjectId, kind: CounterKind, cost: &Cost) -> Option<u32> {
    let obj = cx.s().obj(source);
    // A count of counters is never below none (`Obj::remove_counters` stops there; the put path adds no negative count).
    let available = if live(cx.s(), source) && !obj.zone.is(ZoneKind::PhasedOut) { obj.counters(kind) as u32 } else { 0 };
    let (fixed, copies) = cost.parts.iter().fold((0u32, 0u32), |(fixed, copies), p| {
        if p.x_counters() == Some(kind) {
            (fixed, copies + 1)
        } else if p.kind == Some(kind) && !p.x && !p.rule.does.loyalty && p.rule.does.is(pay::What::Source, pay::Act::RemoveCounters, pay::Zones::NONE) {
            (fixed + p.n, copies)
        } else {
            (fixed, copies)
        }
    });
    if fixed > available {
        return None;
    }
    // A cost made of parts whose removal of X is only the whole's still removes X once.
    let copies = if copies == 0 { 1 } else { copies };
    Some((available - fixed) / copies)
}

/// `source_counter_x_limit` for a cost with a part that removes X counters from its source (`Cost::removes_x_counters`,
/// `pay::source::REMOVE_X_COUNTERS`); `None` for any other cost.
pub(crate) fn source_counter_x_cost(cx: &Cx, source: ObjectId, cost: &Cost) -> Option<Option<u32>> {
    let kind = cost.removes_x_counters()?;
    Some(source_counter_x_limit(cx, source, kind, cost))
}

/// Whether `id` may pay `part` of a cost that has {T} where `taps`, a part that takes permanents chosen (`Does::chooses_permanents`), as the board stands
/// (CR 601.2h): it is what the part says (`Payment::passes`: its filter, asked as `asker`, and not the object it excepts); it is
/// tapped where the part takes tapped permanents ("return a tapped creature you control", CR 702.188a), and not the source
/// where the part taps permanents and the cost has {T} ("{T}, Tap an untapped creature you control": the {T} part taps it, and
/// one permanent can't be tapped to pay both, CR 118.3, 602.2b). Where it takes tapped permanents and the cost has {T}, the
/// source is one: the parts of a cost are paid in any order (CR 601.2h by way of 602.2b), so {T} may tap it first ("{T}, Return
/// a tapped creature you control" may return itself). And the rules let the payer take it for the cost (`bans`: a sacrifice a
/// ban reaches, a beaming up Marooned forbids), the cost paid for `paid`. Whether it is untapped, for a part that taps, is
/// asked apart: the mana abilities activated first may tap it (CR 601.2g).
pub(crate) fn pays_permanents(cx: &Cx, taps: bool, part: &pay::PayPart, asker: &Asker, id: ObjectId, paid: Option<CostFor>) -> bool {
    let by_tap = taps && id == asker.source;
    (!part.rule.does.tapped || cx.s().obj(id).tapped || by_tap) && permanent_allowed(cx, taps, part, asker, id, paid)
}

/// `pays_permanents`, whether `id` is tapped apart: for a part that takes tapped permanents, one a mana ability activated first
/// may tap (CR 601.2g).
pub(crate) fn permanent_allowed(cx: &Cx, taps: bool, part: &pay::PayPart, asker: &Asker, id: ObjectId, paid: Option<CostFor>) -> bool {
    let paying = pay::Payment::of(*asker, None, part, &[]);
    !(part.rule.does.act == pay::Act::Tap && taps && id == asker.source)
        && paying.passes(cx, id)
        && bans::may_take_for(cx, paid, &paying, part.rule, id)
}

/// Whether `eligible` hold `p.n` permanents `p.together`, the part's rule of the group, allows to be chosen together (CR
/// 601.2h): exact, as a target slot's rule is (`select::first_targets`). A part with no rule asks nothing of the group.
pub(crate) fn group_allows(cx: &Cx, source: ObjectId, player: PlayerId, p: &pay::PayPart, eligible: &[ObjectId]) -> bool {
    let candidates: Vec<Target> = eligible.iter().copied().map(Target::Object).collect();
    p.together.is_none() || select::first_targets(cx, p.together, player, source, &candidates, p.n as usize).is_some()
}

/// The parts of `cost` that take permanents chosen (`Does::chooses_permanents`), each with its place among them.
pub(crate) fn permanent_parts(cost: &Cost) -> impl Iterator<Item = pay::PayPart> + '_ {
    cost.parts.iter().filter(|p| p.rule.does.chooses_permanents())
}

/// The permanents `player` controls that could pay the one part of `cost` that takes permanents, a cost to attack imposed by
/// `source` (CR 508.1h): those the combat payment's own step would let them choose (`pay_scheduled_costs`), as it asks them -
/// the payer's permanents, by the rule's filter read from its source and linked text.
pub(crate) fn sacrifice_candidates(cx: &Cx, player: PlayerId, source: ObjectId, by: Option<Linked>, cost: &Cost) -> Vec<ObjectId> {
    let Some(part) = cost.parts.chosen_permanents() else { return Vec::new() };
    let asker = Asker { instance: None, source, controller: player, by, spell: false };
    cx.s().battlefield().iter().copied()
        .filter(|&id| live(cx.s(), id) && cx.s().obj(id).controller == player && pays_permanents(cx, cost.taps(), &part, &asker, id, None))
        .collect()
}

/// Whether the permanent that gave an ability can pay its "Sacrifice [the card that gives this ability]", "Exile [it]" or
/// "Tap [it]" cost (CR 201.5a): still the permanent it was, on the battlefield (CR 400.7); for a
/// sacrifice the payer's (CR 701.21a). An exile has no such limit, nor a tap here: that the giver is untapped is asked
/// by the payment itself (`pay::given::TAP_GIVER`), once the mana is paid, since tapping the giver for that mana
/// leaves it unable to pay (CR 601.2g-h by way of 602.2b, 701.26a). Asked as the ability is activated.
pub(crate) fn granter_pays(cx: &Cx, cost: &Cost, player: PlayerId, granter: ObjectId) -> bool {
    live(cx.s(), granter) && cx.s().obj(granter).zone.is(ZoneKind::Battlefield)
        && (!cost.parts.any(pay::What::Giver, pay::Act::Remove, pay::Zones::GRAVEYARD) || cx.s().obj(granter).controller == player)
}

/// Whether `player` can still pay this much energy (CR 107.14) and life (CR 119.4) once the mana of the cost is paid: the
/// mana abilities activated while paying it (CR 601.2g) may have spent energy or life the rest of the cost needs. `paid` is
/// what the cost is paid for (`payable_life_for`).
pub(crate) fn rest_payable(cx: &Cx, player: PlayerId, energy: u32, life: u32, paid: Option<CostFor>) -> bool {
    cx.s().player(player).energy() >= energy && can_pay_life_for(cx, player, life, paid)
}

/// The most X a part whose X measures what it takes (`PayPart::measures_x`) could be paid at as the board stands (`PayRule::most`,
/// of what it may take whatever X is: its `takes` less what the rules forbid, `bans::takes`), or `None` where no X could pay it.
pub(crate) fn measured_most_now(cx: &Cx, paid: Option<CostFor>, paying: &pay::Payment, rule: &pay::PayRule) -> Option<u32> {
    let most = rule.most?;
    let take = bans::takes(cx, paid, paying, rule);
    most(cx, paying, take.rule.among.as_deref().unwrap_or(&take.from))
}

/// The most X a part whose X measures what it takes may be announced as (CR 107.3a, 601.2b by way of 602.2b): what it could take
/// now measures (`measured_most_now`), 0 where nothing could pay it (any X is then an announcement taken back, CR 734.1). X is
/// announced before the mana abilities of CR 601.2g are activated and what pays it is chosen after them (CR 601.2h), so where the
/// total may include mana (`payment`: the activation cost has some, or a cost change may add it, CR 601.2f) it is more by what
/// they could bring: of permanents, what there could be by then (`most_by_then`: as many as there could be for a count, any
/// mana value for a measure of them, which those abilities may change); of the cards of a graveyard a count takes, those they
/// could put there (`ManaFeed::graveyard`: Lotus Petal sacrificed for mana is an artifact card Winter, Cursed Rider's cost may
/// exile), any card of the payer's outside their library where one may do anything. A count of cards, which every seat may
/// know; an upper bound, the payment refusing an X the cards then there can't pay. Cards in a hand are read as they stand: no
/// mana ability activated then returns one (Grinning Ignus's only as a sorcery).
pub(crate) fn measured_most(cx: &Cx, paid: Option<CostFor>, paying: &pay::Payment, part: &pay::PayPart, payment: bool) -> u32 {
    let now = measured_most_now(cx, paid, paying, part.rule).unwrap_or(0);
    if !payment {
        return now;
    }
    let does = part.rule.does;
    let player = paying.payer();
    if does.from.meets(pay::Zones::BATTLEFIELD) {
        return most_by_then(cx, player, now, if does.counts { permanents_at_most(cx) } else { i32::MAX as u32 });
    }
    if does.counts && does.from == pay::Zones::GRAVEYARD {
        let feed = mana_feed(cx, player);
        // An ability whose effect may do anything may put there any card of its controller's outside their library (which a
        // mana ability never moves a card from, CR 605.1a) and graveyard.
        return now + if feed.opaque { graveyard_reach(cx, player) } else { feed.graveyard };
    }
    now
}

/// The most X a spell may be announced with where parts of `cost`, its additional costs, have an X that measures what they take
/// (CR 107.3a, 601.2b): the least of what each could take once the mana abilities have had their chance (`measured_most`).
pub(crate) fn spell_measured_most(cx: &Cx, spell: ObjectId, player: PlayerId, parts: impl IntoIterator<Item = pay::PayPart>) -> u32 {
    let asker = Asker::spell(spell, player);
    parts.into_iter().filter(|p| p.measures_x())
        .map(|part| measured_most(cx, Some(CostFor::Spell), &pay::Payment::of(asker, None, &part, &[]), &part, true))
        .min()
        .unwrap_or(0)
}

/// How many cards `player` owns outside their library and graveyard (`cards_represented`): what a mana ability whose effect
/// may do anything (`ManaFeed::opaque`) could put into that graveyard.
fn graveyard_reach(cx: &Cx, player: PlayerId) -> u32 {
    let zones = [Zone::hand(player), Zone::exile(player), Zone::BATTLEFIELD, Zone::PHASED_OUT, Zone::STACK, Zone::COMMAND];
    zones.iter().flat_map(|&zone| cx.s().zone(zone).iter().copied()).map(|id| cards_represented(cx, player, id)).sum()
}
