//! What one part of a game did, done to another position (`GameState::carry`).

use super::*;
use std::collections::HashMap;
use std::hash::Hash;

impl GameState {
    /// Makes room here for what the game up to the position `to` made and this one hasn't: its objects, in no zone, and the rows
    /// of the append-only arenas, as they are there. The history and the rows name both by their place, so what a part of
    /// that game did can be done here (`carry`) with nothing made here meanwhile in the place of any of it.
    pub fn make_room(&mut self, to: &GameState) {
        for o in to.objects.iter().skip(self.objects.len()) {
            self.write(Undo::ObjectPopped(Box::new(Obj::new(o.card, o.owner, Zone::GONE))));
        }
        self.append_rows(to);
    }

    /// The rows `to` has of the append-only arenas that this position hasn't, each in its place.
    fn append_rows(&mut self, to: &GameState) {
        for row in to.last_known.iter().skip(self.last_known.len()) {
            self.write(Undo::LastKnownPopped(Box::new(*row)));
        }
        for row in to.cost_receipts.iter().skip(self.cost_receipts.len()) {
            self.write(Undo::CostReceiptPopped(Box::new(*row)));
        }
        if to.members.len() > self.members.len() {
            self.write(Undo::MembersPopped(to.members[self.members.len()..].to_vec()));
        }
        if to.spill_targets.len() > self.spill_targets.len() {
            let at = self.spill_targets.len();
            self.write(Undo::TargetsUnspilled(Box::new((to.spill_targets[at..].to_vec(), to.spill_specs[at..].to_vec()))));
        }
        if to.share_arena.len() > self.share_arena.len() {
            self.write(Undo::SharesPopped(to.share_arena[self.share_arena.len()..].to_vec()));
        }
        if to.merges.len() > self.merges.len() {
            self.write(Undo::MergesPopped(to.merges[self.merges.len()..].to_vec()));
        }
        if to.merged_sources.len() > self.merged_sources.len() {
            self.write(Undo::SourcesPopped(to.merged_sources[self.merged_sources.len()..].to_vec()));
        }
    }

    /// Does to this position what the part of a game between the positions `from` and `to` did: what it changed of each object,
    /// player and list, and nothing else. What else differs between `from` and this position - what led to the one and not to
    /// the other, reversed since (CR 734.1, `cantrip_rules::takeback`) - is as it is here. From `from` itself it is `to` again.
    ///
    /// The part is one in which the rules settled nothing: what they say of the board as it is - who controls a permanent, what
    /// attacks, what still lasts - is settled again on the board here (`cantrip_rules::takeback::Rule`), and is never carried. So
    /// each field below, and each of a row (`object::carry`), is one of two things, and one added doesn't compile until it says
    /// which, as every field of the state is named with no `..`.
    ///
    /// What the part made is in the place it was made in, which is empty here (`make_room`) or the next there is. `place` says
    /// where a place in the history now is (`StackItem::since`).
    pub fn carry(&mut self, from: &GameState, to: &GameState, place: &dyn Fn(u32) -> u32) {
        let GameState {
            // What was done once, which stands.
            players,
            restricted_mana,
            mana_from,
            counter_stamps,
            given,
            objects,
            zones,
            stack,
            turn,
            effects,
            permissions,
            triggers,
            delayed,
            left_stack,
            // The append-only arenas (`append_rows`).
            last_known: _,
            members: _,
            cost_receipts: _,
            spill_targets: _,
            spill_specs: _,
            merges: _,
            merged_objects,
            merged_sources: _,
            share_arena: _,
            extra_turns,
            phase_schedule,
            loop_watch,
            loop_keys,
            statics_seen,
            text_changed,
            rng,
            next_timestamp,
            outcome,
            // What the rules say of the board, of which a part does one thing only: what left the battlefield left combat (CR 506.4),
            // what entered entered attacking, and creatures were paired (CR 702.95c).
            attackers,
            blockers,
            blocks,
            pairs,
            // And does nothing.
            shown_hands,
            // The frames are the run's, which goes on from this position.
            agenda: _,
            // Set below: what is carried here is a change.
            unsettled: _,
            // Fixed at the deal.
            commander: _,
            outside_supply: _,
            minimum_deck_size: _,
            // No part of the position: derived from it, a count of the game's, or set only for the length of a question.
            loop_index: _,
            next_request: _,
            journal: _,
            epoch: _,
            chars_epoch: _,
            static_sources: _,
            judged_face_up: _,
            judged_as: _,
            judged_entering: _,
            moving_together: _,
            settle_held: _,
            returning: _,
            layer_pass: _,
            hand_visibility_interest: _,
            given_checked: _,
        } = to;

        self.make_room(from);
        // The copiable values here of what a copy effect that the part ended was about: the chain says what they are then
        // (`carry_effects`), as what is reversed may have ended another of them.
        let ended = named(&from.effects, &effect_key);
        let goes_on: HashMap<_, _> = named(effects, &effect_key).into_iter().collect();
        let mut copies: Vec<(ObjectId, Option<Copiable>)> = Vec::new();
        for (k, e) in ended {
            if matches!(e.kind, EffectKind::RestoreCopy(_)) && !goes_on.contains_key(&k) && !copies.iter().any(|&(id, _)| id == e.affected) {
                copies.push((e.affected, self.obj(e.affected).copy));
            }
        }
        for (i, (was, is)) in from.objects.iter().zip(objects).enumerate() {
            let row = Obj::carried(was, is, &self.objects[i]);
            if row != self.objects[i] {
                self.write(Undo::Object(ObjectId(i as u32), Box::new(row)));
            }
        }
        for (i, o) in objects.iter().enumerate().skip(from.objects.len()) {
            if i < self.objects.len() {
                self.write(Undo::Object(ObjectId(i as u32), Box::new(*o)));
            } else {
                self.write(Undo::ObjectPopped(Box::new(*o)));
            }
        }
        self.append_rows(to);
        let moved = |item: &StackItem| moved_item(item, place);
        // Found by the spell or ability it was, not by its place: none of what is reversed.
        for item in left_stack.iter().skip(from.left_stack.len()) {
            self.write(Undo::LeftStackPopped(Box::new(moved(item))));
        }

        // The players and the turn.
        for (i, (was, is)) in from.players.iter().zip(players).enumerate() {
            let row = Player::carried(was, is, &self.players[i]);
            if row != self.players[i] {
                self.write(Undo::Player(PlayerId(i as u8), Box::new(row)));
            }
        }
        let row = Turn::carried(&from.turn, turn, &self.turn);
        if row != self.turn {
            self.write(Undo::Turn(Box::new(row)));
        }

        // The mana, by what it is told apart by. What rides some of it (`DelayedWhen::ThatMana`) has the number it was given: a
        // number waits until a spell has been cast, so none of what is reversed had made one free again.
        let key = |m: &ManaFrom| ManaFrom { pool: ManaPool::default(), ..*m };
        if from.mana_from != *mana_from {
            let new = counted(&from.mana_from, mana_from, &self.mana_from, key, |m| m.pool, |k, pool| ManaFrom { pool, ..*k });
            self.write(Undo::ManaFromAll(new));
        }
        if from.restricted_mana != *restricted_mana {
            let key = |m: &RestrictedMana| RestrictedMana { pool: ManaPool::default(), ..*m };
            let new = counted(&from.restricted_mana, restricted_mana, &self.restricted_mana, key, |m| m.pool, |k, pool| RestrictedMana { pool, ..*k });
            self.write(Undo::RestrictedManaSet(new));
        }

        // The zones, in order.
        for slot in 0..zones.len() {
            if let Some(new) = carried_list(&from.zones[slot], &zones[slot], &self.zones[slot], |&id| id, |&id| id) {
                self.relist(new, |s| &s.zones[slot], |at, id| Undo::ZoneRemoved { slot: slot as u32, at, id }, |at| Undo::ZoneInserted { slot: slot as u32, at });
            }
        }
        // The lists whose entries are each a thing of their own: the entry is the one it was if it is the same thing.
        if let Some(new) = carried_list(&from.stack, stack, &self.stack, |i| (i.serial, i.object), moved) {
            let same = new.iter().zip(&self.stack).take_while(|(a, b)| a == b).count();
            while self.stack.len() > same {
                self.write(Undo::StackPushed);
            }
            for item in &new[same..] {
                self.write(Undo::StackPopped(Box::new(*item)));
            }
        }
        self.carry_effects(&from.effects, effects, &copies);
        if let Some(new) = carried_list(&from.permissions, permissions, &self.permissions, |p| *p, |p| *p) {
            self.relist(new, |s| &s.permissions, |at, p| Undo::PermissionRemoved(at, Box::new(p)), Undo::PermissionInserted);
        }
        if let Some(new) = carried_list(&from.triggers, triggers, &self.triggers, |t| *t, |t| moved_trigger(t, place)) {
            self.relist(new, |s| &s.triggers, |at, t| Undo::TriggerRemoved(at, Box::new(t)), Undo::TriggerInserted);
        }
        if let Some(new) = carried_list(&from.delayed, delayed, &self.delayed, |d| *d, |d| moved_delayed(d, place)) {
            self.relist(new, |s| &s.delayed, |at, d| Undo::DelayedRemoved(at, Box::new(d)), Undo::DelayedInserted);
        }
        if let Some(new) = carried_list(&from.counter_stamps, counter_stamps, &self.counter_stamps, |c| (c.object, c.kind), |c| *c) {
            self.write(Undo::CounterStampsSet(new));
        }
        if let Some(new) = carried_list(&from.given, given, &self.given, |g| (g.holder, g.text, g.by, g.ability), |g| *g) {
            self.write(Undo::GivenSet(new));
        }
        if let Some(new) = carried_list(&from.merged_objects, merged_objects, &self.merged_objects, |m| m.0, |m| *m) {
            self.write(Undo::MergedObjectsSet(new));
        }
        if let Some(new) = carried_list(&from.attackers, attackers, &self.attackers, |a| a.id, |a| *a) {
            self.write(Undo::AttackersSet(new));
        }
        if let Some(new) = carried_list(&from.pairs, pairs, &self.pairs, |p| *p, |p| *p) {
            self.write(Undo::PairsSet(new));
        }
        if let Some(new) = carried_list(&from.blockers, blockers, &self.blockers, |b| *b, |b| *b) {
            self.write(Undo::BlockersSet(new));
        }
        if let Some(new) = carried_list(&from.blocks, blocks, &self.blocks, |b| (b.blocker, b.attacker), |b| *b) {
            self.write(Undo::BlocksSet(new));
        }
        if let Some(new) = carried_list(&from.extra_turns, extra_turns, &self.extra_turns, |t| *t, |t| *t) {
            self.write(Undo::ExtraTurnsSet(new));
        }
        if let Some(new) = carried_list(&from.phase_schedule, phase_schedule, &self.phase_schedule, |p| *p, |p| *p) {
            self.write(Undo::PhaseScheduleSet(new));
        }

        // What is one value.
        if from.loop_watch != *loop_watch {
            self.write(Undo::LoopWatchSet(loop_watch.clone()));
        }
        if from.loop_keys != *loop_keys {
            self.write(Undo::LoopKeysSet(loop_keys.clone()));
        }
        // These are only ever set.
        if *statics_seen {
            self.see_statics();
        }
        if *text_changed {
            self.see_text_change();
        }
        debug_assert!(from.shown_hands == *shown_hands, "which hands are public was changed but by settling the game (`cantrip_rules::takeback::Rule`)");
        // The generator: whatever draws from it is kept (`cantrip_rules::takeback::reveals`).
        if from.rng != *rng {
            self.write(Undo::Rng(Box::new(*rng)));
        }
        // What the part stamped keeps its stamp, so what comes after is stamped later.
        if *next_timestamp > self.next_timestamp {
            self.write(Undo::Timestamp(*next_timestamp));
        }
        if from.outcome != *outcome {
            self.write(Undo::Outcome(*outcome));
        }
        self.set_unsettled();
    }

    /// The lasting effects the part ended, changed and made. One ends as any does (`effect_remove`), so that the values of a copy
    /// effect under another are the other's to apply over (CR 613.2a); `copies` holds those the objects had here. A prevention
    /// shield (CR 615.7) is less by what the part had it prevent, and used up only where that is all it has here.
    fn carry_effects(&mut self, from: &[ContinuousEffect], to: &[ContinuousEffect], copies: &[(ObjectId, Option<Copiable>)]) {
        if from == to {
            return;
        }
        for &(id, copy) in copies {
            if matches!(self.obj(id).zone.kind(), ZoneKind::Battlefield | ZoneKind::PhasedOut) && self.obj(id).copy != copy {
                self.update_obj(id, |o| o.copy = copy);
            }
        }
        let was: HashMap<_, _> = named(from, &effect_key).into_iter().map(|(k, e)| (k, *e)).collect();
        let is: HashMap<_, _> = named(to, &effect_key).into_iter().map(|(k, e)| (k, *e)).collect();
        let here: Vec<_> = named(&self.effects, &effect_key).into_iter().map(|(k, _)| k).collect();
        for (at, key) in here.iter().enumerate().rev() {
            let Some(before) = was.get(key) else { continue };
            let after = is.get(key);
            let now = self.effects[at];
            if let Some(left) = shield_left(before, after, &now) {
                if left != now {
                    self.effect_set(at, left);
                }
                continue;
            }
            match after {
                None => self.effect_remove(at),
                // What a copy effect was applied over follows from the chain.
                Some(after) if after != before && !matches!(after.kind, EffectKind::RestoreCopy(_)) => self.effect_set(at, *after),
                Some(_) => {}
            }
        }
        for (key, effect) in named(to, &effect_key) {
            if !was.contains_key(&key) {
                self.effect_push(*effect);
            }
        }
    }

    /// Makes the write `redo` redoes, journalled.
    fn write(&mut self, redo: Undo) {
        let undo = self.turn_back(redo);
        self.journal.entries.push(undo);
    }

    /// Makes one of the lists written an entry at a time `new`: the entries from the first that differs on are taken off and
    /// put back, `put` and `take` being the writes that do (the redo entries of an insertion and of a removal).
    fn relist<T: Copy + PartialEq>(&mut self, new: Vec<T>, list: impl Fn(&GameState) -> &Vec<T>, put: impl Fn(u32, T) -> Undo, take: impl Fn(u32) -> Undo) {
        let same = new.iter().zip(list(self)).take_while(|(a, b)| a == b).count();
        while list(self).len() > same {
            let last = list(self).len() as u32 - 1;
            self.write(take(last));
        }
        for (at, &entry) in new.iter().enumerate().skip(same) {
            self.write(put(at as u32, entry));
        }
    }
}

/// `item` with each place in the history it names where `place` says that now is. Each field is named, so that one that names such a
/// place is seen as it is added; here and in the two below.
fn moved_item(item: &StackItem, place: &dyn Fn(u32) -> u32) -> StackItem {
    let StackItem {
        kind, object, ability, controller, inline_targets, target_count, inline_spec_of, x, kicked, counted, paid, way, modes, choice, subject, data,
        event_amount, members, serial, gift, opponent_choosing, shares, spill, exile_instead, flashback, attacking, since, tapped_since, copied,
        cast_known, acquired, instance, words, chosen,
    } = *item;
    let (since, tapped_since) = (place(since), place(tapped_since));
    StackItem {
        kind, object, ability, controller, inline_targets, target_count, inline_spec_of, x, kicked, counted, paid, way, modes, choice, subject, data,
        event_amount, members, serial, gift, opponent_choosing, shares, spill, exile_instead, flashback, attacking, since, tapped_since, copied,
        cast_known, acquired, instance, words, chosen,
    }
}

fn moved_trigger(trigger: &PendingTrigger, place: &dyn Fn(u32) -> u32) -> PendingTrigger {
    let PendingTrigger { cause, source, ability, controller, subject, data, event_amount, members, count, since, acquired, instance, words, chosen } = *trigger;
    let since = since.map(place);
    PendingTrigger { cause, source, ability, controller, subject, data, event_amount, members, count, since, acquired, instance, words, chosen }
}

fn moved_delayed(delayed: &Delayed, place: &dyn Fn(u32) -> u32) -> Delayed {
    let Delayed { when, source, controller, ability, subject, members, since, acquired, words, unless, chosen } = *delayed;
    let since = place(since);
    Delayed { when, source, controller, ability, subject, members, since, acquired, words, unless, chosen }
}

/// What a lasting effect is told apart by, whatever becomes of its numbers.
fn effect_key(e: &ContinuousEffect) -> (u32, ObjectId, ObjectId, std::mem::Discriminant<EffectKind>) {
    (e.timestamp, e.source, e.affected, std::mem::discriminant(&e.kind))
}

/// The prevention shield of the next so much damage `now` (CR 615.7), with what it prevented between `before` and `after`, none
/// where it was used up, taken off it. None where it is no such shield, or is used up here too.
fn shield_left(before: &ContinuousEffect, after: Option<&ContinuousEffect>, now: &ContinuousEffect) -> Option<ContinuousEffect> {
    let left = |e: &ContinuousEffect| match e.kind {
        EffectKind::Prevention { shield: Shield::Next(n), .. } => Some(n),
        _ => None,
    };
    let (had, has) = (left(before)?, left(now)?);
    let n = has.checked_sub(had - after.map_or(Some(0), left)?).filter(|&n| n > 0)?;
    let EffectKind::Prevention { card, index, to, .. } = now.kind else { return None };
    Some(ContinuousEffect { kind: EffectKind::Prevention { card, index, to, shield: Shield::Next(n) }, ..*now })
}

/// `list`, each entry named by `key` and, where several have one key, by which of them it is.
fn named<'a, T, K: Eq + Hash + Copy>(list: &'a [T], key: &impl Fn(&T) -> K) -> Vec<((K, u32), &'a T)> {
    let mut seen: HashMap<K, u32> = HashMap::new();
    list.iter()
        .map(|entry| {
            let k = key(entry);
            let n = seen.entry(k).or_insert(0);
            *n += 1;
            ((k, *n), entry)
        })
        .collect()
}

/// The list `here` with what was done to it between `from` and `to`: the entries taken off it taken off, those put there put
/// there as `made` makes them, before the entry they are before there or at the end, and those changed changed. Where it was put
/// in another order - a library shuffled - it is in that order, what only `here` holds at the place it has here. None where
/// nothing was done to it. An entry of `from` that isn't in `here` was made by what is reversed, and stays gone.
fn carried_list<T: Clone + PartialEq, K: Eq + Hash + Copy>(from: &[T], to: &[T], here: &[T], key: impl Fn(&T) -> K, made: impl Fn(&T) -> T) -> Option<Vec<T>> {
    if from == to {
        return None;
    }
    let (from, to, here) = (named(from, &key), named(to, &key), named(here, &key));
    let was: HashMap<(K, u32), &T> = from.iter().copied().collect();
    let is: HashMap<(K, u32), &T> = to.iter().copied().collect();
    let now: HashMap<(K, u32), &T> = here.iter().copied().collect();
    let value = |k: &(K, u32), entry: &T| match (was.get(k), is.get(k)) {
        (Some(a), Some(b)) if a != b => made(b),
        _ => entry.clone(),
    };
    let in_order = from.iter().filter(|(k, _)| is.contains_key(k)).map(|(k, _)| *k).eq(to.iter().filter(|(k, _)| was.contains_key(k)).map(|(k, _)| *k));
    if !in_order {
        let mut new: Vec<T> = to
            .iter()
            .filter_map(|(k, entry)| match now.get(k) {
                Some(entry) => Some(value(k, entry)),
                None => (!was.contains_key(k)).then(|| made(entry)),
            })
            .collect();
        for (at, (k, entry)) in here.iter().enumerate() {
            if !was.contains_key(k) && !is.contains_key(k) {
                new.insert(at.min(new.len()), (*entry).clone());
            }
        }
        return Some(new);
    }
    // What was put there, by the entry of `here` it comes before: the next of `to` that is in both.
    let mut before: HashMap<(K, u32), Vec<T>> = HashMap::new();
    let mut last: Vec<T> = Vec::new();
    for (k, entry) in &to {
        if was.contains_key(k) && now.contains_key(k) {
            if !last.is_empty() {
                before.insert(*k, std::mem::take(&mut last));
            }
        } else if !was.contains_key(k) && !now.contains_key(k) {
            last.push(made(entry));
        }
    }
    let mut new = Vec::with_capacity(here.len() + last.len());
    for (k, entry) in &here {
        new.append(&mut before.remove(k).unwrap_or_default());
        if !was.contains_key(k) || is.contains_key(k) {
            new.push(value(k, entry));
        }
    }
    new.append(&mut last);
    Some(new)
}

/// `carried_list` for entries that are an amount of something (`key`): the amounts are added up, and one of which nothing is left
/// is gone.
fn counted<T: Copy + PartialEq + Eq + Hash>(from: &[T], to: &[T], here: &[T], key: impl Fn(&T) -> T, pool: impl Fn(&T) -> ManaPool, with: impl Fn(&T, ManaPool) -> T) -> Vec<T> {
    let keys = |list: &[T]| list.iter().map(&key).collect::<Vec<T>>();
    let (was, is, now) = (keys(from), keys(to), keys(here));
    let mut all = carried_list(&was, &is, &now, |k| *k, |k| *k).unwrap_or_else(|| now.clone());
    for k in now.iter().chain(&is) {
        if !all.contains(k) {
            all.push(*k);
        }
    }
    let of = |list: &[T], k: &T| list.iter().find(|m| key(m) == *k).map_or(ManaPool::default(), &pool);
    all.iter().map(|k| with(k, ManaPool::carried(of(from, k), of(to, k), of(here, k)))).filter(|m| !pool(m).is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A part ended a copy effect over which another was still applied here, ended since by what is reversed: the object has the values
    /// of the later one still, applied over what the ended one had been (CR 613.2a).
    #[test]
    fn a_copy_effect_ended_under_one_that_is_back_leaves_the_later_values() {
        let copy = |n: u16| Some(Copiable::of(CardId(n)));
        let mut here = GameState::new(2, 1);
        let id = here.push_obj(Obj::new(CardId(1), PlayerId(0), Zone::BATTLEFIELD));
        here.zone_push(Zone::BATTLEFIELD, id);
        here.update_obj(id, |o| o.copy = copy(3));
        for (timestamp, prior) in [(10, None), (11, copy(2))] {
            here.effect_push(ContinuousEffect {
                source: id, controller: PlayerId(0), timestamp, affected: id, kind: EffectKind::RestoreCopy(prior), duration: Duration::EndOfTurn, words: Words::NONE,
            });
        }
        let without = |s: &GameState, timestamp: u32| {
            let mut s = s.clone();
            s.effects_retain(|e| e.timestamp != timestamp);
            s
        };
        let from = without(&here, 11);
        let to = without(&from, 10);
        assert_eq!((from.obj(id).copy, to.obj(id).copy), (copy(2), None));
        let ought = without(&here, 10);
        here.carry(&from, &to, &|at| at);
        assert_eq!(here.obj(id).copy, copy(3));
        assert!(here.effects == ought.effects, "{:?}", here.effects);
    }
}
