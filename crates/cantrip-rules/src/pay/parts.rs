//! The parts of a cost other than mana, each its own way: what may pay it, choosing that, and paying it (CR 601.2h).

use cantrip_api::*;
use cantrip_api::pay;

use crate::{Cx, ops, R, Stop};
use crate::cast::cost::{change_any, cost_change_sources};
use crate::layers::live;
use crate::pay::bans::{self, may_pay_life};
use crate::pay::offer::{cards_represented, mana_feed, most_by_then, permanents_at_most};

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
    // Each component's parts, which the whole may hold only some of (`Cost::sequence`).
    let (fixed, copies) = parts_of(cost).flat_map(|part| part.parts.iter()).fold((0u32, 0u32), |(fixed, copies), p| {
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
    let kind = cost.removes_x_counters().or_else(|| parts_of(cost).find_map(Cost::removes_x_counters))?;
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
    let sacrifices = |part: &&Cost| part.sacrifices_self() || part.parts.any(pay::What::Giver, pay::Act::Remove, pay::Zones::GRAVEYARD)
        || part.parts.chosen_permanents().is_some_and(|p| p.n > 0 && p.rule.does.sacrifices());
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

/// The creature type `source` chose in secret as the text `by` (its own, if none) and who chose it, while it is still the
/// permanent that chose it, not one that has left the battlefield (CR 607.2d, 400.7).
pub(super) fn secret_type_of(cx: &Cx, source: ObjectId, by: Option<Linked>) -> Option<(Subtype, PlayerId)> {
    if !live(cx.s(), source) {
        return None;
    }
    cx.s().secret_subtype(by.unwrap_or_else(|| cx.text_linked(source)))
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
        && crate::pay::bans::may_take_for(cx, paid, &paying, part.rule, id)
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


/// Pays a part of a cost with the permanents `player` chose (`Game::pay_with_permanents`): as one event, and only where `player`
/// still controls every one of them. Those paid: each one whose new object this very move made (a replacement's destination
/// among them, CR 118.11), never one moved by something else. An exile is linked to `by` where the cost links it (CR 607.2a,
/// 607.2q). Where a player leaves the game at a question of the payment, it is made whole by what `player` still controls, or
/// not at all (CR 118.3, 800.4a, 800.4f, `Cx::one_event`).
pub(crate) fn pay_permanents(cx: &mut Cx, player: PlayerId, how: PermanentAction, chosen: &[ObjectId], by: Option<Linked>) -> Vec<ObjectId> {
    cx.one_event(|cx| {
        let theirs = |&id: &ObjectId| live(cx.s(), id) && cx.s().obj(id).controller == player;
        if !chosen.iter().all(theirs) {
            return Vec::new();
        }
        let moved = match how {
            PermanentAction::Tap => return ops::tap_together_with(cx, &mut Vec::new(), chosen, player),
            PermanentAction::ReturnToHand => ops::move_toward_hand(cx, chosen, false),
            PermanentAction::Sacrifice => ops::sacrifice(cx, player, chosen),
            PermanentAction::Exile => match by {
                Some(source) => {
                    let still: Vec<ObjectId> = chosen.iter().copied().filter(|&id| live(cx.s(), id) && cx.s().obj(id).zone.is(ZoneKind::Battlefield)).collect();
                    ops::exile_with(cx, &still, source, false)
                }
                None => ops::exile_all(cx, chosen),
            },
        };
        // The verb returns the new objects made by this very action (including replacement destinations), not nested moves.
        // Match through each chosen object's exact new incarnation, rather than a coincidentally adjacent history record.
        chosen.iter().copied().filter(|&id| cx.s().obj(id).became.is_some_and(|new| moved.contains(&new))).collect()
    })
}

/// What a part that takes something off the total cost (`PayRule::less`) took as its payer announced they would pay its cost
/// (CR 601.2b): the objects, and, where only how many was announced (`Less::fixed`), those that could have paid then. The total is
/// determined knowing them (CR 601.2f), and the part is paid with them (CR 601.2h, `Bill::lessened`).
#[derive(Clone)]
pub(crate) struct Lessened {
    pub origin: CostOrigin,
    /// Its cost's component (`atomic_costs`), and its place among that component's parts (`PayParts::lessening`).
    pub component: usize,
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
    for (component, c) in parts_of(cost).enumerate() {
    for (place, part) in c.parts.lessening() {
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
        out.push(Lessened { origin, component, place, part, objects, could });
    }
    }
    Ok(())
}

/// The generic mana `player`'s total could most come down by for the parts of `cost` that take something off it (`PayRule::less`)
/// and take nothing a mana ability could have used first (not those that tap, `tapped_less`), right now, for casting `card`: of
/// what each may take, the most it may that are worth the most. What it comes down by is not known until the player has chosen,
/// so this is only what makes the cast look payable (advice).
pub(crate) fn most_less(cx: &Cx, player: PlayerId, card: ObjectId, cost: &Cost) -> u32 {
    let asker = Asker::spell(card, player);
    parts_of(cost).flat_map(|c| c.parts.lessening()).filter(|(_, p)| p.rule.does.act != pay::Act::Tap).map(|(_, part)| {
        let Some(less) = part.rule.less else { return 0 };
        let paying = pay::Payment::of(asker, None, &part, &[]);
        let take = crate::pay::bans::takes(cx, Some(CostFor::Spell), &paying, part.rule);
        let mut could = take.rule.among.unwrap_or(take.from);
        let most = match take.rule.count {
            Count::Exactly(n) | Count::UpTo(n) => n as usize,
            _ => could.len(),
        };
        could.sort_by_cached_key(|&c| std::cmp::Reverse((less.by)(cx, &paying, &[c])));
        could.truncate(most);
        (less.by)(cx, &paying, &could)
    }).sum()
}

/// What the parts of `cost` that take something off its total by tapping permanents (`PayRule::less`, harmonize's creature) may
/// tap for `card`, each with what tapping it takes off: one tapped so makes no mana for the cost (CR 601.2h), so the advice
/// judges each apart, the permanent kept out of what makes the mana (`available_without`).
pub(crate) fn tapped_less(cx: &Cx, player: PlayerId, card: ObjectId, cost: &Cost) -> Vec<(ObjectId, u32)> {
    let asker = Asker::spell(card, player);
    parts_of(cost).flat_map(|c| c.parts.lessening()).filter(|(_, p)| p.rule.does.act == pay::Act::Tap).flat_map(|(_, part)| {
        let Some(less) = part.rule.less else { return Vec::new() };
        let paying = pay::Payment::of(asker, None, &part, &[]);
        let take = crate::pay::bans::takes(cx, Some(CostFor::Spell), &paying, part.rule);
        take.rule.among.unwrap_or(take.from).into_iter().map(|c| (c, (less.by)(cx, &paying, &[c]))).collect()
    }).collect()
}

/// The generic mana the total cost of casting `source` for `cost` will have, where nothing announced after the parts that take
/// something off it are chosen could change it (CR 601.2b-f): `later`, X, a kicker, the modes a payment decides, splicing onto
/// Arcane or a cost its targets define being still to come; `targeted`, a spell with targets a cost change could read. Every way
/// a reduction by hybrid mana is split and the hybrid symbols are announced (CR 118.7e, 601.2b), asked after it, comes to the same
/// generic mana, or it is unsettled too. The least the total may come to (Trinisphere) is applied after the reductions (CR
/// 601.2f), so not here.
pub(crate) fn settled_generic(cx: &Cx, player: PlayerId, source: ObjectId, cost: &Cost, later: bool, targeted: bool) -> Option<u32> {
    if later || targeted {
        return None;
    }
    let (mut most, mut fewest) = (0u32, u32::MAX);
    change_any(cx, &cost_change_sources(cx), player, Costed::Spell(source), cost.mana, None, &[], None, &mut |c, _least| {
        most = most.max(c.generic);
        fewest = fewest.min(c.generic);
        false
    });
    (most == fewest).then_some(most)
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
    if !may_pay_life(cx, player, paid) {
        0
    } else {
        payable_life(cx, player)
    }
}

/// Whether something stops `player` paying any life for a cost paid for `paid`, whatever their life total: a ban on paying
/// it for that (`payable_life_for`), or their life total unable to go down (CR 119.8, `payable_life`).
pub(crate) fn life_restricted(cx: &Cx, player: PlayerId, paid: Option<CostFor>) -> bool {
    !may_pay_life(cx, player, paid) || !cantrip_api::Game::can_lose_life(cx, player)
}

/// Whether `player`'s life total can't change for the whole of a payment, whatever is activated or paid first (CR 119.8): a
/// resolved effect says so for a time (Teferi's Protection's "until your next turn", CR 611.2a-b), which no permanent leaving
/// the battlefield and no life gained ends. Not one that lasts only while its source stays (`Duration::WhileSourceOnBattlefield`),
/// nor a static ability's (Platinum Emperion's), which end as the permanent leaves (CR 611.2b, 611.3a).
pub(crate) fn life_fixed(cx: &Cx, player: PlayerId) -> bool {
    let s = cx.s();
    !s.effects.is_empty() && s.effects.iter().any(|e| e.kind == EffectKind::LifeTotalCantChange(player) && e.duration != Duration::WhileSourceOnBattlefield)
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
    use crate::counters;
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

    /// What a removal of counters from among permanents may take (`pay::chosen::REMOVE_COUNTERS_AMONG`), and whether that is enough:
    /// the permanents with counters of its kind, each worth those counters toward its number.
    fn counters_among(c: &Cx, source: ObjectId, cost: &Cost) -> (Vec<(ObjectId, i32)>, bool) {
        let part = cost.parts.iter().next().expect("a removal");
        let asker = Asker { instance: None, source, controller: ME, by: None, spell: false };
        let paying = pay::Payment::of(asker, None, &part, &[]);
        let take = crate::pay::bans::takes(c, None, &paying, part.rule);
        let worth = take.rule.goal.as_ref().expect("a total of counters").worth.clone();
        (take.from.iter().copied().zip(worth).collect(), crate::pay::bans::payable(c, None, &paying, part.rule))
    }

    /// CR 118.3, 122.1: "remove two +1/+1 counters from among creatures you control" (Hopeful Initiate) can't be paid with
    /// -1/-1 or stun counters, so one +1/+1 counter among them is too few, and only the +1/+1 counters count.
    #[test]
    fn a_cost_of_one_kind_of_counters_from_among_creatures_takes_only_that_kind() {
        let (mut game, shrunk, grown) = countered_creatures();
        let cost = cantrip_api::remove_kind_counters_among(CounterKind::PlusOne, 2, creatures);
        let c = cx(&mut game);
        assert_eq!(counters_among(&c, grown, &cost), (vec![(grown, 1)], false));
        let mut c = cx(&mut game);
        counters::put(&mut c, shrunk, CounterKind::PlusOne, 1, ME, counters::How::Cost);
        assert_eq!(counters_among(&c, grown, &cost), (vec![(shrunk, 1), (grown, 1)], true));
    }

    /// CR 118.3, 122.1: "remove three counters from among creatures you control" (Tayam, Luminous Enigma) takes counters of
    /// any kinds, -1/-1 and stun counters too.
    #[test]
    fn a_cost_of_any_counters_from_among_creatures_takes_every_kind() {
        let (mut game, shrunk, grown) = countered_creatures();
        let c = cx(&mut game);
        assert_eq!(counters_among(&c, grown, &cantrip_api::remove_counters_among(4, creatures)), (vec![(shrunk, 3), (grown, 1)], true));
        assert!(!counters_among(&c, grown, &cantrip_api::remove_counters_among(5, creatures)).1);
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
