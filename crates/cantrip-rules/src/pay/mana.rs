//! Paying the mana of a cost (CR 601.2g-h, 106.6): what each unit in the pool may pay and for what purpose, choosing between the
//! ways, and spending it, with what may pay besides mana (convoke, delve).

use cantrip_api::*;
use cantrip_state::{ManaPart, ManaTaken};

use crate::{Cx, ops, R, static_rules, Stop};
use crate::cast::announce::{
    announce_life_for, announce_symbol_life, announce_twobrids_for, SymbolLifePaid, x_mana_as_paid,
};
use crate::cast::as_cast::{AsFace, face_of};
use crate::mana::search::{Demand, Supply, transport_flow, transport_flow_as, transports};
use crate::pay::executor::PaymentScope;
use crate::pay::parts::{life_paid, rest_payable};
use crate::pay::window::mana_activation_window;
use crate::permissions::exile_casts_of;

/// What a cost paid for `purpose` is paid for, as a ban on paying life reads it (`CostFor`, `payable_life_for`): casting a
/// spell, activating a mana ability or another ability; `None` for anything else (a special action's cost, a cost to attack
/// or block, one paid as a spell or ability resolves).
fn paid_for_purpose(purpose: Paying, mana_ability: bool) -> Option<CostFor> {
    match purpose {
        Paying::Casting { .. } => Some(CostFor::Spell),
        Paying::Activating(..) if mana_ability => Some(CostFor::ManaAbility),
        Paying::Activating(..) => Some(CostFor::Ability),
        _ => None,
    }
}

// --- Paying ----------------------------------------------------------------------------------------------------------

/// What is still owed after spending one unit of `mana`: a colored symbol of its color first, else generic.
fn spend(owed: &mut ManaCost, mana: Mana) {
    if owed.symbols[mana as usize] > 0 {
        owed.symbols[mana as usize] -= 1;
    } else if let Some(pair) = owed.hybrid.find(|(a, b)| a == mana || b == mana) {
        owed.hybrid.remove(pair);
    } else {
        // X's part where the mana may pay it, else the rest (CR 107.3, 601.2h: "Spend only black mana on X").
        owed.spend_generic(mana);
    }
}

/// One unit of `mana` spent on `owed` as `any` lets it be spent (`AnyMana::spend`), counted in `on_x` where it paid X's part
/// of a cost whose X only some mana may pay (CR 107.3, 601.2h) - by its own type, whatever it was spent as though it were
/// (CR 609.4b). X's part is what is left of it once what has paid generic mana instead of mana (`generic_paid`: delve,
/// improvise, waterbend) and the creatures tapped for convoke have paid theirs (`convoked`), which take X's part first.
fn spend_noting_x(any: AnyMana, on_any: AnyMana, on: &mut ManaCost, owed: &mut ManaCost, mana: Mana, generic_paid: u32, convoking: &[ColorSet], on_x: &mut [u32; 6]) {
    if owed.x_mana.is_any() {
        return spend_on(any, on_any, on, owed, mana);
    }
    let x_left = |owed: &ManaCost| {
        let mut cost = *owed;
        cost.generic -= generic_paid.min(cost.generic);
        convoked(&cost, convoking).x_part()
    };
    let before = x_left(owed);
    spend_on(any, on_any, on, owed, mana);
    if x_left(owed) < before {
        on_x[mana as usize] += 1;
    }
}

/// The mana of each type that pays X's part of `due` (CR 107.3, 601.2h) where the pool pays it one way: the one shape X's
/// part could be paid in (`ManaCost::x_shapes`) that `pays`, nothing where `due` has no such part. `None` where more than
/// one shape could be paid: which mana pays X is then the payer's choice, made as they spend the mana unit by unit.
fn x_paid_one_way(due: &ManaCost, pays: impl Fn(&ManaCost) -> bool) -> Option<[u32; 6]> {
    if due.x_part() == 0 {
        return Some([0; 6]);
    }
    let mut one = None;
    for shape in due.x_shapes() {
        if !pays(&shape) {
            continue;
        }
        if one.is_some() {
            return None;
        }
        one = Some(std::array::from_fn(|m| shape.symbols[m] - due.symbols[m]));
    }
    one
}

/// `spend`, where a unit may also pay a symbol of another type (`any`, CR 609.4b): its own symbol first, then another it may
/// pay, the generic mana last, which leaves what pays only generic mana (delve, improvise) the most to pay.
fn spend_as(any: AnyMana, owed: &mut ManaCost, mana: Mana) {
    let own = owed.symbols[mana as usize] > 0 || owed.hybrid.find(|(a, b)| a == mana || b == mana).is_some();
    if any == AnyMana::No || own {
        return spend(owed, mana);
    }
    // Mana as though of any color pays no {C}, which no color stands for.
    let types = if any == AnyMana::Type { 6 } else { 5 };
    if let Some(i) = (0..types).find(|&i| owed.symbols[i] > 0) {
        owed.symbols[i] -= 1;
    } else if let Some(pair) = owed.hybrid.find(|_| true) {
        owed.hybrid.remove(pair);
    } else if !owed.spend_x_as_any(mana) {
        // X's part as though it were mana that may pay it (CR 609.4b), else the rest.
        owed.spend_generic(mana);
    }
}

/// Whether `player` has an effect giving them a rule for paying one spell's mana cost
/// (`EffectKind::ManaCostRuleForOneSpell`, CR 609.4b, 611.2a): only then does a cast keep the mana cost's share of its total
/// apart as it is paid. Looked for only where a spell is cast or its castability judged.
pub(crate) fn has_mana_cost_spend_rules(s: &cantrip_state::GameState, player: PlayerId) -> bool {
    !s.effects.is_empty() && s.effects.iter().any(|e| matches!(e.kind, EffectKind::ManaCostRuleForOneSpell { .. }) && e.controller == player)
}

/// What each of `player`'s rules for paying one spell's mana cost lets be spent on the mana cost of `spell` (CR 609.4b): the
/// position of its effect, and what it lets (`AnyMana`). The rule is asked as the effect's source and controller (`Asker`),
/// of the spell `q` reads - on the stack as it is cast, or the card as the spell it would be as its castability is judged
/// (`AsFace`).
fn mana_cost_spend_answers(q: &dyn Query, cx: &Cx, player: PlayerId, spell: ObjectId) -> Vec<(usize, AnyMana)> {
    let spending = Spending { player, source: Some(spell), purpose: SpendingFor::Casting };
    cx.s()
        .effects
        .iter()
        .enumerate()
        .filter_map(|(at, e)| match e.kind {
            EffectKind::ManaCostRuleForOneSpell { card, index } if e.controller == player => {
                let asker = Asker { instance: None, source: e.source, controller: e.controller, by: None, spell: false };
                let lets = cx.card(card).mana_cost_spend_rules.get(usize::from(index)).map_or(AnyMana::No, |rule| (rule.lets)(q, &asker, &spending));
                (lets != AnyMana::No).then_some((at, lets))
            }
            _ => None,
        })
        .collect()
}

/// The widest of `mana_cost_spend_answers`.
pub(crate) fn mana_cost_spending(q: &dyn Query, cx: &Cx, player: PlayerId, spell: ObjectId) -> AnyMana {
    if !has_mana_cost_spend_rules(cx.s(), player) {
        return AnyMana::No;
    }
    mana_cost_spend_answers(q, cx, player, spell).into_iter().map(|(_, lets)| lets).max().unwrap_or(AnyMana::No)
}

/// Whether `on`, the mana cost's share of a total that such a rule lets other mana pay, has anything it may change: a symbol
/// a type of mana is asked for by - a Phyrexian one too, which is one mana of its color once it is announced as paid with
/// mana rather than 2 life (CR 107.4f, 601.2b; `on_announced` follows it) - or an {X} whose mana may be restricted.
pub(crate) fn any_type_part(on: &ManaCost) -> bool {
    on.symbols != [0; 6] || !on.hybrid.is_empty() || on.twobrid != [0; 5] || on.has_phyrexian() || on.x > 0
}

/// A face's mana cost `cost` as the share of a total such a rule reaches is judged by the advice (CR 609.4b): a Phyrexian
/// symbol is its color's once it is announced as mana (CR 107.4f, 601.2b), as the advice reads it (`phyrexian_with_life`);
/// every other symbol as it is. With what `player`'s rules let be spent on it, cast as `face` of `card`; none where no rule
/// does.
pub(crate) fn mana_cost_share_judged(cx: &Cx, player: PlayerId, card: ObjectId, face: &CardDef, cost: &ManaCost) -> (AnyMana, ManaCost) {
    if !has_mana_cost_spend_rules(cx.s(), player) {
        return (AnyMana::No, ManaCost::ZERO);
    }
    let lets = match face_of(cx, card, face) {
        Some(f) => mana_cost_spending(&AsFace { cx, spell: card, face: f }, cx, player, card),
        None => mana_cost_spending(cx, cx, player, card),
    };
    if lets == AnyMana::No {
        return (AnyMana::No, ManaCost::ZERO);
    }
    let mut on = *cost;
    for (i, n) in std::mem::take(&mut on.phyrexian).into_iter().enumerate() {
        on.symbols[Color::ALL[i].mana() as usize] += n;
    }
    // A hybrid Phyrexian symbol announced as mana is its two-color hybrid symbol.
    on.hybrid_phyrexian_as_mana();
    (lets, on)
}

/// The mana a payer is asked for: `owed` with every symbol `any` lets any mana pay, and every symbol of `on` (the spell's
/// mana cost's share) it still has that `on_any` lets other mana pay, paid as generic (CR 609.4b). The cost is not changed:
/// this is the payment's view of it.
pub(crate) fn as_paid_on(any: AnyMana, on_any: AnyMana, on: &ManaCost, owed: &ManaCost) -> ManaCost {
    if on_any != AnyMana::No && any_type_part(on) { any.view(&owed.paid_with_any_on(on, on_any == AnyMana::Type)) } else { any.view(owed) }
}

/// `spend_as`, where mana `on_any` says of may also pay the symbols of `on` that `owed` still has (the spell's mana cost's
/// share of the total, CR 609.4b), which `on` loses as they are paid. A unit pays a symbol `on` does not cover - one of its
/// own type, then one `any` lets it pay - before one `on` does, since other mana could pay those later; then `on`'s own of its
/// type, another of `on`'s, X's part, and the generic mana last, as `spend_as` does. Never worse for the payer: which symbol a
/// unit paid is no part of the payment (CR 609.4b), only what can still pay the rest.
fn spend_on(any: AnyMana, on_any: AnyMana, on: &mut ManaCost, owed: &mut ManaCost, mana: Mana) {
    if on_any == AnyMana::No || !any_type_part(on) {
        return spend_as(any, owed, mana);
    }
    let m = mana as usize;
    let count = |cost: &ManaCost, pair: (Mana, Mana)| cost.hybrid.count(pair);
    // How many of `owed`'s symbols of each kind are `on`'s that such mana pays: no more than it has of them, and no {C}
    // where mana as though it were of any color pays it (no color stands for colorless).
    let flex = |on: &ManaCost, owed: &ManaCost, i: usize| if i == Mana::C as usize && on_any != AnyMana::Type { 0 } else { on.symbols[i].min(owed.symbols[i]) };
    let rigid_pair = |on: &ManaCost, owed: &ManaCost, pair: (Mana, Mana)| count(owed, pair) > count(on, pair).min(count(owed, pair));
    let flex_pair = |on: &ManaCost, owed: &ManaCost, pair: (Mana, Mana)| count(on, pair).min(count(owed, pair)) > 0;
    let pairs: Vec<(Mana, Mana)> = owed.hybrid.kinds().map(|(pair, _)| pair).collect();
    let take_pair = |owed: &mut ManaCost, pair: (Mana, Mana)| {
        owed.hybrid.remove(pair);
    };
    let take_on_pair = |on: &mut ManaCost, pair: (Mana, Mana)| {
        on.hybrid.remove(pair);
    };
    let has = |(a, b): (Mana, Mana)| a == mana || b == mana;
    // A symbol `on` does not cover: of its own type, a hybrid one with a half of it, then one `any` lets it pay.
    if owed.symbols[m] > flex(on, owed, m) {
        owed.symbols[m] -= 1;
        return;
    }
    if let Some(&pair) = pairs.iter().find(|&&p| has(p) && rigid_pair(on, owed, p)) {
        return take_pair(owed, pair);
    }
    if any != AnyMana::No {
        // Mana as though of any color pays no {C}, which no color stands for.
        let types = if any == AnyMana::Type { 6 } else { 5 };
        if let Some(i) = (0..types).find(|&i| owed.symbols[i] > flex(on, owed, i)) {
            owed.symbols[i] -= 1;
            return;
        }
        if let Some(&pair) = pairs.iter().find(|&&p| rigid_pair(on, owed, p)) {
            return take_pair(owed, pair);
        }
    }
    // One of `on`'s: of its own type, a hybrid one with a half of it, then any other.
    if flex(on, owed, m) > 0 {
        owed.symbols[m] -= 1;
        on.symbols[m] -= 1;
        return;
    }
    if let Some(&pair) = pairs.iter().find(|&&p| has(p) && flex_pair(on, owed, p)) {
        take_pair(owed, pair);
        return take_on_pair(on, pair);
    }
    if let Some(i) = (0..6).find(|&i| flex(on, owed, i) > 0) {
        owed.symbols[i] -= 1;
        on.symbols[i] -= 1;
        return;
    }
    if let Some(&pair) = pairs.iter().find(|&&p| flex_pair(on, owed, p)) {
        take_pair(owed, pair);
        return take_on_pair(on, pair);
    }
    // X's part as though it were mana that may pay it (CR 609.4b) where it is the mana cost's or `any` lets it be, else the
    // rest.
    if (on.x > 0 || any != AnyMana::No) && owed.spend_x_as_any(mana) {
        return;
    }
    owed.spend_generic(mana);
}

/// Whether the mana a spell's payment spent (`paid`, of which `snow` came from snow sources), with the creatures that
/// convoked it (`convoking`, by their colors, CR 702.51a) and the generic mana paid other than with mana (`generic_paid`:
/// delve, improvise, waterbend), could have paid `total` with mana spent as though it were of another kind only as `any`
/// lets it on the whole total and `on_any` on the mana cost's share `on` (CR 609.4b). Which symbol each unit paid is no part
/// of the payment - "it doesn't change what mana was actually spent" - so a rule for one spell is used only by a spell that
/// needed it (`use_up_mana_cost_spend_rule`). A flow from the mana and the creatures to the symbols (`transports`): a creature
/// pays a symbol of one of its colors or generic mana (X's part too: what restricts X restricts mana, CR 107.3), mana a
/// symbol of its type, X's part where it may, or generic. `wider`: mana spent while a wider reading than `any` held (a
/// permission that left between units, CR 611.3a), or while it could be spent as though it were another type (Sunglasses of
/// Urza's), each unit of which stands for the types that reading let it, by its own type (any color, any type, red for white)
/// as well as its own - as it could when it was spent.
#[allow(clippy::too_many_arguments)]
fn paid_with(any: AnyMana, on_any: AnyMana, on: &ManaCost, total: &ManaCost, paid: &ManaPool, snow: &[u32; 6], wider: &[([u8; 6], ManaPool, [u32; 6])], convoking: &[ColorSet], generic_paid: u32) -> bool {
    /// The mark on a creature's supply: it pays generic mana and X's part whatever restricts X's mana.
    const CREATURE: u8 = 1 << 6;
    let mut cost = as_paid_on(any, on_any, on, total);
    // What paid generic mana other than with mana takes X's part first, as the payment takes it (`ManaCost::x_part`).
    cost.generic -= generic_paid.min(cost.generic);
    let mut supply: Vec<Supply> = Vec::new();
    for (stands_for, paid, snow) in std::iter::once(([0u8; 6], paid, snow)).chain(wider.iter().map(|(a, p, s)| (*a, p, s))) {
        for m in 0..6 {
            let plain = paid.0[m] - snow[m].min(paid.0[m]);
            supply.push(Supply { snow: false, stage: 0, types: 1 << m | stands_for[m], restriction: None, n: plain });
            supply.push(Supply { snow: true, stage: 0, types: 1 << m | stands_for[m], restriction: None, n: snow[m].min(paid.0[m]) });
        }
    }
    for &colors in convoking {
        let types = Color::ALL.iter().filter(|&&c| colors.has(c)).fold(CREATURE, |t, &c| t | 1 << c.mana() as u8);
        supply.push(Supply { snow: false, stage: 0, types, restriction: None, n: 1 });
    }
    supply.retain(|s| s.n > 0);
    let demand = |n: u32, types: u8, snow: bool| Demand { snow, stage: 1, types, payment: None, n };
    let mut base: Vec<Demand> = (0..6).map(|m| demand(cost.symbols[m], 1 << m, false)).collect();
    base.extend(cost.hybrid.kinds().map(|((a, b), n)| demand(n, (1 << a as usize) | (1 << b as usize), false)));
    base.push(demand(cost.plain_generic(), 0b0011_1111 | CREATURE, false));
    base.push(demand(cost.snow, 0b0011_1111, true));
    let part = cost.x_part();
    if part == 0 {
        base.retain(|d| d.n > 0);
        return transports(&supply, &base);
    }
    if !cost.x_mana.one_each {
        base.push(demand(part, cost.x_mana.types | CREATURE, false));
        base.retain(|d| d.n > 0);
        return transports(&supply, &base);
    }
    // One of each type at most (Emblazoned Golem): creatures pay some of it, and mana each set of as many types as is left.
    let types: Vec<u8> = (0..6u8).filter(|&m| cost.x_mana.types & (1 << m) != 0).collect();
    let creatures = count_u32(convoking.len());
    (0..=part.min(creatures)).any(|by_creatures| {
        let by_mana = part - by_creatures;
        (0u32..1 << types.len()).filter(|set| set.count_ones() == by_mana).any(|set| {
            let mut demands = base.clone();
            demands.push(demand(by_creatures, CREATURE, false));
            demands.extend(types.iter().enumerate().filter(|(i, _)| set & (1 << i) != 0).map(|(_, &m)| demand(1, 1 << m, false)));
            demands.retain(|d| d.n > 0);
            transports(&supply, &demands)
        })
    })
}

/// Uses up the rule for paying one spell's mana cost (`EffectKind::ManaCostRuleForOneSpell`, CR 611.2a: "for one spell this
/// turn") that the payment of `spell` just made needed: none where the mana it spent could have paid `total` without one
/// (`paid_with`); otherwise the one letting the least that could have. One spell uses one: two such effects are two spells.
/// `spent_under`: the mana spent while each reading of what other rules let be spent held (by `AnyMana`, with its snow);
/// `any`, the last, for a payment that spent none. `spent_as_though`: the mana spent while some type could be spent as though
/// it were another (`credit_reading`), with what each type of it stood for. Each unit could pay what it could as it was spent.
#[allow(clippy::too_many_arguments)]
fn use_up_mana_cost_spend_rule(cx: &mut Cx, player: PlayerId, spell: ObjectId, any: AnyMana, spent_under: &[(ManaPool, [u32; 6]); 3], spent_as_though: &[(AnyMana, [u8; 6], ManaPool, [u32; 6])], on: &ManaCost, total: &ManaCost, convoking: &[ColorSet], generic_paid: u32) {
    let judged: &Cx = cx;
    let mut answers = mana_cost_spend_answers(judged, judged, player, spell);
    // The narrowest reading any mana was spent under is the cost's view; what was spent under a wider one stands for more.
    let readings = [AnyMana::No, AnyMana::Color, AnyMana::Type];
    let base = readings
        .into_iter()
        .find(|&a| spent_under[a as usize].0 != ManaPool::default() || spent_as_though.iter().any(|&(under, ..)| under == a))
        .unwrap_or(any);
    let mut wider: Vec<([u8; 6], ManaPool, [u32; 6])> = readings
        .into_iter()
        .filter(|&a| a > base && spent_under[a as usize].0 != ManaPool::default())
        .map(|a| ([stands_for(a); 6], spent_under[a as usize].0, spent_under[a as usize].1))
        .collect();
    wider.extend(spent_as_though.iter().map(|&(_, stood, paid, snow)| (stood, paid, snow)));
    let (paid, snow) = &spent_under[base as usize];
    let pays = |lets: AnyMana| paid_with(base, lets, on, total, paid, snow, &wider, convoking, generic_paid);
    if pays(AnyMana::No) {
        return;
    }
    answers.sort_by_key(|a| a.1);
    let Some(&(at, _)) = answers.iter().find(|a| pays(a.1)) else { return };
    let keep: Vec<bool> = (0..cx.s().effects.len()).map(|i| i != at).collect();
    cx.st().effects_keep(&keep);
    // An effect that ends changes the game with no event (CR 603.8).
    cx.state_changed();
}

/// Whether a unit of `mana` pays anything still owed.
fn pays(owed: &ManaCost, mana: Mana) -> bool {
    owed.plain_generic() > 0
        || owed.x_part() > 0 && owed.x_mana.may_pay(mana)
        || owed.symbols[mana as usize] > 0
        || owed.hybrid.find(|(a, b)| a == mana || b == mana).is_some()
}

/// How the pool would pay `owed`: none (it cannot), exactly one way, or more than one.
pub(crate) enum Ways {
    None,
    One([u32; 6]),
    Many,
}

/// What of `owed` the pool does not cover, for the payer to make mana for: each colored symbol the pool has the color for
/// is covered, a hybrid or Phyrexian symbol by either of its colors, and the generic mana by what is left over. Advice for
/// the prompt, not a payment: the pool is spent once it covers the whole cost.
pub(super) fn uncovered(pool: &ManaPool, owed: &ManaCost) -> ManaCost {
    let mut left = pool.0;
    let mut out = *owed;
    for mana in Mana::ALL {
        let i = mana as usize;
        let take = left[i].min(out.symbols[i]);
        left[i] -= take;
        out.symbols[i] -= take;
    }
    // A hybrid symbol by its first half while the pool has that, then by its second.
    out.hybrid = Hybrids::NONE;
    for ((a, b), n) in owed.hybrid.kinds() {
        let by_a = n.min(left[a as usize]);
        left[a as usize] -= by_a;
        let by_b = (n - by_a).min(left[b as usize]);
        left[b as usize] -= by_b;
        out.hybrid.add((a, b), n - by_a - by_b);
    }
    for (i, n) in out.phyrexian.iter_mut().enumerate() {
        let take = left[i].min(*n);
        left[i] -= take;
        *n -= take;
    }
    // A hybrid Phyrexian symbol by either of its colors.
    if out.hybrid_phyrexian != [0; 10] {
        for (i, n) in out.hybrid_phyrexian.iter_mut().enumerate() {
            let (a, b) = ManaCost::hybrid_phyrexian_pair(i);
            for m in [a, b] {
                let take = (*n).min(u8::try_from(left[m as usize]).unwrap_or(u8::MAX));
                left[m as usize] -= u32::from(take);
                *n -= take;
            }
        }
    }
    // X's part, by the mana that may pay it (CR 107.3, 601.2h); then the rest of the generic mana by what is left over.
    for mana in Mana::ALL {
        while out.x_part() > 0 && out.x_mana.may_pay(mana) && left[mana as usize] > 0 {
            left[mana as usize] -= 1;
            out.spend_generic(mana);
        }
    }
    let spare: u32 = left.iter().sum();
    out.spend_plain(spare);
    out
}

pub(crate) fn ways(pool: &ManaPool, owed: &ManaCost) -> Ways {
    if owed.snow > 0 { return Ways::None; }
    // X's part that only some mana may pay ("Spend only black mana on X", CR 107.3, 601.2h): each shape it could be paid in
    // (`ManaCost::x_shapes`) is a way, and shapes that spend the same mana are the same way.
    if owed.x_part() > 0 {
        let mut one: Option<[u32; 6]> = None;
        for shape in owed.x_shapes() {
            match ways(pool, &shape) {
                Ways::None => {}
                Ways::Many => return Ways::Many,
                Ways::One(spent) if one.is_some_and(|o| o != spent) => return Ways::Many,
                Ways::One(spent) => one = Some(spent),
            }
        }
        return one.map_or(Ways::None, Ways::One);
    }
    // How a Phyrexian or a monocolored hybrid symbol is paid is announced before the pool pays it (`announce_life`,
    // `announce_twobrids`, `pool_pays`). One not announced is never free: mana pays a Phyrexian symbol only with its color
    // (CR 107.4f), and a {2/C} symbol is paid with its color or {2} (CR 107.4e), a choice of the payer's.
    let mut owed = *owed;
    for (color, n) in std::mem::take(&mut owed.phyrexian).into_iter().enumerate() {
        let mana = &mut owed.symbols[Color::ALL[color].mana() as usize];
        *mana += n;
    }
    // A hybrid Phyrexian symbol only with either of its colors (CR 107.4f), as its hybrid symbol.
    owed.hybrid_phyrexian_as_mana();
    if owed.twobrid != [0; 5] {
        return if pool_pays(pool, &owed, 0, AnyMana::No) { Ways::Many } else { Ways::None };
    }
    let owed = &owed;
    let mut left = pool.0;
    let mut spent = [0u32; 6];
    for mana in Mana::ALL {
        let need = owed.symbols[mana as usize];
        if left[mana as usize] < need {
            return Ways::None;
        }
        left[mana as usize] -= need;
        spent[mana as usize] += need;
    }
    // A hybrid symbol is paid one way when only one of its colors is in the pool, and is a choice when both are.
    for ((a, b), n) in owed.hybrid.kinds() {
        let only = match (left[a as usize] > 0, left[b as usize] > 0) {
            (true, false) => a,
            (false, true) => b,
            (true, true) => return Ways::Many,
            (false, false) => return Ways::None,
        };
        // Symbols of the kind one by one: once that color runs out, the next has neither.
        if left[only as usize] < n {
            return Ways::None;
        }
        left[only as usize] -= n;
        spent[only as usize] += n;
    }
    let generic = owed.generic;
    let spare: u32 = left.iter().sum();
    if spare < generic {
        return Ways::None;
    }
    let kinds = left.iter().filter(|&&n| n > 0).count();
    if generic == 0 || spare == generic || kinds == 1 {
        let mut g = generic;
        for mana in Mana::ALL {
            let take = left[mana as usize].min(g);
            spent[mana as usize] += take;
            g -= take;
        }
        return Ways::One(spent);
    }
    Ways::Many
}

/// A spendable pool group: its type, captured source quality and restriction are independent (CR 107.4h, 106.6).
#[derive(Clone, Copy)]
pub(super) struct ManaGroup {
    mana: Mana,
    snow: bool,
    restriction: Option<ManaRestriction>,
    from: Option<ManaPart>,
    n: u32,
    /// The other types its units may be spent as though they were (CR 609.4b, `static_rules::spend_as_though`), a bit for
    /// each `Mana`: 0 but while such an ability is in force for the payer (`with_as_though`).
    as_though: u8,
}

/// `groups` with what the payer may spend each type as though it were (`ManaGroup::as_though`, `static_rules::spend_as_though`).
pub(super) fn with_as_though(mut groups: Vec<ManaGroup>, as_though: &[u8; 6]) -> Vec<ManaGroup> {
    if *as_though == [0; 6] {
        return groups;
    }
    for g in &mut groups {
        g.as_though = as_though[g.mana as usize];
    }
    groups
}

/// The groups of a pool of ordinary mana `pool`, each type spent as though it were what `as_though` says (CR 609.4b).
fn pool_groups(pool: &ManaPool, as_though: &[u8; 6]) -> Vec<ManaGroup> {
    Mana::ALL.into_iter().filter(|&m| pool.get(m) > 0)
        .map(|m| ManaGroup { mana: m, snow: false, restriction: None, from: None, n: pool.get(m), as_though: as_though[m as usize] }).collect()
}

/// Whether a unit of `mana`, spent as though it were `spent_as` (CR 609.4b), pays something still owed that it does not pay as
/// its own type: a symbol of that type, a hybrid one with a half of it and none of `mana`, X's part where that type may pay it
/// and `mana` may not. What both pay (generic mana) it pays as its own.
fn pays_only_as(owed: &ManaCost, mana: Mana, spent_as: Mana) -> bool {
    owed.symbols[spent_as as usize] > 0
        || owed.hybrid.find(|(a, b)| (a == spent_as || b == spent_as) && a != mana && b != mana).is_some()
        || owed.x_part() > 0 && owed.x_mana.may_pay(spent_as) && !owed.x_mana.may_pay(mana)
}

pub(super) fn quality_groups(cx: &Cx, player: PlayerId, source: ObjectId, purpose: Paying, told: &[ManaPart]) -> Vec<ManaGroup> {
    let payment = payment_for(cx, player, source, purpose);
    let mut groups: Vec<ManaGroup> = Vec::new();
    for row in cx.s().mana_from_of(player).filter(|e| e.restriction.is_none_or(|r| r.may_pay(&payment))) {
        let from = told.iter().find(|p| p.holds(row)).copied();
        for mana in Mana::ALL {
            let n = row.pool.get(mana);
            if n == 0 { continue; }
            match groups.iter_mut().find(|g| g.mana == mana && g.snow == row.snow() && g.restriction == row.restriction && g.from == from) {
                Some(group) => group.n += n,
                None => groups.push(ManaGroup { mana, snow: row.snow(), restriction: row.restriction, from, n, as_though: 0 }),
            }
        }
    }
    groups
}

/// A full allocation and whether it is unique. Residual alternative paths identify choices without enumerating mana units,
/// so even a large {S} cost paid one way is one operation (CR 601.2h).
pub(super) fn quality_plan(groups: &[ManaGroup], owed: &ManaCost) -> Option<(Vec<u32>, bool)> {
    let supply: Vec<Supply> = groups.iter().map(|g| Supply { stage: 0, types: 1 << g.mana as u8 | g.as_though, restriction: None, n: g.n, snow: g.snow }).collect();
    let mut demand = Vec::new();
    Demand::of(owed, 1, None, &mut demand);
    demand.retain(|d| d.n > 0);
    let flow = transport_flow(&supply, &demand)?;
    let first = 1 + supply.len();
    let used: Vec<u32> = (0..supply.len()).map(|i| (0..demand.len()).map(|j| flow[first + j][1 + i]).sum::<u64>() as u32).collect();
    for i in 0..supply.len() {
        for j in 0..demand.len() {
            let (start, end) = (1 + i, first + j);
            if flow[end][start] == 0 { continue; }
            let mut seen = vec![false; flow.len()];
            let mut queue = std::collections::VecDeque::from([start]);
            seen[start] = true;
            while let Some(here) = queue.pop_front() {
                for next in 0..flow.len() {
                    if (here, next) == (start, end) || seen[next] || flow[here][next] == 0 { continue; }
                    if next == end { return Some((used, false)); }
                    seen[next] = true;
                    queue.push_back(next);
                }
            }
        }
    }
    Some((used, true))
}

/// What a maximum valid allocation leaves unpaid, without counting one snow unit twice.
pub(super) fn quality_uncovered(groups: &[ManaGroup], owed: &ManaCost) -> ManaCost {
    let supply: Vec<Supply> = groups.iter().map(|g| Supply { stage: 0, types: 1 << g.mana as u8 | g.as_though, restriction: None, n: g.n, snow: g.snow }).collect();
    let mut demand = Vec::new();
    Demand::of(owed, 1, None, &mut demand);
    let Some(residual) = transport_flow_as(&supply, &demand, true) else { return *owed };
    let (first, sink) = (1 + supply.len(), residual.len() - 1);
    let mut out = *owed;
    for m in 0..6 { out.symbols[m] = residual[first + m][sink] as u32; }
    // A demand for each kind of hybrid symbol after the types' (`Demand::of`): what of it is still unpaid.
    let mut at = 6;
    out.hybrid = Hybrids::NONE;
    for (pair, _) in owed.hybrid.kinds() {
        out.hybrid.add(pair, residual[first + at][sink] as u32);
        at += 1;
    }
    out.generic = residual[first + at][sink] as u32;
    out.snow = residual[first + at + 1][sink] as u32;
    out
}

/// Names in an `AssignMana` option the part its mana is of (`ManaPart`), none for mana no rule tells apart.
fn name_part(option: &mut ActionOption, part: Option<ManaPart>) {
    let Some(part) = part else { return };
    (option.source, option.rider, option.kinds) = (part.source, part.rider, part.kinds);
}

/// The part of `told` an `AssignMana` option or answer names (`name_part`).
fn named_part(told: &[ManaPart], source: Option<ObjectId>, rider: u32, kinds: SourceKinds) -> Option<ManaPart> {
    told.iter().find(|p| (p.source, p.rider, p.kinds) == (source, rider, kinds)).copied()
}

fn quality_assign_options(groups: &[ManaGroup], owed: &ManaCost) -> Vec<ActionOption> {
    let mut out = Vec::new();
    for g in groups {
        for pay_snow in [false, true] {
            if if pay_snow { !g.snow || owed.snow == 0 } else { !pays(owed, g.mana) } { continue; }
            let mut option = ActionOption::simple(ActionKind::AssignMana);
            name_part(&mut option, g.from);
            option.mana = Some(g.mana);
            option.restriction = g.restriction;
            option.snow = g.snow;
            option.pay_snow = pay_snow;
            out.push(option);
        }
        // A unit the payer may spend as though it were another type (CR 609.4b) is offered so too, wherever that pays what it
        // would not as its own: which way it is spent is the payer's choice (CR 601.2h).
        if g.as_though == 0 { continue; }
        for spent_as in Mana::ALL.into_iter().filter(|&t| g.as_though & (1 << t as u8) != 0 && pays_only_as(owed, g.mana, t)) {
            let mut option = ActionOption::simple(ActionKind::AssignMana);
            name_part(&mut option, g.from);
            option.mana = Some(g.mana);
            option.restriction = g.restriction;
            option.snow = g.snow;
            option.spend_as = Some(spent_as);
            out.push(option);
        }
    }
    out
}

/// Advisory completions for shared scripted payment, using the exact same snow/type matching as the rules. Every
/// offered assignment remains legal; this does not hide a payer's choice to spend a different source or pay another symbol.
/// `told` is what the payment tells apart (`static_rules::mana_told_apart`).
pub(crate) fn viable_pool_assignments(state: &GameState, player: PlayerId, remaining: &ManaCost, options: &[ActionOption], told: &[ManaPart]) -> Vec<usize> {
    let mut groups: Vec<ManaGroup> = Vec::new();
    let mut mapped = Vec::new();
    for (index, option) in options.iter().enumerate().filter(|(_, o)| o.kind == ActionKind::AssignMana) {
        let Some(mana) = option.mana else { continue };
        let from = named_part(told, option.source, option.rider, option.kinds);
        let at = match groups.iter().position(|g| g.mana == mana && g.snow == option.snow && g.restriction == option.restriction && g.from == from) {
            Some(at) => at,
            None => {
                let pick = cantrip_state::ManaPick::Quality { snow: option.snow, from, except: told };
                let n = state.mana_from_of(player).filter(|row| row.restriction == option.restriction && pick.takes(row))
                    .map(|row| row.pool.get(mana)).sum();
                groups.push(ManaGroup { mana, snow: option.snow, restriction: option.restriction, from, n, as_though: 0 });
                groups.len() - 1
            }
        };
        // A unit offered as though it were another type may be spent so (CR 609.4b).
        if let Some(t) = option.spend_as {
            groups[at].as_though |= 1 << t as u8;
        }
        mapped.push((index, at));
    }
    mapped.into_iter().filter_map(|(index, at)| {
        if groups[at].n == 0 { return None; }
        let option = &options[index];
        let mut rest = *remaining;
        if option.pay_snow {
            if !option.snow || rest.snow == 0 { return None; }
            rest.snow -= 1;
        } else { spend(&mut rest, option.spend_as.unwrap_or(groups[at].mana)); }
        let mut with = groups.clone();
        with[at].n -= 1;
        quality_plan(&with, &rest).is_some().then_some(index)
    }).collect()
}

fn take_group(cx: &mut Cx, player: PlayerId, group: ManaGroup, n: u32, told: &[ManaPart], taken: &mut Vec<ManaTaken>, record: bool) -> u32 {
    crate::takeback::spend(cx, player, group.restriction, group.mana, n,
        cantrip_state::ManaPick::Quality { snow: group.snow, from: group.from, except: told }, taken, record)
}

/// The pool units that would pay something owed, as `AssignMana` options, in the C# engine's order: colorless first,
/// then colors the cost does not name, then the colors it names. Ordinary mana a rule tells apart by its source (`told`,
/// each part with its mana, CR 106.3) is offered as that part's, after the ordinary mana of its kind no rule tells apart.
fn assign_options(pool: &ManaPool, restricted: &[(ManaRestriction, ManaPool)], told: &[(ManaPart, ManaPool)], owed: &ManaCost) -> Vec<ActionOption> {
    let named = |mana: Mana| {
        owed.symbols[mana as usize] > 0 || owed.hybrid.find(|(a, b)| a == mana || b == mana).is_some()
    };
    let order = [Mana::C, Mana::W, Mana::U, Mana::B, Mana::R, Mana::G];
    let mut out = Vec::new();
    // Restricted mana first, then the rest.
    for (restriction, pool) in restricted {
        for mana in order {
            if pool.get(mana) > 0 && pays(owed, mana) {
                let mut option = ActionOption::simple(ActionKind::AssignMana);
                option.mana = Some(mana);
                option.restriction = Some(*restriction);
                out.push(option);
            }
        }
    }
    for pass in 0..3 {
        for mana in order {
            let kind = if mana == Mana::C { 0 } else if named(mana) { 2 } else { 1 };
            if kind != pass || pool.get(mana) == 0 || !pays(owed, mana) {
                continue;
            }
            let apart: u32 = told.iter().map(|(_, p)| p.get(mana)).sum();
            if pool.get(mana) > apart {
                let mut option = ActionOption::simple(ActionKind::AssignMana);
                option.mana = Some(mana);
                out.push(option);
            }
            for &(part, from) in told {
                if from.get(mana) > 0 {
                    let mut option = ActionOption::simple(ActionKind::AssignMana);
                    option.mana = Some(mana);
                    name_part(&mut option, Some(part));
                    out.push(option);
                }
            }
        }
    }
    out
}

/// The ordinary mana in `player`'s pool of each of the `told` parts (CR 106.3).
fn told_pools(cx: &Cx, player: PlayerId, told: &[ManaPart]) -> Vec<(ManaPart, ManaPool)> {
    let mut out: Vec<(ManaPart, ManaPool)> = told.iter().map(|&p| (p, ManaPool::default())).collect();
    for e in cx.s().mana_from_of(player) {
        if e.restriction.is_none()
            && let Some(at) = told.iter().position(|p| p.holds(e))
        {
            for m in 0..6 {
                out[at].1 .0[m] += e.pool.0[m];
            }
        }
    }
    out
}

/// Records what a payment for `on` spent, one `Event::ManaSpent` for each source it took mana from, in the order it first
/// took from each (CR 106.3, 601.2h).
fn record_spent(cx: &mut Cx, player: PlayerId, on: ObjectId, cast: bool, taken: &[ManaTaken]) {
    // The mana a source made as a Cave, or as a snow source, and the mana it made as neither are two records (CR 106.3,
    // 107.4h: what it was is captured as it produces the mana, and may differ from one time to the next), so each record is
    // all of one kind or none of it: what "mana from a snow source spent on" a cost is, by type, can be read back
    // (Illusionary Mask's {S}).
    let mut by: Vec<(ObjectId, u32, SourceKinds, ManaTally)> = Vec::new();
    for t in taken {
        let at = match by.iter().position(|&(source, rider, kinds, _)| (source, rider, kinds) == (t.source, t.rider, t.kinds)) {
            Some(at) => at,
            None => {
                by.push((t.source, t.rider, t.kinds, ManaTally::default()));
                by.len() - 1
            }
        };
        by[at].3.add(t.mana, t.n);
    }
    for (source, rider, kinds, mana) in by {
        cx.record(Event::ManaSpent { player, source, on, cast, mana, kinds, rider });
    }
}

/// Activating an ability of `source`, which has these characteristics as it is activated (CR 602.2b, 605.3a), as far as
/// restricted mana is concerned: its card types, subtypes and colors ("abilities of colorless Eldrazi", CR 105.2c); and
/// whether it is a permanent, for "abilities of [type]s" (CR 109.2), or a card in another zone, which only "abilities of
/// [type] sources" reads (CR 109.2c); and whether it is an equip ability (CR 702.6a).
/// `x_cost`: whether its activation cost contains {X} (CR 602.2b, 107.3).
pub(crate) fn ability_payment(cx: &Cx, source: ObjectId, chars: &Chars, equip: bool, x_cost: bool) -> ManaPayment {
    let on_battlefield = cx.s().obj(source).zone.is(ZoneKind::Battlefield);
    ManaPayment::Ability { source: chars.types, subtypes: chars.subtypes, colors: chars.colors, on_battlefield, equip, x_cost }
}

/// What mana `player` may spend on the activation of the ability `instance` of `source` as though it were mana of another kind
/// (CR 609.4b), for what is announced before its costs are paid (CR 601.2b by way of 602.2b, 605.3a): what the payment then asks
/// (`spend_any_now`). `equip` and `x_cost` as `ability_payment` has them.
pub(crate) fn activation_any(cx: &Cx, player: PlayerId, source: ObjectId, equip: bool, x_cost: bool, instance: AbilityInstance) -> AnyMana {
    static_rules::spend_any_mana_for(cx, player, source, || SpendingFor::Activating(ability_payment(cx, source, &cx.chars(source), equip, x_cost), instance))
}

/// What paying for `source` is, as far as restricted mana is concerned (CR 106.6): casting it, when it is a spell on the
/// stack being cast; activating one of its abilities; or anything else. Only casting a spell is limited to spells (CR
/// 601.2g): paying "unless its controller pays" (CR 118.12) or a copy's cost for the spell on the stack is not casting it;
/// and only an ability's activation is activating one (CR 602.2b, 605.3a), never a special action (CR 116.2). An
/// ability's source is judged as it was activated (`Paying::Activating`), however its costs have moved it since (an ability
/// of a land card in the hand is an ability of a land source).
/// Whether the cost contains {X} is the payment's own word (`Paying`), kept as it determined the cost: a spell's total cost
/// (CR 601.2f), an activation cost (CR 602.2b), a special action's or a resolving cost (CR 107.3).
pub(crate) fn payment_for(cx: &Cx, player: PlayerId, source: ObjectId, purpose: Paying) -> ManaPayment {
    match purpose {
        Paying::Casting { x_cost } if cx.s().obj(source).zone.is(ZoneKind::Stack) => {
            // The subtypes, only where some of the player's mana is limited by them.
            spell_payment(cx, player, source, cx.s().restricted_of(player).any(|(r, _)| r.reads_subtypes_or_colors()), x_cost)
        }
        Paying::Activating(payment, _) => payment,
        Paying::CumulativeUpkeep => ManaPayment::CumulativeUpkeep,
        Paying::Unlocking => ManaPayment::UnlockDoor,
        // The permanent is a creature as it is turned up (CR 116.2b, 708.2a), as "turn creatures face up" reads it.
        Paying::TurningUp { x_cost } => ManaPayment::TurnFaceUp { creature: cx.chars(source).types.has(CardType::Creature), x_cost },
        Paying::Casting { x_cost } | Paying::Other { x_cost } => ManaPayment::Other { x_cost },
    }
}

/// What paying for `source` is, as a "spend mana as though it were mana of any color" rule asks (CR 609.4b), as `payment_for`
/// judges it: casting a spell only while it is a spell on the stack being cast; activating an ability with its source as it
/// was when the activation began, however its costs have moved it since (CR 602.2a, 113.7a), and the ability as it had it then.
pub(crate) fn spending_for(cx: &Cx, source: ObjectId, purpose: Paying) -> SpendingFor {
    match purpose {
        Paying::Casting { .. } if cx.s().obj(source).zone.is(ZoneKind::Stack) => SpendingFor::Casting,
        Paying::Activating(payment, ability) => SpendingFor::Activating(payment, ability),
        _ => SpendingFor::Other,
    }
}

/// Casting `spell`, a spell on the stack, as it is there (CR 601.2g): its card types, supertypes, mana value with X as
/// announced (CR 202.3e: 0 for a copy with no mana cost or of a back face, CR 707.9b, 202.3b, and for a face-down spell,
/// CR 708.4; the cast half's alone, CR 709.3b), whether its mana cost has {X} and the zone it was cast from (CR 601.2a), its
/// colors (CR 105.2: a face-down spell's none, CR 708.2); its subtypes only `with_subtypes`, where some mana at hand is
/// limited by them; `x_cost`, whether its total cost contains {X} (CR 601.2f), as the cast determined it.
pub(crate) fn spell_payment(cx: &Cx, payer: PlayerId, spell: ObjectId, with_subtypes: bool, x_cost: bool) -> ManaPayment {
    let chars = cx.chars(spell);
    let subtypes = if with_subtypes { chars.subtypes } else { SubtypeSet::NONE };
    ManaPayment::Spell {
        types: chars.types,
        subtypes,
        colors: chars.colors,
        legendary: chars.supertypes.legendary,
        mana_value: cx.mana_value(spell),
        x: cx.mana_cost(spell).x > 0,
        from: cx.s().obj(spell).cast_from.unwrap_or(ZoneKind::Stack),
        commander: cx.s().obj(spell).commander && cx.s().obj(spell).owner == payer,
        card: cast_card(cx, payer, spell),
        face_down: cx.s().obj(spell).face_down,
        x_cost,
    }
}

/// The card `spell` was cast from, as the object it was before it was put on the stack (CR 601.2a, 400.7), where the payer
/// has mana limited to that one card (`ManaRestriction::Card`): the card such mana names that became this spell. An object
/// becomes one other at most, so no two such cards are this spell's. `ObjectId::NONE` where no mana at hand names it.
fn cast_card(cx: &Cx, payer: PlayerId, spell: ObjectId) -> ObjectId {
    if !cx.s().has_restricted_mana(payer) {
        return ObjectId::NONE;
    }
    cx.s()
        .restricted_of(payer)
        .filter_map(|(r, _)| r.names_card())
        .find(|&card| card != ObjectId::NONE && cx.s().obj(card).became == Some(spell))
        .unwrap_or(ObjectId::NONE)
}

/// The restriction a mana ability of `source` puts on the mana it adds (CR 106.6), asked while the ability's text is read
/// (`ability_text`): a subtype its text names is read through its words (CR 612: Artificial Evolution makes Maelstrom of the Spirit Dragon's mana for Elf spells),
/// and "the chosen type" is the creature type chosen for it as it entered (CR 607.2a, 614.12a), or none if none was.
pub fn restriction_from(cx: &Cx, source: ObjectId, restriction: ManaRestriction, by: Option<Linked>) -> ManaRestriction {
    // "If that mana is spent on a Dragon creature spell" (Carnelian Orb of Dragonkind): its subtypes read the same way.
    if let ManaRestriction::SubtypeGainsHaste(subtypes) = restriction {
        let words = Query::words(cx, source);
        return ManaRestriction::SubtypeGainsHaste(subtypes.iter().fold(SubtypeSet::NONE, |set, t| set.with(words.subtype(t))));
    }
    let ManaRestriction::Subtypes(mut s) = restriction else { return restriction };
    if s.chosen {
        let chosen = cx.s().chosen_subtype(by.unwrap_or_else(|| cx.text_linked(source)));
        s.subtypes = chosen.map_or(SubtypeSet::NONE, |t| SubtypeSet::of(&[t]));
        s.chosen = false;
    } else {
        let words = Query::words(cx, source);
        s.subtypes = s.subtypes.iter().fold(SubtypeSet::NONE, |set, t| set.with(words.subtype(t)));
    }
    ManaRestriction::Subtypes(s)
}

/// What mana under `restriction` does to what it is spent on, paying for `source` (CR 106.6): what any such mana does
/// (`ManaRestriction::effects`), or, for mana whose effect depends on it (`effects_ask_payment`: Carnelian Orb of
/// Dragonkind's haste for a Dragon creature spell), what it does to this payment, the spell's subtypes worked out.
fn spent_effects(cx: &Cx, player: PlayerId, source: ObjectId, purpose: Paying, restriction: ManaRestriction) -> u8 {
    if !restriction.effects_ask_payment() {
        return restriction.effects();
    }
    let payment = match purpose {
        Paying::Casting { x_cost } if cx.s().obj(source).zone.is(ZoneKind::Stack) => spell_payment(cx, player, source, true, x_cost),
        _ => payment_for(cx, player, source, purpose),
    };
    restriction.effects_on(&payment)
}

/// The restricted mana `player` has that may pay for `source`, with its restriction.
fn restricted_for(cx: &Cx, player: PlayerId, source: ObjectId, purpose: Paying) -> Vec<(ManaRestriction, ManaPool)> {
    if !cx.s().has_restricted_mana(player) {
        return Vec::new();
    }
    let payment = payment_for(cx, player, source, purpose);
    cx.s().restricted_of(player).filter(|(restriction, _)| restriction.may_pay(&payment)).collect()
}

/// The pool a cost for `source` may be paid from: unrestricted mana and the restricted mana that may pay for it.
pub(crate) fn spendable(cx: &Cx, player: PlayerId, source: ObjectId, purpose: Paying) -> ManaPool {
    let mut pool = cx.s().player(player).pool;
    for (_, restricted) in restricted_for(cx, player, source, purpose) {
        for m in Mana::ALL {
            pool.0[m as usize] += restricted.0[m as usize];
        }
    }
    pool
}

/// Takes `spent` out of the pool, restricted mana first (it is what the C# engine prefers spending), each unit's source
/// pushed onto `taken`. What the mana taken does to what it pays for (`ManaRestriction::effects`).
fn take_mana(cx: &mut Cx, player: PlayerId, source: ObjectId, purpose: Paying, spent: &[u32; 6], taken: &mut Vec<ManaTaken>, record: bool) -> u8 {
    let restricted = restricted_for(cx, player, source, purpose);
    let mut used = 0u8;
    for mana in Mana::ALL {
        let mut need = spent[mana as usize];
        for (restriction, _) in &restricted {
            let take = crate::takeback::spend(cx, player, Some(*restriction), mana, need, cantrip_state::ManaPick::Any, taken, record);
            if take > 0 {
                used |= spent_effects(cx, player, source, purpose, *restriction);
            }
            need -= take;
        }
        if need > 0 {
            crate::takeback::spend(cx, player, None, mana, need, cantrip_state::ManaPick::Any, taken, record);
        }
    }
    used
}

/// What besides mana may pay a spell's total cost (CR 601.2f-h): convoke (CR 702.51a), delve (CR 702.66a), improvise
/// (CR 702.126a), and whether mana may be spent on it at all ("You can't spend mana to cast this spell", CR 601.2h).
#[derive(Clone, Copy)]
pub(crate) struct Helpers<'a> {
    pub with: PayWith,
    /// Waterbend (CR 701.67a-b): how many of the generic mana an untapped artifact or creature tapped may pay {1} of.
    pub waterbend: u32,
    /// How many waterbend costs the payment pays, whatever they come to (a waterbend {X} announced as 0 is still one): each is a
    /// waterbend, recorded as the whole payment is made (CR 701.67c).
    pub waterbends: u32,
    /// An untapped creature tapped pays {1} of the generic mana (Heirloom Epic).
    pub creatures: bool,
    pub no_mana: bool,
    /// What the mana pays for (CR 106.6): casting `source`, a spell (CR 601.2g), activating one of its abilities (CR
    /// 602.2b, 605.3a), or anything else.
    pub purpose: Paying,
    /// The attacking creatures whose cost to attack this pays (CR 508.1h-j), for the question to name.
    pub attackers: &'a [ObjectId],
    /// The blocking creatures whose cost to block this pays (CR 509.1d-f), for the question to name.
    pub blockers: &'a [ObjectId],
    /// The life the total cost asks besides its mana (CR 119.4, 601.2h), paid with it once the mana is: for the question to
    /// say.
    pub life: u32,
    /// What a permission to cast the spell lets pay for it (CR 609.4b): mana of any type pays any of its symbols, mana as
    /// though of any color all but {C}.
    pub any: AnyMana,
    /// The static ability of a permanent or an emblem `any` is given by, "you may cast ... and mana of any type can be spent
    /// to cast those spells" (Tinybones, Bauble Burglar's, CR 604.1): it applies only while it is there (CR 611.3a), so it
    /// is asked again as each unit is spent (`spend_any_now`). `None` where `any` is an effect's, which lasts (Gonti's).
    pub any_by: Option<Grant>,
    /// The symbols of the total that are the spell's mana cost's (CR 601.2f), kept apart from its additional costs and cost
    /// increases for a rule that reaches only them (`EffectKind::ManaCostRuleForOneSpell`, CR 609.4b: "to pay that spell's mana
    /// cost"), and what that rule lets be spent on them (`mana_cost_any`). `ManaCost::ZERO` and `AnyMana::No` for every other
    /// payment. A rule for one spell is used up by a payment that could not have been made without it
    /// (`use_up_mana_cost_spend_rule`).
    pub mana_cost: ManaCost,
    pub mana_cost_any: AnyMana,
    /// The time for activating mana abilities is over (CR 601.2g): the payment of a spell with assist, whose players each had
    /// a window of their own before anything was paid (CR 702.132a).
    pub abilities_closed: bool,
    /// Which step of a payment with assist this is (CR 702.132a), for the question to say.
    pub assist: AssistStep,
    /// A mana ability's payment of its own mana cost (CR 605.3a): what it does is recorded, step by step, for a take-back
    /// that keeps the mana abilities it was paid with (`takeback::Run`).
    pub mana_ability: bool,
    /// The other objects a resolution's "exile it" (`Cost::exile_self`) exiles with its source: every object a merged
    /// permanent became (CR 731.3c). They are exiled together with it, and none of them pays another part (CR 118.3).
    pub exiled_with_source: &'a [ObjectId],
    /// What the text of the spell being cast says may pay its X (`CardDef::x_mana`, "Spend only black mana on X"), read
    /// through the spell's words as the mana is paid (`x_mana_as_paid`, CR 611.3a), never as X was announced. `XMana::ANY`
    /// for every other payment: an activated ability keeps the words it was put on the stack with (CR 113.7a), so what was
    /// read as its X was announced still holds.
    pub x_mana: XMana,
    /// The symbols of the total announced to be paid with life rather than their mana (CR 601.2h, `announce_symbol_life`),
    /// already taken out of the mana owed: their life is paid with the mana (`pay_mana_inner`). `SymbolLifePaid::NONE` for
    /// a payment that announces its own as it begins (one with its mana abilities' window still to come).
    pub symbol_life: SymbolLifePaid,
}

impl Helpers<'_> {
    /// The blockers a payment of a cost to block names (`RequestKind::PayCosts::blockers`), none for any other payment.
    #[allow(clippy::box_collection)]
    pub(super) fn blockers_asked(&self) -> Option<Box<Vec<ObjectId>>> {
        (!self.blockers.is_empty()).then(|| Box::new(self.blockers.to_vec()))
    }
}

impl Helpers<'static> {
    pub const NONE: Helpers<'static> =
        Helpers { with: PayWith::NONE, waterbend: 0, waterbends: 0, creatures: false, no_mana: false, purpose: Paying::OTHER, attackers: &[], blockers: &[], life: 0, any: AnyMana::No, any_by: None, mana_cost: ManaCost::ZERO, mana_cost_any: AnyMana::No, abilities_closed: false, assist: AssistStep::None, mana_ability: false, exiled_with_source: &[], x_mana: XMana::ANY, symbol_life: SymbolLifePaid::NONE };
}

/// What a mana payment is for, as far as restricted mana is concerned (CR 106.6): see `payment_for`. Each says whether the
/// cost paid contains {X} (`ManaPayment::contains_x`, CR 107.3), as the payment that determined the cost found it: an
/// ability's in its `ManaPayment`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Paying {
    /// Casting a spell: `x_cost`, whether its total cost contains {X} (CR 601.2f, `ManaPayment::Spell::x_cost`).
    Casting { x_cost: bool },
    /// Activating an ability, its source as it was when the activation began, and which ability of it that is, as it had it
    /// then (CR 602.2a, 113.7a).
    Activating(ManaPayment, AbilityInstance),
    CumulativeUpkeep,
    /// Unlocking a door (CR 709.5e), a special action (CR 116.2): only mana limited to unlocking doors is limited to it.
    Unlocking,
    /// Turning a face-down permanent face up (CR 116.2b, 702.37e, 702.168d, 701.40b, 701.58b), a special action: only mana limited
    /// to turning permanents face up is limited to it.
    TurningUp { x_cost: bool },
    Other { x_cost: bool },
}

impl Paying {
    /// Anything else, for a cost with no {X}.
    pub const OTHER: Paying = Paying::Other { x_cost: false };

    /// Whether it is casting a spell (CR 601.2).
    pub fn casting(self) -> bool {
        matches!(self, Paying::Casting { .. })
    }
}

impl Helpers<'_> {
    /// Whether anything besides mana may pay.
    pub fn any(&self) -> bool {
        self.with.any() || self.waterbend > 0 || self.creatures
    }
}

/// Pays a mana cost (CR 601.2g-h) with nothing but mana, for anything but casting a spell or activating an ability.
pub fn pay_mana(cx: &mut Cx, player: PlayerId, source: ObjectId, total: ManaCost) -> R<ManaPool> {
    pay_mana_with(cx, player, source, total, &Helpers::NONE)
}

/// The pips of a cost a creature tapped for convoke may pay (CR 702.51a): a colored symbol of a color it has, or either
/// color of a hybrid symbol it has one of. Colorless is not a color, so never {C} (CR 105.1).
fn convoke_pips(cost: &ManaCost) -> Vec<[Option<Mana>; 2]> {
    let mut pips = Vec::new();
    for mana in Mana::ALL {
        for _ in 0..cost.symbols[mana as usize] {
            pips.push([Some(mana), None]);
        }
    }
    for (a, b) in cost.hybrid.iter() {
        pips.push([Some(a), Some(b)]);
    }
    pips
}

/// Which creature (by index) pays each pip when as many pips as possible are paid by creatures of their colors.
fn convoke_match(pips: &[[Option<Mana>; 2]], creatures: &[ColorSet]) -> Vec<Option<usize>> {
    fn accepts(pip: &[Option<Mana>; 2], colors: ColorSet) -> bool {
        pip.iter().flatten().any(|m| m.color().is_some_and(|c| colors.has(c)))
    }
    fn assign(p: usize, pips: &[[Option<Mana>; 2]], creatures: &[ColorSet], paid_by: &mut [Option<usize>], seen: &mut [bool]) -> bool {
        for c in 0..creatures.len() {
            if seen[c] || !accepts(&pips[p], creatures[c]) {
                continue;
            }
            seen[c] = true;
            let holder = paid_by.iter().position(|&x| x == Some(c));
            if holder.is_none_or(|q| assign(q, pips, creatures, paid_by, seen)) {
                paid_by[p] = Some(c);
                return true;
            }
        }
        false
    }
    let mut paid_by = vec![None; pips.len()];
    for p in 0..pips.len() {
        let mut seen = vec![false; creatures.len()];
        assign(p, pips, creatures, &mut paid_by, &mut seen);
    }
    paid_by
}

/// What is left of a cost once creatures with these colors have been tapped for convoke (CR 702.51a): each pays a
/// symbol of a color it has where one can, and {1} otherwise, which leaves the most for mana to pay.
pub(crate) fn convoked(cost: &ManaCost, creatures: &[ColorSet]) -> ManaCost {
    if creatures.is_empty() {
        return *cost;
    }
    let pips = convoke_pips(cost);
    let paid_by = convoke_match(&pips, creatures);
    let matched = paid_by.iter().flatten().count();
    let mut left = *cost;
    left.generic = left.generic.saturating_sub((creatures.len() - matched) as u32);
    // The pips come in the cost's order, colored symbols first and hybrid symbols after.
    let mut at = 0;
    for mana in Mana::ALL {
        let mut kept = 0;
        for _ in 0..cost.symbols[mana as usize] {
            if paid_by[at].is_none() {
                kept += 1;
            }
            at += 1;
        }
        left.symbols[mana as usize] = kept;
    }
    // Each hybrid symbol a creature did not pay is left.
    left.hybrid = Hybrids::NONE;
    for pair in cost.hybrid.iter() {
        if paid_by[at].is_none() {
            left.hybrid.add(pair, 1);
        }
        at += 1;
    }
    left
}

/// Whether creatures with these colors could all be tapped for convoke towards a cost: each paying a different symbol
/// of a color it has, and the rest no more than the generic mana.
fn can_convoke(cost: &ManaCost, creatures: &[ColorSet]) -> bool {
    let pips = convoke_pips(cost);
    let matched = convoke_match(&pips, creatures).iter().flatten().count();
    creatures.len() - matched <= cost.generic as usize
}

/// The permanents and cards that could pay something of `due` instead of mana right now (CR 601.2h), in the order the
/// C# engine offers them: delve's graveyard cards, then improvise's artifacts, then convoke's creatures; each once.
fn pay_candidates(
    cx: &Cx,
    player: PlayerId,
    source: ObjectId,
    helpers: &Helpers,
    cost: &ManaCost,
    due: &ManaCost,
    tapped: &[ColorSet],
    delved: &[ObjectId],
    bent: u32,
) -> Vec<ActionOption> {
    let mut out: Vec<ActionOption> = Vec::new();
    if helpers.with.delve && due.generic > 0 {
        for &id in cx.s().zone(Zone::graveyard(player)) {
            if id != source && !delved.contains(&id) {
                out.push(ActionOption::on(ActionKind::ExileToPay, id, PAY_DELVE));
            }
        }
    }
    if helpers.with.improvise || helpers.with.convoke || helpers.waterbend > 0 || helpers.creatures {
        for id in cx.permanents_of(player) {
            if cx.s().obj(id).tapped || out.iter().any(|o| o.source == Some(id)) {
                continue;
            }
            let chars = cx.chars(id);
            // Each is tapped for one thing only (CR 601.2h), as the payer chooses. Improvise's artifact pays {1} of any of the
            // generic mana, so it is offered for that rather than for a waterbend cost, whose taps pay only its own generic
            // mana (CR 701.67b, 702.126a); convoke's creature is offered for convoke and, while a waterbend cost has generic
            // mana left, for that too: it then convokes nothing (CR 702.51c).
            let improvise = helpers.with.improvise && due.generic > 0 && chars.is(CardType::Artifact);
            let mut convoke = false;
            if helpers.with.convoke && chars.is(CardType::Creature) {
                let mut with = tapped.to_vec();
                with.push(chars.colors);
                convoke = can_convoke(cost, &with);
            }
            if helpers.waterbend > bent && due.generic > 0 && !improvise && (chars.is(CardType::Artifact) || chars.is(CardType::Creature)) {
                if convoke {
                    out.push(ActionOption::on(ActionKind::TapToPay, id, PAY_CONVOKE));
                }
                out.push(ActionOption::on(ActionKind::TapToPay, id, PAY_WATERBEND));
            } else if helpers.creatures && due.generic > 0 && chars.is(CardType::Creature) {
                out.push(ActionOption::on(ActionKind::TapToPay, id, PAY_WATERBEND));
            } else if improvise {
                out.push(ActionOption::on(ActionKind::TapToPay, id, PAY_IMPROVISE));
            } else if convoke {
                out.push(ActionOption::on(ActionKind::TapToPay, id, PAY_CONVOKE));
            }
        }
    }
    out
}

/// Pays a mana cost (CR 601.2g-h): silently when the pool pays it in exactly one way and nothing else could pay any of
/// it, otherwise by asking, with the player's mana abilities, the pool's mana and whatever else may pay (convoke's
/// creatures, delve's cards, improvise's artifacts) offered, until nothing is owed. Once one of those has paid, no
/// mana ability is offered any more: the cost is being paid, which comes after every mana ability (CR 601.2g-h).
pub(crate) fn pay_mana_with(cx: &mut Cx, player: PlayerId, source: ObjectId, total: ManaCost, helpers: &Helpers) -> R<ManaPool> {
    Ok(pay_mana_used(cx, player, source, total, helpers)?.0)
}

/// `pay_mana_with`, and what the mana spent does to what it paid for (`ManaRestriction::effects`, CR 106.6).
pub(crate) fn pay_mana_used(cx: &mut Cx, player: PlayerId, source: ObjectId, total: ManaCost, helpers: &Helpers) -> R<(ManaPool, u8)> {
    pay_mana_inner(cx, player, source, total, helpers, None, None)
}

/// Pays scheduled mana while allowing the other cost operations to run between pool units.
pub(super) fn pay_mana_used_scheduled(cx: &mut Cx, player: PlayerId, source: ObjectId, total: ManaCost, helpers: &Helpers, scope: PaymentScope, checkpoint: Option<&mut dyn FnMut(&mut Cx, &mut Vec<Event>, &mut Vec<(ObjectId, CostPart)>, &mut Vec<ObjectId>) -> R<bool>>) -> R<(ManaPool, u8)> {
    pay_mana_inner(cx, player, source, total, helpers, Some(scope), checkpoint)
}

/// Commit the selected helper taps and delve exiles as their simultaneous groups, and retain the old objects paid.
pub(super) fn commit_mana_helpers(cx: &mut Cx, source: ObjectId, scope: Option<PaymentScope>, tapped: &mut Vec<Event>, helper_receipts: &mut Vec<(ObjectId, CostPart)>, delved: &mut Vec<ObjectId>) {
    if !tapped.is_empty() { cx.emit_batch(tapped, None); tapped.clear(); }
    if let Some(scope) = scope {
        for (object, part) in helper_receipts.drain(..) { scope.record(cx, source, object, CostOrigin::ManaTotal, 0, part); }
    } else { helper_receipts.clear(); }
    if !delved.is_empty() {
        ops::exile_all(cx, delved);
        if let Some(scope) = scope {
            for &object in delved.iter() { scope.record(cx, source, object, CostOrigin::ManaTotal, 0, CostPart::Delve); }
        }
        delved.clear();
    }
}

/// Commit the units spent so far before another cost may inspect the game, then resume that cost's scheduler. Whether the
/// position changed meanwhile (`GameState::epoch`): another part of the cost paid can change what the mana may be spent as
/// (`spend_any_now`); going straight back to the mana does not.
fn checkpoint_mana(cx: &mut Cx, player: PlayerId, source: ObjectId, purpose: Paying, taken: &mut Vec<ManaTaken>, tapped: &mut Vec<Event>, helper_receipts: &mut Vec<(ObjectId, CostPart)>, delved: &mut Vec<ObjectId>, checkpoint: &mut Option<&mut dyn FnMut(&mut Cx, &mut Vec<Event>, &mut Vec<(ObjectId, CostPart)>, &mut Vec<ObjectId>) -> R<bool>>) -> R<bool> {
    let Some(hook) = checkpoint.as_deref_mut() else { return Ok(false) };
    let cast = purpose.casting() && cx.s().obj(source).zone.is(ZoneKind::Stack);
    record_spent(cx, player, source, cast, taken);
    taken.clear();
    let epoch = cx.s().epoch;
    if !hook(cx, tapped, helper_receipts, delved)? { *checkpoint = None; }
    Ok(cx.s().epoch != epoch)
}

/// What `player` may spend as though it were mana of another kind on the payment for `source` at this moment (CR 609.4b): the
/// cast's own permission's (`Helpers::any`) and the static abilities' of the battlefield. It is how the mana may be spent,
/// so it is read as each unit is spent (CR 118.3a), never once for the whole payment: a static ability's effect applies only
/// while the ability is there (CR 611.3a), and a permanent that gave it sacrificed for mana in the payment's window (CR
/// 601.2g), or as another part of the cost paid between units (CR 601.2h: in any order), lets no unit after be spent so,
/// while one spent before was paid as it was (CR 609.4b: it doesn't change what was spent).
///
/// With it, for each type of mana the other types the payer may spend it as though it were (`static_rules::spend_as_though`:
/// Sunglasses of Urza), read with it from the same permanents: all zero, and not asked, while no permanent has such a rule.
pub(crate) fn spend_any_now(cx: &Cx, player: PlayerId, source: ObjectId, helpers: &Helpers) -> (AnyMana, [u8; 6]) {
    let given = match helpers.any_by {
        // A permanent's permission gone, or no longer its controller's (CR 109.5, 611.3a), lets nothing.
        Some(g) if helpers.any != AnyMana::No && !exile_casts_of(cx.cards(), cx.s(), &cx.g.log).iter().any(|c| c.grant == g && c.controller == player) => AnyMana::No,
        _ => helpers.any,
    };
    let spenders = static_rules::any_mana_spenders(cx);
    let any = given.max(static_rules::lets_spend_any_mana(cx, &spenders, &Spending { player, source: Some(source), purpose: spending_for(cx, source, helpers.purpose) }));
    (any, if spenders.is_empty() { [0; 6] } else { static_rules::spend_as_though(cx, &spenders, player) })
}

/// `uncovered`, where the payer may spend some mana as though it were another type (`as_though`, CR 609.4b): as a flow.
pub(super) fn uncovered_as(pool: &ManaPool, owed: &ManaCost, as_though: &[u8; 6]) -> ManaCost {
    if *as_though == [0; 6] { uncovered(pool, owed) } else { quality_uncovered(&pool_groups(pool, as_though), owed) }
}

/// Whether `after`, what more mana leaves uncovered, is less than `before`: another cost, or where mana may be spent as though it
/// were another type (`as_though`, found as a flow whose leftover symbols may fall differently), less of it.
pub(super) fn uncovered_helps(after: &ManaCost, before: &ManaCost, as_though: &[u8; 6]) -> bool {
    if *as_though == [0; 6] { after != before } else { after.mana_value() < before.mana_value() }
}

fn pay_mana_inner(cx: &mut Cx, player: PlayerId, source: ObjectId, mut total: ManaCost, helpers: &Helpers, scope: Option<PaymentScope>, mut checkpoint: Option<&mut dyn FnMut(&mut Cx, &mut Vec<Event>, &mut Vec<(ObjectId, CostPart)>, &mut Vec<ObjectId>) -> R<bool>>) -> R<(ManaPool, u8)> {
    // A Phyrexian symbol not yet announced is announced now, each paid with its color or 2 life (CR 107.4f), before any mana
    // ability is activated to pay it, and its life is paid with the mana. A cost to attack is the one that gets here so
    // (CR 508.1h-j: the total is determined, then mana abilities are activated, then all of it is paid): a spell's or an
    // ability's symbols are announced as it is proposed (CR 118.13a, 601.2b), and a cost paid as one resolves announces its
    // own (`pay_announced`, CR 118.13b). A payment that is neither for a cast nor for an activation is what reaches here
    // with one, so no ban on paying life to cast or activate (`payable_life_for`) applies to it.
    let life = if total.has_phyrexian() { announce_life_for(cx, player, source, &mut total, helpers.any, None, Some(helpers.purpose), !helpers.abilities_closed)? } else { 0 };
    // A monocolored hybrid symbol not yet announced (a cost changed after the announcement) is announced now, as the cost
    // is paid (CR 118.13b).
    if total.twobrid != [0; 5] {
        announce_twobrids_for(cx, player, source, &mut total, helpers.any, Some(helpers.purpose), None)?;
    }
    // The symbols a static ability lets the payer pay with life rather than mana (CR 601.2h, K'rrik's), announced before the
    // mana abilities' window as a payment with its window still to come begins (`announce_symbol_life`); a cast's, an
    // activation's, a cost to attack's and a resolution's are announced before their own windows and come here in `helpers`.
    let own;
    let helpers = if !helpers.abilities_closed && helpers.symbol_life.life == 0 {
        let paid = paid_for_purpose(helpers.purpose, helpers.mana_ability);
        let symbol_life = announce_symbol_life(cx, player, source, &mut total, helpers.purpose, paid, helpers.life + life, true)?;
        own = Helpers { symbol_life, life: helpers.life + symbol_life.life, ..*helpers };
        &own
    } else {
        helpers
    };
    // CR 609.4b: a player who may spend mana as though it were mana of any color for this cost pays each colored symbol with
    // any mana, and one who may spend mana of any type on it every symbol; the cost is not changed, nor is what was spent.
    // What is owed keeps the cost's symbols, since what pays instead of mana pays only some of them (delve and improvise
    // generic mana, convoke a symbol of its creature's color, CR 702.66a, 702.126a, 702.51a); the mana is asked for as the
    // payment's view of what is left. It is read as each unit is spent (`spend_any_now`): after the mana abilities' window,
    // and again after anything else is done between units - another part of the cost paid (`checkpoint_mana`), a permanent
    // tapped to pay - which alone could change it (`read_any`); spending the pool's mana does not.
    let mut any = AnyMana::No;
    // With it, what each type may be spent as though it were (CR 609.4b, `static_rules::spend_as_though`): all zero but while
    // such an ability is in force, when the pool's mana is offered and paid as a flow (`ManaGroup::as_though`), a unit the
    // payer chooses to spend as though it were another type paying as that type (`ActionOption::spend_as`).
    let mut as_though = [0u8; 6];
    let mut read_any = true;
    // The mana spent while each reading of it held (by `AnyMana`), with how much of each type came from snow sources: what
    // a unit could pay is what it could as it was spent, for whether the payment needed a rule for one spell
    // (`use_up_mana_cost_spend_rule`). `credited`, how much of `paid` and `snow_spent` is already counted there. Mana spent
    // while some type could be spent as though it were another is counted apart, with what each type could stand for then.
    let mut spent_under = [(ManaPool::default(), [0u32; 6]); 3];
    let mut spent_as_though: Vec<(AnyMana, [u8; 6], ManaPool, [u32; 6])> = Vec::new();
    let mut credited = (ManaPool::default(), [0u32; 6]);
    // The symbols of the spell's mana cost that a rule reaching only them lets other mana pay (CR 609.4b, 601.2f), losing
    // those it pays.
    let on_any = helpers.mana_cost_any;
    let mut on = helpers.mana_cost;
    // The mana from snow sources spent, by type: what a {S} symbol was paid with (CR 107.4h), for whether the payment needed
    // a rule for one spell (`use_up_mana_cost_spend_rule`).
    let mut snow_spent = [0u32; 6];
    let mut owed = total;
    let mut paid = ManaPool::default();
    let mut used = 0u8;
    // What has paid instead of mana: creatures tapped for convoke (by their colors), and cards exiled or artifacts
    // tapped for {1} each.
    let mut convoking: Vec<ColorSet> = Vec::new();
    let mut generic_paid: u32 = 0;
    // The cards delve exiles: one payment (CR 702.66a, 601.2h), exiled together when the cost is paid, so that a
    // "one or more cards are put into exile" ability triggers once (CR 603.2c).
    let mut delved: Vec<ObjectId> = Vec::new();
    // The tapping that has paid, announced together once it is all paid.
    let mut tapped_to_pay: Vec<Event> = Vec::new();
    let mut helper_receipts: Vec<(ObjectId, CostPart)> = Vec::new();
    // How many of the generic mana tapping has paid for as waterbend (CR 701.67b), against what waterbend may pay.
    let mut bent: u32 = 0;
    // The mana spent, unit by unit, with the source of each (CR 106.3).
    let mut taken: Vec<ManaTaken> = Vec::new();
    // The mana of each type spent on X's part, where only some mana may pay it (CR 107.3, 601.2h: `Event::SpentOnX`).
    let mut on_x = [0u32; 6];
    let record = helpers.mana_ability;
    // CR 601.2g: all mana abilities precede every payment, even when the pool can already pay. Closing this window
    // is a separate choice from spending mana or using convoke, delve, improvise, or waterbend (CR 601.2h).
    if !helpers.abilities_closed && !total.is_zero() {
        mana_activation_window(cx, player, source, total, helpers, life)?;
    }
    loop {
        // What may pay X is what the spell's text says as each unit is spent (CR 611.3a), not as X was announced: the mana
        // abilities' window, a part of the cost paid between units or a permanent tapped to pay may have changed the text.
        x_mana_as_paid(cx, source, helpers, &mut owed);
        x_mana_as_paid(cx, source, helpers, &mut total);
        let mut cost = owed;
        cost.generic = cost.generic.saturating_sub(generic_paid);
        let left = convoked(&cost, &convoking);
        if left.is_zero() {
            break;
        }
        if read_any {
            credit_reading(&mut spent_under, &mut spent_as_though, &mut credited, any, &as_though, &paid, &snow_spent);
            (any, as_though) = spend_any_now(cx, player, source, helpers);
            read_any = false;
        }
        let due = as_paid_on(any, on_any, &on, &left);
        let pool = if helpers.no_mana { ManaPool::default() } else { spendable(cx, player, source, helpers.purpose) };
        let candidates =
            if helpers.any() { pay_candidates(cx, player, source, helpers, &cost, &left, &convoking, &delved, bent) } else { Vec::new() };
        let mut decided = ways(&pool, &due);
        let x_restricted = left.x_part() > 0 && !left.x_mana.is_any();
        // Every unit that could be spent on this is, as itself and from no snow source, and nothing else could pay instead:
        // there is nothing to choose, so nothing is told apart.
        let all_spent = candidates.is_empty() && !x_restricted && as_though == [0; 6] && due.snow == 0
            && matches!(decided, Ways::One(spent) if spent == pool.0) && !cx.s().mana_from_of(player).any(|m| m.snow());
        // Mana a rule tells apart by its source (CR 106.3), by the source that produced it.
        let told = if helpers.no_mana || all_spent { Vec::new() } else { static_rules::mana_told_apart(cx.s(), cx.cards(), player, source) };
        let told_mana = told_pools(cx, player, &told);
        // Mana that may be spent as though it were another type is paid as a flow too (`ManaGroup::as_though`), and so is
        // restricted mana (CR 106.6) told apart by its source, each restriction's mana from each source a group of its own.
        let qualified = due.snow > 0 || as_though != [0; 6]
            || cx.s().mana_from_of(player).any(|m| m.snow() || m.restriction.is_some() && told.iter().any(|p| p.holds(m)));
        let groups = if qualified && !helpers.no_mana { Some(with_as_though(quality_groups(cx, player, source, helpers.purpose, &told), &as_though)) } else { None };
        // Which mana pays X's part, where only some mana may (CR 107.3, 601.2h), is the payer's choice as much as which pays
        // the rest: the pool pays the cost one way only where it pays X's part one way. Mana spent as though it were another
        // type pays X as its own type still (CR 609.4b), so a payment that may spend it so has no one way of paying X's part.
        let x_one_way = |pays: &dyn Fn(&ManaCost) -> bool| {
            if !x_restricted { Some([0; 6]) } else if any == AnyMana::No && as_though == [0; 6] && (on_any == AnyMana::No || on.x == 0) { x_paid_one_way(&due, pays) } else { None }
        };
        if let Some(groups) = &groups {
            decided = Ways::Many;
            if let Some((plan, true)) = quality_plan(groups, &due).filter(|_| candidates.is_empty() && checkpoint.is_none())
                && let Some(x) = x_one_way(&|shape| quality_plan(groups, shape).is_some())
            {
                for (group, n) in groups.iter().copied().zip(plan) {
                    if n == 0 { continue; }
                    if take_group(cx, player, group, n, &told, &mut taken, record) != n { return Err(Stop::Cancel); }
                    paid.0[group.mana as usize] += n;
                    if group.snow { snow_spent[group.mana as usize] += n; }
                    if let Some(r) = group.restriction { used |= spent_effects(cx, player, source, helpers.purpose, r); }
                }
                add_on_x(&mut on_x, Some(x));
                break;
            }
        }
        // Ordinary mana and restricted mana of a kind are different units (CR 106.6): spending only some of that kind
        // is the player's choice, even when the pool pays the cost one way. So is spending only some of the mana of a kind
        // that came from sources a rule tells apart (CR 106.3, 601.2h).
        if let Ways::One(spent) = decided
            && !told.is_empty()
        {
            let plain = cx.s().player(player).pool;
            let split = Mana::ALL.iter().any(|&m| {
                let apart: u32 = told_mana.iter().map(|(_, p)| p.get(m)).sum();
                let groups = told_mana.iter().filter(|(_, p)| p.get(m) > 0).count() + usize::from(plain.get(m) > apart);
                groups > 1 && spent[m as usize] > 0 && spent[m as usize] < pool.get(m)
            });
            if split {
                decided = Ways::Many;
            }
        }
        if let Ways::One(spent) = decided {
            let plain = cx.s().player(player).pool;
            let restricted = restricted_for(cx, player, source, helpers.purpose);
            let choice = Mana::ALL.iter().any(|&m| {
                let apart: u32 = told_mana.iter().map(|(_, p)| p.get(m)).sum();
                let kinds = restricted.iter().filter(|(_, p)| p.get(m) > 0).count()
                    + told_mana.iter().filter(|(_, p)| p.get(m) > 0).count()
                    + usize::from(plain.get(m) > apart);
                kinds > 1 && spent[m as usize] > 0 && spent[m as usize] < pool.get(m)
            });
            if choice {
                decided = Ways::Many;
            }
        }
        let x_paid = if matches!(decided, Ways::One(_)) { x_one_way(&|shape| !matches!(ways(&pool, shape), Ways::None)) } else { None };
        if matches!(decided, Ways::One(_)) && x_paid.is_none() {
            decided = Ways::Many;
        }
        let spend_pool = |cx: &mut Cx, paid: &mut ManaPool, used: &mut u8, taken: &mut Vec<ManaTaken>, spent: [u32; 6]| {
            *used |= take_mana(cx, player, source, helpers.purpose, &spent, taken, record);
            for mana in Mana::ALL {
                paid.0[mana as usize] += spent[mana as usize];
            }
        };
        if let Ways::One(spent) = decided
            && candidates.is_empty()
        {
            if checkpoint.is_none() {
                spend_pool(cx, &mut paid, &mut used, &mut taken, spent);
                add_on_x(&mut on_x, x_paid);
                break;
            }
            let Some(mana) = Mana::ALL.into_iter().find(|m| spent[*m as usize] > 0) else { break };
            let mut one = [0; 6];
            one[mana as usize] = 1;
            spend_pool(cx, &mut paid, &mut used, &mut taken, one);
            spend_noting_x(any, on_any, &mut on, &mut owed, mana, generic_paid, &convoking, &mut on_x);
            let mut left = owed;
            left.generic -= generic_paid.min(left.generic);
            if !convoked(&left, &convoking).is_zero() {
                read_any |= checkpoint_mana(cx, player, source, helpers.purpose, &mut taken, &mut tapped_to_pay, &mut helper_receipts, &mut delved, &mut checkpoint)?;
            }
            continue;
        }
        let mut options = Vec::new();
        if matches!(decided, Ways::One(_)) && checkpoint.is_none() {
            // The pool's one way of paying, which the player may take or pay some other way instead.
            options.push(ActionOption::simple(ActionKind::ConfirmCasting));
        } else if !helpers.no_mana {
            let restricted = restricted_for(cx, player, source, helpers.purpose);
            options.extend(match &groups {
                Some(groups) => quality_assign_options(groups, &due),
                None => assign_options(&cx.s().player(player).pool, &restricted, &told_mana, &due),
            });
        }
        options.extend(candidates);
        // An action whose payment has made hidden information known is not given up (`takeback::may_take_back`) - but for
        // a payment left with no other way on, which can't be completed and so is taken back (CR 601.2h, 734.1).
        if helpers.assist != AssistStep::HelperPays && (crate::takeback::may_take_back(cx.g) || options.is_empty()) {
            options.push(ActionOption::simple(ActionKind::CancelCasting));
        }
        let shown = if helpers.any() {
            let mut t = total;
            t.generic = t.generic.saturating_sub(generic_paid);
            convoked(&t, &convoking)
        } else {
            total
        };
        let ask = RequestKind::PayCosts { source, total: shown, remaining: due, options, mana_abilities: false, announcing: false, x: 0, most: 0, least: 0, loyalty: false, attackers: helpers.attackers.to_vec(), blockers: helpers.blockers_asked(), life: helpers.life + u32::from(life), governs: "", assist: helpers.assist, x_cost: None };
        // The player assisting pays for a spell that is not theirs to take back (CR 702.132a).
        let Some(answer) = cx.ask_paying(player, ask, helpers.assist != AssistStep::HelperPays)? else {
            read_any = true;
            continue;
        };
        match answer {
            Answer::Act(action) => match action.kind {
                ActionKind::AssignMana => {
                    let mana = action.mana.expect("mana");
                    if groups.is_some() {
                        let from = named_part(&told, action.source, action.rider, action.kinds);
                        let group = ManaGroup { mana, snow: action.snow, restriction: action.restriction, from, n: 1, as_though: 0 };
                        if take_group(cx, player, group, 1, &told, &mut taken, record) != 1 { return Err(Stop::Cancel); }
                        if let Some(r) = action.restriction { used |= spent_effects(cx, player, source, helpers.purpose, r); }
                        paid.0[mana as usize] += 1;
                        if action.snow { snow_spent[mana as usize] += 1; }
                        if action.pay_snow {
                            owed.snow -= 1;
                        } else if let Some(spent_as) = action.spend_as {
                            // Spent as though it were another type (CR 609.4b): it pays as that type, and is still its own -
                            // spent on X as its own (`Event::SpentOnX`).
                            let before = on_x;
                            spend_noting_x(any, on_any, &mut on, &mut owed, spent_as, generic_paid, &convoking, &mut on_x);
                            if on_x != before {
                                on_x[spent_as as usize] -= 1;
                                on_x[mana as usize] += 1;
                            }
                        } else {
                            spend_noting_x(any, on_any, &mut on, &mut owed, mana, generic_paid, &convoking, &mut on_x);
                        }
                        let mut left = owed;
                        left.generic -= generic_paid.min(left.generic);
                        if !convoked(&left, &convoking).is_zero() {
                            read_any |= checkpoint_mana(cx, player, source, helpers.purpose, &mut taken, &mut tapped_to_pay, &mut helper_receipts, &mut delved, &mut checkpoint)?;
                        }
                        continue;
                    }
                    match action.restriction {
                        // Only mana of a restriction that may pay for this (CR 106.6): `validate` holds the answer
                        // to the options, which offer no other.
                        Some(r) => {
                            used |= spent_effects(cx, player, source, helpers.purpose, r);
                            crate::takeback::spend(cx, player, Some(r), mana, 1, cantrip_state::ManaPick::Any, &mut taken, record);
                        }
                        // Mana of the source the option names, or of none a rule tells apart (CR 106.3).
                        None => {
                            let pick = match named_part(&told, action.source, action.rider, action.kinds) {
                                Some(part) => cantrip_state::ManaPick::From(part),
                                None => cantrip_state::ManaPick::Except(&told),
                            };
                            crate::takeback::spend(cx, player, None, mana, 1, pick, &mut taken, record);
                        }
                    }
                    paid.0[mana as usize] += 1;
                    spend_noting_x(any, on_any, &mut on, &mut owed, mana, generic_paid, &convoking, &mut on_x);
                    let mut left = owed;
                    left.generic -= generic_paid.min(left.generic);
                    if !convoked(&left, &convoking).is_zero() {
                        read_any |= checkpoint_mana(cx, player, source, helpers.purpose, &mut taken, &mut tapped_to_pay, &mut helper_receipts, &mut delved, &mut checkpoint)?;
                    }
                }
                ActionKind::ConfirmCasting => {
                    let Ways::One(spent) = decided else { return Err(Stop::Cancel) };
                    spend_pool(cx, &mut paid, &mut used, &mut taken, spent);
                    add_on_x(&mut on_x, x_paid);
                    break;
                }
                ActionKind::TapToPay => {
                    let id = action.source.expect("source");
                    let colors = cx.chars(id).colors;
                    // The creatures and artifacts tapped to pay are tapped as the cost is paid, all at once (CR 601.2h): their
                    // events are announced together when it is (CR 603.2c).
                    if ops::tap_quietly(cx, id) {
                        read_any = true;
                        tapped_to_pay.push(Event::Tapped { permanent: id, player });
                        let part = if action.index == PAY_CONVOKE { CostPart::Convoke }
                            else if action.index == PAY_IMPROVISE { CostPart::Improvise }
                            else if bent < helpers.waterbend { CostPart::Waterbend }
                            else { CostPart::TapForMana };
                        helper_receipts.push((id, part));
                    }
                    if action.index == PAY_CONVOKE {
                        convoking.push(colors);
                        // CR 702.51c: it convoked the spell, for "creatures that convoked it" to ask the history.
                        cx.record(Event::Convoked { creature: id, spell: source });
                    } else {
                        generic_paid += 1;
                        if action.index == PAY_WATERBEND {
                            bent += 1;
                        }
                    }
                    let mut left = owed;
                    left.generic -= generic_paid.min(left.generic);
                    if !convoked(&left, &convoking).is_zero() {
                        read_any |= checkpoint_mana(cx, player, source, helpers.purpose, &mut taken, &mut tapped_to_pay, &mut helper_receipts, &mut delved, &mut checkpoint)?;
                    }
                }
                ActionKind::ExileToPay => {
                    let id = action.source.expect("source");
                    delved.push(id);
                    generic_paid += 1;
                    let mut left = owed;
                    left.generic -= generic_paid.min(left.generic);
                    if !convoked(&left, &convoking).is_zero() {
                        read_any |= checkpoint_mana(cx, player, source, helpers.purpose, &mut taken, &mut tapped_to_pay, &mut helper_receipts, &mut delved, &mut checkpoint)?;
                    }
                }
                _ => return Err(Stop::Cancel),
            },
            _ => return Err(Stop::Cancel),
        }
    }
    // The life of the symbols paid with life rather than their mana (CR 601.2h, `SymbolLifePaid`), paid with it only while the
    // static abilities that let it still do, for this payer, as much: one whose source was sacrificed for mana in the window,
    // or another part of the cost paid first took away (CR 601.2g-h), leaves them owed as mana, and the payment is given up.
    let symbol = helpers.symbol_life;
    if symbol.life > 0 && static_rules::symbol_life(cx, player).life_of(&symbol.symbols) != Some(symbol.life) {
        return Err(Stop::Cancel);
    }
    let (life, paid_for) = if symbol.life > 0 { (life + symbol.life, symbol.paid) } else { (life, None) };
    // The life its Phyrexian symbols take, paid with the mana (CR 508.1j: all costs, no partial payment): a mana ability
    // that cost life while paying (Mana Confluence) may have left too little, which gives the whole payment up.
    if !rest_payable(cx, player, 0, life, paid_for) {
        return Err(Stop::Cancel);
    }
    if life > 0 {
        ops::pay_life(cx, player, life_paid(life));
    }
    if !taken.is_empty() {
        let cast = helpers.purpose.casting() && cx.s().obj(source).zone.is(ZoneKind::Stack);
        record_spent(cx, player, source, cast, &taken);
    }
    // A rule for paying a mana cost that is for one spell (CR 611.2a) is used up by the spell whose payment needed it.
    if on_any != AnyMana::No && any_type_part(&helpers.mana_cost) {
        credit_reading(&mut spent_under, &mut spent_as_though, &mut credited, any, &as_though, &paid, &snow_spent);
        use_up_mana_cost_spend_rule(cx, player, source, any, &spent_under, &spent_as_though, &helpers.mana_cost, &total, &convoking, generic_paid);
    }
    if on_x != [0; 6] {
        let cast = helpers.purpose.casting() && cx.s().obj(source).zone.is(ZoneKind::Stack);
        for mana in Mana::ALL.into_iter().filter(|&m| on_x[m as usize] > 0) {
            cx.record(Event::SpentOnX { player, on: source, cast, mana, n: on_x[mana as usize] });
        }
    }
    commit_mana_helpers(cx, source, scope, &mut tapped_to_pay, &mut helper_receipts, &mut delved);
    Ok((paid, used))
}

/// Counts the mana `paid` (and `snow` of it) that `credited` does not yet count as spent under the reading `under` holds
/// (`pay_mana_inner`'s `spent_under`).
fn credit_spent(under: &mut (ManaPool, [u32; 6]), credited: &mut (ManaPool, [u32; 6]), paid: &ManaPool, snow: &[u32; 6]) {
    for m in 0..6 {
        under.0.0[m] += paid.0[m] - credited.0.0[m];
        under.1[m] += snow[m] - credited.1[m];
    }
    *credited = (*paid, *snow);
}

/// `credit_spent` under the reading `any`, or - where some type could be spent as though it were another (`as_though`) - apart,
/// with what each type of it could stand for then (`paid_with`'s `wider`): every type `any` lets, and those it could be spent
/// as though it were (CR 609.4b).
#[allow(clippy::too_many_arguments)]
fn credit_reading(spent_under: &mut [(ManaPool, [u32; 6]); 3], spent_as_though: &mut Vec<(AnyMana, [u8; 6], ManaPool, [u32; 6])>, credited: &mut (ManaPool, [u32; 6]), any: AnyMana, as_though: &[u8; 6], paid: &ManaPool, snow: &[u32; 6]) {
    if *as_though == [0; 6] {
        return credit_spent(&mut spent_under[any as usize], credited, paid, snow);
    }
    let mut under = (ManaPool::default(), [0u32; 6]);
    credit_spent(&mut under, credited, paid, snow);
    if under.0 != ManaPool::default() {
        let wide = stands_for(any);
        spent_as_though.push((any, as_though.map(|t| t | wide), under.0, under.1));
    }
}

/// What a unit spent under the reading `any` stands for besides its own type (`paid_with`'s `wider`): any color, any type, or
/// nothing more.
pub(crate) fn stands_for(any: AnyMana) -> u8 {
    match any {
        AnyMana::No => 0,
        AnyMana::Color => 0b0001_1111,
        AnyMana::Type => 0b0011_1111,
    }
}

/// `x`, the mana of each type a payment made one way spent on X's part (`x_paid_one_way`), added to what it has spent on it.
fn add_on_x(on_x: &mut [u32; 6], x: Option<[u32; 6]>) {
    for (spent, n) in on_x.iter_mut().zip(x.unwrap_or_default()) {
        *spent += n;
    }
}

/// Whether `pool` pays `owed` now, however its symbols that can be paid in more than one way are paid (CR 118.13): each
/// Phyrexian symbol with its color or 2 life, a hybrid one with either color or 2 life, at most `life_room` life between
/// them (CR 107.4f), and each monocolored hybrid symbol with its color or {2} (CR 107.4e). Symbols of one kind and color are alike, so each choice is how many of them
/// are paid each way. `any`: the payer may spend mana as though it were mana of any color or type for it (CR 609.4b), so once
/// those symbols are announced each one it covers is paid with any mana (`AnyMana::view`), as `pay_mana_used` pays it.
pub(crate) fn pool_pays(pool: &ManaPool, owed: &ManaCost, life_room: i32, any: AnyMana) -> bool {
    pool_announcements_pay(owed, life_room, any, &|cost| !matches!(ways(pool, cost), Ways::None))
}

/// Whether `f` holds for `cost` with some of its symbols paid with life rather than mana as `rules` let them be (CR 601.2h,
/// `announce_symbol_life`: K'rrik's), at most `budget` life between them, the rest left as mana: each choice of how many of
/// each kind a rule reaches (a colored symbol's type, a hybrid symbol's pair) that no further symbol would fit into, since
/// paying more with life never asks more mana. `f` is given the cost left and the life the symbols take. Advice: the payment
/// asks the real choice.
pub(crate) fn symbols_paid_with_life(cost: &ManaCost, rules: &static_rules::SymbolLife, budget: u64, f: &mut dyn FnMut(&ManaCost, u64) -> bool) -> bool {
    // A monocolored hybrid symbol of a color reached ({2/B}) not yet announced: as {B}, which life may then pay, or as {2},
    // which it may not (CR 601.2b, K'rrik's ruling) - how many of them each way, since they are alike.
    if let Some(c) = (0..5).find(|&c| cost.twobrid[c] > 0 && rules.of(Color::ALL[c].mana()).is_some()) {
        let n = cost.twobrid[c];
        return (0..=n).rev().any(|k| {
            let mut next = *cost;
            next.twobrid[c] = 0;
            next.symbols[Color::ALL[c].mana() as usize] += k;
            next.add_generic(2 * (n - k));
            symbols_paid_with_life(&next, rules, budget, f)
        });
    }
    // Each kind reached: the symbol, how many the cost has, and the life each takes.
    let mut kinds: Vec<((Mana, Mana), u32, u64)> = Vec::new();
    for m in Mana::ALL {
        if let Some(life) = rules.of(m).filter(|_| cost.symbols[m as usize] > 0) {
            kinds.push(((m, m), cost.symbols[m as usize], u64::from(life)));
        }
    }
    for (pair, n) in cost.hybrid.kinds() {
        if let Some(life) = rules.of_symbol(pair) {
            kinds.push((pair, n, u64::from(life)));
        }
    }
    if kinds.is_empty() {
        return f(cost, 0);
    }
    fn go(at: usize, rest: ManaCost, left: u64, budget: u64, kinds: &[((Mana, Mana), u32, u64)], f: &mut dyn FnMut(&ManaCost, u64) -> bool) -> bool {
        let Some(&((a, b), n, life)) = kinds.get(at) else {
            // Only a choice no further symbol fits into: one with room for another pays no more mana than this.
            let more = kinds.iter().any(|&((a, b), _, life)| life <= left && if a == b { rest.symbols[a as usize] > 0 } else { rest.hybrid.count((a, b)) > 0 });
            return !more && f(&rest, budget - left);
        };
        let most = u64::from(n).min(left / life) as u32;
        (0..=most).rev().any(|k| {
            let mut next = rest;
            if a == b { next.symbols[a as usize] -= k; } else { next.hybrid.remove_n((a, b), k); }
            go(at + 1, next, left - u64::from(k) * life, budget, kinds, f)
        })
    }
    go(0, *cost, budget, budget, &kinds, f)
}

pub(crate) fn pool_announcements_pay(owed: &ManaCost, life_room: i32, any: AnyMana, pays: &impl Fn(&ManaCost) -> bool) -> bool {
    fn go(rest: ManaCost, life_room: i32, any: AnyMana, at: usize, pays: &impl Fn(&ManaCost) -> bool) -> bool {
        if at == 10 {
            // Then each pair's hybrid Phyrexian symbols (CR 107.4f): how many are paid with 2 life, the rest with mana of
            // either color, as their two-color hybrid symbols.
            return if rest.hybrid_phyrexian == [0; 10] { pays(&any.view(&rest)) } else { go_hybrid(rest, life_room, any, 0, pays) };
        }
        let (color, phyrexian) = (at % 5, at < 5);
        let n = if phyrexian { rest.phyrexian[color] } else { rest.twobrid[color] };
        let mana = Color::ALL[color].mana() as usize;
        // `other` of them paid the other way: with 2 life, or with {2}.
        (0..=n).any(|other| {
            let mut next = rest;
            next.symbols[mana] += n - other;
            let room = if phyrexian {
                next.phyrexian[color] = 0;
                life_room - 2 * other as i32
            } else {
                next.twobrid[color] = 0;
                next.add_generic(2 * other);
                life_room
            };
            room >= 0 && go(next, room, any, at + 1, pays)
        })
    }
    fn go_hybrid(rest: ManaCost, life_room: i32, any: AnyMana, pair: usize, pays: &impl Fn(&ManaCost) -> bool) -> bool {
        if pair == 10 {
            return pays(&any.view(&rest));
        }
        let n = rest.hybrid_phyrexian[pair];
        (0..=n).any(|life| {
            let mut next = rest;
            next.hybrid_phyrexian[pair] = 0;
            let room = life_room - 2 * life as i32;
            next.hybrid.add(ManaCost::hybrid_phyrexian_pair(pair), u32::from(n - life));
            room >= 0 && go_hybrid(next, room, any, pair + 1, pays)
        })
    }
    go(*owed, life_room, any, 0, pays)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::priority_options;
    use crate::cast::ways::tests::{BEAR, cx, EXILER, ME, table, THEM};
    use crate::mana::search::spent_as;

    /// "Spend this mana only to cast your commander" (Queen's Diamond, CR 106.6): your commander is a commander you own (CR
    /// 903.3d). A commander exiled and cast by a player who does not own it - here through a permission to cast cards in exile -
    /// is not that player's commander: their {G}{G} so restricted neither has it offered nor says it may pay for it, where the
    /// owner's does both.
    #[test]
    fn mana_for_your_commander_pays_for_a_commander_you_own_and_not_another_players() {
        for owner in [ME, THEM] {
            let (mut game, ids) = table(&[(&EXILER, Zone::BATTLEFIELD, ME), (&BEAR, Zone::exile(owner), owner)]);
            let bear = ids[1];
            game.state.update_obj(bear, |obj| obj.commander = true);
            game.state.add_mana(ME, Mana::G, 2, ids[0], Some(ManaRestriction::YourCommander), ManaLasts::Step, false);
            let mut cx = cx(&mut game);
            let offered = priority_options(&mut cx, ME).iter().any(|o| o.kind == ActionKind::CastSpell && o.source == Some(bear));
            assert_eq!(offered, owner == ME, "the cast is offered for the restricted mana only to the commander's owner ({owner:?})");
            let ManaPayment::Spell { commander, .. } = spell_payment(&cx, ME, bear, false, false) else { panic!("a spell's payment") };
            assert_eq!(commander, owner == ME, "the spell is the payer's commander only if the payer owns it ({owner:?})");
        }
    }

    #[test]
    fn mana_of_any_type_pays_a_symbol_before_the_generic_mana() {
        // CR 609.4b: mana of any type pays {1}{U}{C} as {3}, and a unit pays its own symbol, then another, the generic
        // last, which is left for delve or improvise (CR 702.66a, 702.126a).
        let mut owed = mana("{1}{U}{C}");
        assert_eq!(AnyMana::Type.view(&owed), mana("{3}"));
        spend_as(AnyMana::Type, &mut owed, Mana::C);
        assert_eq!(owed, mana("{1}{U}"));
        spend_as(AnyMana::Type, &mut owed, Mana::R);
        assert_eq!(owed, mana("{1}"));
        // A unit of another type pays {C} itself, which as though of any color it does not.
        let mut owed = mana("{C}");
        spend_as(AnyMana::Type, &mut owed, Mana::R);
        assert_eq!(owed, ManaCost::ZERO);
        let mut owed = mana("{C}");
        spend_as(AnyMana::Color, &mut owed, Mana::R);
        assert_eq!(owed, mana("{C}"));
        // As though of any color, mana pays no {C} (Mycosynth Lattice's ruling): red pays the {U} and then the generic.
        let mut owed = mana("{1}{U}{C}");
        assert_eq!(AnyMana::Color.view(&owed), mana("{2}{C}"));
        spend_as(AnyMana::Color, &mut owed, Mana::R);
        spend_as(AnyMana::Color, &mut owed, Mana::R);
        assert_eq!(owed, mana("{C}"));
    }

    #[test]
    fn a_rule_on_the_mana_cost_reaches_its_share_of_the_total_alone() {
        // CR 609.4b, 601.2f: Muck Rats' {B} under Derelor's {B} more is {B}{B}, of which one {B} is the mana cost's; mana of
        // any type pays that one, and the increase is still paid with black.
        let (share, total) = (mana("{B}"), mana("{B}{B}"));
        assert_eq!(as_paid_on(AnyMana::No, AnyMana::Type, &share, &total), mana("{1}{B}"));
        // {C} is a type and no color (CR 106.1b): any type pays it, as though of any color it does not.
        assert_eq!(as_paid_on(AnyMana::No, AnyMana::Type, &mana("{C}"), &mana("{1}{C}")), mana("{2}"));
        assert_eq!(as_paid_on(AnyMana::No, AnyMana::Color, &mana("{C}"), &mana("{1}{C}")), mana("{1}{C}"));
        // A share the total no longer has (a reduction took it, Morophon's ruling) is no part of it.
        assert_eq!(as_paid_on(AnyMana::No, AnyMana::Type, &mana("{G}{G}"), &mana("{G}")), mana("{1}"));
        // No rule: the total as it is.
        assert_eq!(as_paid_on(AnyMana::No, AnyMana::No, &share, &total), total);
        // A hybrid symbol of the share is paid as generic; one of an additional cost is not.
        assert_eq!(as_paid_on(AnyMana::No, AnyMana::Type, &mana("{G/W}"), &mana("{G/W}{U/R}")), mana("{1}{U/R}"));
    }

    #[test]
    fn mana_spent_on_the_mana_cost_pays_what_only_its_own_type_may_first() {
        // CR 609.4b: owed {B}{B}, one the mana cost's. Black pays the increase's {B}, whatever mana could pay the other.
        let (mut share, mut owed) = (mana("{B}"), mana("{B}{B}"));
        spend_on(AnyMana::No, AnyMana::Type, &mut share, &mut owed, Mana::B);
        assert_eq!((owed, share), (mana("{B}"), mana("{B}")));
        // Red pays the mana cost's {B}, which the share loses.
        spend_on(AnyMana::No, AnyMana::Type, &mut share, &mut owed, Mana::R);
        assert_eq!((owed, share), (ManaCost::ZERO, ManaCost::ZERO));
        // With the increase's {B} left, red can only pay the share's: then nothing pays the increase but black.
        let (mut share, mut owed) = (mana("{B}"), mana("{1}{B}{B}"));
        spend_on(AnyMana::No, AnyMana::Type, &mut share, &mut owed, Mana::R);
        assert_eq!((owed, share), (mana("{1}{B}"), ManaCost::ZERO));
        // A hybrid symbol of the increase is paid before the share's of the same pair.
        let (mut share, mut owed) = (mana("{G/W}"), mana("{G/W}{G/W}"));
        spend_on(AnyMana::No, AnyMana::Type, &mut share, &mut owed, Mana::G);
        let pairs = |c: &ManaCost| c.hybrid.len();
        assert_eq!((pairs(&owed), pairs(&share)), (1, 1));
        spend_on(AnyMana::No, AnyMana::Type, &mut share, &mut owed, Mana::U);
        assert_eq!((owed, share), (ManaCost::ZERO, ManaCost::ZERO));
        // Mana as though of any color for the whole total (Mycosynth Lattice) pays a symbol it covers before the share's,
        // which colorless mana could then still pay.
        let (mut share, mut owed) = (mana("{G}"), mana("{G}{U}"));
        spend_on(AnyMana::Color, AnyMana::Type, &mut share, &mut owed, Mana::G);
        assert_eq!((owed, share), (mana("{G}"), mana("{G}")));
        spend_on(AnyMana::Color, AnyMana::Type, &mut share, &mut owed, Mana::C);
        assert_eq!(owed, ManaCost::ZERO);
    }

    #[test]
    fn a_rule_for_one_spell_is_needed_only_where_the_mana_spent_could_not_pay_without_it() {
        // CR 609.4b: which symbol each unit paid is no part of the payment. {1}{G} paid with blue and green needed nothing;
        // paid with two blue it needed the rule.
        let (share, total) = (mana("{1}{G}"), mana("{1}{G}"));
        let pool = |w: u32, u: u32, g: u32| ManaPool([w, u, 0, 0, g, 0]);
        assert!(paid_with(AnyMana::No, AnyMana::No, &share, &total, &pool(0, 1, 1), &[0; 6], &[], &[], 0));
        assert!(!paid_with(AnyMana::No, AnyMana::No, &share, &total, &pool(0, 2, 0), &[0; 6], &[], &[], 0));
        assert!(paid_with(AnyMana::No, AnyMana::Type, &share, &total, &pool(0, 2, 0), &[0; 6], &[], &[], 0));
        // A green-and-white creature that convoked (CR 702.51a) pays the {G}, so blue paid only the generic mana.
        let gw = ColorSet::NONE.with(Color::Green).with(Color::White);
        assert!(paid_with(AnyMana::No, AnyMana::No, &share, &total, &pool(0, 1, 0), &[0; 6], &[], &[gw], 0));
        // {G}{W} with that creature and green mana: the creature pays the {W}, the green the {G}.
        assert!(paid_with(AnyMana::No, AnyMana::No, &mana("{G}{W}"), &mana("{G}{W}"), &pool(0, 0, 1), &[0; 6], &[], &[gw], 0));
        // A {S} symbol takes mana from a snow source (CR 107.4h): the green spent on {S}{G} was from snow, the blue not.
        let snowy = ManaCost { snow: 1, ..mana("{G}") };
        let snow_g = [0, 0, 0, 0, 1, 0];
        assert!(!paid_with(AnyMana::No, AnyMana::No, &mana("{G}"), &snowy, &pool(0, 1, 1), &snow_g, &[], &[], 0));
        assert!(paid_with(AnyMana::No, AnyMana::No, &mana("{G}"), &snowy, &pool(0, 1, 1), &[0, 1, 0, 0, 0, 0], &[], &[], 0));
        // What delve or improvise paid is generic mana's (CR 702.66a, 702.126a).
        assert!(paid_with(AnyMana::No, AnyMana::No, &share, &total, &pool(0, 0, 1), &[0; 6], &[], &[], 1));
    }

    #[test]
    fn mana_spent_while_a_wider_rule_held_pays_what_it_could_as_it_was_spent() {
        // CR 609.4b, 611.3a: {1}{G} paid with two blue, one spent while mana could be spent as though it were any color (a
        // Mycosynth Lattice since sacrificed) - that unit could pay the {G}, so the payment needed no rule for one spell. Both
        // spent after the Lattice left, it did.
        let (share, total) = (mana("{1}{G}"), mana("{1}{G}"));
        let blue = |n: u32| ManaPool([0, n, 0, 0, 0, 0]);
        let color = [stands_for(AnyMana::Color); 6];
        let any_type = [stands_for(AnyMana::Type); 6];
        assert!(paid_with(AnyMana::No, AnyMana::No, &share, &total, &blue(1), &[0; 6], &[(color, blue(1), [0; 6])], &[], 0));
        assert!(!paid_with(AnyMana::No, AnyMana::No, &share, &total, &blue(2), &[0; 6], &[], &[], 0));
        // Mana as though it were of any color pays no {C} (CR 105.1); mana of any type does (CR 106.1b).
        let (share, total) = (mana("{1}{C}"), mana("{1}{C}"));
        assert!(!paid_with(AnyMana::No, AnyMana::No, &share, &total, &blue(1), &[0; 6], &[(color, blue(1), [0; 6])], &[], 0));
        assert!(paid_with(AnyMana::No, AnyMana::No, &share, &total, &blue(1), &[0; 6], &[(any_type, blue(1), [0; 6])], &[], 0));
    }

    #[test]
    fn mana_spent_as_though_it_were_another_type_pays_what_that_type_could() {
        // CR 609.4b: {R} paid with a white unit spent while it could be spent as though it were red (Sunglasses of Urza): it
        // could pay the {R}, so the payment needed no rule for one spell; a white unit spent without that, or a blue one
        // spent with it (only white stands for red), could not.
        let (share, total) = (mana("{R}"), mana("{R}"));
        let white = ManaPool([1, 0, 0, 0, 0, 0]);
        let blue = ManaPool([0, 1, 0, 0, 0, 0]);
        let mut white_as_red = [0u8; 6];
        white_as_red[Mana::W as usize] = 1 << Mana::R as u8;
        assert!(paid_with(AnyMana::No, AnyMana::No, &share, &total, &ManaPool::default(), &[0; 6], &[(white_as_red, white, [0; 6])], &[], 0));
        assert!(!paid_with(AnyMana::No, AnyMana::No, &share, &total, &white, &[0; 6], &[], &[], 0));
        assert!(!paid_with(AnyMana::No, AnyMana::No, &share, &total, &ManaPool::default(), &[0; 6], &[(white_as_red, blue, [0; 6])], &[], 0));
    }

    #[test]
    fn a_unit_spent_as_though_it_were_another_type_is_offered_only_where_that_pays_more() {
        // CR 609.4b: white as though red is offered for an {R}, a red hybrid without white, and X's part only red may pay;
        // not for generic mana (white pays that as itself) nor for {R/W} (white pays it as its own half).
        assert!(pays_only_as(&mana("{R}"), Mana::W, Mana::R));
        assert!(pays_only_as(&mana("{R/G}"), Mana::W, Mana::R));
        assert!(!pays_only_as(&mana("{2}"), Mana::W, Mana::R));
        assert!(!pays_only_as(&mana("{R/W}"), Mana::W, Mana::R));
        let x = ManaCost::ZERO.plus_x(2, XMana::only(Mana::R));
        assert!(pays_only_as(&x, Mana::W, Mana::R));
        assert!(!pays_only_as(&ManaCost::ZERO.plus_x(2, XMana::either(Mana::W, Mana::R)), Mana::W, Mana::R));
        // A unit's widening reaches every type each of its types may be spent as (`spent_as`).
        let mut white_as_red = [0u8; 6];
        white_as_red[Mana::W as usize] = 1 << Mana::R as u8;
        assert_eq!(spent_as(&white_as_red, 1 << Mana::W as u8), 1 << Mana::W as u8 | 1 << Mana::R as u8);
        assert_eq!(spent_as(&white_as_red, 1 << Mana::U as u8), 1 << Mana::U as u8);
    }

    /// CR 702.51a: each creature tapped for convoke pays a hybrid symbol of a color it has, whichever of the cost's symbols
    /// it is - the fifth and sixth too (Oversoul of Dusk's {G/W}{G/W}{G/W}{G/W}{G/W}, convoke granted by Wand of the
    /// Worldsoul, and a kicker's {W/U} beside it); only what no creature paid is left.
    #[test]
    fn convoke_pays_every_hybrid_symbol_of_a_cost() {
        let white = ColorSet::NONE.with(Color::White);
        let cost = mana("{G/W}{G/W}{G/W}{G/W}{G/W}{W/U}");
        assert_eq!(convoked(&cost, &[white; 6]), ManaCost::ZERO);
        let left = convoked(&cost, &[white; 5]);
        assert_eq!((left.hybrid.len(), left.mana_value()), (1, 1));
    }
}
