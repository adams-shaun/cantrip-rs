//! What the rules let a payment take, judged once, by the core, from what a part does (CR 101.2, 118.3, 118.12a, 701.21a): a
//! part never asks it. A part says what it may take (`PayRule::takes`) and what paying it does (`PayRule::does`); what a ban
//! forbids of that is taken away here, for every part alike, whether a mechanic shares it or a card writes it, and for every
//! asker of it - the question, the check of its answer (which reads the question's cards), the payment and the offer.
//!
//! - A part that takes a permanent from the battlefield to a graveyard sacrifices it (CR 701.21a): only one its payer controls,
//!   not one that can't be sacrificed (Hithlain Rope), not to cast a spell or activate an ability while a static ability
//!   forbids that sacrifice for it (`CardDef::cost_bans`: Yasharn, Implacable Earth), and not for a cost a resolving spell or
//!   ability has its payer pay while that spell or ability can't cause them to sacrifice (CR 118.12a; Sigarda, Host of
//!   Herons; Tamiyo, Collector of Tales's ruling).
//! - A part that takes a card from a hand to a graveyard discards it (CR 701.9a): not for a cost a resolving spell or ability
//!   has its payer pay while that can't cause them to discard.
//! - A part that puts counters on what it takes can't take what counters of its kind can't be put on (CR 101.2, 118.3; Solemnity's
//!   ruling: a loyalty ability's plus, "put a page counter on this artifact"), but where it puts none.
//! - A part that taps its source is the {T} symbol (`Does::taps_source`): a creature that hasn't been under its controller's
//!   control continuously since their most recent turn began can't pay it, unless it has haste or a static ability lets its
//!   abilities be activated as though it had (CR 302.6).
//! - A part a ban on costs reads as a keyword's act (`PayRule::banned_as`: beam me up's return) can't take what a static ability
//!   forbids that act for a cost to cast or activate (Marooned's "can't be beamed up", CR 101.2).
//! - Life paid to cast a spell or activate an ability (CR 119.4) is judged by `may_pay_life`, which every reader of a ban on
//!   life asks; a part that draws on life asks it too as it comes (`Does::draws`, docs/payment-design.md, stage 4c).
//!
//! `paid` is what the cost is paid for (`PaymentScope::paid_for`): a spell, an ability, a mana ability, or `None` for a cost paid
//! as something resolves, a special action's (CR 116.2) or a cost to attack or block, which the bans on costs leave alone.

use cantrip_api::*;
use cantrip_api::pay::{Act, Draws, PayRule, Payment, Take, Zones};

use crate::{static_rules, Cx};

/// What `rule` may take for `paying` now (`PayRule::takes`), but what the rules forbid it to take (`may_take`), the total each
/// object is worth to its goal kept beside it.
pub(crate) fn takes(cx: &Cx, paid: Option<CostFor>, paying: &Payment, rule: &PayRule) -> Take {
    let mut take = (rule.takes)(cx, paying);
    if !judged(rule) {
        return take;
    }
    // Most often every one may be taken, and nothing is kept aside to say so.
    let Some(first) = take.from.iter().position(|&id| !may_take(cx, paid, paying, rule, id)) else {
        return take;
    };
    let keep: Vec<bool> = take.from.iter().enumerate()
        .map(|(at, &id)| at < first || at > first && may_take(cx, paid, paying, rule, id)).collect();
    let mut at = 0;
    take.from.retain(|_| { at += 1; keep[at - 1] });
    if let Some(goal) = &mut take.rule.goal {
        let mut at = 0;
        goal.worth.retain(|_| { at += 1; keep[at - 1] });
    }
    if let Some(among) = &mut take.rule.among {
        among.retain(|id| take.from.contains(id));
    }
    for slot in &mut take.slots {
        slot.from.retain(|id| take.from.contains(id));
    }
    take
}

/// Whether `rule`'s part can be paid for `paying` as the board stands (CR 118.3, 601.2h): it is `able`, and what it may take
/// (`takes`, the bans' leave of it) can meet its rule, each object it names one by one a different one (`Take::slots`).
///
/// A part that draws on life or energy (`Does::draws`) takes no object: it is payable where its payer has that much as it is paid
/// - life only where nothing forbids paying it for what the cost is paid for (CR 119.4, 119.8, `may_pay_life`), 0 always (CR
/// 119.4b) - each part as it comes, after the others paid before it (CR 601.2h).
pub(crate) fn payable(cx: &Cx, paid: Option<CostFor>, paying: &Payment, rule: &PayRule) -> bool {
    match rule.does.draws {
        Some(Draws::Life) if !crate::pay::parts::can_pay_life_for(cx, paying.payer(), paying.n, paid) => return false,
        Some(Draws::Energy) if cx.s().player(paying.payer()).energy() < paying.n => return false,
        _ => {}
    }
    (rule.able)(cx, paying) && {
        let take = takes(cx, paid, paying, rule);
        cantrip_api::select::reachable(cx, &take.rule, paying.payer(), paying.asker.source, &take.from)
            && super::offer::slots_filled(&take.slots.iter().map(|s| s.from.as_slice()).collect::<Vec<_>>())
    }
}

/// Whether a part could be forbidden something it takes: it takes from the battlefield or a hand to a graveyard, puts counters, is
/// {T}, or a ban on costs reads it as a keyword's act (`PayRule::banned_as`).
fn judged(rule: &PayRule) -> bool {
    let does = &rule.does;
    does.act == Act::Remove && does.to == Zones::GRAVEYARD && does.from.meets(Zones::BATTLEFIELD.and(Zones::HAND))
        || does.act == Act::PutCounters
        || does.taps_source()
        || rule.banned_as.is_some()
}

/// Whether the payer of `paying` may take `id` for `rule`'s part, of a cost paid for `paid`, as `takes` judges each one it lists.
pub(crate) fn may_take_for(cx: &Cx, paid: Option<CostFor>, paying: &Payment, rule: &PayRule, id: ObjectId) -> bool {
    may_take(cx, paid, paying, rule, id)
}

/// Whether the payer of `paying` may take `id` for `rule`'s part, of a cost paid for `paid`: a sacrifice, a discard, counters put,
/// a {T} or a keyword's act that the rules allow (the module's words). Anything else a part does no ban reaches.
fn may_take(cx: &Cx, paid: Option<CostFor>, paying: &Payment, rule: &PayRule, id: ObjectId) -> bool {
    if !judged(rule) {
        return true;
    }
    // A keyword's act a static ability forbids by name (Marooned's "can't be beamed up"), for a cost paid to cast or activate.
    if let Some(as_paid) = rule.banned_as
        && paid.is_some_and(|f| banned(cx, paying.payer(), f, as_paid(id)))
    {
        return false;
    }
    let does = &rule.does;
    if !(does.act == Act::Remove && does.to == Zones::GRAVEYARD && does.from.meets(Zones::BATTLEFIELD.and(Zones::HAND))
        || does.act == Act::PutCounters
        || does.taps_source())
    {
        return true;
    }
    if does.act == Act::PutCounters {
        return paying.n == 0
            || paying.kind().is_none_or(|kind| !static_rules::counters_banned(cx, cx.cards(), id, cx.s().obj(id).controller, kind));
    }
    let payer = paying.payer();
    if does.taps_source() {
        return !crate::layers::summoning_sick(cx.cards(), cx.s(), &cx.g.log, id) || static_rules::activates_as_though_haste(cx, payer, id);
    }
    match cx.s().obj(id).zone.kind() {
        ZoneKind::Battlefield => may_sacrifice_for(cx, payer, id, paid),
        ZoneKind::Hand => paid.is_some() || resolution_may_cause(cx, payer, CauseKind::Discard),
        _ => true,
    }
}

/// Whether `player` may sacrifice `id` to pay a cost paid for `paid` (CR 701.21a, 118.3): only a permanent they control ("a
/// player can't sacrifice ... a permanent they don't control"); not a permanent that can't be sacrificed at all (CR 101.2,
/// `static_rules::cant_be_sacrificed`: Hithlain Rope), whatever the cost is for; not to cast a spell or activate an ability
/// while a static ability says it can't be sacrificed for that (`CardDef::cost_bans`: Yasharn, Implacable Earth's nonland
/// permanents, Angel of Jubilation's creatures), which leave a cost paid for anything else (`None`) alone; and, for a cost a
/// resolving spell or ability has the player pay ("unless [they] sacrifice", "you may sacrifice ... If you do", CR 118.12),
/// not when that spell or ability can't cause them to sacrifice (CR 101.2, Tamiyo, Collector of Tales's ruling: "something
/// happens unless you sacrifice" can't be paid).
pub(crate) fn may_sacrifice_for(cx: &Cx, player: PlayerId, id: ObjectId, paid: Option<CostFor>) -> bool {
    cx.s().obj(id).controller == player
        && !static_rules::cant_be_sacrificed(cx, cx.cards(), id)
        && match paid {
            Some(f) => !banned(cx, player, f, CostPayment::Sacrifice(id)),
            None => resolution_may_cause(cx, player, CauseKind::Sacrifice),
        }
}

/// Whether `player` may pay life, any amount but 0, for a cost paid for `paid`, as far as the bans on costs go (CR 101.2,
/// 119.4b; `CardDef::cost_bans`: Yasharn, Implacable Earth; Karn's Sylex, for abilities that aren't mana abilities). A cost paid
/// for anything else (`None`: as something resolves, Yasharn's ruling "Other things may still cause players to pay life"; a
/// special action's) they leave alone.
pub(crate) fn may_pay_life(cx: &Cx, player: PlayerId, paid: Option<CostFor>) -> bool {
    paid.is_none_or(|f| !banned(cx, player, f, CostPayment::Life))
}

/// Whether a static ability forbids `player` to make `payment` for a cost paid for `paid_for` (`static_rules::cost_banned`).
pub(crate) fn banned(cx: &Cx, player: PlayerId, paid_for: CostFor, payment: CostPayment) -> bool {
    static_rules::cost_banned(cx, cx.cards(), player, paid_for, payment)
}

/// Whether the spell or ability resolving now, if any, may cause `player` to do `kind` (CR 101.2, `cantrip_api::may_cause`):
/// what a cost it has them pay may take (CR 118.12). Nothing is resolving for a special action's cost, which it leaves alone.
pub(crate) fn resolution_may_cause(cx: &Cx, player: PlayerId, kind: CauseKind) -> bool {
    cx.effect_controller().is_none_or(|by| cantrip_api::may_cause(cx, by, player, kind))
}
