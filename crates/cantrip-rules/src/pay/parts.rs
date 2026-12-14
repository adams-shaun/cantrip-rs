//! The parts of a cost other than mana, each its own way: what may pay it, choosing that, and paying it (CR 601.2h).

use cantrip_api::*;

use crate::{counters, Cx, ops, R, static_rules, Stop};
use crate::cast::cost::{change_any, cost_change_sources};
use crate::layers::live;
use crate::pay::offer::{assign_parts, cards_represented, mana_feed};

/// The atomic cost components, in declaration order.
pub(crate) fn atomic_costs<'a>(cost: &'a Cost, out: &mut Vec<&'a Cost>) {
    if cost.components.is_empty() { out.push(cost); } else { for c in cost.components { atomic_costs(c, out); } }
}

/// `atomic_costs` as an iterator, allocating nothing for a cost of one part (nearly every cost).
pub(crate) fn parts_of<'a>(cost: &'a Cost) -> impl Iterator<Item = &'a Cost> + 'a {
    let flat = (!cost.components.is_empty()).then(|| {
        let mut parts = Vec::new();
        atomic_costs(cost, &mut parts);
        parts
    });
    let single = flat.is_none().then_some(cost);
    single.into_iter().chain(flat.into_iter().flatten())
}

/// The largest X a source-counter payment can take (CR 118.3), shared by Tetravus's resolving payment and the
/// storage lands' activations. Fixed removals consume their counters first; repeated variable components share X.
/// A departed incarnation or phased-out source supplies no counters. No mana-X picker limit applies to this count.
/// `None` when the fixed removals alone take more counters than the source has: no X at all is payable (CR 118.3).
pub(crate) fn source_counter_x_limit(cx: &Cx, source: ObjectId, kind: CounterKind, cost: &Cost) -> Option<u32> {
    let obj = cx.s().obj(source);
    // A count of counters is never below none (`Obj::remove_counters` stops there; the put path adds no negative count).
    let available = if live(cx.s(), source) && !obj.zone.is(ZoneKind::PhasedOut) { obj.counters(kind) as u32 } else { 0 };
    let (fixed, copies) = parts_of(cost).fold((0u32, 0u32), |(fixed, copies), part| {
        let n = part.remove_counters.filter(|(k, _)| *k == kind).map_or(0, |(_, n)| u32::from(n));
        let variable = matches!(part.variable, Some(VariableCost::RemoveAnyNumberOfCounters(k)) if k == kind);
        (fixed + n, copies + u32::from(variable))
    });
    if fixed > available {
        return None;
    }
    // A cost made of parts whose own variable part is only the whole's still removes X once.
    let copies = if copies == 0 { 1 } else { copies };
    Some((available - fixed) / copies)
}

/// `source_counter_x_limit` for a cost whose variable part removes counters from its source; `None` for any other cost.
pub(crate) fn source_counter_x_cost(cx: &Cx, source: ObjectId, cost: &Cost) -> Option<Option<u32>> {
    let Some(VariableCost::RemoveAnyNumberOfCounters(kind)) = cost.variable else { return None };
    Some(source_counter_x_limit(cx, source, kind, cost))
}

/// How many atomic parts `cost` has (`atomic_costs`).
pub(super) fn part_count(cost: &Cost) -> usize {
    if cost.components.is_empty() { 1 } else { cost.components.iter().map(part_count).sum() }
}

/// Which atomic component names the permanent whose producible mana the ability refers to.
pub(super) fn color_sacrifice_component(def: &ActivatedDef) -> Option<usize> {
    let mut parts = Vec::new();
    atomic_costs(&def.cost, &mut parts);
    let sacrifices = |part: &&Cost| part.sacrifice_self || part.sacrifice_granter
        || !part.tap_permanents && part.permanents.is_some_and(|p| p.count > 0 && p.action == PermanentAction::Sacrifice);
    match def.colors_from_sacrifice_component {
        Some(component) => parts.get(component).filter(|part| sacrifices(part)).map(|_| component),
        None => {
            let mut matches = parts.iter().enumerate().filter(|(_, part)| sacrifices(part));
            let first = matches.next().map(|(index, _)| index);
            let ambiguous = matches.next().is_some();
            debug_assert!(!ambiguous, "a mana ability with multiple sacrifice components must specify which determines its colors");
            if ambiguous { None } else { first }
        }
    }
}

/// What craft may exile as its materials (CR 702.167a): the permanents the payer controls, then the cards in their
/// graveyard, that pass the materials' filter, the source apart (it is exiled as itself, not as a material).
pub(super) fn material_candidates(cx: &Cx, source: ObjectId, controller: PlayerId, m: &Materials, by: Option<Linked>) -> Vec<ObjectId> {
    let asker = Asker { instance: None, source, controller, by, spell: false };
    let mut out = cx.permanents_of(controller);
    // Cards in the graveyard: a token put there (a Treasure sacrificed for the mana) is no card, and ceases to exist there
    // (CR 111.7, 704.5d).
    out.extend(cx.s().zone(Zone::graveyard(controller)).iter().copied().filter(|&id| !cx.s().obj(id).token));
    out.retain(|&id| id != source && (m.filter)(cx, &asker, id));
    out
}

/// Chooses craft's materials (CR 702.167a, 601.2h), always asked, even when the choice is forced: exactly `count` of
/// them, or `count` or more. Too few left to choose among (one gone since the ability was offered) is a cost that can't
/// be paid, and the activation is taken back.
pub(super) fn choose_materials(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost, by: Option<Linked>) -> R<Vec<ObjectId>> {
    let Some(m) = cost.materials else { return Ok(Vec::new()) };
    // The source is exiled with them: one a mana ability moved while paying can't be (CR 601.2h).
    if !live(cx.s(), source) {
        return Err(Stop::Cancel);
    }
    let cards = material_candidates(cx, source, player, m, by);
    if cards.len() < m.count as usize {
        return Err(Stop::Cancel);
    }
    // Materials named one by one: each asked in turn among what is left that passes its filter and still leaves each later
    // one a separate object, so no choice offered is one that can't be finished. With none (one gone since the ability was
    // offered) the cost can't be paid, and the activation is taken back (CR 602.2b, 601.2h).
    if !m.parts.is_empty() {
        let asker = Asker { instance: None, source, controller: player, by, spell: false };
        let mut chosen: Vec<ObjectId> = Vec::new();
        for (i, part) in m.parts.iter().enumerate() {
            let left: Vec<ObjectId> = cards
                .iter()
                .copied()
                .filter(|&c| {
                    !chosen.contains(&c) && (part.filter)(cx, &asker, c) && {
                        let mut used: Vec<ObjectId> = chosen.iter().copied().chain(std::iter::once(c)).collect();
                        assign_parts(cx, &asker, &m.parts[i + 1..], &cards, &mut used)
                    }
                })
                .collect();
            if left.is_empty() {
                return Err(Stop::Cancel);
            }
            let ask = RequestKind::Craft { source, cards: left, minimum: 1, maximum: 1, quality: part.quality };
            match cx.ask_core(player, ask, true)? {
                Answer::Cards(one) => chosen.extend(one),
                _ => return Err(Stop::Cancel),
            }
        }
        return Ok(chosen);
    }
    let maximum = if m.or_more { u32::try_from(cards.len()).unwrap_or(u32::MAX) } else { u32::from(m.count) };
    let ask = RequestKind::Craft { source, cards, minimum: u32::from(m.count), maximum, quality: m.quality };
    match cx.ask_core(player, ask, true)? {
        Answer::Cards(cards) => Ok(cards),
        _ => Err(Stop::Cancel),
    }
}

/// Pays craft's exile (CR 702.167a): the source and the materials chosen, from the battlefield and the graveyard, all at
/// once (CR 601.2h). The source goes first, so the history holds it and then the materials, just before the activation:
/// what `cantrip_mechanics::craft` reads to find the exiled cards used to craft a permanent (CR 702.167c).
pub(super) fn pay_materials(cx: &mut Cx, source: ObjectId, chosen: &[ObjectId]) {
    // Nothing that is no longer the object it was is moved (CR 400.7).
    let moves: Vec<ops::Moving> = std::iter::once(source)
        .chain(chosen.iter().copied())
        .filter(|&id| live(cx.s(), id))
        .map(|id| ops::Moving::to(id, Zone::exile(cx.s().obj(id).owner)))
        .collect();
    ops::move_together(cx, &moves, ZoneReason::Exile);
}

/// What a cost that beholds may choose among (CR 701.4a): the permanents its payer controls and the cards in their hand
/// that pass the filter, `except` apart - a spell's card, judged in the hand before it is cast (it is on the stack by the
/// time the cost is paid). An activated ability's source is no exception: a permanent may behold itself.
pub(crate) fn behold_candidates(cx: &Cx, except: Option<ObjectId>, controller: PlayerId, cost: &Cost, source: ObjectId, by: Option<Linked>) -> Vec<ObjectId> {
    let Some((_, filter, _)) = cost.behold else { return Vec::new() };
    let asker = Asker { instance: None, source, controller, by, spell: false };
    let mut out = cx.permanents_of(controller);
    out.extend(cx.s().zone(Zone::hand(controller)).iter().copied());
    out.retain(|&id| Some(id) != except && filter(cx, &asker, id));
    out
}

/// The creature types that `n` of `have`, the cards a cost may behold, share (`Cost::behold_type`): the ones the cost can be
/// announced with (CR 601.2b-c), in `Subtype::CREATURE_TYPES` order.
pub(super) fn behold_types(cx: &Cx, have: &[ObjectId], n: u8) -> Vec<Subtype> {
    let chars: Vec<Chars> = have.iter().map(|&id| cx.chars(id)).collect();
    Subtype::CREATURE_TYPES.into_iter().filter(|&t| chars.iter().filter(|c| c.has_subtype(t)).count() >= n as usize).collect()
}

/// Chooses what a cost beholds (CR 701.4a, 601.2h), always asked, even when the choice is forced.
pub(crate) fn choose_behold(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost) -> R<Vec<ObjectId>> {
    Ok(choose_behold_of(cx, player, source, cost)?.0)
}

/// `choose_behold`, and the creature type chosen first where the cost names one (`Cost::behold_type`, CR 601.2b-c): of the
/// types `n` of the cards it may behold share, always asked. The cards beheld all have it.
fn choose_behold_of(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost) -> R<(Vec<ObjectId>, Option<Subtype>)> {
    choose_behold_apart(cx, player, source, cost, &[], &[], None)
}

/// `choose_behold_of` within a payment: none of `taken`, what the payment's other parts paid with, is exiled again (CR 118.3),
/// and none of `moving`, what its parts still to be carried out at the commit will move (`Deferred::moving`), is there to
/// behold.
pub(super) fn choose_behold_apart(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost, taken: &[ObjectId], moving: &[ObjectId], by: Option<Linked>) -> R<(Vec<ObjectId>, Option<Subtype>)> {
    let Some((n, _, _)) = cost.behold else { return Ok((Vec::new(), None)) };
    let mut eligible = behold_candidates(cx, None, player, cost, source, by);
    if cost.behold_exile { eligible.retain(|id| !taken.contains(id)); }
    eligible.retain(|id| !moving.contains(id));
    let mut announced = None;
    if cost.behold_type {
        let choices = behold_types(cx, &eligible, n);
        let ask = RequestKind::ChooseSubtype { source, choices, purpose: WordUse::Chosen };
        let Answer::Subtype(chosen) = cx.ask_core(player, ask, true)? else { return Err(Stop::Cancel) };
        eligible.retain(|&id| cx.chars(id).has_subtype(chosen));
        announced = Some(chosen);
    }
    let ask = RequestKind::choose_cards(source, Purpose::Behold, eligible.clone(), eligible, u32::from(n), false, "");
    match cx.ask_core(player, ask, true)? {
        Answer::Cards(cards) => Ok((cards, announced)),
        _ => Err(Stop::Cancel),
    }
}

/// Pays the behold part of a cost (CR 701.4a): each card chosen from the hand is revealed; a permanent is only chosen.
/// With `exile` ("behold a Kithkin and exile it"), each chosen is then exiled, linked to `spell` and so to the permanent it
/// becomes (CR 607.2q), and none stays revealed on the stack: they are in exile. Returns the cards revealed.
pub(crate) fn pay_behold(cx: &mut Cx, player: PlayerId, spell: ObjectId, exile: bool, chosen: &[ObjectId]) -> Vec<ObjectId> {
    let revealed: Vec<ObjectId> = chosen.iter().copied().filter(|&id| cx.s().obj(id).zone.is(ZoneKind::Hand)).collect();
    if !revealed.is_empty() {
        Game::reveal(cx, player, &revealed);
    }
    if exile && !chosen.is_empty() {
        let by = Query::text_linked(cx, spell);
        ops::exile_with(cx, chosen, by, false);
        return Vec::new();
    }
    revealed
}

/// What a cost that chooses an object may choose among (`Cost::choose`, CR 601.2h): the permanents on the battlefield and the
/// cards in exile that pass its filter, which says whose. The spell's own card is in neither as it is judged, from where it
/// is cast, or chosen, on the stack.
pub(super) fn choose_candidates(cx: &Cx, controller: PlayerId, cost: &Cost, source: ObjectId, by: Option<Linked>, spell: bool) -> Vec<ObjectId> {
    let Some((filter, _)) = cost.choose else { return Vec::new() };
    let asker = Asker { instance: None, source, controller, by, spell };
    let mut out = cx.s().zone(Zone::BATTLEFIELD).to_vec();
    for p in cx.s().seats() {
        out.extend(cx.s().zone(Zone::exile(p)).iter().copied());
    }
    out.retain(|&id| filter(cx, &asker, id));
    out
}

/// Chooses the object a spell's cost chooses (`Cost::choose`, CR 601.2h), always asked, even when the choice is forced.
/// None for a cost without one.
pub(super) fn choose_object(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost, by: Option<Linked>, spell: bool) -> R<Option<ObjectId>> {
    let Some((_, name)) = cost.choose else { return Ok(None) };
    let eligible = choose_candidates(cx, player, cost, source, by, spell);
    if eligible.is_empty() {
        return Err(Stop::Cancel);
    }
    let ask = RequestKind::choose_cards(source, Purpose::Choose, eligible.clone(), eligible, 1, false, name);
    match cx.ask_core(player, ask, true)? {
        Answer::Cards(cards) => Ok(cards.first().copied()),
        _ => Err(Stop::Cancel),
    }
}

/// The objects the cost or announcement of the spell or ability at `at` on the stack chose or revealed, added to its
/// `StackItem::members`: the object a spell's cost chose (`Cost::choose`), which its effect names, and the cards revealed
/// from a hand (behold, CR 701.4a; splice, CR 702.47a), as they stay revealed until it leaves the stack (CR 701.20a,
/// `ops::seen_by_all`).
pub(super) fn add_revealed_to_item(cx: &mut Cx, at: usize, revealed: &[ObjectId]) {
    if revealed.is_empty() {
        return;
    }
    let mut with = cx.s().stack[at];
    let mut objects = cx.s().members(with.members).to_vec();
    objects.extend_from_slice(revealed);
    with.members = cx.st().members_push(&objects);
    cx.st().stack_set(at, with);
}

/// The creatures a cost that blights may put its counters on (CR 701.68a): not one that can't have -1/-1 counters put on it
/// (CR 101.2, 118.3: Melira, Sylvok Outcast; Solemnity's ruling).
pub(crate) fn blight_candidates(cx: &Cx, controller: PlayerId) -> Vec<ObjectId> {
    cx.permanents_of(controller)
        .into_iter()
        .filter(|&id| {
            cx.chars(id).is(CardType::Creature) && !static_rules::counters_banned(cx, cx.cards(), id, controller, CounterKind::MinusOne)
        })
        .collect()
}

/// How many -1/-1 counters a cost blights for: its fixed N, and X where it is a blight X (`VariableCost::BlightX`, the X announced).
pub(super) fn blight_count(cost: &Cost, x: u32) -> u32 {
    cost.blight + if matches!(cost.variable, Some(VariableCost::BlightX)) { x } else { 0 }
}

/// Chooses the creature a cost blights (CR 701.68a, 601.2h), always asked, even when the choice is forced.
pub(crate) fn choose_blight(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost, x: u32) -> R<Option<ObjectId>> {
    if blight_count(cost, x) == 0 && !matches!(cost.variable, Some(VariableCost::BlightX)) {
        return Ok(None);
    }
    let eligible = blight_candidates(cx, player);
    if eligible.is_empty() {
        return Err(Stop::Cancel);
    }
    let ask = RequestKind::choose_cards(source, Purpose::Blight, eligible.clone(), eligible, 1, false, "");
    match cx.ask_core(player, ask, true)? {
        Answer::Cards(cards) => cards.first().copied().map(Some).ok_or(Stop::Cancel),
        _ => Err(Stop::Cancel),
    }
}

/// Pays the blight part of a cost (CR 701.68a): the -1/-1 counters go on the creature chosen, put by the player paying
/// (CR 118.3, 122.6a).
pub(crate) fn pay_blight(cx: &mut Cx, player: PlayerId, cost: &Cost, chosen: Option<ObjectId>, x: u32) {
    if let Some(creature) = chosen {
        counters::put(cx, creature, CounterKind::MinusOne, blight_count(cost, x) as i32, player, counters::How::Cost);
    }
}

/// What a cost that removes counters from among permanents may take them from (CR 118.3, 122.1): each kind of counter the
/// cost names (every kind, or its one) on each permanent the payer controls that passes the filter, with how many there
/// are, in battlefield order.
pub(super) fn counter_pools(cx: &Cx, source: ObjectId, controller: PlayerId, among: CountersAmong, by: Option<Linked>) -> Vec<CounterPool> {
    let asker = Asker { instance: None, source, controller, by, spell: false };
    let mut pools = Vec::new();
    for id in cx.permanents_of(controller) {
        if !(among.filter)(cx, &asker, id) {
            continue;
        }
        let obj = cx.s().obj(id);
        for kind in CounterKind::ALL {
            if among.kind.is_some_and(|k| k != kind) {
                continue;
            }
            let count = obj.counters(kind);
            if count > 0 {
                pools.push(CounterPool { object: id, kind, count: count as u32 });
            }
        }
    }
    pools
}

/// Whether there are counters enough among the permanents a cost removes them from (CR 118.3).
pub(super) fn counters_among_payable(cx: &Cx, source: ObjectId, controller: PlayerId, cost: &Cost) -> bool {
    cost.remove_counters_among
        .is_none_or(|among| counter_pools(cx, source, controller, among, None).iter().map(|p| p.count as u32).sum::<u32>() >= among.count as u32)
}

/// Chooses the counters a cost removes from among permanents (CR 601.2h), always asked, even when the choice is forced. Too
/// few left (some gone since the action was offered) is a cost that can't be paid, and the spell or ability is taken back.
pub(crate) fn choose_counters_among(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost) -> R<Vec<(ObjectId, CounterKind, u32)>> {
    choose_counters_among_by(cx, player, source, cost, None)
}

pub(super) fn choose_counters_among_by(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost, by: Option<Linked>) -> R<Vec<(ObjectId, CounterKind, u32)>> {
    let Some(among) = cost.remove_counters_among else { return Ok(Vec::new()) };
    let total = among.count;
    let pools = counter_pools(cx, source, player, among, by);
    if pools.iter().map(|p| p.count as u32).sum::<u32>() < total {
        return Err(Stop::Cancel);
    }
    match cx.ask_core(player, RequestKind::RemoveCounters { source, pools, total, up_to: false, onto: None }, true)? {
        Answer::Counters(taken) => Ok(taken),
        _ => Err(Stop::Cancel),
    }
}

/// Pays a removal of counters from among permanents (CR 118.3): each chosen number of each kind comes off its permanent.
pub(crate) fn pay_counters_among(cx: &mut Cx, taken: &[(ObjectId, CounterKind, u32)]) {
    for &(object, kind, n) in taken {
        counters::remove(cx, object, kind, n as i32);
    }
}

/// The creatures that could be tapped for crew or saddle (CR 702.122a, 702.171a): the controller's other untapped
/// creatures, summoning sick or not, each with what it counts as towards the total power (CR 702.122b).
pub(super) fn tap_candidates(cx: &Cx, source: ObjectId, controller: PlayerId, t: &TapCreatures) -> (Vec<ObjectId>, Vec<i32>) {
    let mut cards = Vec::new();
    let mut powers = Vec::new();
    for id in cx.permanents_of(controller) {
        if id == source || cx.s().obj(id).tapped {
            continue;
        }
        let c = cx.chars(id);
        if !c.is(CardType::Creature) {
            continue;
        }
        // "As though its power were 2 greater": the power it counts with is 2 more than its power, a negative one too. A
        // power still negative counts as it is (CR 107.1b: "If a calculation or comparison needs to use a negative value,
        // it does so"), so tapping it takes from the total.
        let bonus = if t.greater_with.is_some_and(|k| c.has(k)) { 2 } else { 0 };
        cards.push(id);
        // "... as though its power were tripled": what the creature counts as for this cost (CR 702.122b).
        powers.push(crate::static_rules::tapped_power(cx, id, c.power.unwrap_or(0).saturating_add(bonus), source));
    }
    (cards, powers)
}

/// Chooses the creatures a crew, saddle or teamwork cost taps (CR 601.2h), always asked, even when the choice is forced.
/// Chosen once the mana abilities have been activated (CR 601.2g), which may have tapped a creature the cost was to tap
/// (one that taps for mana): with too little power left untapped the cost can't be paid (CR 601.2h), and the spell or
/// ability is taken back (CR 734.1) - not asked, since no answer would do.
pub(crate) fn choose_tappers(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost) -> R<Vec<ObjectId>> {
    let Some(t) = cost.tap_creatures else { return Ok(Vec::new()) };
    let (cards, powers) = tap_candidates(cx, source, player, &t);
    // As `can_pay_other` judges it: a negative power only takes from the total (CR 107.1b).
    if powers.iter().map(|&p| p.max(0) as u32).sum::<u32>() < t.power as u32 {
        return Err(Stop::Cancel);
    }
    let ask = RequestKind::TapForPower { source, purpose: Purpose::TapToPay, cards, powers, minimum: t.power, up_to: false };
    match cx.ask_core(player, ask, true)? {
        Answer::Cards(cards) => Ok(cards),
        _ => Err(Stop::Cancel),
    }
}

/// Pays `{T}` on a cost's source (CR 602.2b, 601.2h): tapped now, before any other part of the cost moves it. When the cost also
/// taps other permanents (`cost.tap_permanents`, or `others`: the creatures of a tap-creatures cost) they are tapped at once,
/// so its `Event::Tapped` waits to be announced in their batch (CR 603.2c) and the source is returned as pending; otherwise it is
/// announced here and nothing is pending.
pub(crate) fn tap_source(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost, others: bool) -> Vec<ObjectId> {
    if !cost.tap {
        return Vec::new();
    }
    if !(cost.tap_permanents || others) {
        ops::tap(cx, source, player);
        return Vec::new();
    }
    if ops::tap_quietly(cx, source) { vec![source] } else { Vec::new() }
}

/// The creature type `source` chose in secret as the text `by` (its own, if none) and who chose it, while it is still the
/// permanent that chose it, not one that has left the battlefield (CR 607.2d, 400.7).
pub(super) fn secret_type_of(cx: &Cx, source: ObjectId, by: Option<Linked>) -> Option<(Subtype, PlayerId)> {
    if !live(cx.s(), source) {
        return None;
    }
    cx.s().secret_subtype(by.unwrap_or_else(|| cx.text_linked(source)))
}

/// Pays the exert and tap-creatures parts of a cost.
pub(crate) fn pay_exert_and_tappers(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost, tappers: &[ObjectId], pending: &mut Vec<ObjectId>) {
    if cost.exert {
        ops::exert(cx, source, player);
    }
    if cost.unattach_self {
        ops::unattach(cx, source);
    }
    // Nothing to announce with, when there are none: the cost's `{T}` waits for its other taps (`tap_source`).
    if !tappers.is_empty() {
        ops::tap_together_with(cx, pending, tappers, player);
    }
}

/// Whether `hand` holds the cards `discards` asks, each card paying one instruction (CR 601.2h): a matching of the
/// instructions' cards to cards that pass their filters (Kuhn's augmenting paths), so a Dryad Arbor pays either a "land
/// card" or a "creature card" but not both. A card entering at the same time as the permanent whose entering asks for the
/// discard (Mox Diamond) pays none (CR 614.13a, `ops::moves_already`).
pub(super) fn discards_payable(cx: &Cx, asker: &Asker, hand: &[ObjectId], discards: &Discards) -> bool {
    let instructions: Vec<_> = discards.parts().collect();
    discard_instructions_payable(cx, asker, hand, &instructions)
}

pub(super) fn discard_instructions_payable(cx: &Cx, asker: &Asker, hand: &[ObjectId], instructions: &[DiscardPart]) -> bool {
    let total: usize = instructions.iter().map(|&(count, _)| count as usize).sum();
    if total > hand.len() {
        return false;
    }
    // One slot for each card an instruction takes, and the cards of the hand each may take.
    let slots: Vec<Vec<usize>> = instructions
        .iter().copied()
        .flat_map(|(n, filter)| {
            let fits: Vec<usize> = (0..hand.len()).filter(|&i| !crate::ops::moves_already(cx, hand[i]) && filter.is_none_or(|f| f(cx, asker, hand[i]))).collect();
            std::iter::repeat_n(fits, n as usize)
        })
        .collect();
    fn augment(slot: usize, slots: &[Vec<usize>], taken_by: &mut [Option<usize>], seen: &mut [bool]) -> bool {
        for &card in &slots[slot] {
            if seen[card] {
                continue;
            }
            seen[card] = true;
            if taken_by[card].is_none_or(|other| augment(other, slots, taken_by, seen)) {
                taken_by[card] = Some(slot);
                return true;
            }
        }
        false
    }
    let mut taken_by = vec![None; hand.len()];
    (0..slots.len()).all(|slot| augment(slot, &slots, &mut taken_by, &mut vec![false; hand.len()]))
}

/// The cards a cost discards: all of them, and those among them that pay an instruction naming a characteristic of the card
/// ("discard a land card", CR 701.9c).
#[derive(Default)]
pub(crate) struct Discarding {
    pub(super) cards: Vec<ObjectId>,
    paying: Vec<ObjectId>,
}

/// Chooses the cards a cost discards (CR 601.2h), always asked, even when the choice is forced: one question for each of
/// its instructions (`Discards::parts`), those that name a characteristic first, each from the cards the ones before left
/// (retrace's land card, then escalate's card). A choice that leaves a later instruction too few cards can't pay the cost,
/// and is taken back (CR 601.2h, 734.1).
pub(crate) fn choose_discards(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost, by: Option<Linked>) -> R<Discarding> {
    choose_discards_mode(cx, player, source, cost, by, &[], true, false)
}

pub(super) fn choose_discards_apart(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost, by: Option<Linked>, taken: &[ObjectId]) -> R<Discarding> {
    choose_discards_mode(cx, player, source, cost, by, taken, true, true)
}

/// Special actions select/pay their ordinary discards first, and their random discards after all other costs.
#[allow(clippy::too_many_arguments)]
pub(crate) fn choose_discards_mode(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost, by: Option<Linked>, taken: &[ObjectId], ordinary: bool, random: bool) -> R<Discarding> {
    if !cost.components.is_empty() {
        let mut parts = Vec::new();
        atomic_costs(cost, &mut parts);
        let mut out = Discarding::default();
        for part in parts {
            let used: Vec<ObjectId> = taken.iter().chain(&out.cards).copied().collect();
            let chosen = choose_discards_mode(cx, player, source, part, by, &used, ordinary, random)?;
            out.cards.extend(chosen.cards);
            out.paying.extend(chosen.paying);
        }
        return Ok(out);
    }
    // "Discard your hand" (CR 701.9) chooses nothing: every card in it, the source (on the stack by now) not among them.
    if ordinary && cost.discard_hand {
        if cx.s().zone(Zone::hand(player)).iter().any(|id| taken.contains(id)) { return Err(Stop::Cancel); }
        return Ok(Discarding { cards: cx.s().zone(Zone::hand(player)).iter().copied().filter(|&c| c != source).collect(), paying: Vec::new() });
    }
    let asker = Asker { instance: None, source, controller: player, by, spell: false };
    // None that moves with the permanent whose entering asks this (CR 614.13a).
    let hand: Vec<ObjectId> = cx.s().zone(Zone::hand(player)).iter().copied().filter(|&c| !crate::ops::moves_already(cx, c)).collect();
    let mut out = Discarding::default();
    for (n, filter) in cost.discard.parts().filter(|_| ordinary) {
        let eligible: Vec<ObjectId> =
            hand.iter().copied().filter(|&c| c != source && !taken.contains(&c) && !out.cards.contains(&c) && filter.is_none_or(|f| f(cx, &asker, c))).collect();
        if eligible.len() < n as usize {
            return Err(Stop::Cancel);
        }
        let ask = RequestKind::choose_cards(source, Purpose::Discard, hand.clone(), eligible, n, false, "");
        let Answer::Cards(cards) = cx.ask_core(player, ask, true)? else { return Err(Stop::Cancel) };
        if filter.is_some() {
            out.paying.extend_from_slice(&cards);
        }
        out.cards.extend(cards);
    }
    if random && cost.discard_at_random > 0 {
        let mut eligible: Vec<ObjectId> = hand.iter().copied().filter(|&c| c != source && !taken.contains(&c) && !out.cards.contains(&c)).collect();
        let n = cost.discard_at_random as usize;
        if eligible.len() < n { return Err(Stop::Cancel); }
        if n < eligible.len() {
            for i in 0..n { let at = i + Game::choose_at_random(cx, eligible.len() - i); eligible.swap(i, at); }
        }
        out.cards.extend(eligible.into_iter().take(n));
    }
    Ok(out)
}

/// Chooses the cards a cost exiles from the hand (CR 601.2h, 118.9), always asked, even when the choice is forced: the
/// hand is shown, and the cards that pass the filter are the ones that may be chosen - none another cost of the same payment
/// already took (`taken`): one card pays one cost (CR 601.2h, 118.3).
pub(super) fn choose_hand_exiles(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost, by: Option<Linked>, taken: &[ObjectId]) -> R<Vec<ObjectId>> {
    let Some((n, filter)) = cost.exile_from_hand else { return Ok(Vec::new()) };
    let asker = Asker { instance: None, source, controller: player, by, spell: false };
    let hand: Vec<ObjectId> = cx.s().zone(Zone::hand(player)).to_vec();
    let eligible: Vec<ObjectId> = hand.iter().copied().filter(|&c| c != source && !taken.contains(&c) && filter(cx, &asker, c)).collect();
    if eligible.len() < n as usize {
        return Err(Stop::Cancel);
    }
    let ask = RequestKind::choose_cards(source, Purpose::ExileToPay, hand, eligible, n, false, "");
    match cx.ask_core(player, ask, true)? {
        Answer::Cards(cards) => Ok(cards),
        _ => Err(Stop::Cancel),
    }
}

/// Collect evidence N (CR 701.59a): the cards, with total mana value N or more, that a cost exiles from the graveyard;
/// always asked. None of `taken`, the cards another cost of the same payment exiles, is among them (CR 601.2h, 118.3).
fn choose_evidence(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost, taken: &[ObjectId]) -> R<Vec<ObjectId>> {
    let (cards, values, minimum, symbols) = if let Some((color, n)) = symbol_cost(cx, source, cost) {
        let cards: Vec<ObjectId> = symbol_exiles(cx, player, source, color).into_iter().filter(|c| !taken.contains(c)).collect();
        let values: Vec<u32> = cards.iter().map(|&c| cx.mana_symbols(c, color)).collect();
        (cards, values, u32::from(n), Some(color))
    } else if cost.collect_evidence > 0 {
        let cards: Vec<ObjectId> = cx.s().zone(Zone::graveyard(player)).iter().copied().filter(|&c| c != source && !taken.contains(&c)).collect();
        let values: Vec<u32> = cards.iter().map(|&c| cx.mana_value(c)).collect();
        (cards, values, cost.collect_evidence, None)
    } else {
        return Ok(Vec::new());
    };
    // Too little to exile is a cost that can't be paid (CR 601.2h, 701.59a): the cast or activation is taken back.
    if values.iter().sum::<u32>() < minimum {
        return Err(Stop::Cancel);
    }
    let ask = RequestKind::CollectEvidence { source, cards, values, minimum, symbols };
    match cx.ask_core(player, ask, true)? {
        Answer::Cards(cards) => Ok(cards),
        _ => Err(Stop::Cancel),
    }
}

/// What a cost exiling cards with N or more mana symbols of a color among their mana costs asks (`Cost::exile_symbols`): the
/// color as the words of `source`'s text have it now, and N. The cost's two color words - which cards it may exile and which
/// of their symbols count - are words of that text, which a text-changing effect changes (CR 612.1, 612.2): Sleight of Mind
/// changing "black" to "red" on Baron Helmut Zemo makes it "any number of red cards ... fifteen or more red mana symbols". Read
/// through `Query::words` of the source, as a cost's filter reads a color it names (`Asker::source`), wherever the cost is
/// judged or paid.
pub(super) fn symbol_cost(cx: &Cx, source: ObjectId, cost: &Cost) -> Option<(Color, u8)> {
    cost.exile_symbols.map(|(printed, n)| (Query::words(cx, source).color(printed), n))
}

/// The cards of `player`'s graveyard a cost counting mana symbols of `color` may exile: those of that color, the source apart
/// (Baron Helmut Zemo's "any number of black cards"). `color` is the cost's as its source's words have it (`symbol_cost`).
pub(super) fn symbol_exiles(cx: &Cx, player: PlayerId, source: ObjectId, color: Color) -> Vec<ObjectId> {
    cx.s().zone(Zone::graveyard(player)).iter().copied().filter(|&c| c != source && cx.chars(c).colors.has(color)).collect()
}

/// The graveyards a cost exiles cards from: `player`'s, or every player's for one "from a single graveyard"
/// (`Cost::exile_from_a_graveyard`).
fn exile_graveyards(cx: &Cx, player: PlayerId, cost: &Cost) -> Vec<PlayerId> {
    if cost.exile_from_a_graveyard { cx.s().seats().collect() } else { vec![player] }
}

/// The cards of the graveyards a cost exiles from (`exile_graveyards`) it may exile: any but the source, or those of the
/// quality it names (CR 601.2h).
pub(crate) fn graveyard_exiles(cx: &Cx, player: PlayerId, source: ObjectId, cost: &Cost, by: Option<Linked>) -> Vec<ObjectId> {
    let asker = Asker { instance: None, source, controller: player, by, spell: false };
    let keep = |c: ObjectId| c != source && cost.exile_from_graveyard_of.is_none_or(|f| f(cx, &asker, c));
    let mut out: Vec<ObjectId> = cx.s().zone(Zone::graveyard(player)).iter().copied().filter(|&c| keep(c)).collect();
    if cost.exile_from_a_graveyard {
        for owner in cx.s().seats().filter(|&p| p != player) {
            out.extend(cx.s().zone(Zone::graveyard(owner)).iter().copied().filter(|&c| keep(c)));
        }
    }
    out
}

/// The most of `cards`, a cost's `graveyard_exiles`, that are in any one graveyard: as many as its exile could take of
/// them. All of them for an exile from the payer's graveyard, whose cards are all there.
pub(super) fn most_in_one_graveyard(cx: &Cx, cost: &Cost, cards: &[ObjectId]) -> usize {
    if !cost.exile_from_a_graveyard {
        return cards.len();
    }
    cx.s().seats().map(|owner| cards.iter().filter(|&&c| cx.s().obj(c).zone == Zone::graveyard(owner)).count()).max().unwrap_or(0)
}

/// "From a single graveyard" (CR 601.2h): the cards chosen are all of one graveyard. A selection part, so the answer is
/// checked by it and a client offers only the cards of the graveyard of the first card chosen.
fn of_one_graveyard(q: &dyn Query, choice: &Choice, _: u32) -> Verdict {
    let Some(&first) = choice.selected.first() else { return Verdict::any(choice) };
    let zone = q.obj(first).zone;
    Verdict::each(choice, |c| q.obj(c).zone == zone)
}

const OF_ONE_GRAVEYARD: Part = select::part(&(of_one_graveyard as SelectFn), 0, "from a single graveyard");

/// Chooses the cards a cost exiles from the graveyard (CR 601.2h), always asked, even when the choice is forced: a number of
/// them (escape's), then the cards collect evidence or a count of mana symbols takes. One card pays one cost (CR 118.3): none
/// another part of the same payment took (`taken`, and the first part's for the second) may be chosen.
pub(crate) fn choose_exiles(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost, taken: &[ObjectId]) -> R<Vec<ObjectId>> {
    choose_exiles_by(cx, player, source, cost, taken, None)
}

pub(super) fn choose_exiles_by(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost, taken: &[ObjectId], by: Option<Linked>) -> R<Vec<ObjectId>> {
    let mut out = Vec::new();
    if cost.exile_from_graveyard > 0 {
        let n = cost.exile_from_graveyard as usize;
        let eligible: Vec<ObjectId> = graveyard_exiles(cx, player, source, cost, by).into_iter().filter(|c| !taken.contains(c)).collect();
        // The graveyards that hold enough of them: the payer's own, or for an exile "from a single graveyard" any player's.
        let graveyards: Vec<Zone> = exile_graveyards(cx, player, cost)
            .into_iter()
            .map(Zone::graveyard)
            .filter(|&zone| eligible.iter().filter(|&&c| cx.s().obj(c).zone == zone).count() >= n)
            .collect();
        // Too few to exile is a cost that can't be paid (CR 601.2h): the cast or activation is taken back (CR 734.1).
        if graveyards.is_empty() {
            return Err(Stop::Cancel);
        }
        let eligible: Vec<ObjectId> = eligible.into_iter().filter(|&c| graveyards.contains(&cx.s().obj(c).zone)).collect();
        let shown: Vec<ObjectId> = graveyards.iter().flat_map(|&zone| cx.s().zone(zone).iter().copied()).filter(|&c| c != source).collect();
        let mut rule = Selection::listed(Count::Exactly(cost.exile_from_graveyard), &shown, eligible);
        // All of them from the one graveyard the first card chosen is in (CR 601.2h).
        if graveyards.len() > 1 {
            rule = rule.with(OF_ONE_GRAVEYARD);
        }
        let ask = RequestKind::ChooseCards { source, purpose: Purpose::ExileToPay, cards: shown, rule: Box::new(rule) };
        match cx.ask_core(player, ask, true)? {
            Answer::Cards(cards) => out = cards,
            _ => return Err(Stop::Cancel),
        }
    }
    if cost.collect_evidence > 0 || cost.exile_symbols.is_some() {
        let apart: Vec<ObjectId> = taken.iter().chain(&out).copied().collect();
        out.extend(choose_evidence(cx, player, source, cost, &apart)?);
    }
    Ok(out)
}

/// Pays the exile part of a cost: the chosen cards, together. Returns the cards as they are in exile, new objects
/// (CR 400.7).
pub(crate) fn pay_exiles(cx: &mut Cx, chosen: &[ObjectId]) -> Vec<ObjectId> {
    if chosen.is_empty() {
        return Vec::new();
    }
    let moves: Vec<ops::Moving> = chosen.iter().map(|&id| ops::Moving::to(id, Zone::exile(cx.s().obj(id).owner))).collect();
    ops::move_together(cx, &moves, ZoneReason::Exile)
}

/// Whether `id` may pay a permanents cost now: it passes the cost's filter, and is tapped if the cost asks for tapped
/// permanents ("return a tapped creature you control", CR 702.188a). When the cost taps permanents and also has {T}
/// ("{T}, Tap an untapped creature you control"), the source is not one of them: it is tapped by the {T} part of the same
/// cost, and one permanent can't be tapped to pay both (CR 118.3, 602.2b). When it asks for tapped permanents and has {T},
/// the source is one: the parts of a cost are paid in any order (CR 601.2h by way of 602.2b), so {T} may tap it first
/// ("{T}, Return a tapped creature you control" may return itself), as `activate` and `activate_mana` pay it.
/// `paid` is what the cost is paid for (`permanent_allowed`).
pub(crate) fn pays_permanents(cx: &Cx, cost: &Cost, p: &PermanentCost, asker: &Asker, id: ObjectId, paid: Option<CostFor>) -> bool {
    let tapped = cx.s().obj(id).tapped || cost.tap && id == asker.source;
    !(cost.tap && cost.tap_permanents && id == asker.source)
        && (!p.tapped || tapped)
        && (p.filter)(cx, asker, id)
        && permanent_allowed(cx, cost, p, asker.controller, id, paid)
}

/// The permanents `player` controls that could pay the one permanent component of `cost`, a cost to attack imposed by
/// `source` (CR 508.1h): those the combat payment's own step would let them choose (`pay_scheduled_costs`), as it
/// asks them - the payer's permanents, by the rule's filter read from its source and linked text.
pub(crate) fn sacrifice_candidates(cx: &Cx, player: PlayerId, source: ObjectId, by: Option<Linked>, cost: &Cost) -> Vec<ObjectId> {
    let Some(p) = cost.permanents else { return Vec::new() };
    let asker = Asker { instance: None, source, controller: player, by, spell: false };
    cx.s().battlefield().iter().copied()
        .filter(|&id| live(cx.s(), id) && cx.s().obj(id).controller == player && pays_permanents(cx, cost, &p, &asker, id, None))
        .collect()
}

/// Whether `player` may pay a permanents cost paid for `paid` with `id` as far as the static abilities that forbid some
/// payments go (CR 101.2, `CardDef::cost_bans`): a sacrifice one forbids can't be made (CR 701.21a), and tapping, returning
/// or exiling a permanent is no sacrifice.
pub(super) fn permanent_allowed(cx: &Cx, cost: &Cost, p: &PermanentCost, player: PlayerId, id: ObjectId, paid: Option<CostFor>) -> bool {
    if p.excluded == Some(id) {
        return false;
    }
    if cost.tap_permanents {
        return true;
    }
    match p.action {
        PermanentAction::Sacrifice => may_sacrifice_for(cx, player, id, paid),
        PermanentAction::BeamUp => !paid.is_some_and(|f| static_rules::cost_banned(cx, cx.cards(), player, f, CostPayment::BeamUp(id))),
        _ => true,
    }
}

/// Whether the permanents a cost chose before its mana was paid can still pay it (CR 601.2h, 118.3): each still the
/// permanent it was (CR 400.7), and untapped if the cost taps it. A mana ability activated while paying (CR 601.2g) may
/// have sacrificed or tapped one - the Lotus Petal Crabomination emerges from, sacrificed for {B} - and then the cost
/// can't be paid with it: what it was paid for is taken back, never paid with less.
fn chosen_still_pay(cx: &Cx, cost: &Cost, chosen: &[ObjectId]) -> bool {
    chosen.iter().all(|&id| {
        let o = cx.s().obj(id);
        live(cx.s(), id) && o.zone.is(ZoneKind::Battlefield) && !(cost.tap_permanents && o.tapped)
    })
}

/// Whether the permanent that gave an ability can pay its "Sacrifice [the card that gives this ability]", "Exile [it]" or
/// "Tap [it]" cost (CR 201.5a): still the permanent it was, on the battlefield (`chosen_still_pay`, CR 400.7); for a
/// sacrifice the payer's (CR 701.21a). An exile has no such limit, nor a tap here: that the giver is untapped is asked
/// by the payment itself (`SpellPayment::TapGranter`), once the mana is paid, since tapping the giver for that mana
/// leaves it unable to pay (CR 601.2g-h by way of 602.2b, 701.26a). Asked as the ability is activated.
pub(crate) fn granter_pays(cx: &Cx, cost: &Cost, player: PlayerId, granter: ObjectId) -> bool {
    chosen_still_pay(cx, &Cost::NONE, &[granter]) && (!cost.sacrifice_granter || cx.s().obj(granter).controller == player)
}

/// Whether `eligible` hold `p.count` permanents `p.together`, the cost's rule of the group (CR 601.2h), allows to be chosen
/// together: exact, as a target slot's rule is (`select::first_targets`). A cost with no rule asks nothing of the group.
pub(super) fn group_allows(cx: &Cx, source: ObjectId, player: PlayerId, p: &PermanentCost, eligible: &[ObjectId]) -> bool {
    let candidates: Vec<Target> = eligible.iter().copied().map(Target::Object).collect();
    p.together.is_none() || select::first_targets(cx, p.together, player, source, &candidates, p.count as usize).is_some()
}

/// Chooses the permanents a cost names (CR 601.2h), always asked, even when the choice is forced. Too few to choose
/// among (tapped ones, judged once the mana is paid) is a cost that can't be paid: the announcement is taken back. `paid` is
/// what the cost is paid for (`permanent_allowed`).
pub(crate) fn choose_permanents(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost, paid: Option<CostFor>, by: Option<Linked>) -> R<Vec<ObjectId>> {
    choose_permanents_apart(cx, player, source, cost, paid, by, &[])
}

/// `choose_permanents`, none of `taken` among those it may choose: the permanents another cost of the same payment chose are not
/// offered again (CR 118.3; CR 702.153b: each casualty is paid with a creature of its own).
pub(super) fn choose_permanents_apart(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost, paid: Option<CostFor>, by: Option<Linked>, taken: &[ObjectId]) -> R<Vec<ObjectId>> {
    if !cost.components.is_empty() {
        let mut parts = Vec::new();
        atomic_costs(cost, &mut parts);
        let objects = cx.permanents_of(player);
        let asker = Asker { instance: None, source, controller: player, by, spell: false };
        let mut slots = Vec::new();
        for part in parts {
            if let Some(p) = part.permanents {
                if p.count as usize > objects.len() { return Err(Stop::Cancel); }
                let mut atomic = *part;
                atomic.tap |= cost.tap;
                atomic.permanents = Some(PermanentCost { count: 1, ..p });
                for _ in 0..p.count { slots.push(atomic); }
            }
        }
        fn complete(cx: &Cx, asker: &Asker, paid: Option<CostFor>, slots: &[Cost], objects: &[ObjectId], tapped: &mut Vec<ObjectId>, gone: &mut Vec<ObjectId>) -> bool {
            let Some((cost, rest)) = slots.split_first() else { return true };
            let Some(p) = cost.permanents else { return false };
            for &id in objects {
                let used = if cost.tap_permanents { &mut *tapped } else { &mut *gone };
                if used.contains(&id) || !pays_permanents(cx, cost, &p, asker, id, paid) { continue; }
                used.push(id);
                let possible = complete(cx, asker, paid, rest, objects, tapped, gone);
                if cost.tap_permanents { tapped.pop(); } else { gone.pop(); }
                if possible { return true; }
            }
            false
        }
        let mut tapped = taken.to_vec();
        let mut gone = taken.to_vec();
        let mut all = Vec::new();
        for (index, part) in slots.iter().enumerate() {
            let Some(p) = part.permanents else { continue };
            let mut eligible = Vec::new();
            for &id in &objects {
                let used = if part.tap_permanents { &mut tapped } else { &mut gone };
                if used.contains(&id) || !pays_permanents(cx, part, &p, &asker, id, paid) { continue; }
                used.push(id);
                let fits = complete(cx, &asker, paid, &slots[index + 1..], &objects, &mut tapped, &mut gone);
                if part.tap_permanents { tapped.pop(); } else { gone.pop(); }
                if fits { eligible.push(id); }
            }
            if eligible.is_empty() { return Err(Stop::Cancel); }
            let purpose = match p.action {
                _ if part.tap_permanents => Purpose::TapToPay,
                PermanentAction::ReturnToHand | PermanentAction::BeamUp => Purpose::ReturnToHand,
                PermanentAction::Exile => Purpose::ExileToPay,
                PermanentAction::Sacrifice => Purpose::SacrificeCost,
            };
            let creatures = eligible.iter().all(|&id| cx.chars(id).is(CardType::Creature));
            let kind = match (p.tapped, p.action) {
                (true, _) if creatures => "tapped creature",
                (true, _) => "tapped permanent",
                (false, PermanentAction::Exile) if creatures => "creature",
                (false, PermanentAction::Exile) => "permanent",
                _ => "",
            };
            let ask = RequestKind::choose_cards(source, purpose, eligible.clone(), eligible, 1, false, kind);
            let selected = match cx.ask_core(player, ask, true)? { Answer::Cards(cards) => cards, _ => return Err(Stop::Cancel) };
            if part.tap_permanents { tapped.extend(&selected); } else { gone.extend(&selected); }
            all.extend(selected);
        }
        return Ok(all);
    }
    let Some(p) = cost.permanents else { return Ok(Vec::new()) };
    let asker = Asker { instance: None, source, controller: player, by, spell: false };
    let eligible: Vec<ObjectId> =
        cx.permanents_of(player).into_iter().filter(|&id| !taken.contains(&id) && pays_permanents(cx, cost, &p, &asker, id, paid)).collect();
    if eligible.len() < p.count as usize || !group_allows(cx, source, player, &p, &eligible) {
        return Err(Stop::Cancel);
    }
    let purpose = match p.action {
        _ if cost.tap_permanents => Purpose::TapToPay,
        PermanentAction::ReturnToHand | PermanentAction::BeamUp => Purpose::ReturnToHand,
        PermanentAction::Exile => Purpose::ExileToPay,
        PermanentAction::Sacrifice => Purpose::SacrificeCost,
    };
    // A cost of tapped permanents says so, and names creatures when those are all it can take (web-slinging's). An exile
    // of permanents says they are permanents (or creatures), not cards from a hand or graveyard as other exiles to pay are.
    let creatures = eligible.iter().all(|&id| cx.chars(id).is(CardType::Creature));
    let kind = match (p.tapped, p.action) {
        (true, _) if creatures => "tapped creature",
        (true, _) => "tapped permanent",
        (false, PermanentAction::Exile) if creatures => "creature",
        (false, PermanentAction::Exile) => "permanent",
        (false, _) => "",
    };
    // A rule of the group ("with different names") rides the question, which the core checks every answer by (CR 601.2h).
    let mut rule = Selection::listed(Count::Exactly(p.count), &eligible, eligible.clone()).called(kind);
    if let Some(together) = p.together {
        rule = rule.with(*together);
    }
    let ask = RequestKind::ChooseCards { source, purpose, cards: eligible, rule: Box::new(rule) };
    match cx.ask_core(player, ask, true)? {
        Answer::Cards(cards) => Ok(cards),
        _ => Err(Stop::Cancel),
    }
}

/// Pays the discard part of a cost: the chosen cards, together (CR 701.9). Those an instruction names by a characteristic
/// ("Discard a creature card") can't be put into a hidden zone unrevealed (CR 701.9c, `ops::discard_paying`).
pub(crate) fn pay_discards(cx: &mut Cx, chosen: &Discarding) {
    if chosen.cards.is_empty() {
        return;
    }
    ops::discard_paying(cx, &chosen.cards, &chosen.paying);
}

/// Whether `player` can still pay this much energy (CR 107.14) and life (CR 119.4) once the mana of the cost is paid: the
/// mana abilities activated while paying it (CR 601.2g) may have spent energy or life the rest of the cost needs. `paid` is
/// what the cost is paid for (`payable_life_for`).
pub(crate) fn rest_payable(cx: &Cx, player: PlayerId, energy: u32, life: u32, paid: Option<CostFor>) -> bool {
    cx.s().player(player).energy() >= energy && can_pay_life_for(cx, player, life, paid)
}

/// Pays the life and counters parts of a cost.
pub(crate) fn pay_life_and_counters(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost) {
    if cost.energy > 0 {
        ops::pay_energy(cx, player, cost.energy);
    }
    if cost.life > 0 {
        ops::pay_life(cx, player, life_paid(cost.life));
    }
    if let Some((kind, n)) = cost.remove_counters {
        counters::remove(cx, source, kind, n as i32);
    }
    // Counters a cost puts on its source are put by the player paying it (CR 118.3, 122.6a): what replaces counters being
    // put applies.
    if let Some((kind, n)) = cost.put_counters {
        counters::put(cx, source, kind, n as i32, player, counters::How::Cost); // a counter count is an i32 everywhere in the engine
    }
}

/// The kind of counter a cost that removes a counter of any kind takes from the source (CR 118.3): the only kind it has,
/// or the payer's choice among several, made as the cost is chosen.
pub(crate) fn choose_counter_kind(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost) -> R<Option<CounterKind>> {
    if !cost.remove_any_counter {
        return Ok(None);
    }
    counters::choose_kind(cx, player, source, source, true)
}

/// The other cards of `player`'s hand that could pay "exile any number of [white] cards from your hand" (`ExileFromHandForLess`).
pub(crate) fn hand_exiles_for_less(cx: &Cx, source: ObjectId, player: PlayerId, cost: ExileFromHandForLess, by: Option<Linked>) -> Vec<ObjectId> {
    let asker = Asker { instance: None, source, controller: player, by, spell: false };
    cx.s().zone(Zone::hand(player)).iter().copied().filter(|&c| c != source && (cost.filter)(cx, &asker, c)).collect()
}

/// "You may exile any number of [white] cards from your hand" (`ExileFromHandForLess`), as the intention to pay it is
/// announced (CR 601.2b): which of the cards that could pay will, any number of them or none, so the total cost is
/// determined knowing how many (CR 601.2f). Nothing moves yet. Not asked when no card could pay.
pub(crate) fn announce_hand_exiles(cx: &mut Cx, player: PlayerId, spell: ObjectId, could: &[ObjectId]) -> R<Vec<ObjectId>> {
    if could.is_empty() {
        return Ok(Vec::new());
    }
    let hand = cx.s().zone(Zone::hand(player)).to_vec();
    let ask = RequestKind::choose_cards(spell, Purpose::ExileToPay, hand, could.to_vec(), count_u32(could.len()), true, "");
    match cx.ask_core(player, ask, true)? {
        Answer::Cards(cards) => Ok(cards),
        _ => Err(Stop::Cancel),
    }
}

/// The cards `announce_hand_exiles` chose, as the cost is paid (CR 601.2h): the same cards while the cards that could pay are
/// the ones that could as they were chosen (`could`). A mana ability activated while paying (CR 601.2g) may have taken one
/// from the hand, put another there or changed one's color; then as many as were announced, which the total cost was locked
/// in with (CR 601.2f), are chosen again from the cards that could pay now, since which ones pay is chosen as it is paid.
/// With too few, the cost can't be paid, and the cast is taken back (CR 601.2h, 734.1).
pub(crate) fn confirm_hand_exiles(cx: &mut Cx, player: PlayerId, spell: ObjectId, cost: ExileFromHandForLess, chosen: &[ObjectId], could: &[ObjectId], taken: &[ObjectId]) -> R<Vec<ObjectId>> {
    if chosen.is_empty() {
        return Ok(Vec::new());
    }
    let now: Vec<ObjectId> = hand_exiles_for_less(cx, spell, player, cost, None).into_iter().filter(|id| !taken.contains(id)).collect();
    if now.as_slice() == could {
        return Ok(chosen.to_vec());
    }
    if now.len() < chosen.len() {
        return Err(Stop::Cancel);
    }
    let hand = cx.s().zone(Zone::hand(player)).to_vec();
    let ask = RequestKind::choose_cards(spell, Purpose::ExileToPay, hand, now, count_u32(chosen.len()), false, "");
    match cx.ask_core(player, ask, true)? {
        Answer::Cards(cards) => Ok(cards),
        _ => Err(Stop::Cancel),
    }
}

/// The permanents a variable sacrifice may take, or the other cards in the graveyard an exile may take (CR 601.2h). `paid`
/// is what the cost is paid for: a sacrifice a static ability forbids for it is no candidate (CR 101.2, `may_sacrifice_for`).
pub(crate) fn variable_candidates(cx: &Cx, source: ObjectId, player: PlayerId, variable: VariableCost, paid: Option<CostFor>, by: Option<Linked>) -> Vec<ObjectId> {
    match variable {
        VariableCost::SacrificeX(filter)
        | VariableCost::SacrificeOneOrMore(filter)
        | VariableCost::SacrificeAnyNumber { filter, .. }
        | VariableCost::SacrificeWithPowerX(filter) => {
            let asker = Asker { instance: None, source, controller: player, by, spell: false };
            cx.permanents_of(player).into_iter().filter(|&id| filter(cx, &asker, id) && may_sacrifice_for(cx, player, id, paid)).collect()
        }
        VariableCost::ExileFromGraveyardWithTypes(_) => {
            cx.s().zone(Zone::graveyard(player)).iter().copied().filter(|&c| c != source).collect()
        }
        VariableCost::ExileAnyNumber(spec) => {
            let by = by.or_else(|| cx.resolving().map(|item| Query::linked(cx, item)));
            let asker = Asker { instance: None, source, controller: player, by, spell: false };
            (spec.candidates)(cx, &asker)
        }
        // Counters on the source, not objects.
        VariableCost::RemoveAnyNumberOfCounters(_) => Vec::new(),
        VariableCost::DiscardOneOrMore(filter) => {
            let asker = Asker { instance: None, source, controller: player, by, spell: false };
            cx.s().zone(Zone::hand(player)).iter().copied().filter(|&c| c != source && filter(cx, &asker, c)).collect()
        }
        VariableCost::BlightX => blight_candidates(cx, player),
        VariableCost::TapX(filter) => tap_x_candidates(cx, source, player, filter, false, by),
        VariableCost::Measured(measured) => measured_candidates(cx, source, player, measured, paid, by),
    }
}

/// The objects a measured cost may take (CR 601.2h): `player`'s permanents, or the other cards of their graveyard or of their
/// hand, that pass its filter, a sacrifice a static ability forbids for `paid` none of them (CR 101.2, `may_sacrifice_for`).
pub(crate) fn measured_candidates(cx: &Cx, source: ObjectId, player: PlayerId, measured: MeasuredCost, paid: Option<CostFor>, by: Option<Linked>) -> Vec<ObjectId> {
    let asker = Asker { instance: None, source, controller: player, by, spell: false };
    let filter = measured.filter;
    let cards_of = |zone: Zone| -> Vec<ObjectId> { cx.s().zone(zone).iter().copied().filter(|&c| c != source && filter(cx, &asker, c)).collect() };
    match measured.take {
        CostTake::Sacrifice => cx.permanents_of(player).into_iter().filter(|&id| filter(cx, &asker, id) && may_sacrifice_for(cx, player, id, paid)).collect(),
        CostTake::ExilePermanents => cx.permanents_of(player).into_iter().filter(|&id| filter(cx, &asker, id)).collect(),
        CostTake::ExileFromGraveyard => cards_of(Zone::graveyard(player)),
        CostTake::Discard => cards_of(Zone::hand(player)),
    }
}

/// The mana values of `objects` (CR 202.3).
pub(crate) fn mana_values(cx: &Cx, objects: &[ObjectId]) -> Vec<u32> {
    objects.iter().map(|&id| cx.mana_value(id)).collect()
}

/// Whether objects with the mana values `values` could be taken to measure `x` (`CostMeasure`): that many of them; one of them
/// of that value; one or more of them of that total.
pub(super) fn measured_reaches(measure: CostMeasure, values: &[u32], x: u32) -> bool {
    match measure {
        CostMeasure::Count => values.len() >= x as usize,
        CostMeasure::ManaValue => values.contains(&x),
        CostMeasure::TotalManaValue => {
            if x == 0 {
                return values.contains(&0);
            }
            // Which totals up to x some of them make.
            let mut makes = vec![false; x as usize + 1];
            makes[0] = true;
            for &v in values.iter().filter(|&&v| v > 0 && v <= x) {
                for total in (v as usize..=x as usize).rev() {
                    makes[total] |= makes[total - v as usize];
                }
            }
            makes[x as usize]
        }
    }
}

/// The words for a measured cost at X = `x`, as the order its payment is asked in names it.
pub(super) fn measured_label(measured: MeasuredCost, x: u32) -> String {
    let (verb, things) = match measured.take {
        CostTake::Sacrifice => ("Sacrifice", "permanent"),
        CostTake::ExilePermanents => ("Exile", "permanent"),
        CostTake::ExileFromGraveyard => ("Exile", "card"),
        CostTake::Discard => ("Discard", "card"),
    };
    match measured.measure {
        CostMeasure::Count => format!("{verb} {x} {things}{}", if x == 1 { "" } else { "s" }),
        CostMeasure::ManaValue => format!("{verb} a {things} with mana value {x}"),
        CostMeasure::TotalManaValue => format!("{verb} {things}s with total mana value {x}"),
    }
}

/// The most X a measured cost may be announced as (CR 601.2b): the most its candidates could measure, and 0 for a measure with
/// no candidate to come to more (a mana value is none of theirs, CR 734.1: that is an announcement taken back).
pub(crate) fn measured_most(measure: CostMeasure, values: &[u32]) -> u32 {
    match measure {
        CostMeasure::Count => count_u32(values.len()),
        CostMeasure::ManaValue => values.iter().copied().max().unwrap_or(0),
        CostMeasure::TotalManaValue => values.iter().sum(),
    }
}

/// The most X a measured cost may be announced as (CR 601.2b by way of 602.2b), `most` being what its candidates measure
/// now. X is announced before the mana abilities of CR 601.2g are activated and the cards are chosen after them (CR 601.2h),
/// so "Exile X [cards] from your graveyard" may take a card one of those abilities puts there - Lotus Petal sacrificed for
/// mana is an artifact card Winter, Cursed Rider's cost may exile: for it, the most is more by the cards they could put
/// there (`ManaFeed::graveyard`, what the offer's allowance `graveyard_may_grow` reads), where the total may include mana -
/// the activation cost has some (`mana`), or a cost change may add it (CR 601.2f). A count of cards, which every seat may
/// know; an upper bound, as the allowance is: an X the cards then chosen can't pay is taken back whole (`choose_measured`,
/// CR 734.1). Of permanents, `most` is already what there could be by then (`most_by_then`). Cards in a hand are read as they
/// stand: no mana ability activated then returns one (Grinning Ignus's only as a sorcery).
pub(crate) fn measured_most_fed(cx: &Cx, player: PlayerId, measured: MeasuredCost, most: u32, mana: bool) -> u32 {
    if measured.take != CostTake::ExileFromGraveyard || measured.measure != CostMeasure::Count || !mana && cost_change_sources(cx).is_empty() {
        return most;
    }
    let feed = mana_feed(cx, player);
    // An ability whose effect may do anything may put there any card of its controller's outside their library (which a
    // mana ability never moves a card from, CR 605.1a) and graveyard.
    most + if feed.opaque { graveyard_reach(cx, player) } else { feed.graveyard }
}

/// How many cards `player` owns outside their library and graveyard (`cards_represented`): what a mana ability whose effect
/// may do anything (`ManaFeed::opaque`) could put into that graveyard.
fn graveyard_reach(cx: &Cx, player: PlayerId) -> u32 {
    let zones = [Zone::hand(player), Zone::exile(player), Zone::BATTLEFIELD, Zone::PHASED_OUT, Zone::STACK, Zone::COMMAND];
    zones.iter().flat_map(|&zone| cx.s().zone(zone).iter().copied()).map(|id| cards_represented(cx, player, id).0).sum()
}

/// Whether some X could pay a measured cost: X may be 0 for a count (CR 107.3a), but a mana value or a total of X needs an
/// object to take.
fn measured_payable(measure: CostMeasure, values: &[u32]) -> bool {
    match measure {
        CostMeasure::Count => true,
        CostMeasure::ManaValue | CostMeasure::TotalManaValue => !values.is_empty(),
    }
}

/// The permanents "Tap X untapped [permanents] you control" may tap (CR 118.3): those of `player`'s that pass the filter
/// (which names them untapped), but the source when the same cost has {T}, which taps it (`pays_permanents`).
pub(crate) fn tap_x_candidates(cx: &Cx, source: ObjectId, player: PlayerId, filter: ObjectFilter, tap: bool, by: Option<Linked>) -> Vec<ObjectId> {
    let asker = Asker { instance: None, source, controller: player, by, spell: false };
    cx.permanents_of(player).into_iter().filter(|&id| !(tap && id == source) && filter(cx, &asker, id)).collect()
}

/// The most a blight X may be announced as (CR 701.68a, 601.2b): the greatest toughness among the creatures its payer controls,
/// and 0 with none to put the counters on (CR 701.68b).
pub(crate) fn blight_x_most(cx: &Cx, player: PlayerId) -> u32 {
    if blight_candidates(cx, player).is_empty() {
        return 0;
    }
    cx.permanents_of(player)
        .into_iter()
        .filter(|&id| cx.chars(id).is(CardType::Creature))
        .filter_map(|id| cx.chars(id).toughness)
        .map(|t| t.max(0) as u32)
        .max()
        .unwrap_or(0)
}

/// Whether a permanent's power is `x` or greater ("a creature with power X or greater", CR 702.153a): one with no power
/// has none to be.
pub(super) fn power_at_least(cx: &Cx, id: ObjectId, x: u32) -> bool {
    cx.chars(id).power.is_some_and(|p| i64::from(p) >= i64::from(x))
}

/// How many card types appear among these cards (CR 205.2a).
pub(super) fn types_among(cx: &Cx, cards: &[ObjectId]) -> usize {
    let mut seen = TypeSet::NONE;
    for &c in cards {
        for t in cx.chars(c).types.iter() {
            seen = seen.with(t);
        }
    }
    seen.iter().count()
}

/// Whether a variable cost could be paid at all: X may be zero, "one or more" needs one, and the exile needs enough types.
pub(super) fn variable_payable(cx: &Cx, source: ObjectId, player: PlayerId, variable: VariableCost, paid: Option<CostFor>) -> bool {
    match variable {
        // X may be 0 (CR 107.3a).
        VariableCost::SacrificeX(_) | VariableCost::SacrificeAnyNumber { .. } | VariableCost::RemoveAnyNumberOfCounters(_) | VariableCost::TapX(_) => true,
        // Blight X, even X = 0, needs a creature you control to put the counters on (CR 701.68b).
        VariableCost::BlightX => !blight_candidates(cx, player).is_empty(),
        VariableCost::SacrificeOneOrMore(_) | VariableCost::DiscardOneOrMore(_) => !variable_candidates(cx, source, player, variable, paid, None).is_empty(),
        // Its power is read as the cost is paid (CR 601.2h), after the mana abilities of CR 601.2g, which may change it: any
        // permanent that passes the filter may yet pay.
        VariableCost::SacrificeWithPowerX(_) => !variable_candidates(cx, source, player, variable, paid, None).is_empty(),
        VariableCost::ExileFromGraveyardWithTypes(n) => {
            types_among(cx, &variable_candidates(cx, source, player, variable, paid, None)) >= n.max(1) as usize
        }
        VariableCost::ExileAnyNumber(spec) => {
            let by = cx.resolving().map(|item| Query::linked(cx, item));
            let asker = Asker { instance: None, source, controller: player, by, spell: false };
            (spec.valid)(cx, &asker, &variable_candidates(cx, source, player, variable, paid, by))
        }
        VariableCost::Measured(measured) => measured_payable(measured.measure, &mana_values(cx, &variable_candidates(cx, source, player, variable, paid, None))),
    }
}

pub(super) fn ask_cards(cx: &mut Cx, player: PlayerId, source: ObjectId, purpose: Purpose, cards: Vec<ObjectId>, count: usize, up_to: bool) -> R<Vec<ObjectId>> {
    let ask = RequestKind::choose_cards(source, purpose, cards.clone(), cards, u32::try_from(count).unwrap_or(u32::MAX), up_to, "");
    match cx.ask_core(player, ask, true)? {
        Answer::Cards(cards) => Ok(cards),
        _ => Err(Stop::Cancel),
    }
}

/// What a variable cost takes, chosen as the cost is chosen (CR 601.2h): the permanents to sacrifice, the cards to exile,
/// or the cards to discard. `x` is the X announced for `SacrificeX`; `paid` is what the cost is paid for
/// (`variable_candidates`).
/// None of `taken`, the cards another cost of the same payment discards or exiles, is a candidate (CR 601.2h, 118.3).
pub(super) fn choose_variable_by(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost, x: u32, paid: Option<CostFor>, taken: &[ObjectId], by: Option<Linked>) -> R<(Vec<ObjectId>, Vec<ObjectId>, Discarding)> {
    let Some(variable) = cost.variable else { return Ok((Vec::new(), Vec::new(), Discarding::default())) };
    let candidates: Vec<ObjectId> = variable_candidates(cx, source, player, variable, paid, by).into_iter().filter(|c| !taken.contains(c)).collect();
    if let VariableCost::DiscardOneOrMore(_) = variable {
        // The hand shown, the cards that pass the filter eligible, as many as the payer likes but one at least: none chosen
        // gives the payment up. Each card pays an instruction that names a characteristic of it (CR 701.9c).
        if candidates.is_empty() {
            return Err(Stop::Cancel);
        }
        let hand = cx.s().zone(Zone::hand(player)).to_vec();
        let n = count_u32(candidates.len());
        let ask = RequestKind::choose_cards(source, Purpose::Discard, hand, candidates, n, true, "");
        let Answer::Cards(cards) = cx.ask_core(player, ask, true)? else { return Err(Stop::Cancel) };
        if cards.is_empty() {
            return Err(Stop::Cancel);
        }
        return Ok((Vec::new(), Vec::new(), Discarding { paying: cards.clone(), cards }));
    }
    if let VariableCost::Measured(measured) = variable {
        let chosen = choose_measured(cx, player, source, measured, candidates, x)?;
        return Ok(match measured.take {
            CostTake::Sacrifice => (chosen, Vec::new(), Discarding::default()),
            CostTake::ExilePermanents | CostTake::ExileFromGraveyard => (Vec::new(), chosen, Discarding::default()),
            // Each card pays an instruction that names a characteristic of it, its mana value (CR 701.9c).
            CostTake::Discard => (Vec::new(), Vec::new(), Discarding { paying: chosen.clone(), cards: chosen }),
        });
    }
    let (sacrifices, exiles) = choose_variable_permanents(cx, player, source, variable, candidates, x)?;
    Ok((sacrifices, exiles, Discarding::default()))
}

/// What a measured cost takes at X = `x`, chosen as the cost is paid (CR 601.2h) from `candidates`. The measure is read then,
/// after the mana abilities of CR 601.2g that may have changed what the candidates are worth: X announced that they can no
/// longer make is taken back (CR 734.1). A discard is chosen from the hand shown whole, the cards that may pay it eligible.
fn choose_measured(cx: &mut Cx, player: PlayerId, source: ObjectId, measured: MeasuredCost, candidates: Vec<ObjectId>, x: u32) -> R<Vec<ObjectId>> {
    if !measured_reaches(measured.measure, &mana_values(cx, &candidates), x) {
        return Err(Stop::Cancel);
    }
    let purpose = match measured.take {
        CostTake::Sacrifice => Purpose::SacrificeCost,
        CostTake::ExilePermanents | CostTake::ExileFromGraveyard => Purpose::ExileToPay,
        CostTake::Discard => Purpose::Discard,
    };
    let ask = |cx: &mut Cx, eligible: Vec<ObjectId>, count: usize, up_to: bool| -> R<Vec<ObjectId>> {
        let shown = if measured.take == CostTake::Discard { cx.s().zone(Zone::hand(player)).to_vec() } else { eligible.clone() };
        let ask = RequestKind::choose_cards(source, purpose, shown, eligible, count_u32(count), up_to, "");
        match cx.ask_core(player, ask, true)? {
            Answer::Cards(cards) => Ok(cards),
            _ => Err(Stop::Cancel),
        }
    };
    Ok(match measured.measure {
        CostMeasure::Count if x == 0 => Vec::new(),
        CostMeasure::Count => ask(cx, candidates, x as usize, false)?,
        CostMeasure::ManaValue => {
            let eligible: Vec<ObjectId> = candidates.into_iter().filter(|&id| cx.mana_value(id) == x).collect();
            ask(cx, eligible, 1, false)?
        }
        CostMeasure::TotalManaValue => {
            let count = candidates.len();
            let chosen = ask(cx, candidates, count, true)?;
            let total: u64 = chosen.iter().map(|&id| u64::from(cx.mana_value(id))).sum();
            // A choice that doesn't come to X does not pay: the announcement is rewound.
            if total != u64::from(x) || chosen.is_empty() {
                return Err(Stop::Cancel);
            }
            chosen
        }
    })
}

/// `choose_variable`'s sacrifices and exiles.
fn choose_variable_permanents(cx: &mut Cx, player: PlayerId, source: ObjectId, variable: VariableCost, candidates: Vec<ObjectId>, x: u32) -> R<(Vec<ObjectId>, Vec<ObjectId>)> {
    match variable {
        // The counters are put by `pay_blight`, on the creature `choose_blight` chose.
        // A tap X cost is a tap cost by the time anything is chosen (`activate`). A discard and a measured cost are chosen by
        // `choose_variable_by` and `choose_measured`.
        VariableCost::DiscardOneOrMore(_) | VariableCost::RemoveAnyNumberOfCounters(_) | VariableCost::BlightX | VariableCost::TapX(_) | VariableCost::Measured(_) => Ok((Vec::new(), Vec::new())),
        VariableCost::SacrificeX(_) | VariableCost::SacrificeAnyNumber { .. } => {
            if x == 0 {
                return Ok((Vec::new(), Vec::new()));
            }
            // A creature that would have paid has gone since X was announced: the announcement is taken back.
            if candidates.len() < x as usize {
                return Err(Stop::Cancel);
            }
            Ok((ask_cards(cx, player, source, Purpose::SacrificeCost, candidates, x as usize, false)?, Vec::new()))
        }
        VariableCost::SacrificeWithPowerX(_) => {
            // Its power is read as the cost is paid (CR 601.2h): one that has shrunk below X since X was announced does not
            // pay, and with none that does the announcement is taken back.
            let eligible: Vec<ObjectId> = candidates.into_iter().filter(|&id| power_at_least(cx, id, x)).collect();
            if eligible.is_empty() {
                return Err(Stop::Cancel);
            }
            Ok((ask_cards(cx, player, source, Purpose::SacrificeCost, eligible, 1, false)?, Vec::new()))
        }
        VariableCost::SacrificeOneOrMore(_) => {
            if candidates.is_empty() {
                return Err(Stop::Cancel);
            }
            // As the C# engine asked it: one mandatory permanent (unless it is the only one), then up to all the rest.
            let first = if candidates.len() > 1 {
                match ask_cards(cx, player, source, Purpose::SacrificeCost, candidates.clone(), 1, false)?.first() {
                    Some(&f) => f,
                    None => return Err(Stop::Cancel),
                }
            } else {
                candidates[0]
            };
            let mut chosen = vec![first];
            let rest: Vec<ObjectId> = candidates.into_iter().filter(|&c| c != first).collect();
            if !rest.is_empty() {
                let n = rest.len();
                let more = ask_cards(cx, player, source, Purpose::SacrificeCost, rest.clone(), n, true)?;
                chosen.extend(rest.into_iter().filter(|c| more.contains(c)));
            }
            Ok((chosen, Vec::new()))
        }
        VariableCost::ExileAnyNumber(spec) => {
            let by = cx.resolving().map(|item| Query::linked(cx, item));
            let asker = Asker { instance: None, source, controller: player, by, spell: false };
            let count = candidates.len();
            let chosen = if count == 0 { Vec::new() } else { ask_cards(cx, player, source, Purpose::ExileToPay, candidates, count, true)? };
            if !(spec.valid)(cx, &asker, &chosen) { return Err(Stop::Cancel); }
            Ok((Vec::new(), chosen))
        }
        VariableCost::ExileFromGraveyardWithTypes(n) => {
            if types_among(cx, &candidates) < n.max(1) as usize {
                return Err(Stop::Cancel);
            }
            let count = candidates.len();
            let chosen = ask_cards(cx, player, source, Purpose::ExileToPay, candidates, count, true)?;
            // A choice covering too few card types does not pay: the announcement is rewound.
            if types_among(cx, &chosen) < n.max(1) as usize {
                return Err(Stop::Cancel);
            }
            Ok((Vec::new(), chosen))
        }
    }
}

/// Pays the permanents part of a cost, once the rest is paid. `ability` is the activated ability whose cost it is: the
/// permanents its cost exiles are "exiled with" its source, linked to the other abilities of its text (CR 406.6, 607.2a). A
/// permanent spell's are linked by the caller to the spell, and so to the permanent it becomes (CR 607.2q); an instant's or a
/// sorcery's are not, that rule being of abilities (CR 607.2a). Where a player leaves the game at a question of the payment, it is
/// made whole by what `player` still controls, or not at all (CR 118.3, 800.4a, 800.4f, `Cx::one_event`).
pub(crate) fn pay_permanents(cx: &mut Cx, player: PlayerId, cost: &Cost, chosen: &[ObjectId], ability: Option<Linked>, pending: &mut Vec<ObjectId>) -> Vec<(usize, ObjectId)> {
    if !cost.components.is_empty() {
        let mut parts = Vec::new();
        atomic_costs(cost, &mut parts);
        let mut at = 0;
        let mut selections = Vec::new();
        for part in parts {
            let n = part.permanents.map_or(0, |p| p.count as usize);
            selections.push((part, &chosen[at..at + n]));
            at += n;
        }
        let mut paid = Vec::new();
        // A permanent can be tapped for one component and sacrificed for another: pay taps first.
        for tap in [true, false] {
            for (component, (part, objects)) in selections.iter().enumerate() {
                if part.tap_permanents == tap {
                    paid.extend(pay_permanents(cx, player, part, objects, ability, pending).into_iter().map(|(_, object)| (component, object)));
                }
            }
        }
        return paid;
    }
    cx.one_event(|cx| {
        let theirs = |&id: &ObjectId| live(cx.s(), id) && cx.s().obj(id).controller == player;
        if chosen.iter().all(theirs) { pay_permanents_at_once(cx, player, cost, chosen, ability, pending) } else { Vec::new() }
    })
}

fn pay_permanents_at_once(cx: &mut Cx, player: PlayerId, cost: &Cost, chosen: &[ObjectId], ability: Option<Linked>, pending: &mut Vec<ObjectId>) -> Vec<(usize, ObjectId)> {
    if cost.tap_permanents {
        return ops::tap_together_with(cx, pending, chosen, player).into_iter().map(|id| (0, id)).collect();
    }
    let moved = match cost.permanents.map(|p| p.action) {
        // Paid with each one returned, though a replacement sends it elsewhere (CR 118.11): a commander put into the command
        // zone instead (CR 903.9b) is still the attacker ninjutsu returned.
        Some(PermanentAction::ReturnToHand | PermanentAction::BeamUp) => ops::move_toward_hand(cx, chosen, false),
        Some(PermanentAction::Sacrifice) => ops::sacrifice(cx, player, chosen),
        Some(PermanentAction::Exile) => match ability {
            Some(source) => {
                let still: Vec<ObjectId> = chosen.iter().copied().filter(|&id| live(cx.s(), id) && cx.s().obj(id).zone.is(ZoneKind::Battlefield)).collect();
                ops::exile_with(cx, &still, source, false)
            }
            None => ops::exile_all(cx, chosen),
        },
        None => Vec::new(),
    };
    // The verb returns the new objects made by this very action (including replacement destinations), not nested moves.
    // Match through each chosen object's exact new incarnation, rather than a coincidentally adjacent history record.
    chosen.iter().copied().filter(|&id| cx.s().obj(id).became.is_some_and(|new| moved.contains(&new))).map(|id| (0, id)).collect()
}

/// The most an emerge cost could come down by right now (CR 702.119a): the mana values of the richest permanents it could
/// sacrifice. What it comes down by is not known until the player has chosen, so this is only what makes the cast worth
/// offering.
pub(crate) fn emerge_reduction(cx: &Cx, player: PlayerId, card: ObjectId, cost: &Cost) -> u32 {
    let Some(p) = cost.permanents.filter(|_| cost.emerge) else { return 0 };
    let asker = Asker { instance: None, source: card, controller: player, by: None, spell: true };
    let mut values: Vec<u32> =
        cx.permanents_of(player).into_iter().filter(|&id| pays_permanents(cx, cost, &p, &asker, id, Some(CostFor::Spell))).map(|id| cx.mana_value(id)).collect();
    values.sort_unstable_by(|a, b| b.cmp(a));
    values.iter().take(p.count as usize).sum::<u32>()
}

/// The creatures a cost that taps one to reduce its mana may tap (CR 702.180a): the controller's untapped creatures. A
/// creature with summoning sickness may be tapped, since this is not its own {T} ability (CR 302.6, 107.5).
pub(crate) fn reducer_candidates(cx: &Cx, controller: PlayerId) -> Vec<ObjectId> {
    cx.permanents_of(controller).into_iter().filter(|&id| !cx.s().obj(id).tapped && cx.chars(id).is(CardType::Creature)).collect()
}

/// What tapping `creature` takes off the generic mana of the total cost (CR 702.180a): its power, none if that is below 0.
pub(crate) fn reduction_of(cx: &Cx, creature: ObjectId) -> u32 {
    cx.chars(creature).power.unwrap_or(0).max(0) as u32
}

/// Chooses the creature a cost taps to reduce its mana (CR 702.180b, 601.2b): up to one untapped creature, asked as the cost
/// is chosen, before any target. Nothing is asked when there is no creature to tap.
///
/// The prompt says what tapping each creature takes off: its power, but never more than the generic mana the total cost will
/// have (CR 702.180a), since colored mana does not come down (CR 601.2f). That total is only settled once X, a kicker, the
/// modes a payment decides, splicing and the targets are announced (CR 601.2b-f), all after this question: while any of them
/// could still change it, or the hybrid symbols could be announced into different generic mana (CR 107.4e, 118.7e), the most
/// tapping it could take is its power, and the prompt says "up to" (`up_to`). Settled, the cost changes in play are applied
/// and the prompt says exactly min(power, generic).
pub(crate) fn choose_reducer(cx: &mut Cx, player: PlayerId, source: ObjectId, cost: &Cost, later: bool, targeted: bool) -> R<Option<ObjectId>> {
    if !cost.tap_to_reduce {
        return Ok(None);
    }
    let eligible = reducer_candidates(cx, player);
    if eligible.is_empty() {
        return Ok(None);
    }
    // Before any target is chosen (CR 601.2b), so a change that reads the targets is not in it: `targeted` is a spell with
    // targets that a cost change (its own, or one in play) could read. Every way a reduction by hybrid mana is split and the
    // hybrid symbols are announced (CR 118.7e, 601.2b), asked after it, comes to the same generic mana, or it is unsettled
    // too. The least the total may come to (Trinisphere) is applied after the reduction (CR 601.2f), so not here.
    let (mut most, mut fewest) = (0u32, u32::MAX);
    change_any(cx, &cost_change_sources(cx), player, Costed::Spell(source), cost.mana, None, &[], None, &mut |c, _least| {
        most = most.max(c.generic);
        fewest = fewest.min(c.generic);
        false
    });
    let up_to = later || most != fewest || targeted;
    let powers = eligible
        .iter()
        .map(|&c| (if up_to { reduction_of(cx, c) } else { reduction_of(cx, c).min(most) }) as i32)
        .collect();
    let ask = RequestKind::TapForPower { source, purpose: Purpose::TapToReduce, cards: eligible, powers, minimum: 0, up_to };
    match cx.ask_core(player, ask, true)? {
        Answer::Cards(cards) => Ok(cards.first().copied()),
        _ => Err(Stop::Cancel),
    }
}

/// Life being paid, as the change to a life total: never more than the payer has (CR 119.4, judged before it is paid), so
/// it is a life total's width.
pub(crate) fn life_paid(life: u32) -> i32 {
    i32::try_from(life).unwrap_or(i32::MAX)
}

/// Whether `player` could pay `life` life now (CR 119.4): any amount of 0 (CR 119.4b), otherwise only with a life total
/// at least that high, and not while they can't lose life or their life total can't change (CR 119.8).
pub fn can_pay_life(cx: &Cx, player: PlayerId, life: u32) -> bool {
    // CR 119.4b: 0 life can always be paid.
    life == 0 || i64::from(payable_life(cx, player)) >= i64::from(life)
}

/// Whether `player` could pay `life` life now for a cost paid for `paid` (CR 119.4): as `can_pay_life` says, and any amount
/// but 0 not at all where a static ability says life can't be paid for it (`payable_life_for`).
pub fn can_pay_life_for(cx: &Cx, player: PlayerId, life: u32, paid: Option<CostFor>) -> bool {
    // CR 119.4b: 0 life can always be paid, "even if an effect says players can't pay life".
    life == 0 || i64::from(payable_life_for(cx, player, paid)) >= i64::from(life)
}

/// The most life `player` may pay for a cost paid for `paid` (CR 119.4): `payable_life`, or none at all to cast a spell or
/// activate an ability while a static ability says life can't be paid for it (CR 101.2, `CardDef::cost_bans`: Yasharn,
/// Implacable Earth; Karn's Sylex, for abilities that aren't mana abilities). `None` is a payment for anything else - a cost
/// paid as a spell or ability resolves (Yasharn's ruling: "Other things may still cause players to pay life"), a special
/// action's - which they leave alone.
pub fn payable_life_for(cx: &Cx, player: PlayerId, paid: Option<CostFor>) -> i32 {
    if paid.is_some_and(|f| static_rules::cost_banned(cx, cx.cards(), player, f, CostPayment::Life)) {
        0
    } else {
        payable_life(cx, player)
    }
}

/// Whether something stops `player` paying any life for a cost paid for `paid`, whatever their life total: a ban on paying
/// it for that (`payable_life_for`), or their life total unable to go down (CR 119.8, `payable_life`).
pub(crate) fn life_restricted(cx: &Cx, player: PlayerId, paid: Option<CostFor>) -> bool {
    paid.is_some_and(|f| static_rules::cost_banned(cx, cx.cards(), player, f, CostPayment::Life)) || !cantrip_api::Game::can_lose_life(cx, player)
}

/// Whether `player`'s life total can't change for the whole of a payment, whatever is activated or paid first (CR 119.8): a
/// resolved effect says so for a time (Teferi's Protection's "until your next turn", CR 611.2a-b), which no permanent leaving
/// the battlefield and no life gained ends. Not one that lasts only while its source stays (`Duration::WhileSourceOnBattlefield`),
/// nor a static ability's (Platinum Emperion's), which end as the permanent leaves (CR 611.2b, 611.3a).
pub(crate) fn life_fixed(cx: &Cx, player: PlayerId) -> bool {
    let s = cx.s();
    !s.effects.is_empty() && s.effects.iter().any(|e| e.kind == EffectKind::LifeTotalCantChange(player) && e.duration != Duration::WhileSourceOnBattlefield)
}

/// Whether `player` may sacrifice `id` to pay a cost paid for `paid` (CR 701.21a, 118.3): only a permanent they control ("a
/// player can't sacrifice ... a permanent they don't control"); not a permanent that can't be sacrificed at all (CR 101.2, `static_rules::cant_be_sacrificed`: Hithlain Rope), whatever the cost is for; not to cast
/// a spell or activate an ability while a static ability says it can't be sacrificed for that (`CardDef::cost_bans`:
/// Yasharn, Implacable Earth's nonland permanents, Angel of Jubilation's creatures), which leave a cost paid for anything
/// else (`None`) alone; and, for a cost a resolving spell or ability has the player pay ("unless [they] sacrifice", "you
/// may sacrifice ... If you do", CR 118.12), not when that spell or ability can't cause them to sacrifice (CR 101.2,
/// Tamiyo, Collector of Tales's ruling: "something happens unless you sacrifice" can't be paid).
pub(crate) fn may_sacrifice_for(cx: &Cx, player: PlayerId, id: ObjectId, paid: Option<CostFor>) -> bool {
    cx.s().obj(id).controller == player
        && !static_rules::cant_be_sacrificed(cx, cx.cards(), id)
        && match paid {
            Some(f) => !static_rules::cost_banned(cx, cx.cards(), player, f, CostPayment::Sacrifice(id)),
            None => resolution_may_cause(cx, player, CauseKind::Sacrifice),
        }
}

/// Whether the spell or ability resolving now, if any, may cause `player` to do `kind` (CR 101.2, `cantrip_api::may_cause`):
/// what a cost it has them pay may take (CR 118.12). Nothing is resolving for a special action's cost, which it leaves alone.
pub(super) fn resolution_may_cause(cx: &Cx, player: PlayerId, kind: CauseKind) -> bool {
    cx.effect_controller().is_none_or(|by| cantrip_api::may_cause(cx, by, player, kind))
}

/// The most life `player` may pay (CR 119.4): their life total, or none at all while they can't lose life (CR 119.8: "a cost
/// that involves having that player pay life can't be paid") or their life total can't change (Teferi's Protection's ruling:
/// "You can't pay a cost that includes the payment of any amount of life other than 0 life").
pub fn payable_life(cx: &Cx, player: PlayerId) -> i32 {
    if cantrip_api::Game::can_lose_life(cx, player) {
        cx.s().player(player).life
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cast::ways::tests::{BEAR, cx, ME, table};
    use crate::Game;

    fn creatures(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
        q.chars(id).is(CardType::Creature)
    }

    /// Two creatures of the first player's: one with two -1/-1 counters and a stun counter, the other with one +1/+1
    /// counter.
    fn countered_creatures() -> (Game, ObjectId, ObjectId) {
        let (mut game, ids) = table(&[(&BEAR, Zone::BATTLEFIELD, ME), (&BEAR, Zone::BATTLEFIELD, ME)]);
        let mut c = cx(&mut game);
        counters::put(&mut c, ids[0], CounterKind::MinusOne, 2, ME, counters::How::Cost);
        counters::put(&mut c, ids[0], CounterKind::Stun, 1, ME, counters::How::Cost);
        counters::put(&mut c, ids[1], CounterKind::PlusOne, 1, ME, counters::How::Cost);
        (game, ids[0], ids[1])
    }

    /// CR 118.3, 122.1: "remove two +1/+1 counters from among creatures you control" (Hopeful Initiate) can't be paid with
    /// -1/-1 or stun counters, so one +1/+1 counter among them is too few, and the choice offers only +1/+1 counters.
    #[test]
    fn a_cost_of_one_kind_of_counters_from_among_creatures_takes_only_that_kind() {
        let (mut game, shrunk, grown) = countered_creatures();
        let cost = cantrip_api::remove_kind_counters_among(CounterKind::PlusOne, 2, creatures);
        let among = cost.remove_counters_among.expect("a removal");
        let c = cx(&mut game);
        assert!(!counters_among_payable(&c, grown, ME, &cost));
        let pools: Vec<_> = counter_pools(&c, grown, ME, among, None).iter().map(|p| (p.object, p.kind, p.count)).collect();
        assert_eq!(pools, [(grown, CounterKind::PlusOne, 1)]);
        let mut c = cx(&mut game);
        counters::put(&mut c, shrunk, CounterKind::PlusOne, 1, ME, counters::How::Cost);
        assert!(counters_among_payable(&c, grown, ME, &cost));
        let pools: Vec<_> = counter_pools(&c, grown, ME, among, None).iter().map(|p| (p.object, p.kind, p.count)).collect();
        assert_eq!(pools, [(shrunk, CounterKind::PlusOne, 1), (grown, CounterKind::PlusOne, 1)]);
    }

    /// CR 118.3, 122.1: "remove three counters from among creatures you control" (Tayam, Luminous Enigma) takes counters of
    /// any kinds, -1/-1 and stun counters too.
    #[test]
    fn a_cost_of_any_counters_from_among_creatures_takes_every_kind() {
        let (mut game, shrunk, grown) = countered_creatures();
        let cost = cantrip_api::remove_counters_among(4, creatures);
        let c = cx(&mut game);
        assert!(counters_among_payable(&c, grown, ME, &cost));
        assert!(!counters_among_payable(&c, grown, ME, &cantrip_api::remove_counters_among(5, creatures)));
        let pools: Vec<_> = counter_pools(&c, grown, ME, cost.remove_counters_among.expect("a removal"), None).iter().map(|p| (p.object, p.kind)).collect();
        assert_eq!(pools.len(), 3);
        assert!(pools.contains(&(shrunk, CounterKind::MinusOne)) && pools.contains(&(shrunk, CounterKind::Stun)) && pools.contains(&(grown, CounterKind::PlusOne)));
    }
}

#[cfg(test)]
#[path = "../pay_life_replacement_tests.rs"]
mod pay_life_replacement_tests;

#[cfg(test)]
#[path = "../random_discard_cost_tests.rs"]
mod random_discard_cost_tests;

#[cfg(test)]
#[path = "../symbol_exile_words_tests.rs"]
mod symbol_exile_words_tests;
