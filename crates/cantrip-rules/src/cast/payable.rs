//! Whether a cast or an activation could be paid for at some legal announcement (CR 601.2b-h): the search of modes, targets and X,
//! and what covers a spell's total - the mana at hand, and what may pay for it besides.

use cantrip_api::*;
use cantrip_state::{XCost, XCosted};

use crate::{Cx, later_boards as later, ops, static_rules};
use crate::activate::{activated, activation_available};
use crate::advice::advice_game;
use crate::cast::announce::least_x;
use crate::cast::as_cast::{AsFace, cast_face_id, face_of, spell_chars};
use crate::cast::cost::{
    at_least, change_any, Deltas, deltas_as, deltas_watched, lasting_changes, least_cost, least_cost_parts, modal_cost,
    NO_SHARE, Share, x_total,
};
use crate::layers;
use crate::mana::available::{
    activation_covered, affordable_with, Available, available, available_in_public, available_without, Tap, TapFor,
};
use crate::pay::mana::{
    ability_payment, activation_any, any_type_part, as_paid_on, convoked, mana_cost_share_judged, spell_payment,
};
use crate::pay::offer::{
    activating, activation_takes, can_pay_other, imposed_takes, life_payable_fed, mana_feed, spell_takes, variable_most,
};
use crate::pay::parts::{blight_x_most, emerge_reduction, payable_life_for, reducer_candidates, reduction_of};
use crate::pay::window::ManaWindow;
use crate::permissions::{judging_cast, MOST_MANA_VALUE_TRIED};
use crate::targets::{
    candidates, divided_slots, divided_x_bound, eligible_modes, mode_specs, offer_spell, target_candidates,
    targets_with_cast, within_together,
};

/// How many steps - target announcements, choices toward one, and announcements made before the targets - the search for a
/// payable announcement (`some_cast`, `some_activation`) takes before it stops and answers that one might be paid for:
/// advice that offers an action whose cost the choices then made leave unpayable, and that is taken back (CR 601.2h,
/// 734.1), never one that withholds an action that could be taken. Reached only by many choices among many candidates
/// ("any number of targets" over a dozen) on a spell or ability something could change the cost of.
pub(crate) const ANNOUNCEMENT_BUDGET: u32 = 4096;

/// What is announced before the targets that the total cost follows from (CR 601.2b, 601.2f): the modes (a mask as
/// `StackItem::modes` holds them, with their costs, CR 700.2, 702.172a, 702.120a), X, the kicker (the times kicked, or the
/// X of a kicker with {X}), the optional additional cost, and the mana of the cards spliced onto the spell (CR 702.47a).
/// `NONE` is the cheapest: what the advice judges before anything is announced.
/// `spell` is the card as the spell will be once they are announced (`Announcing`), for the cost changes to read.
#[derive(Clone)]
pub(super) struct Earlier {
    pub(super) modes: Option<u32>,
    pub(super) x: u32,
    pub(super) kicks: u32,
    pub(super) paid: bool,
    pub(super) splice: ManaCost,
    pub(super) spell: Option<Obj>,
}

impl Earlier {
    const NONE: Earlier = Earlier { modes: None, x: 0, kicks: 0, paid: false, splice: ManaCost::ZERO, spell: None };
}

/// The game as a spell's targets and total cost are judged once what comes before them is announced (CR 601.2b-c, 601.2f):
/// the card has the X, the kicker, the optional cost and the gift announced, as the spell on the stack will (a filter reads
/// them: "if this spell was kicked, instead target any creature").
pub(super) struct Announcing<'a> {
    pub(super) q: &'a dyn Query,
    pub(super) spell: ObjectId,
    pub(super) obj: Obj,
    /// The X its targets are judged with (`Query::announced_x`): none where they may be any that some X allows.
    pub(super) x: Option<u32>,
}

impl Query for Announcing<'_> {
    fn announced_x(&self) -> Option<u32> {
        self.x
    }

    fn words(&self, id: ObjectId) -> Words {
        self.q.words(id)
    }

    fn others_text(&self) -> OthersText<'_> {
        self.q.others_text()
    }

    fn can_attach_to(&self, attachment: ObjectId, host: ObjectId) -> bool {
        crate::attach::host_allows(self, attachment, host, true)
    }

    fn enchanting_forbidden(&self, host: ObjectId, aura: ObjectId, attaching: bool) -> bool {
        self.q.enchanting_forbidden(host, aura, attaching)
    }

    fn ability_giver(&self, asker: &Asker) -> Option<ObjectId> {
        self.q.ability_giver(asker)
    }

    fn can_untap(&self, permanent: ObjectId) -> bool {
        self.q.can_untap(permanent)
    }

    fn goaders(&self, creature: ObjectId) -> Vec<PlayerId> {
        self.q.goaders(creature)
    }

    fn colorless_as_damage_source(&self, source: ObjectId, colors: ColorSet) -> bool {
        self.q.colorless_as_damage_source(source, colors)
    }

    fn has_granted_way(&self, card: ObjectId) -> bool {
        self.q.has_granted_way(card)
    }

    fn mana_could_pay(&self, mana: &[(Mana, u32, bool)], at_most: u32, cost: &ManaCost) -> bool {
        crate::mana::search::mana_could_pay(mana, at_most, cost)
    }

    fn producible_types(&self, permanent: ObjectId) -> (ColorSet, bool) {
        self.q.producible_types(permanent)
    }

    fn seen_by_all(&self, id: ObjectId) -> bool {
        self.q.seen_by_all(id)
    }

    fn speculate_resolution(&self, item: Target, settled: &dyn Fn(&cantrip_api::Speculated<'_>) -> bool, visit: &mut dyn FnMut(&cantrip_api::Speculated<'_>) -> std::ops::ControlFlow<()>) -> cantrip_api::Speculation<()> {
        self.q.speculate_resolution(item, settled, visit)
    }

    fn linked_card(&self, card: CardId) -> CardId {
        self.q.linked_card(card)
    }

    fn names_its_source(&self, waiting: Waiting) -> bool {
        self.q.names_its_source(waiting)
    }

    fn text_linked(&self, source: ObjectId) -> Linked {
        self.q.text_linked(source)
    }

    fn state(&self) -> &GameState {
        self.q.state()
    }

    fn instructing(&self) -> Option<&StackItem> {
        self.q.instructing()
    }

    fn activation_under_way(&self) -> Option<ActivationUnderWay> {
        self.q.activation_under_way()
    }

    fn effect_controller(&self) -> Option<PlayerId> {
        self.q.effect_controller()
    }

    /// The spell's counts the X announced for each {X} in its mana cost (CR 202.3e), where the view beneath, which doesn't know it
    /// yet, counts 0 - or counts the X the spell on the stack already has.
    fn mana_value(&self, id: ObjectId) -> u32 {
        let value = self.q.mana_value(id);
        if id != self.spell {
            return value;
        }
        let beneath = self.q.obj(id);
        let counted = if beneath.zone.is(ZoneKind::Stack) { beneath.x } else { 0 };
        let per = u32::from(self.q.mana_cost(id).x);
        value + per * self.obj.x - per * counted
    }

    fn card(&self, id: CardId) -> &'static CardDef {
        self.q.card(id)
    }

    fn card_table(&self) -> &CardTable {
        self.q.card_table()
    }

    fn chars(&self, id: ObjectId) -> Chars {
        self.q.chars(id)
    }

    fn token_chars(&self, card: CardId, copy: Option<Copiable>) -> Chars {
        self.q.token_chars(card, copy)
    }

    fn copiable_colors(&self, id: ObjectId) -> ColorSet {
        self.q.copiable_colors(id)
    }

    fn card_id(&self, def: &'static CardDef) -> CardId {
        self.q.card_id(def)
    }

    fn lost_all_abilities(&self, id: ObjectId) -> bool {
        self.q.lost_all_abilities(id)
    }

    fn events(&self) -> &[Record] {
        self.q.events()
    }

    fn can_target(&self, asker: &Asker, target: Target) -> bool {
        self.q.can_target(asker, target)
    }

    fn obj(&self, id: ObjectId) -> &Obj {
        if id == self.spell { &self.obj } else { self.q.obj(id) }
    }
}

/// The candidates of a slot that the search takes as alike (`AnnouncementSearch::slot`), and whether a cost change judged
/// since told any of them apart. `reads_x`: whether a change read what the X announced is part of - the spell's mana value (CR
/// 202.3e) or its record, all that `Announcing` answers of it that X changes.
#[derive(Default)]
pub(crate) struct Watching {
    pub(super) alike: std::cell::RefCell<Vec<ObjectId>>,
    pub(super) told: std::cell::Cell<bool>,
    pub(super) reads_x: std::cell::Cell<bool>,
}

/// The game as the cost changes read it while some candidates are taken as alike (`Watching`): every way a change could tell
/// one of them from another is noted - asking about one of them (its characteristics, its mana value, whether it may be
/// targeted), or reading anything that could name one (an object's record, the state, the history). A change that only
/// counts its targets, or reads the spell it costs, tells none apart (Fireball's "{1} more for each target beyond the
/// first"). A change compares a target to no object it was not given or did not read, so to tell two alike candidates apart
/// it must read one of these.
pub(super) struct Watch<'a> {
    pub(super) q: &'a dyn Query,
    pub(super) w: &'a Watching,
    /// The spell being costed, a card not yet cast, where its record names no other object (`Obj::links_an_object`): reading
    /// it tells no candidates apart. A record that links one (what exiled it, what it became, ...) is noted as any is.
    pub(super) spell: Option<ObjectId>,
}

impl Watch<'_> {
    fn note(&self, id: ObjectId) {
        if self.w.alike.borrow().contains(&id) {
            self.w.told.set(true);
        }
    }
}

impl Query for Watch<'_> {
    fn words(&self, id: ObjectId) -> Words {
        self.note(id);
        self.q.words(id)
    }

    fn others_text(&self) -> OthersText<'_> {
        self.q.others_text()
    }

    fn can_attach_to(&self, attachment: ObjectId, host: ObjectId) -> bool {
        crate::attach::host_allows(self, attachment, host, true)
    }

    fn enchanting_forbidden(&self, host: ObjectId, aura: ObjectId, attaching: bool) -> bool {
        self.note(host);
        self.q.enchanting_forbidden(host, aura, attaching)
    }

    fn ability_giver(&self, asker: &Asker) -> Option<ObjectId> {
        self.note(asker.source);
        let giver = self.q.ability_giver(asker);
        if let Some(giver) = giver {
            self.note(giver);
        }
        giver
    }

    fn can_untap(&self, permanent: ObjectId) -> bool {
        self.w.told.set(true);
        self.q.can_untap(permanent)
    }

    fn goaders(&self, creature: ObjectId) -> Vec<PlayerId> {
        self.w.told.set(true);
        self.q.goaders(creature)
    }

    fn colorless_as_damage_source(&self, source: ObjectId, colors: ColorSet) -> bool {
        self.note(source);
        self.q.colorless_as_damage_source(source, colors)
    }

    fn has_granted_way(&self, card: ObjectId) -> bool {
        self.w.told.set(true);
        self.q.has_granted_way(card)
    }

    fn mana_could_pay(&self, mana: &[(Mana, u32, bool)], at_most: u32, cost: &ManaCost) -> bool {
        crate::mana::search::mana_could_pay(mana, at_most, cost)
    }

    fn producible_types(&self, permanent: ObjectId) -> (ColorSet, bool) {
        self.w.told.set(true);
        self.q.producible_types(permanent)
    }

    fn seen_by_all(&self, id: ObjectId) -> bool {
        self.note(id);
        self.q.seen_by_all(id)
    }

    fn speculate_resolution(&self, item: Target, settled: &dyn Fn(&cantrip_api::Speculated<'_>) -> bool, visit: &mut dyn FnMut(&cantrip_api::Speculated<'_>) -> std::ops::ControlFlow<()>) -> cantrip_api::Speculation<()> {
        self.w.told.set(true);
        self.q.speculate_resolution(item, settled, visit)
    }

    fn linked_card(&self, card: CardId) -> CardId {
        self.q.linked_card(card)
    }

    fn names_its_source(&self, waiting: Waiting) -> bool {
        self.q.names_its_source(waiting)
    }

    fn text_linked(&self, source: ObjectId) -> Linked {
        self.q.text_linked(source)
    }

    fn state(&self) -> &GameState {
        self.w.told.set(true);
        self.q.state()
    }

    fn instructing(&self) -> Option<&StackItem> {
        self.w.told.set(true);
        self.q.instructing()
    }

    fn activation_under_way(&self) -> Option<ActivationUnderWay> {
        self.w.told.set(true);
        self.q.activation_under_way()
    }

    /// A player, which names none of the candidates.
    fn effect_controller(&self) -> Option<PlayerId> {
        self.q.effect_controller()
    }

    fn mana_value(&self, id: ObjectId) -> u32 {
        self.note(id);
        if Some(id) == self.spell {
            self.w.reads_x.set(true);
        }
        self.q.mana_value(id)
    }

    fn card(&self, id: CardId) -> &'static CardDef {
        self.q.card(id)
    }

    fn card_table(&self) -> &CardTable {
        self.q.card_table()
    }

    fn chars(&self, id: ObjectId) -> Chars {
        self.note(id);
        self.q.chars(id)
    }

    fn token_chars(&self, card: CardId, copy: Option<Copiable>) -> Chars {
        self.q.token_chars(card, copy)
    }

    fn copiable_colors(&self, id: ObjectId) -> ColorSet {
        self.q.copiable_colors(id)
    }

    fn card_id(&self, def: &'static CardDef) -> CardId {
        self.q.card_id(def)
    }

    fn lost_all_abilities(&self, id: ObjectId) -> bool {
        self.note(id);
        self.q.lost_all_abilities(id)
    }

    fn events(&self) -> &[Record] {
        self.w.told.set(true);
        self.q.events()
    }

    fn can_target(&self, asker: &Asker, target: Target) -> bool {
        if let Target::Object(id) = target {
            self.note(id);
        }
        self.q.can_target(asker, target)
    }

    fn obj(&self, id: ObjectId) -> &Obj {
        // An object's record may name another (what it is attached to): only the costed card's, where it links none, tells
        // nothing.
        if Some(id) != self.spell || self.q.obj(id).links_an_object() {
            self.w.told.set(true);
        }
        if Some(id) == self.spell {
            self.w.reads_x.set(true);
        }
        self.q.obj(id)
    }
}

/// What looking for a payable announcement came to: one found, none, or the budget spent.
#[derive(PartialEq, Clone, Copy)]
pub(crate) enum Found {
    Yes,
    No,
    Spent,
}

/// The announcements of a spell's or ability's targets (CR 601.2c) for one announcement of what comes before them, as
/// `choose_slots` takes them: segment by segment (the spell's own slots, then each spliced card's in the order spliced,
/// CR 702.47b, their targets chosen after the spell's own, 702.47d), each segment's slots in order, the targets of a slot
/// different, a slot that chose nothing ("up to") keeping its place with `Target::None` among several, and a segment's
/// trailing empty slots taking none.
///
/// The last slot's candidates that no cost change could tell apart are taken as alike: objects the changes are not given
/// (`named`) nor chosen earlier. An announcement with some of them is judged once for each number of them, with the first
/// that many; while the changes judged read nothing that tells them apart (`Watch`), every other choice of as many is the
/// same to them. Once one does, the slot is walked whole. So Fireball's targets are judged by how many there are, not by
/// every set of them.
struct AnnouncementSearch<'a, K> {
    q: &'a dyn Query,
    asker: &'a Asker,
    /// Each slot, the opponent it is for, its segment, and how many slots its segment has.
    slots: Vec<(TargetSpec, Option<PlayerId>, usize, usize)>,
    counted: u32,
    gift: bool,
    key: &'a dyn Fn(&[Target], &Watching) -> K,
    covered: &'a mut dyn FnMut(&[Target]) -> bool,
    /// What the cost changes made of the announcements judged: `covered` is asked once for each.
    seen: Vec<K>,
    budget: &'a mut u32,
    /// The objects the cost changes are given (their sources, what is costed): never taken as alike.
    named: &'a [ObjectId],
    watching: Watching,
}

impl<K: PartialEq> AnnouncementSearch<'_, K> {
    fn spend(&mut self) -> bool {
        *self.budget = self.budget.saturating_sub(1);
        *self.budget > 0
    }

    /// The announcement of slot `at` on, after `targets` (its segment from `start`) for the slots before it.
    fn slot(&mut self, at: usize, targets: &mut Vec<Target>, start: usize) -> Found {
        if !self.spend() {
            return Found::Spent;
        }
        let mut start = start;
        if at > 0 && self.slots.get(at).is_none_or(|s| s.2 != self.slots[at - 1].2) {
            // A segment's trailing slots that chose nothing take no place (`choose_slots`).
            while targets.len() > start && targets.last() == Some(&Target::None) {
                targets.pop();
            }
            start = targets.len();
        }
        let Some(&(spec, slot_player, _, in_segment)) = self.slots.get(at) else {
            let key = (self.key)(targets, &self.watching);
            if self.seen.contains(&key) {
                return Found::No;
            }
            self.seen.push(key);
            return if (self.covered)(targets) { Found::Yes } else { Found::No };
        };
        let earlier: &[Target] = if in_segment > 1 { &targets[start..] } else { &[] };
        let candidates = candidates(self.q, self.asker, &spec, earlier, Target::None, [u32::MAX; 2], slot_player, self.q.announced_x(), self.gift, None);
        let (candidates, together) = within_together(self.q, self.asker, &spec, self.counted, candidates);
        let (least, most) = spec.bounds(self.counted);
        if candidates.len() < least as usize || (candidates.is_empty() && spec.required()) {
            return Found::No;
        }
        let count = most.min(cantrip_state::count_u32(candidates.len())) as usize;
        let least = (least as usize).min(count);
        let before = targets.len();
        // The last slot, of no rule of its targets together, with candidates to take as alike: judged by how many of them,
        // while the changes tell none apart.
        if at + 1 == self.slots.len() && together.is_none() && !self.watching.told.get() {
            let alike: Vec<ObjectId> = candidates
                .iter()
                .filter_map(|&t| if let Target::Object(id) = t { Some(id) } else { None })
                .filter(|id| !self.named.contains(id) && !targets.contains(&Target::Object(*id)))
                .collect();
            if alike.len() > 1 && count > 1 {
                let named: Vec<Target> = candidates.iter().copied().filter(|t| !matches!(t, Target::Object(id) if alike.contains(id))).collect();
                *self.watching.alike.borrow_mut() = alike.clone();
                let found = self.alike(at, targets, start, &named, &alike, (least, count, in_segment > 1 && spec.max <= 1));
                self.watching.alike.borrow_mut().clear();
                targets.truncate(before);
                if found != Found::No || !self.watching.told.get() {
                    return found;
                }
                // A change told them apart: the slot is walked whole.
            }
        }
        let mut chosen: Vec<usize> = Vec::with_capacity(count);
        let mut picked: Vec<Target> = Vec::new();
        for n in least..=count {
            // Each `n` of the candidates, in order (CR 601.2c: different ones).
            chosen.clear();
            chosen.extend(0..n);
            loop {
                let allowed = together.is_none() || {
                    picked.clear();
                    picked.extend(chosen.iter().map(|&i| candidates[i]));
                    select::targets_together(self.q, together.as_slice(), self.asker.controller, self.asker.source, &picked)
                };
                if allowed {
                    targets.extend(chosen.iter().map(|&i| candidates[i]));
                    if in_segment > 1 && spec.max <= 1 && n == 0 {
                        targets.push(Target::None);
                    }
                    let found = self.slot(at + 1, targets, start);
                    targets.truncate(before);
                    if found != Found::No {
                        return found;
                    }
                } else if !self.spend() {
                    return Found::Spent;
                }
                // The next `n` of them, if any.
                let Some(i) = (0..n).rev().find(|&i| chosen[i] < candidates.len() - n + i) else { break };
                chosen[i] += 1;
                for j in i + 1..n {
                    chosen[j] = chosen[j - 1] + 1;
                }
            }
        }
        Found::No
    }

    /// The last slot `at` judged with its `alike` candidates taken as alike: each choice of its `named` ones, with the first
    /// so many of the alike ones to make each number from `least` to `count` (`pad`: a slot of one that chose nothing keeps
    /// its place). Stops, answering no, once a change tells the alike ones apart.
    fn alike(&mut self, at: usize, targets: &mut Vec<Target>, start: usize, named: &[Target], alike: &[ObjectId], (least, count, pad): (usize, usize, bool)) -> Found {
        let before = targets.len();
        let mut chosen: Vec<usize> = Vec::new();
        for n in 0..=named.len().min(count) {
            chosen.clear();
            chosen.extend(0..n);
            loop {
                for k in least.saturating_sub(n)..=(count - n).min(alike.len()) {
                    targets.extend(chosen.iter().map(|&i| named[i]));
                    targets.extend(alike[..k].iter().map(|&id| Target::Object(id)));
                    if pad && n + k == 0 {
                        targets.push(Target::None);
                    }
                    let found = self.slot(at + 1, targets, start);
                    targets.truncate(before);
                    if found != Found::No || self.watching.told.get() {
                        return found;
                    }
                }
                let Some(i) = (0..n).rev().find(|&i| chosen[i] < named.len() - n + i) else { break };
                chosen[i] += 1;
                for j in i + 1..n {
                    chosen[j] = chosen[j - 1] + 1;
                }
            }
        }
        Found::No
    }
}

/// Whether some legal announcement of the targets of `segments` after `prefix` (the target announced with the action, if
/// any), with what was announced before them (`counted`, `paid` - the times kicked or 1 if bargained -, `gift`, and `q` reading them), has a total cost `covered`
/// holds for. `key` is what the cost changes make of an announcement (`deltas`), the only part of the cost the targets
/// reach: `covered` is asked once for each different one.
#[allow(clippy::too_many_arguments)]
pub(crate) fn some_announcement<K: PartialEq>(
    q: &dyn Query,
    cx: &Cx,
    asker: &Asker,
    prefix: &[Target],
    segments: &[Vec<TargetSpec>],
    (counted, paid, gift): (u32, u32, bool),
    budget: &mut u32,
    named: &[ObjectId],
    key: &dyn Fn(&[Target], &Watching) -> K,
    covered: &mut dyn FnMut(&[Target]) -> bool,
) -> Found {
    let mut slots = Vec::new();
    for (segment, specs) in segments.iter().enumerate() {
        let expanded = crate::resolve::expand_specs(cx.s(), asker.controller, specs);
        let n = expanded.len();
        slots.extend(expanded.into_iter().map(|(spec, player, _)| (spec.when_paid(paid).when_promised(gift), player, segment, n)));
    }
    let watching = Watching::default();
    let mut search = AnnouncementSearch { q, asker, slots, counted, gift, key, covered, seen: Vec::new(), budget, named, watching };
    let mut targets = prefix.to_vec();
    search.slot(0, &mut targets, prefix.len())
}

/// The objects the cost changes of `costed` are given (`CostChange`'s source, and what is costed): the permanents with cost
/// changes, the sources of lasting ones, and the costed object. A change may compare a target to these without reading
/// anything, so they are never taken as alike (`AnnouncementSearch`).
fn named_by_changes(cx: &Cx, a: &Available, costed: ObjectId) -> Vec<ObjectId> {
    let mut named = a.changers.clone();
    named.push(costed);
    named.extend(cx.s().effects.iter().filter(|e| matches!(e.kind, EffectKind::SpellCostChange { .. })).map(|e| e.source));
    named
}

/// Whether a slot's number of targets, or a part of the rule of its targets together ("with total mana value X or less",
/// "mana value X or less"), is counted by X or the kicker (CR 601.2b-c), unkicked or kicked.
fn reads_count(spec: &TargetSpec) -> bool {
    [*spec, spec.when_paid(1)].iter().any(|s| s.min == TargetSpec::COUNTED || s.max == TargetSpec::COUNTED || s.together_counted())
}

/// The most X (or times kicked) that could make a difference to the targets of slots counted by it (`reads_count`): the
/// candidates there are, or their mana values together for a slot whose rule of its targets together reads it - a mana
/// value of the targets' (each at most X, or all of them together), which no X past their total changes; past that more
/// only costs more. A part reading X as anything but a mana value (a total power) must widen this bound.
fn count_bound<'a>(cx: &Cx, asker: &Asker, specs: impl Iterator<Item = &'a TargetSpec>) -> u32 {
    let mut bound = 0u32;
    for spec in specs.filter(|s| reads_count(s)) {
        let candidates = target_candidates(cx, asker, &spec.when_paid(1));
        let n = if spec.together_counted() {
            candidates.iter().map(|&t| if let Target::Object(id) = t { cx.mana_value(id) } else { 0 }).sum::<u32>()
        } else {
            cantrip_state::count_u32(candidates.len())
        };
        bound = bound.max(n);
    }
    bound
}

/// The choices of modes `modal` could be cast or activated with, between `range`'s numbers (CR 700.2), as masks: of the
/// modes that could be chosen now (`eligible_modes`), each once, or for a modal that repeats up to its most each
/// (CR 700.2d).
fn mode_masks(cx: &Cx, asker: &Asker, modal: &ModalDef, range: (u8, u8)) -> Vec<u32> {
    fn go(modal: &ModalDef, eligible: &[u8], at: usize, chosen: u8, mask: u32, (min, max): (u8, u8), out: &mut Vec<u32>) {
        let Some(&mode) = eligible.get(at) else {
            // A modal counted in pawprints may choose none (CR 700.2i).
            if chosen >= if modal.pawprints > 0 { min } else { min.max(1) } {
                out.push(mask);
            }
            return;
        };
        // What one choice of the mode takes of `max`: its pawprints (CR 107.18), or one mode.
        let weight = if modal.pawprints > 0 { modal.modes.get(usize::from(mode)).map_or(1, |m| m.pawprints.max(1)) } else { 1 };
        let most = if modal.repeat { (max.saturating_sub(chosen) / weight).min(15) } else { u8::from(chosen < max) };
        let shift = if modal.repeat { 4 * u32::from(mode) } else { u32::from(mode) };
        if shift >= 32 {
            return go(modal, eligible, at + 1, chosen, mask, (min, max), out);
        }
        for times in 0..=most {
            go(modal, eligible, at + 1, chosen + times * weight, mask | (u32::from(times) << shift), (min, max), out);
        }
    }
    let eligible = eligible_modes(cx, asker, modal);
    // A condition on the modal definition may allow more modes than its printed default.
    let (min, mut max) = range;
    max = max.max(modal.most(cx, asker, 0));
    let mut out = Vec::new();
    go(modal, &eligible, 0, 0, 0, (min, max), &mut out);
    out
}

/// The cards in `player`'s hand that could be spliced onto the Arcane spell `card` (CR 702.47a) and bring targets: one without
/// adds to the cost and changes nothing a cost change reads.
fn splice_cards(cx: &Cx, player: PlayerId, card: ObjectId) -> Vec<ObjectId> {
    if !cx.chars(card).has_subtype(Subtype::Arcane) {
        return Vec::new();
    }
    let targeted = |c: ObjectId| {
        let def = cx.card(cx.s().obj(c).card);
        c != card && def.splice.is_some() && def.spell.is_some_and(|s| !s.targets.is_empty())
    };
    cx.s().zone(Zone::hand(player)).iter().copied().filter(|&c| targeted(c)).collect()
}

/// `f` for each order of the `cards` that could be spliced (CR 702.47b: each once, in the order chosen), none first, walked
/// one at a time so the search's budget bounds it: stops at the first answer that is not no.
fn each_splice_order(cards: &[ObjectId], now: &mut Vec<ObjectId>, f: &mut dyn FnMut(&[ObjectId]) -> Found) -> Found {
    let found = f(now);
    if found != Found::No {
        return found;
    }
    for &c in cards {
        if !now.contains(&c) {
            now.push(c);
            let found = each_splice_order(cards, now, f);
            now.pop();
            if found != Found::No {
                return found;
            }
        }
    }
    Found::No
}

/// Whether casting `def` of `asker.source` could be paid for at some legal announcement (CR 601.2b-c, 601.2f): its modes, X,
/// kicker, optional cost, gift and splices, then the targets they bring, its total cost determined from all of them -
/// This Town Ain't Big Enough ("costs {3} less to cast if it targets a permanent you control", up to two targets) is
/// cast for {1}{U} aimed at a permanent of its caster's, and Fireball ("costs {1} more to cast for each target beyond the
/// first", any number of targets) for its {R} with one target or none. `prefix` is the target announced with the cast, where
/// it is (`targets_with_cast`): the kicker, optional cost and splices are judged with it, and X at its least, which is all
/// its target needs. `x_symbols` is the {X} of the cost being paid; `raised`, the larger X that limited mana or a cost change
/// asks for (`raised_x`), each judged too. `owed` is whether the optional cost is owed (`offer_costed`), so that it is announced as
/// paid. Past `ANNOUNCEMENT_BUDGET` it answers yes.
#[allow(clippy::too_many_arguments)]
fn some_cast(
    cx: &Cx,
    a: &Available,
    asker: &Asker,
    def: &'static CardDef,
    x_symbols: u8,
    raised: &[u32],
    owed: bool,
    prefix: Option<&[Target]>,
    budget: &mut u32,
    covered: &dyn Fn(&[Target], &Earlier) -> bool,
) -> bool {
    let (player, card) = (asker.controller, asker.source);
    let face = face_of(cx, card, def);
    let splices = splice_cards(cx, player, card);
    let named = named_by_changes(cx, a, card);
    let own = cx.cards().spell_targets_of(def);
    let open = prefix.is_none();
    // Promised to each opponent in the game, or not (CR 702.174a-b).
    let mut gifts: Vec<Option<PlayerId>> = vec![None];
    if open && def.gift.is_some() {
        gifts.extend(cx.s().opponents(player).filter(|&p| !cx.s().player(p).lost).map(Some));
    }
    // The optional cost, paid or not - or paid, where it is the cost of the permission that lets the cast be made (`owed`).
    let paid: &[bool] = match (def.optional_cost, owed) {
        (None, _) => &[false],
        (Some(_), true) => &[true],
        (Some(_), false) => &[false, true],
    };
    let mode_specs_all = def.modal.iter().flat_map(|m| m.modes.iter().flat_map(|mode| mode.targets.iter()));
    let splice_specs = splices.iter().flat_map(|&c| cx.card(cx.s().obj(c).card).spell.map_or(&[][..], |s| s.targets).iter());
    let mut bound = count_bound(cx, asker, own.iter().chain(mode_specs_all).chain(splice_specs));
    // A total divided that X sets (CR 601.2d): as many targets as there are candidates need a total that large.
    bound = bound.max(divided_x_bound(cx, asker, def.divide, own));
    let kicks = match def.kicker {
        Some(k) if k.multi || k.cost.x > 0 => 0..=bound.max(1),
        Some(_) => 0..=1,
        _ => 0..=0,
    };
    // A kicker takes the X announced (CR 601.2b, `cast`); otherwise X from its least, up to what changes the targets. X is
    // announced for the {X} of the cost, or for an additional cost that pays X life or sacrifices X permanents (CR 601.2b,
    // 107.3), up to the life or permanents there are.
    let least = least_x(def.x_cant_be_zero);
    let variable = def.additional_cost.and_then(|c| c.variable);
    let x_life = def.additional_cost.is_some_and(|c| c.pay_x_life);
    let x_sacrifices = matches!(variable, Some(VariableCost::SacrificeX(_) | VariableCost::SacrificeWithPowerX(_) | VariableCost::BlightX));
    let cap = if x_life {
        payable_life_for(cx, player, Some(CostFor::Spell)).max(0) as u32
    } else if matches!(variable, Some(VariableCost::BlightX)) {
        blight_x_most(cx, player)
    } else if let Some(v @ VariableCost::SacrificeX(_)) = variable {
        variable_most(cx, card, player, v, Some(CostFor::Spell), None)
    } else {
        u32::MAX
    };
    let most = bound.max(least).min(cap).max(least);
    let (x_least, x_most) = if def.kicker.is_some() || (x_symbols == 0 && !x_life && !x_sacrifices && !crate::x_rules::defines(def.x_rule)) {
        (0, 0)
    } else if open { (least, most) } else { (least, least) };
    let raised_most = if raised.is_empty() { 0 } else { cap.min(crate::x_rules::upper(cx, asker, def.x_rule, prefix.unwrap_or(&[]))) };
    let raised = || raised.iter().copied().filter(|&x| x > x_most && x <= raised_most);
    for &paid in paid {
        // CR 601.2b, 118.3: the optional cost's other parts (a sacrifice) can be paid only if there is something to pay them with.
        if paid && def.optional_cost.is_some_and(|o| !can_pay_other(cx, card, player, &o.cost)) {
            continue;
        }
        for kicks in kicks.clone() {
            for x in crate::x_rules::values(cx, asker, def.x_rule, prefix.unwrap_or(&[]), x_least, x_most).chain(raised()) {
                // A kicker with {X} announces X and is kicked when it is not 0 (CR 702.33a, 107.3).
                let (x, kicked) = match def.kicker {
                    Some(k) if k.cost.x > 0 => (kicks, u32::from(kicks > 0)),
                    _ => (x, kicks),
                };
                let counted = if x > 0 { x } else { kicked };
                let mut obj = *cx.s().obj(card);
                (obj.x, obj.kicked, obj.paid) = (x, kicked, u32::from(paid));
                // A kicker that is not mana is kicked by paying it (CR 702.33a).
                if paid && def.optional_cost.is_some_and(|o| o.kicker) {
                    (obj.kicked, obj.paid) = (1, 0);
                }
                let masks: Vec<Option<u32>> = match def.modal {
                    Some(modal) if open => {
                        let range = match modal.when_paid {
                            Some(range) if paid || kicked > 0 => range,
                            _ => (modal.min, modal.max),
                        };
                        mode_masks(cx, asker, modal, range).into_iter().map(Some).collect()
                    }
                    _ => vec![None],
                };
                for &gift in &gifts {
                    obj.gift = gift;
                    let view = Announcing { q: cx, spell: card, obj: obj, x: None };
                    let key = |targets: &[Target], watching: &Watching| {
                        deltas_watched(cx, &a.changers, player, Costed::Spell(card), face, targets, Some(&obj), Some(watching))
                    };
                    for &mask in &masks {
                        let mine: Vec<TargetSpec> = match (prefix, def.modal, def.divide) {
                            (Some(_), _, _) => Vec::new(),
                            (None, Some(modal), _) => mode_specs(modal, mask.unwrap_or(0)),
                            (None, None, Some(divide)) => match divided_slots(own, divide.total_for(cx, asker, x)) {
                                Some(slots) => slots,
                                None => continue,
                            },
                            (None, None, None) => own.to_vec(),
                        };
                        let found = each_splice_order(&splices, &mut Vec::new(), &mut |order| {
                            let mut segments = vec![mine.clone()];
                            let mut splice = ManaCost::ZERO;
                            for &c in order {
                                let spliced = cx.card(cx.s().obj(c).card);
                                segments.push(spliced.spell.map_or(Vec::new(), |s| s.targets.to_vec()));
                                splice = splice.plus(&spliced.splice.unwrap_or(ManaCost::ZERO));
                            }
                            let earlier = Earlier { modes: mask, x, kicks, paid, splice, spell: Some(obj) };
                            some_announcement(
                                &view,
                                cx,
                                asker,
                                prefix.unwrap_or(&[]),
                                &segments,
                                (counted, kicked.max(u32::from(paid)), gift.is_some()),
                                budget,
                                &named,
                                &key,
                                &mut |t| covered(t, &earlier),
                            )
                        });
                        if found != Found::No || *budget == 0 {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}

/// Whether activating the ability `def` (the `ability` of `asker.source`) for `cost` could be paid for at some legal
/// announcement (CR 602.2b, 601.2b-c, 601.2f): its modes and X, then the targets they bring. `covered` is asked with the
/// cost X makes it. Past `ANNOUNCEMENT_BUDGET` it answers yes.
pub(crate) fn some_activation(
    cx: &Cx,
    a: &Available,
    asker: &Asker,
    def: &ActivatedDef,
    ability: AbilityRef,
    x_mana: XMana,
    cost: ManaCost,
    covered: &dyn Fn(ManaCost, &[Target]) -> bool,
) -> bool {
    let (player, id) = (asker.controller, asker.source);
    let key = |targets: &[Target], watching: &Watching| {
        deltas_watched(cx, &a.changers, player, Costed::Ability(id, ability, asker.by), None, targets, None, Some(watching))
    };
    let named = named_by_changes(cx, a, id);
    let mode_specs_all = def.modal.iter().flat_map(|m| m.modes.iter().flat_map(|mode| mode.targets.iter()));
    let least = least_x(def.x_cant_be_zero);
    // X of the mana cost (CR 107.3a), or of a "−X" loyalty cost (CR 606.4), which costs no mana. An X the text defines is not
    // announced (CR 107.3c): `covered` reads it for each announcement of the targets.
    let announces_x = (cost.x > 0 && def.x_defined.is_none()) || def.cost.loyalty == Some(LOYALTY_MINUS_X);
    let bound = count_bound(cx, asker, def.targets.iter().chain(mode_specs_all));
    let bound = if announces_x { bound.max(divided_x_bound(cx, asker, def.divide, def.targets)) } else { bound };
    let xs = if announces_x { least..=bound.max(least) } else { 0..=0 };
    let masks: Vec<u32> = match def.modal {
        Some(modal) => mode_masks(cx, asker, modal, (modal.min, modal.max)),
        None => vec![0],
    };
    let mut budget = ANNOUNCEMENT_BUDGET;
    for x in xs {
        let mut owed = cost;
        if cost.x > 0 && def.x_defined.is_none() {
            // "Spend only black mana on X" (CR 107.3, 601.2h): X's generic mana only that mana may pay.
            owed = cost.with_x_mana(x_mana).plus_x(u32::from(x) * u32::from(cost.x), x_mana);
            owed.x = 0;
        }
        for &mask in &masks {
            let specs = match (def.modal, def.divide) {
                (Some(modal), _) => mode_specs(modal, mask),
                (None, Some(divide)) => match divided_slots(def.targets, divide.total_for(cx, asker, x)) {
                    Some(slots) => slots,
                    None => continue,
                },
                (None, None) => def.targets.to_vec(),
            };
            let found = some_announcement(cx, cx, asker, &[], &[specs], (u32::from(x), 0, false), &mut budget, &named, &key, &mut |t| covered(owed, t));
            if found != Found::No || budget == 0 {
                return true;
            }
        }
    }
    false
}

/// Whether a cast may be begun (CR 601.2a-c), and how payable it looks (`ActionOption::looks`, advice that gates nothing): it is
/// offered where its modes and targets could be announced (`offer_spell`), whatever its cost. The total cost is determined
/// once the targets are announced (CR 601.2c, 601.2f), after what is announced before them (CR 601.2b): where something could
/// change the cost, a cast whose one target is announced with it looks payable if it does for some candidate (`covered`), with
/// the cards that could be spliced onto it and their targets; any other if some legal announcement does (`some_cast`).
/// Otherwise it is judged once, with no target. `owed` is whether the optional cost of the card's own "you may cast this spell
/// as though it had flash if you pay {2} more" is owed with this cast (`flash_cost_needed`): every announcement pays it, so the
/// one judged with nothing announced does. `prior`: whether its other costs look payable; where they don't, neither does the cast.
///
/// Each judgment is made at the least X, and at each larger one that brings the spell to a mana value some mana at hand
/// asks for, or at which the cost changes come to something else (`raised_x`): X is announced before the total is determined
/// (CR 601.2b, 601.2f), so what reduces the total, and what pays instead of mana, has that X to take from.
#[allow(clippy::too_many_arguments)]
pub(super) fn offer_costed(
    cx: &Cx,
    a: &Available,
    asker: &Asker,
    def: &'static CardDef,
    x_symbols: u8,
    owed: bool,
    prior: bool,
    option: &mut ActionOption,
    covered: impl Fn(&[Target], &Earlier) -> bool,
) -> bool {
    // Overloaded, it has no targets and no modes to announce (CR 702.96b): offered though there is nothing the card could target.
    let begun = option.index == WAY_OVERLOAD || offer_spell(cx, asker, def, option);
    if begun {
        let looks = prior && looks_payable(cx, a, asker, def, x_symbols, owed, option, covered);
        option.looks = a.looks(looks);
    }
    begun
}

/// Whether the cast `offer_costed` offers looks payable on the board as it stands.
#[allow(clippy::too_many_arguments)]
fn looks_payable(
    cx: &Cx,
    a: &Available,
    asker: &Asker,
    def: &'static CardDef,
    x_symbols: u8,
    owed: bool,
    option: &ActionOption,
    covered: impl Fn(&[Target], &Earlier) -> bool,
) -> bool {
    let covered = |targets: &[Target], earlier: &Earlier| covered(targets, &Earlier { paid: earlier.paid || owed, ..earlier.clone() });
    // CR 107.3a: the {X} of a waterbend cost an additional cost has is announced with the spell's own.
    let x_symbols = x_symbols + def.additional_cost.map_or(0, |c| c.waterbend.x);
    let changes = !a.changers.is_empty() || !def.own_cost_changes.is_empty() || lasting_changes(cx) || def.x_rule.is_some();
    // The optional cost that is owed is paid by every announcement, so its parts that are not mana (a behold, CR 701.4a) must look
    // payable for the cast to: `covered` judges the mana, with the cost paid, and so do the targets it asks of.
    if owed && def.optional_cost.is_some_and(|o| !can_pay_other(cx, asker.source, asker.controller, &o.cost)) {
        return false;
    }
    let raised = || raised_x(cx, a, asker.controller, asker.source, def, x_symbols);
    // Overloaded, it is judged with no targets, with the X of the overload cost announced, which counts in the mana value its mana
    // cost's {X} gives it (CR 118.9c, 202.3e).
    if option.index == WAY_OVERLOAD {
        let at = |x: u32| {
            let mut spell = *cx.s().obj(asker.source);
            spell.x = x;
            covered(&[], &Earlier { x, spell: Some(spell), ..Earlier::NONE })
        };
        return at(least_x(def.x_cant_be_zero)) || raised().into_iter().any(at);
    }
    if !changes {
        return covered(&[], &Earlier::NONE) || raised().into_iter().any(|x| covered(&[], &Earlier { x, ..Earlier::NONE }));
    }
    let raised = raised();
    // A kicker, an optional cost or a splice announced after the target announced with the cast (CR 601.2b-c) may change
    // what a change reads ("if this spell was kicked") or bring targets of its own.
    // So may an X that can't be 0 (CR 107.3a): nothing announced is judged with X 0.
    let announces = def.kicker.is_some() || def.optional_cost.is_some() || def.x_cant_be_zero || !splice_cards(cx, asker.controller, asker.source).is_empty() || def.x_rule.is_some() || !raised.is_empty();
    let mut budget = ANNOUNCEMENT_BUDGET;
    if targets_with_cast(cx.cards(), def) {
        let mut judge =
            |prefix: &[Target]| covered(prefix, &Earlier::NONE) || announces && some_cast(cx, a, asker, def, x_symbols, &raised, owed, Some(prefix), &mut budget, &covered);
        option.targets_optional && judge(&[]) || option.target_candidates.iter().any(|&t| judge(&[t]))
    } else {
        some_cast(cx, a, asker, def, x_symbols, &raised, owed, None, &mut budget, &covered)
    }
}

/// Whether the life the cost changes add to casting `card` as `def` with these targets (CR 118.8, 601.2f: "cost an
/// additional 3 life") could be paid, with the life its own additional cost asks, from its caster's life total (CR 119.4,
/// 118.3) by the time it is paid, after the mana abilities (CR 601.2g-h): judged as printed life is (`life_payable_fed`).
/// Advice, as `least_cost` is. `taking`: the cast's costs beside the card's own (`spell_takes`) may take a permanent - the way
/// it is cast by, an alternative cost another object gives, what a permission adds.
#[allow(clippy::too_many_arguments)]
pub(super) fn added_life_payable(cx: &Cx, a: &Available, player: PlayerId, card: ObjectId, def: &CardDef, targets: &[Target], earlier: &Earlier, taking: &dyn Fn() -> bool) -> bool {
    if a.changers.is_empty() && def.own_cost_changes.is_empty() && !lasting_changes(cx) {
        return true;
    }
    let added = deltas_as(cx, &a.changers, player, Costed::Spell(card), face_of(cx, card, def), targets, earlier.spell.as_ref()).life;
    added == 0
        || life_payable_fed(cx, player, added + def.additional_cost.map_or(0, |c| c.life), Some(CostFor::Spell), || taking() || spell_takes(cx, player, card, def), || mana_feed(cx, player))
}

/// What `player` has to pay for the announcement `paid` with, X announced as `n`, as the cast or activation pays it: never
/// the creature harmonize taps (CR 702.180b, 601.2h), tapped for the cost before any mana is; with the artifacts and creatures
/// that may be tapped for a waterbend cost paid instead of the mana cost (CR 701.67a-b), as its offer has them; for an activation, what the
/// priority menu offers it by (`activation_available`: the source of a {T} cost, CR 602.2b, 605.3b; a waterbend cost).
pub(crate) fn x_available(cx: &Cx, player: PlayerId, source: ObjectId, paid: &XCost, n: u32) -> Available {
    let def = match paid.costed {
        XCosted::Spell => {
            let a = available_without(cx, player, paid.reducer, ManaWindow::Payment);
            return if paid.bent > 0 { a.tapping(cx, player, TapFor::bending(paid.bent)) } else { a };
        }
        XCosted::Ability(AbilityInstance { ability, .. }, _) | XCosted::SpecialAction(ability) => activated(cx, ability),
    };
    let plain = std::cell::OnceCell::new();
    let own = def.and_then(|def| {
        let bend = def.cost.mana.generic + n * u32::from(def.cost.mana.x);
        activation_available(cx, player, source, def, bend, || plain.get_or_init(|| available(cx, player)))
    });
    own.or_else(|| plain.into_inner()).unwrap_or_else(|| available(cx, player))
}

/// Whether `player` could pay for the announcement `paid` with X announced as `n` (advice, CR 601.2g), by the steps the cast
/// or activation takes once X is announced: the total `x_total` gives, the modes where they come after X, the targets - some
/// legal announcement of them (CR 601.2c), as `some_announcement` finds it - and the cost they add
/// (`CardDef::cost_of_targets`), the cost changes applied as they are then (CR 601.2f, `change_any`: each way the payer
/// could announce a reduction's hybrid symbols), the life they add payable (CR 118.8, 119.4), the reduction announced
/// before X, and the least the total may come to. Past `ANNOUNCEMENT_BUDGET` it answers no: never more X than can be paid.
pub(crate) fn defined_x_payable(cx: &Cx, player: PlayerId, source: ObjectId, paid: &XCost, n: u32) -> bool {
    x_payable(cx, &x_available(cx, player, source, paid, n), player, source, paid, n, false)
}

/// `defined_x_payable` by `a`, what there is to pay with. `required`: for a cast that must be made if able (`required_x`), the
/// answer is no only where none of it could be: past `ANNOUNCEMENT_BUDGET` it is yes, and there have to be legal targets though
/// no cost follows them - but for a spell with gift, promised after X (CR 702.174m), which its targets may turn on.
pub(crate) fn x_payable(cx: &Cx, a: &Available, player: PlayerId, source: ObjectId, paid: &XCost, n: u32, required: bool) -> bool {
    let (costed, by, spell, ability) = match paid.costed {
        XCosted::Spell => (Costed::Spell(source), None, true, None),
        XCosted::Ability(AbilityInstance { ability, .. }, by) => (Costed::Ability(source, ability, by), by, false, activated(cx, ability)),
        XCosted::SpecialAction(ability) => (Costed::SpecialAction(source, ability), None, false, None),
    };
    let asker = Asker { instance: None, source, controller: player, by, spell };
    let obj = *cx.s().obj(source);
    let card = spell.then(|| cx.card(cx.cards().cast_as(&obj)));
    // The spell as it is once X is announced (`cast`), for the changes and the targets to read.
    let mut announced = obj;
    if spell {
        announced.x = n;
        if paid.kicker.is_some() {
            announced.kicked = u32::from(n > 0);
        }
    }
    let earlier = spell.then_some(&announced);
    let aimed = required && card.is_some_and(|d| d.gift.is_none());
    let view = Announcing { q: cx, spell: source, obj: announced, x: aimed.then_some(n) };
    let pays_for = match costed {
        Costed::Spell(_) => Some(CostFor::Spell),
        _ => ability.and_then(activating),
    };
    let own_life = card.and_then(|d| d.additional_cost).map_or(0, |c| c.life) + ability.map_or(0, |d| d.cost.life);
    let of_targets = card.and_then(|d| d.cost_of_targets);
    // What mana may pay for the activation (CR 609.4b), as its payment asks, its cost having the {X} being announced; for a
    // spell, what the permission it is cast by lets be spent, a static ability's being asked of it on the stack
    // (`covers_spell`).
    let any = match paid.costed {
        XCosted::Ability(instance, _) => activation_any(cx, player, source, ability.is_some_and(|d| d.equip), true, instance),
        _ => paid.any,
    };
    let changes = !a.changers.is_empty()
        || spell && lasting_changes(cx)
        || card.is_some_and(|d| !d.own_cost_changes.is_empty())
        || ability.is_some_and(|d| d.cost_change.is_some());
    let share = match card {
        Some(_) if any_type_part(&paid.mana_cost) => mana_cost_share_judged(cx, player, source, cx.card(obj.card), &paid.mana_cost),
        _ => NO_SHARE,
    };
    let covered = |cost: ManaCost, targets: &[Target]| -> bool {
        let mut cost = cost;
        if let Some(of) = of_targets {
            let added = of(&view, &asker, targets);
            if !can_pay_other(cx, source, player, &added) {
                return false;
            }
            cost = cost.plus(&added.mana);
        }
        if changes {
            let added = deltas_as(cx, &a.changers, player, costed, None, targets, earlier).life;
            // Paid after the mana abilities, which may gain life first (CR 601.2g-h): judged as printed life is.
            // What may take a permanent first: the spell's own costs and those it is given; the ability's own; an additional
            // cost a static ability applies.
            let takes = || match (card, ability) {
                (Some(def), _) => spell_takes(cx, player, source, def) || paid.takes,
                (None, Some(def)) => activation_takes(cx, &a.changers, player, costed, def),
                (None, None) => imposed_takes(cx, &a.changers, cx, player, costed),
            };
            if added > 0 && !life_payable_fed(cx, player, added + own_life, pays_for, takes, || mana_feed(cx, player)) {
                return false;
            }
        }
        change_any(cx, &a.changers, player, costed, cost, None, targets, earlier, &mut |total, least| {
            let mut total = total;
            // A reduction announced before X comes off once the total is determined (CR 601.2f, 118.7a), as the cast takes it:
            // the cards exiled for it, and the power of the creature harmonize taps (CR 702.180a).
            total.generic = total.generic.saturating_sub(paid.reduced).saturating_sub(paid.reducer.map_or(0, |c| reduction_of(cx, c)));
            // An X paid in mana is an {X} of the cost, whatever X is - but a kicker {X} at 0, which leaves it unkicked (CR
            // 702.33a, 601.2f: an additional cost not paid is no part of the total) - so the cost contains {X} (CR 107.3).
            let x_cost = paid.kicker.is_none() || n > 0 || paid.base.x > 0;
            let total = ManaCost { x: 0, ..at_least(total, least) };
            match card {
                // A spell by what the offer of it is judged by: what may pay instead of mana (convoke, delve, improvise, assist, a
                // waterbend cost's taps) pays here too, and mana as the permission it is cast by lets it be spent (CR 609.4b).
                Some(def) => covers_spell(cx, a, player, source, def, total, paid.exiled, any, share, x_cost, n, &|| paid.takes, None),
                None => match paid.costed {
                    XCosted::Ability(instance, _) if total.mana_value() > 0 => {
                        let equip = ability.is_some_and(|d| d.equip);
                        let purpose = SpendingFor::Activating(ability_payment(cx, source, &cx.chars(source), equip, true), instance);
                        activation_covered(cx, a, player, source, &total, &ability_payment(cx, source, &cx.chars(source), false, x_cost), purpose, any, &|| false)
                    }
                    _ => affordable_with(cx, a, player, source, &total, x_cost, any),
                },
            }
        })
    };
    let pre = x_total(paid, n);
    let modal = card.and_then(|d| d.modal).or(ability.and_then(|d| d.modal));
    // Modes chosen after X (CR 601.2b, 700.2: "choose both instead" if kicked) are some choice of them, with their costs.
    let masks: Vec<Option<u32>> = match (paid.modes, modal) {
        (None, Some(modal)) => {
            let range = match modal.when_paid {
                Some(range) if announced.paid > 0 || announced.kicked > 0 => range,
                _ => (modal.min, modal.max),
            };
            mode_masks(cx, &asker, modal, range).into_iter().map(Some).collect()
        }
        _ => vec![None],
    };
    let named = named_by_changes(cx, a, source);
    // What the changes make of an announcement; a cost its targets define reads them as the changes don't, so it tells every
    // candidate apart (`Watching`).
    let key = |targets: &[Target], watching: &Watching| {
        if of_targets.is_some() {
            watching.told.set(true);
        }
        (deltas_watched(cx, &a.changers, player, costed, None, targets, earlier, Some(watching)), of_targets.map(|_| targets.to_vec()))
    };
    let counted = if n > 0 { n } else { announced.kicked };
    let mut budget = ANNOUNCEMENT_BUDGET;
    for mask in masks {
        let cost = match (mask, modal) {
            (Some(mask), Some(modal)) => match modal_cost(modal, mask, pre) {
                Some(cost) => cost,
                None => continue,
            },
            _ => pre,
        };
        // Targets the action announced, or none to choose: the total is judged once.
        if !paid.targets_later || !aimed && !changes && of_targets.is_none() && !card.is_some_and(|d| crate::x_rules::defines(d.x_rule)) {
            if covered(cost, &paid.targets) {
                return true;
            }
            continue;
        }
        let chosen = mask.or(paid.modes).unwrap_or(0);
        let (own, divide) = match (card, ability) {
            (Some(def), _) => (cx.cards().spell_targets_of(def), def.divide),
            (None, Some(def)) => (def.targets, def.divide),
            (None, None) => (&[][..], None),
        };
        let specs = match (modal, divide) {
            (Some(modal), _) => mode_specs(modal, chosen),
            (None, Some(divide)) => match divided_slots(own, divide.total_for(&view, &asker, n)) {
                Some(slots) => slots,
                None => continue,
            },
            (None, None) => own.to_vec(),
        };
        let found = some_announcement(&view, cx, &asker, &[], &[specs], (counted, announced.kicked.max(u32::from(announced.paid > 0)), false), &mut budget, &named, &key, &mut |t| covered(cost, t));
        if found == Found::Yes || required && found == Found::Spent {
            return true;
        }
    }
    false
}

/// The spell a card or face is when cast, as far as the mana limited to some spells is concerned (CR 106.6): advice,
/// which the payment judges again on the stack. Its subtypes are the face's, a changeling face's every creature type
/// (CR 702.73a), and for the whole card those effects give it where it is. They and its colors are only worked out when some
/// mana at hand is restricted by subtype or by color (`ManaRestriction::reads_subtypes_or_colors`: "colorless spells",
/// CR 105.2c); otherwise no mana at hand reads them. A face's colors, which only the layers say (`layers::chars_as_face`),
/// are worked out only when some mana at hand reads colors (`ManaRestriction::reads_colors`), and are empty otherwise.
///
/// Its mana value is its own with X as `announced` (`mana_value_at`); `x`, whether its mana cost has {X} in it. `x_cost`,
/// whether the total cost judged contains {X} (`spell_x_cost`).
///
/// A spell being cast, judged as its X is announced, is what it is on the stack (`spell_payment`), which doesn't say its X yet.
fn spell_kind(cx: &Cx, a: &Available, player: PlayerId, card: ObjectId, def: &CardDef, x_cost: bool, announced: u32) -> ManaPayment {
    if cx.s().obj(card).zone.is(ZoneKind::Stack) {
        let mut kind = spell_payment(cx, player, card, a.reads_subtypes_or_colors(), x_cost);
        if let ManaPayment::Spell { mana_value, .. } = &mut kind {
            *mana_value = mana_value_at(cx, card, def, announced);
        }
        return kind;
    }
    let whole = cx.card(cx.s().obj(card).card);
    let mana_value = mana_value_at(cx, card, def, announced);
    let (types, legendary, x, face_down) = (def.types, def.supertypes.legendary, def.cost.x > 0, def.face_down);
    // Cast from where the card is (CR 601.2a). The payer's own commander (CR 903.3, 903.3d): the card was designated a commander
    // and the payer owns it.
    let from = cx.s().obj(card).zone.kind();
    let commander = cx.s().obj(card).commander && cx.s().obj(card).owner == player;
    if !a.reads_subtypes_or_colors() {
        return ManaPayment::Spell { types, subtypes: SubtypeSet::NONE, colors: ColorSet::NONE, legendary, mana_value, x, from, commander, card, face_down, x_cost };
    }
    let mut subtypes = def.subtypes;
    // Those of the spell it would be on the stack, where they could be other than the card's where it is (`SpellsAsCast`):
    // Cavern of Souls's "a creature spell of the chosen type" finds a Vampire in the creature The Tomb of Aclazotz casts.
    // Its colors likewise (CR 105.2, 202.2): the spell's, else the card's where it is as the face it is cast as, judged face up
    // (`chars_as_cast`'s), an effect's color counted (Painter's Servant's) - else the face's own.
    let itself = std::ptr::eq(def, whole);
    let face = if itself { None } else { face_of(cx, card, def) };
    let colors = match spell_chars(cx, card, face) {
        Some(spell) => {
            subtypes = subtypes.union(spell.subtypes);
            spell.colors
        }
        None => {
            let _face_up = layers::judged_face_up(cx.s(), card);
            match face {
                None if itself => {
                    let chars = cx.chars(card);
                    subtypes = subtypes.union(chars.subtypes);
                    chars.colors
                }
                // Worked out through the layers only where some mana at hand reads them (`ManaRestriction::reads_colors`):
                // where none does, mana limited by subtype alone (Cavern of Souls's) asks only the face's subtypes.
                Some(face) if a.reads_colors() => layers::chars_as_face(cx.cards(), cx.s(), &cx.g.log, card, face).colors,
                Some(_) => ColorSet::NONE,
                None => def.colors(),
            }
        }
    };
    if def.keywords.has(Keyword::Changeling) && (def.types.has(CardType::Creature) || def.types.has(CardType::Kindred)) {
        subtypes = Subtype::CREATURE_TYPES.into_iter().fold(subtypes, SubtypeSet::with);
    }
    ManaPayment::Spell { types, subtypes, colors, legendary, mana_value, x, from, commander, card, face_down, x_cost }
}

/// The mana value the spell `def` (the card `card`) has with X announced as `x`, or as the least it may be (CR 202.3e): the
/// face's, or for the back face of a nonmodal double-faced card its front face's (CR 712.6b); for a spell on the stack, whose
/// X isn't announced yet, its own.
fn mana_value_at(cx: &Cx, card: ObjectId, def: &CardDef, x: u32) -> u32 {
    let x = x.max(u32::from(least_x(def.x_cant_be_zero)));
    if cx.s().obj(card).zone.is(ZoneKind::Stack) {
        return cx.mana_value(card) + x * u32::from(cx.mana_cost(card).x);
    }
    let whole = cx.card(cx.s().obj(card).card);
    if !def.has_cost && whole.back.is_some_and(|b| std::ptr::eq(b, def)) {
        return whole.cost.mana_value();
    }
    def.cost.mana_value() + x * u32::from(def.cost.x)
}

/// The X beside the least that the spell `def` (the card `card`), whose cost has `x_symbols` {X}, is judged at (advice), in
/// rising order: for each mana value that mana at hand limited by it asks for (CR 106.6: Ashling, Rimebound's "spells with mana
/// value 4 or greater"), the least X that brings the spell there (CR 202.3e); and each X at which the cost changes come to
/// something other than at the X before (`deltas_by_x`: The Scarlet Witch's "spells with mana value 4 or greater cost {X}
/// less"). From one of them to the next the same mana may pay for the spell and the changes are the same, so its cost is only
/// greater. Empty where neither asks, where X doesn't change the spell's mana value, and where its text defines X (CR
/// 107.3c). With assist (CR 702.132a), the other players' mana asks too; and so does the first X above the least, where what one
/// of them takes for their mana may free the caster's.
pub(crate) fn raised_x(cx: &Cx, a: &Available, player: PlayerId, card: ObjectId, def: &CardDef, x_symbols: u8) -> Vec<u32> {
    if x_symbols == 0 || crate::x_rules::defines(def.x_rule) {
        return Vec::new();
    }
    let least = least_x(def.x_cant_be_zero);
    let value = mana_value_at(cx, card, def, least);
    let per = mana_value_at(cx, card, def, least + 1) - value;
    if per == 0 {
        return Vec::new();
    }
    let mut asked: Vec<u32> = a.mana_values_asked().collect();
    let mut raised: Vec<u32> = Vec::new();
    if pay_with(cx, &a.grantors, player, card, def, face_of(cx, card, def)).assist {
        for p in helpers(cx, player) {
            let by = available_in_public(cx, p, player);
            asked.extend(by.mana_values_asked());
            if later::may_take(cx, p, &by) {
                // A cost with no generic mana but X's has none to assist with at X 0: only a greater one lets them free the
                // caster's mana (`covers_spell`). Where not every board is judged, any such X is payable.
                raised.push(least + 1);
                later::assisting(cx, player, p, a, &mut |_, by, own| {
                    asked.extend(by.mana_values_asked().chain(own.mana_values_asked()));
                    true
                });
            }
        }
    }
    raised.extend(asked.into_iter().filter(|&m| m > value).map(|m| least + (m - value).div_ceil(per)));
    if !a.changers.is_empty() || !def.own_cost_changes.is_empty() || lasting_changes(cx) {
        raised.extend(deltas_by_x(cx, &a.changers, player, card, def, &[]).into_iter().skip(1).map(|(x, _)| x));
    }
    raised.sort_unstable();
    raised.dedup();
    raised
}

/// What the cost changes of casting `def` (the card `card`) come to with the least X announced, and at each larger X where they
/// come to something other than at the X before (CR 601.2b, 601.2f). Only the first where no change that applies reads the
/// spell's mana value or record (`Watching::reads_x`), all that the X announced is part of. Otherwise each X is asked, up to a
/// mana value of `MOST_MANA_VALUE_TRIED`: a change that reads the mana value compares it with a number its text prints, none
/// of them near that, so past it every change is what it is there.
pub(super) fn deltas_by_x(cx: &Cx, sources: &[ObjectId], player: PlayerId, card: ObjectId, def: &CardDef, targets: &[Target]) -> Vec<(u32, Deltas)> {
    let face = face_of(cx, card, def);
    let watching = Watching::default();
    let mut spell = *cx.s().obj(card);
    let mut at = |x: u32| {
        spell.x = x;
        deltas_watched(cx, sources, player, Costed::Spell(card), face, targets, Some(&spell), Some(&watching))
    };
    let least = least_x(def.x_cant_be_zero);
    let mut last = at(least);
    let mut steps = vec![(least, last)];
    if watching.reads_x.get() {
        let value = mana_value_at(cx, card, def, least);
        let per = mana_value_at(cx, card, def, least + 1) - value;
        let more = if per == 0 { 0 } else { MOST_MANA_VALUE_TRIED.saturating_sub(value) / per };
        for x in least + 1..=least + more {
            let now = at(x);
            if now != last {
                steps.push((x, now));
                last = now;
            }
        }
    }
    steps
}

/// Whether the total cost of casting `def` could contain {X} (advice, CR 601.2f, 107.3), judged as `cost`: an {X} still on
/// it (`ManaCost::x`: the mana cost's or the alternative cost's it is cast for, kept as X is added), its additional cost's
/// waterbend {X}, a kicker {X} it may be kicked for, or an {X} the permission it is cast by defines (`routed`, Hama's).
/// More than the cast may come to - it may leave the kicker unpaid - never less, so no cast mana for such costs could pay
/// for goes unoffered; the payment judges the total the cast locks in (`cast`).
pub(crate) fn spell_x_cost(def: &CardDef, cost: &ManaCost, routed: bool) -> bool {
    cost.x > 0 || routed || def.additional_cost.is_some_and(|c| c.waterbend.x > 0) || def.kicker.is_some_and(|k| k.cost.x > 0)
}

/// What a static ability lets `player` spend as though it were mana of another kind to cast `card` as `def` (CR 609.4b:
/// Oath of Nissa's "mana of any color ... to cast planeswalker spells", Vizier of the Menagerie's "mana of any type ... to
/// cast creature spells"), asked before it is cast: the rule reads the card as the spell it would be, the face it would be
/// cast as (CR 712.8c, 709.3a, 716.4, `AsFace`). Mana spent so for every payment (`Available::any`) is not asked again.
fn casts_with_any_mana(cx: &Cx, a: &Available, player: PlayerId, card: ObjectId, def: &CardDef) -> AnyMana {
    if a.spenders.is_empty() || a.any == AnyMana::Type {
        return AnyMana::No;
    }
    let spending = Spending { player, source: Some(card), purpose: SpendingFor::Casting };
    match face_of(cx, card, def) {
        Some(face) => static_rules::lets_spend_any_mana(&AsFace { cx, spell: card, face }, &a.spenders, &spending),
        None => static_rules::lets_spend_any_mana(cx, &a.spenders, &spending),
    }
}

/// Whether `cost` could be paid to cast `card` as `def` (advice, CR 601.2g-h): by the mana at hand that may pay for that
/// spell (`spell_kind`), spent as though it were mana of any color or type where a static ability lets `player` do so for it
/// (`casts_with_any_mana`, CR 609.4b). `x`: the X announced, which `cost` has in it (`Earlier::x`).
#[allow(clippy::too_many_arguments)]
pub(super) fn spell_covers(cx: &Cx, a: &Available, player: PlayerId, card: ObjectId, def: &CardDef, cost: &ManaCost, share: Share, x: u32, taking: &dyn Fn() -> bool) -> bool {
    let apart = a.apart_from(cx, player, card);
    let a = apart.as_ref().unwrap_or(a);
    let bending;
    let a = match waterbend_tap(def, a.tap_cap, x) {
        Some(tap) => {
            bending = a.tapping(cx, player, tap);
            &bending
        }
        None => a,
    };
    let cast = JudgedCast { player, card, def, x_cost: spell_x_cost(def, cost, false), x, any: AnyMana::No, share };
    cast.covered(cx, a, cost, &|_, _| true, &|| taking() || spell_takes(cx, player, card, def))
}

/// A cast whose total cost is judged: what its mana is judged by on each board (`Available::on_each`).
struct JudgedCast<'a> {
    player: PlayerId,
    card: ObjectId,
    def: &'a CardDef,
    /// Whether the total cost contains {X} (`spell_x_cost`), and the X announced (`spell_kind`).
    x_cost: bool,
    x: u32,
    /// What mana the permission it is cast by lets pay it (CR 609.4b), and what of the cost that is (`as_paid_on`).
    any: AnyMana,
    share: Share,
}

impl JudgedCast<'_> {
    /// Whether `a` covers `cost`, of the boards it could be paid on, those that `on` says: the spell is what it is on each (CR
    /// 106.6), and its mana may be spent as a permanent lets it there (CR 609.4b). `on` is asked of the board as it is with `None`.
    fn covered(&self, cx: &Cx, a: &Available, cost: &ManaCost, on: &dyn Fn(Option<&Cx>, &Available) -> bool, takes: &dyn Fn() -> bool) -> bool {
        let how = |cx: &Cx, a: &Available| {
            let any = self.any.max(casts_with_any_mana(cx, a, self.player, self.card, self.def));
            (any, spell_kind(cx, a, self.player, self.card, self.def, self.x_cost, self.x))
        };
        let here = std::cell::OnceCell::new();
        a.on_each(cx, &|elsewhere, board| {
            if !on(elsewhere, board) {
                return false;
            }
            let there;
            let (any, kind) = match elsewhere {
                Some(cx) => {
                    there = how(cx, board);
                    &there
                }
                None => here.get_or_init(|| how(cx, a)),
            };
            board.covers_here(cost, kind, &|cost| as_paid_on(*any, self.share.0, &self.share.1, cost), takes)
        })
    }
}

/// Whether the additional costs a card has (CR 118.8) could be paid, whatever way it is cast.
pub(super) fn extra_payable(cx: &Cx, id: ObjectId, player: PlayerId, def: &CardDef) -> bool {
    def.additional_cost.is_none_or(|extra| can_pay_other(cx, id, player, &extra))
        && (def.additional_choice.is_empty() || def.additional_choice.iter().any(|c| can_pay_other(cx, id, player, &c.cost)))
}

/// Whether a way of casting `card` is worth offering (advice, CR 601.2g): the least its mana can come to, with emerge's
/// richest sacrifice, is covered; or, for harmonize (CR 702.180a), is covered once some untapped creature is tapped for
/// its power, that creature then not tapping for mana. `targets` and `earlier`: what is announced before the total is
/// determined (CR 601.2b-c, 601.2f), as `least_cost` judges it.
#[allow(clippy::too_many_arguments)]
pub(super) fn way_covered(
    cx: &Cx,
    a: &Available,
    player: PlayerId,
    card: ObjectId,
    def: &CardDef,
    total: &Cost,
    way: &Cost,
    any: AnyMana,
    targets: &[Target],
    earlier: &Earlier,
    taking: &dyn Fn() -> bool,
) -> bool {
    // The way's own reductions (emerge, harmonize) come before the least the total may come to (Trinisphere), as the cast
    // applies them (CR 601.2f).
    // The totals retain mana but deliberately omit independent permanent costs. Emerge's reduction still reads the
    // original way's sacrifice, not those totals or an unrelated permanent cost added by the casting permission.
    // A way of its own is an alternative cost (CR 118.9): no mana cost is paid, so no share of it is kept apart.
    // `taking`: the way's cost and what the permission adds may take a permanent (emerge's sacrifice, `covers_taking`).
    least_cost_parts(cx, a, player, card, def, total.mana, NO_SHARE, targets, earlier, taking, &mut |mut cost, least| {
        cost.generic = cost.generic.saturating_sub(emerge_reduction(cx, player, card, way));
        // The mana the permission lets pay it pays it (CR 609.4b), as `cast` pays it.
        if covers_total(cx, a, player, card, def, at_least(cost, least), total.exile_from_graveyard, any, NO_SHARE, false, earlier.x, taking) {
            return true;
        }
        way.tap_to_reduce
            && reducer_candidates(cx, player).into_iter().any(|creature| {
                let without = available_without(cx, player, Some(creature), ManaWindow::Payment);
                let mut reduced = cost;
                reduced.generic = reduced.generic.saturating_sub(reduction_of(cx, creature));
                covers_total(cx, &without, player, card, def, at_least(reduced, least), total.exile_from_graveyard, any, NO_SHARE, false, earlier.x, taking)
            })
    })
}

/// The permanents on the battlefield that give spells convoke, delve or improvise (`CardDef::grants_pay_with`, CR 601.2f-h):
/// found from the board, as the cost changers are, and empty in nearly every game.
pub(crate) fn pay_with_grantors(cx: &Cx) -> Vec<ObjectId> {
    cx.s()
        .battlefield()
        .iter()
        .copied()
        .filter(|&id| cx.cards().texts(cx.s(), cx.s().obj(id)).any(|c| cx.cards().pay_with_grants[c.0 as usize]) && !cx.lost_all_abilities(id))
        .collect()
}

/// What besides mana may pay the total cost of `spell`, cast by `player` as `def` (CR 601.2f-h): its own convoke, delve and
/// improvise (CR 702.51a, 702.66a, 702.126a), and those the permanents `grantors` give it ("noncreature spells you cast have
/// improvise"), read with its characteristics as that spell - as `face` (`AsFace`) when it is judged in a zone before it is
/// cast as one of its faces. Several instances of one are redundant (CR 702.51d, 702.66c, 702.126c).
pub(super) fn pay_with(cx: &Cx, grantors: &[ObjectId], player: PlayerId, spell: ObjectId, def: &CardDef, face: Option<CardId>) -> PayWith {
    let mut with = def.pay_with;
    if grantors.is_empty() {
        return with;
    }
    // Each permanent's own text, though an ability of it is having the spell cast (`Query::others_text`).
    let _others = cx.others_text();
    let view;
    let q: &dyn Query = match face {
        Some(face) => {
            view = AsFace { cx, spell, face };
            &view
        }
        None => cx,
    };
    for &source in grantors {
        for grant in cx.cards().texts(cx.s(), cx.s().obj(source)).flat_map(|c| cx.card(c).grants_pay_with) {
            let given = grant(q, source, player, spell);
            with.convoke |= given.convoke;
            with.delve |= given.delve;
            with.improvise |= given.improvise;
        }
    }
    with
}

/// Whether a spell cast as `def` may have permanents tapped to pay for it: convoke's creatures, improvise's artifacts, a
/// waterbend cost's (`pay_with`, `waterbend_tap`) - which a part of its cost that taps permanents shares them with (`Claim`).
pub(super) fn spell_may_tap(cx: &Cx, a: &Available, player: PlayerId, card: ObjectId, def: &CardDef) -> bool {
    let with = pay_with(cx, &a.grantors, player, card, def, face_of(cx, card, def));
    with.convoke || with.improvise || waterbend_tap(def, 0, 0).is_some()
}

/// How many of the generic mana of a waterbend cost (CR 701.67a-b) of `generic` the artifacts and creatures `payer` has untapped
/// could pay right now, a tap for {1} each. It judges against the board as it is now, during resolution: every untapped artifact
/// and creature counts, whether or not it has a mana ability (none has been used yet, and the payer may use one instead), up to
/// `generic`.
pub(crate) fn bendable(cx: &Cx, payer: PlayerId, generic: u32) -> u32 {
    if generic == 0 {
        return 0;
    }
    let taps = cx
        .permanents_of(payer)
        .into_iter()
        .filter(|&id| !cx.s().obj(id).tapped)
        .filter(|&id| {
            let chars = cx.chars(id);
            chars.is(CardType::Artifact) || chars.is(CardType::Creature)
        })
        .count() as u32;
    generic.min(taps)
}

/// The artifacts and creatures a spell's waterbend cost (CR 701.67a-b) may have tapped for it (advice, CR 601.2g-h): each pays {1}
/// of the waterbend cost's generic mana and together no more than that, never a tax on it (CR 701.67b); one that could make
/// mana is judged with being tapped for it as one more alternative (`TapFor`, `Available::tapping`). An X in the waterbend
/// cost is judged at `x`, the X announced, or at the least it may be announced as (CR 107.3a), as an activated ability's is.
/// `routed` is the waterbend cost the permission it is cast by names beside the card's own (`Available::tap_cap`,
/// `Route::terms`): its alternative cost (Hama).
fn waterbend_tap(def: &CardDef, routed: u32, x: u32) -> Option<TapFor> {
    let w = def.additional_cost.map(|c| c.waterbend).filter(|w| w.generic > 0 || w.x > 0)?;
    Some(TapFor::bending(w.generic + u32::from(w.x) * u32::from(least_x(def.x_cant_be_zero)).max(x) + routed))
}

/// Whether a spell's total cost could be paid (advice, CR 601.2g-h): by the mana at hand, with what else may pay for it
/// (convoke's creatures, delve's graveyard, improvise's artifacts) each paying their share, or by those alone when no
/// mana may be spent on it. A permanent that could make mana is either tapped for the spell or spent for its mana, never
/// both (`TapFor`), each way judged (`Available::tapping`). `exiled` is how many
/// cards another part of the cost exiles from the graveyard, which delve cannot also use. `any`: what mana the permission
/// it is cast by lets pay it (CR 609.4b), out of what is left once the others have paid their share.
/// `routed_x`: the cost the permission it is cast by names instead of its mana cost is an {X} that permission defines
/// (`CastTerms::instead_x`, Hama's). `x`: the X announced, which `cost` has in it (`Earlier::x`).
#[allow(clippy::too_many_arguments)]
pub(super) fn covers_total(cx: &Cx, a: &Available, player: PlayerId, card: ObjectId, def: &CardDef, cost: ManaCost, exiled: u32, any: AnyMana, share: Share, routed_x: bool, x: u32, taking: &dyn Fn() -> bool) -> bool {
    let x_cost = spell_x_cost(def, &cost, routed_x);
    covers_spell(cx, a, player, card, def, cost, exiled, any, share, x_cost, x, taking, None)
}

/// `covers_spell` of a spell with assist, whoever assists with it.
#[allow(clippy::too_many_arguments)]
#[cold]
#[inline(never)]
fn covers_assisted(cx: &Cx, a: &Available, player: PlayerId, card: ObjectId, def: &CardDef, cost: ManaCost, exiled: u32, any: AnyMana, share: Share, x_cost: bool, x: u32, taking: &dyn Fn() -> bool) -> bool {
    let covers = |cx: &Cx, a: &Available, paid: u32| covers_spell(cx, a, player, card, def, cost, exiled, any, share, x_cost, x, taking, Some(paid));
    let pays = |cx: &Cx, helper: PlayerId, a: &Available, over: u32| assist_could_pay(cx, a, helper, card, def, over..=cost.generic, x_cost, x);
    let (mut most, mut takers) = (0, Vec::new());
    for helper in helpers(cx, player) {
        let by = available_in_public(cx, helper, player);
        most = most.max(pays(cx, helper, &by, most + 1));
        if later::may_take(cx, helper, &by) {
            takers.push(helper);
        }
    }
    // Or once a permanent of the helper's has left for their mana: they activate theirs before the caster does.
    covers(cx, a, most) || {
        let mut covered = false;
        let told = takers.iter().all(|&helper| {
            later::assisting(cx, player, helper, a, &mut |board, by, own| {
                covered = covers(board, own, pays(board, helper, by, 1));
                !covered
            })
        });
        covered || !told
    }
}

/// `covers_total` with whether the total cost contains {X} known (`x_cost`): the one judgment of what may pay for a spell, for
/// the card before it is cast and for the spell being cast as its X is announced (CR 601.2b, `x_payable`), so what the one
/// offers the other never takes back. `assisted`: how much of its generic mana another player pays (CR 702.132a), where that is
/// known already.
#[allow(clippy::too_many_arguments)]
fn covers_spell(
    cx: &Cx,
    a: &Available,
    player: PlayerId,
    card: ObjectId,
    def: &CardDef,
    cost: ManaCost,
    exiled: u32,
    any: AnyMana,
    share: Share,
    x_cost: bool,
    x: u32,
    taking: &dyn Fn() -> bool,
    assisted: Option<u32>,
) -> bool {
    let apart = a.apart_from(cx, player, card);
    let a = apart.as_ref().unwrap_or(a);
    let no_mana = def.keywords.has(Keyword::CantSpendManaToCast);
    let given = |cx: &Cx, a: &Available| pay_with(cx, &a.grantors, player, card, def, face_of(cx, card, def));
    let with = given(cx, a);
    // Assist (CR 702.132a): another player may pay generic mana of it - as much as the one who could pay the most.
    let cost = if with.assist && !no_mana && cost.generic > 0 {
        let Some(paid) = assisted else {
            return covers_assisted(cx, a, player, card, def, cost, exiled, any, share, x_cost, x, taking);
        };
        ManaCost { generic: cost.generic.saturating_sub(paid), ..cost }
    } else {
        cost
    };
    let cast = JudgedCast { player, card, def, x_cost, x, any, share };
    if no_mana {
        return covers_without_mana(cx, a, &cast, cost, exiled, with);
    }
    // Its other costs may take a permanent, and with it what stops life being paid (`covers_taking`): asked only there.
    let takes = || taking() || spell_takes(cx, player, card, def);
    let covers = |by: PayWith| {
        // On the boards where that is what it is given (`grantors`): a permanent that lends it convoke is there as its cost is
        // paid, or lends it nothing (CR 611.3a).
        let on = |elsewhere: Option<&Cx>, a: &Available| elsewhere.map_or(with, |cx| given(cx, a)) == by;
        // The artifacts and creatures that may be tapped for it, each for one thing only (CR 601.2h): for improvise or convoke
        // where it may be, and otherwise for the waterbend cost (CR 701.67a-b), whose taps pay its generic mana alone - the card's
        // own and the one the permission it is cast by names instead of the mana cost (`a.tap_cap`, Hama's).
        let own = waterbend_tap(def, a.tap_cap, x);
        let tap = if by.improvise || by.convoke {
            Some(TapFor { bend: own.map_or(a.tap_cap, |t| t.bend), ..TapFor::spell(by) })
        } else {
            own
        };
        let tapping;
        let a = match tap {
            Some(tap) => {
                tapping = a.tapping(cx, player, tap);
                &tapping
            }
            None => a,
        };
        let less = |generic: u32| cast.covered(cx, a, &ManaCost { generic: cost.generic.saturating_sub(generic), ..cost }, &on, &takes);
        if !by.delve {
            return less(0);
        }
        // Delve exiles from the graveyard as the total cost is paid (CR 702.66a, 601.2h), after the mana abilities (CR 601.2g):
        // the cards they could put there could pay for generic mana too (a Lotus Petal sacrificed for its mana is one more card
        // to exile). The payment refuses what they did not.
        let there = delvable(cx, player, card, exiled);
        less(there) || {
            let feed = mana_feed(cx, player);
            if feed.opaque { less(u32::MAX) } else { feed.graveyard > 0 && less(there + feed.graveyard) }
        }
    };
    covers(with) || {
        let mut others: Vec<PayWith> = Vec::new();
        for (later, board) in a.later().iter().filter_map(|later| Some((later, later.board()?))) {
            let by = board.ask(cx, &|cx| given(cx, later));
            if by != with && !others.contains(&by) {
                others.push(by);
            }
        }
        others.into_iter().any(covers)
    }
}

/// How many cards in `player`'s graveyard delve could exile for the cast of `card` (CR 702.66a), `exiled` of them exiled for
/// another part of its cost.
fn delvable(cx: &Cx, player: PlayerId, card: ObjectId, exiled: u32) -> u32 {
    let there = cx.s().zone(Zone::graveyard(player)).iter().filter(|&&c| c != card).count();
    count_u32(there).saturating_sub(exiled)
}

/// `covers_spell` of a spell no mana can be spent to cast (Hogaak, Arisen Necropolis): every artifact and creature that may be
/// is tapped for it, and the cards of the graveyard exiled, there as its cost is paid - on the board as it is, or on one the mana
/// abilities activated first leave (`later::by_then`, CR 601.2g-h).
fn covers_without_mana(cx: &Cx, a: &Available, cast: &JudgedCast, cost: ManaCost, exiled: u32, with: PayWith) -> bool {
    let JudgedCast { player, card, def, x, .. } = *cast;
    let bend = waterbend_tap(def, a.tap_cap, x).map_or(a.tap_cap, |t| t.bend);
    let covers = |cx: &Cx, with: PayWith| {
        let tap = TapFor { bend, ..TapFor::spell(with) };
        let (mut creatures, mut bent): (Vec<ColorSet>, u32) = (Vec::new(), 0);
        for id in cx.permanents_of(player) {
            match tap.payer(cx, id, &cx.chars(id)) {
                Some(Tap::Pays(colors)) => creatures.push(colors),
                Some(Tap::Bends) => bent += 1,
                None => {}
            }
        }
        let mut left = convoked(&ManaCost { generic: cost.generic - cost.generic.min(bent).min(bend), ..cost }, &creatures);
        if with.delve {
            let feed = mana_feed(cx, player);
            left.generic = if feed.opaque { 0 } else { left.generic.saturating_sub(delvable(cx, player, card, exiled) + feed.graveyard) };
        }
        left.is_zero()
    };
    covers(cx, with) || {
        let mut covered = false;
        let told = later::by_then(cx, player, &mut |board| {
            covered = covers(board, pay_with(board, &pay_with_grantors(board), player, card, def, face_of(board, card, def)));
            !covered
        });
        covered || !told
    }
}

/// The players who could be chosen to assist `caster` (CR 702.132a).
fn helpers(cx: &Cx, caster: PlayerId) -> impl Iterator<Item = PlayerId> {
    cx.s().turn_order_from(caster).filter(move |&p| p != caster && cx.s().in_game(p))
}

/// The most of the amounts `of` of generic mana of the spell `def` (the card `card`) that `helper`, another player than its
/// caster, could pay for it with assist (CR 702.132a), 0 for none: with their pool and their mana abilities, `a`, as the advice
/// counts them, and one more for each card in their hand, which the caster doesn't see (CR 400.2): any of them may be one that
/// makes a mana (Elvish Spirit Guide), and none is told to be.
/// `x_cost`: whether the total cost contains {X} (`spell_x_cost`); `x`, the X announced (`spell_kind`).
#[allow(clippy::too_many_arguments)]
fn assist_could_pay(cx: &Cx, a: &Available, helper: PlayerId, card: ObjectId, def: &CardDef, of: std::ops::RangeInclusive<u32>, x_cost: bool, x: u32) -> u32 {
    let kind = spell_kind(cx, a, helper, card, def, x_cost, x);
    let hidden = count_u32(cx.s().zone(Zone::hand(helper)).len());
    of.rev().find(|&n| a.covers_for(&ManaCost { generic: n.saturating_sub(hidden), ..ManaCost::ZERO }, &kind)).unwrap_or(0)
}

/// Whether `player` could pay `mana`, what casting `face` of `card`, its way `way`, as an effect resolves pays as its mana
/// cost, with what the terms add (advice, CR 601.2f-h, as a cast is offered): the least it could come to, with the cost changes, paid from the
/// pool and what the mana abilities `player` may activate add.
///
/// It is the advice the priority offers are judged by (`offer_costed`): the card's own additional costs that are not mana
/// (`extra_payable`: Bone Splinters' creature to sacrifice), the targets it could be announced with and what they make the
/// cost (a cost change that reads them: Terror of the Peaks' 3 life, `added_life_payable`), and the least total the choices
/// before the targets could make it. Where it can't tell, it says the cast could be paid; the search a required cast is made
/// by (`required`) ends whatever it says. `mana_cost`: whether `mana` is the face's mana cost, whose share a rule of the
/// caster's for paying one spell's mana cost reaches as the cast keeps it apart (`mana_cost_share_judged`, CR 601.2f, 609.4b):
/// the same share the priority offers judge (`Offer::offer`). `taking`: the cost cast for takes a permanent beside the card's
/// own costs (`spell_takes`). `by`: the way a permanent gives it that the cost is (`CostFrom::Way`), which the spell has (CR
/// 400.7g, `judging_cast`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn could_pay_cast(
    cx: &Cx,
    card: ObjectId,
    player: PlayerId,
    face: &'static CardDef,
    way: u8,
    by: Option<Grant>,
    mana: ManaCost,
    mana_cost: bool,
    terms: CastTerms,
    taking: bool,
) -> bool {
    if could_pay_cast_here(cx, card, player, face, way, by, mana, mana_cost, terms, taking) {
        return true;
    }
    // Announcing it puts it on the stack before anything is paid (CR 601.2a, 601.2g): a hand of one card fewer lets a mana ability
    // be activated, or a cost be reduced, that isn't now (Carnage Interpreter's power, read by Fanatic of Rhonas's and Ghalta's).
    let mut copy = advice_game(cx.g);
    if crate::required::under_way(cx.g) {
        crate::required::begin(&mut copy, cx.frame);
    }
    let mut there = Cx { g: &mut copy, entering: None, lineage: Vec::new(), damage: None, producing: None, reached: None, ..*cx };
    let judged = cast_face_id(cx, card, way);
    ops::as_cast(&mut there, card, judged, by, player, |cx| could_pay_cast_here(cx, card, player, face, way, by, mana, mana_cost, terms, taking))
}

/// `could_pay_cast` of the card where it is.
#[allow(clippy::too_many_arguments)]
fn could_pay_cast_here(
    cx: &Cx,
    card: ObjectId,
    player: PlayerId,
    face: &'static CardDef,
    way: u8,
    by: Option<Grant>,
    mana: ManaCost,
    mana_cost: bool,
    terms: CastTerms,
    taking: bool,
) -> bool {
    if !extra_payable(cx, card, player, face) {
        return false;
    }
    let mut base = mana;
    base.generic += terms.more;
    let a = available(cx, player);
    let any = AnyMana::of(terms.any_type, terms.any_color);
    let share = if mana_cost { mana_cost_share_judged(cx, player, card, face, &face.cost) } else { NO_SHARE };
    let asker = Asker { instance: None, source: card, controller: player, by: None, spell: true };
    let mut option = ActionOption::on(ActionKind::CastSpell, card, way);
    let covered = |targets: &[Target], earlier: &Earlier| {
        least_cost(cx, &a, player, card, face, base, share, targets, earlier, &|| taking, &mut |least| covers_total(cx, &a, player, card, face, least, 0, any, share, terms.instead_x && terms.instead.is_some(), earlier.x, &|| taking))
            && added_life_payable(cx, &a, player, card, face, targets, earlier, &|| taking)
    };
    // A cast that could be begun whose cost it can't be told can't be paid could be made (`Looks::Unsure`).
    judging_cast(cx, card, by, player, || offer_costed(cx, &a, &asker, face, base.x, false, true, &mut option, covered) && option.looks.worth_trying())
}
