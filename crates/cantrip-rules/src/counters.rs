//! Counters (CR 122): the one path by which counters come to be on an object or a player.
//!
//! Every counter that is put on anything is put by a player (CR 122.6a, 608.2, 120.3b-d, 715.3c), and that player is
//! named here, never left out: "if you would put one or more counters" (Innkeeper's Talent, Vorinclex) asks who it is.
//! The counters are put through the replacement effects of counters being put (CR 614.1a) - on a permanent, a permanent
//! entering with them (CR 122.6, 614.1c) or a player - and the `CountersPut` event (`PlayerCountersPut` for a player's)
//! names the player too. The storage
//! (`Obj::counters`, `Player::poison` and the rest) is private to `cantrip-state`, and its one adder, `put_path_add`, is
//! called from this module alone (`only_the_put_path_puts_counters`). Taking counters off (`remove`) is not putting them.

use cantrip_api::*;
use cantrip_state::Obj;

use crate::layers::live;
use crate::{Cx, ops, replace};

/// How counters are put, besides by whom: by an effect (CR 609.1), or as a cost (CR 118.3) or a turn-based action
/// (CR 715.3c), which "if an effect would put one or more counters" (Doubling Season, `CounterPlacement::effect`) does
/// not see. Every other replacement of counters being put applies to all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Effect,
    Cost,
    TurnBased,
}

/// `amount` counters of one kind put on `id` by `by` (CR 122.6). Nothing for an amount of none or fewer.
pub fn put(cx: &mut Cx, id: ObjectId, kind: CounterKind, amount: i32, by: PlayerId, how: How) {
    if amount <= 0 {
        return;
    }
    let mut counts = [0; CounterKind::COUNT];
    counts[kind as usize] = amount;
    put_all(cx, id, counts, by, how);
}

/// A restriction on this effect's final placement, not a replacement effect or a permanent-wide counter ban
/// (Clockwork Beast and Clockwork Avian; CR 101.2, 608.2c, 609.3, 614.17). Replacements see the requested quantity first.
pub fn put_with_limit(cx: &mut Cx, id: ObjectId, kind: CounterKind, amount: i32, by: PlayerId, maximum_total: i32) {
    if amount <= 0 { return; }
    let mut counts = [0; CounterKind::COUNT]; counts[kind as usize] = amount;
    let placement = Placement { object: id, counts, by };
    let limit = CounterLimit { object: id, kind, maximum_total };
    let events = cx.instruction(|cx| {
        let mut batch = Batch { pending: vec![placement], limit: Some(limit), ..Default::default() };
        while let Some(player) = batch.next_player(cx, |_| false) { batch.prepare_next(cx, player, How::Effect); }
        batch.retain_allowed(cx);
        batch.place(cx)
    }, |_| true);
    if !events.is_empty() { cx.emit_batch(&events, None); }
}

#[derive(Clone, Copy)]
struct CounterLimit {
    object: ObjectId,
    kind: CounterKind,
    maximum_total: i32,
}

/// Counters of several kinds put on `id` together by `by` (CR 122.6): one placement of `put_together`, announced as one
/// event however many kinds it has.
pub fn put_all(cx: &mut Cx, id: ObjectId, counts: [i32; CounterKind::COUNT], by: PlayerId, how: How) {
    put_together(cx, &[Placement { object: id, counts, by }], how);
}

/// Counters put on one object as one result (CR 122.6), of each kind, and the player who puts them (CR 122.6a): all one
/// player puts on it in one event, one instruction's or the damage of several sources dealt as counters (CR 120.3d,
/// `Batch::push`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub object: ObjectId,
    pub counts: [i32; CounterKind::COUNT],
    pub by: PlayerId,
}

/// A cost paid on already chosen recipients (CR 118.3, 118.11, 118.12a): validate the whole before paying any part.
/// Keep separate components separate even on the same object (Sheltering Ancient's cost paid for each age counter);
/// a replacement that changes one component to zero still pays that component, rather than invalidating the cost. A recipient that
/// leaves with a player who leaves the game as one is paid (CR 800.4a) makes it a cost that can't be paid, of which nothing is
/// (`Cx::one_event`).
pub fn pay_cost(cx: &mut Cx, payer: PlayerId, puts: &[(ObjectId, CounterKind, i32)]) -> bool {
    cx.one_event(|cx| pay_whole(cx, payer, puts))
}

fn pay_whole(cx: &mut Cx, payer: PlayerId, puts: &[(ObjectId, CounterKind, i32)]) -> bool {
    if cx.s().player(payer).lost || puts.iter().any(|&(object, kind, amount)| {
        amount < 0 || amount > 0 && (!live(cx.s(), object)
            || cx.s().obj(object).zone.is(ZoneKind::PhasedOut)
            || cx.s().obj(object).zone.is(ZoneKind::Battlefield)
                && crate::static_rules::counters_banned(cx, cx.cards(), object, cx.s().obj(object).controller, kind))
    }) {
        return false;
    }
    // The components are separate actions, paid after every choice is made (CR 702.24a). Do not merge their replacement
    // or trigger observations: a later component sees the earlier one's counters. A replacement may modify a later
    // recipient or prevent its placement; that still pays the declared cost (CR 118.11).
    for &(object, kind, amount) in puts {
        put(cx, object, kind, amount, payer, How::Cost);
    }
    true
}

/// Counters put on several objects by one instruction, or of several kinds on one (CR 608.2, 101.4): one simultaneous
/// event, which a "one or more" ability sees once (CR 603.2c, 122.6). Each placement is its own: the replacement effects of
/// counters being put apply to each (CR 614.1a), and the caller makes what one instruction puts on an object one
/// placement (`Game::add_counters_together`). Each object's counters are first what the replacement effects of counters being put on it leave (CR 614.1a,
/// 616.1), every object's worked out before any counter goes on (CR 614.6: a replacement modifies the event before it
/// happens); then they are all put on, and all announced together.
pub fn put_together(cx: &mut Cx, placements: &[Placement], how: How) {
    put_mixed_together(cx, placements, &[], how);
}

/// One simultaneous instruction's permanent and player counters (CR 701.34a, 101.4, 616.1). All kinds on one
/// recipient form one placement. Nothing is added until
/// every replacement is prepared. Proliferate, ordinary placements and damage use this same batch/put path.
pub(crate) fn put_mixed_together(cx: &mut Cx, placements: &[Placement], players: &[PlayerPlacement], how: How) {
    let events = cx.instruction(|cx| place_mixed(cx, placements, players, how), |_| true);
    if !events.is_empty() { cx.emit_batch(&events, None); }
}

fn place_mixed(cx: &mut Cx, placements: &[Placement], players: &[PlayerPlacement], how: How) -> Vec<Event> {
    let mut batch = Batch { pending: placements.to_vec(), player_pending: players.to_vec(), ..Default::default() };
    while let Some(player) = batch.next_player(cx, |_| false) {
        batch.prepare_next(cx, player, how);
    }
    batch.retain_allowed(cx);
    batch.place(cx)
}

/// The existing counter preparation/application split as one mixed batch. Damage holds this batch alongside its
/// life results, inserting those occurrences into the same APNAP sequence; proliferate has only counter occurrences.
/// This is work pending for one instruction, never a second record of counters or event history.
#[derive(Default)]
pub(crate) struct Batch {
    pending: Vec<Placement>,
    player_pending: Vec<PlayerPlacement>,
    prepared: Vec<Placement>,
    player_prepared: Vec<PlayerPlacement>,
    limit: Option<CounterLimit>,
}

impl Batch {
    /// What one player puts on one object in one event is one placement, whatever several sources and effects it is of
    /// (CR 120.4c, 122.6): Vizier of Remedies' ruling, "If multiple creatures with wither and/or infect deal damage to a
    /// creature at once, Vizier of Remedies causes only one counter fewer to be put on that creature. Its effect doesn't
    /// apply separately for each creature dealing damage." Another player's counters on it are a placement of their own.
    pub(crate) fn push(&mut self, placement: Placement) {
        match self.pending.iter_mut().find(|p| p.object == placement.object && p.by == placement.by) {
            Some(same) => {
                for (n, more) in same.counts.iter_mut().zip(placement.counts) {
                    *n += more;
                }
            }
            None => self.pending.push(placement),
        }
    }

    /// What one player gives another in one event, as `push`: the poison counters of several sources with infect (CR 120.3b).
    pub(crate) fn push_player(&mut self, placement: PlayerPlacement) {
        match self.player_pending.iter_mut().find(|p| p.player == placement.player && p.by == placement.by) {
            Some(same) => {
                let (c, more) = (&mut same.counts, placement.counts);
                (c.poison, c.energy, c.experience, c.rad) = (c.poison + more.poison, c.energy + more.energy, c.experience + more.experience, c.rad + more.rad);
            }
            None => self.player_pending.push(placement),
        }
    }

    /// Re-read controllers between occurrences: concessions/continuations can return an unprepared recipient to an
    /// earlier player, restarting APNAP (CR 101.4d). `also` includes the damage batch's still-pending life occurrences.
    pub(crate) fn next_player(&self, cx: &Cx, also: impl Fn(PlayerId) -> bool) -> Option<PlayerId> {
        cx.s().apnap().find(|&player| {
            also(player) || self.pending.iter().any(|p| cx.s().obj(p.object).controller == player)
                || self.player_pending.iter().any(|p| p.player == player)
        })
    }

    pub(crate) fn prepare_next(&mut self, cx: &mut Cx, player: PlayerId, how: How) {
        if let Some(at) = self.pending.iter().position(|p| cx.s().obj(p.object).controller == player) {
            let mut placement = self.pending.remove(at);
            prepare(cx, &mut placement, how);
            self.prepared.push(placement);
        } else if let Some(at) = self.player_pending.iter().position(|p| p.player == player) {
            let mut placement = self.player_pending.remove(at);
            prepare_player(cx, &mut placement);
            self.player_prepared.push(placement);
        }
    }

    /// Drops what would be put on an object that is gone (CR 400.7): one that left in the event these are put in.
    pub(crate) fn retain_there(&mut self, cx: &Cx) {
        self.prepared.retain(|p| can_put(cx, p.object));
    }

    /// Validate all original counter results against one state after replacement continuations, before application.
    pub(crate) fn retain_allowed(&mut self, cx: &Cx) {
        retain_allowed(cx, &mut self.prepared);
        retain_players_allowed(cx, &mut self.player_prepared);
    }

    /// All results are prepared and allowed: apply through the single put path and return the players' and the
    /// permanents' events for the caller to announce with the rest of its instruction. No replacement runs against
    /// partially updated state.
    pub(crate) fn place(self, cx: &mut Cx) -> Vec<Event> {
        // The players' first, as they are applied; with no player placement, the permanents' list as it is.
        let players = if self.player_prepared.is_empty() { Vec::new() } else { place_players_prepared(cx, &self.player_prepared) };
        let permanents = match self.limit {
            Some(limit) => place_prepared_with_limit(cx, &self.prepared, Some(limit)),
            None => place_prepared(cx, &self.prepared),
        };
        if players.is_empty() {
            return permanents;
        }
        let mut events = players;
        events.extend(permanents);
        events
    }
}

/// Phased-out permanents cannot be affected (CR 702.26b); an object gone from its zone is another (CR 400.7).
fn can_put(cx: &Cx, id: ObjectId) -> bool {
    live(cx.s(), id) && !cx.s().obj(id).zone.is(ZoneKind::PhasedOut)
}

/// Apply replacements to one placement, putting nothing yet (CR 614.6).
pub(crate) fn prepare(cx: &mut Cx, placement: &mut Placement, how: How) {
    placement.counts = placement.counts.map(|n| n.max(0));
    if !can_put(cx, placement.object) {
        placement.counts = [0; CounterKind::COUNT];
    } else if cx.s().obj(placement.object).zone.is(ZoneKind::Battlefield) {
        let controller = cx.s().obj(placement.object).controller;
        placement.counts = replace::counters(cx, placement.object, controller, placement.by, false, how == How::Effect, placement.counts);
    }
}

/// Recheck recipients and prohibitions after every replacement's continuation, before any original result applies
/// (CR 101.2, 614.6). Damage does this for all result kinds against the same pre-result state.
pub(crate) fn retain_allowed(cx: &Cx, placements: &mut [Placement]) {
    for placement in placements {
        placement.counts = if can_put(cx, placement.object) {
            replace::without_banned(cx, placement.object, cx.s().obj(placement.object).controller, placement.counts)
        } else {
            [0; CounterKind::COUNT]
        };
    }
}

/// Put prepared, allowed counters through the single journalled put path. No replacement choice remains here; the
/// caller announces these events together with every other result of its instruction (CR 603.2c).
pub(crate) fn place_prepared(cx: &mut Cx, placements: &[Placement]) -> Vec<Event> {
    place_prepared_with_limit(cx, placements, None)
}

fn place_prepared_with_limit(cx: &mut Cx, placements: &[Placement], limit: Option<CounterLimit>) -> Vec<Event> {
    let mut events = Vec::new();
    for m in placements {
        if m.counts.iter().all(|&n| n <= 0) {
            continue;
        }
        let (id, mut semantic) = (m.object, m.counts.map(|n| n.max(0)));
        // Apply the restriction after counter replacements and before physical storage checks or events.
        if let Some(limit) = limit.filter(|limit| limit.object == id) {
            let room = (limit.maximum_total - cx.s().obj(id).counters(limit.kind)).max(0);
            semantic[limit.kind as usize] = semantic[limit.kind as usize].min(room);
        }
        if semantic.iter().all(|&n| n <= 0) { continue; }
        let counts = semantic.map(|n| n.max(0));
        cx.st().update_obj(id, |o| o.put_path_add(&counts));
        // The layers look for hone counters from now on (CR 122.1j).
        if counts[CounterKind::Hone as usize] > 0 {
            cx.st().see_statics();
        }
        // CR 613.7c: a counter gets a timestamp as it is put on, and every counter of its kind already there gets the same
        // one; the ability a keyword counter gives applies in layer 6 at it (CR 613.1f, 122.1b).
        if cx.s().obj(id).zone.is(ZoneKind::Battlefield) {
            for k in CounterKind::KEYWORDS {
                if counts[k as usize] > 0 {
                    cx.st().stamp_counters(id, k);
                }
            }
        }
        // The counters that were put are announced (CR 121.1, 122.6a), for a Saga's chapters (CR 715.2b) and for "whenever
        // counters are put on this", as many as the replacements left, with the player who put them.
        for kind in CounterKind::ALL {
            let amount = counts[kind as usize];
            if amount > 0 {
                let total = cx.s().obj(id).counters(kind);
                let types = if cx.s().obj(id).zone.is(ZoneKind::Battlefield) { cx.chars(id).types } else { TypeSet::default() };
                events.push(Event::CountersPut { object: id, kind, amount, total, by: m.by, types });
            }
        }
    }
    events
}

/// Takes up to `n` counters of one kind off `id` (CR 122.1): what a cost removes (CR 118.3), what an effect removes, and
/// the state-based action of CR 704.5q, emitted as `Event::CountersRemoved`: the abilities that trigger on counters coming
/// off are looked for as they come off (CR 603.2), "when the last [kind] counter is removed" among them - suspend's
/// (CR 702.62a) and a Siege's (CR 310.12b), which the layers give an object with suspend and a Siege
/// (`intrinsic::SUSPEND_CAST`, `SIEGE_DEFEAT`).
pub fn remove(cx: &mut Cx, id: ObjectId, kind: CounterKind, n: i32) {
    // What came off is recorded, with what removed it as the record's cause: "a mire counter has not been removed from with
    // this artifact" (Cyclopean Tomb) asks the history. And with the player who removed it, as counters put are with the player
    // who put them (CR 122.6a): the player whose action or cost it is, or the controller of the effect doing it; none for the
    // rules' own (CR 704.5q). "When you remove the last intervention counter" (Divine Intervention) asks it.
    let by = cx.acting_player();
    if let Some(event) = take_off(cx, id, kind, n, by) {
        cx.emit(event);
    }
}

/// `remove` by `by`, its event left to the caller to announce with what happens at the same time. None where nothing came off.
pub(crate) fn take_off(cx: &mut Cx, id: ObjectId, kind: CounterKind, n: i32, by: Option<PlayerId>) -> Option<Event> {
    if n <= 0 || !can_put(cx, id) {
        return None;
    }
    let before = cx.s().obj(id).counters(kind);
    if before <= 0 {
        return None;
    }
    cx.st().update_obj(id, |o| o.remove_counters(kind, n));
    let total = cx.s().obj(id).counters(kind);
    ops::end_lapsed_durations(cx, id);
    Some(Event::CountersRemoved { object: id, kind, amount: before - total, total, by })
}

/// "Move" up to `n` counters of one kind from `from` onto `to` (CR 122.5): `move_among` with that one move. How many came
/// off `from`.
pub fn mv(cx: &mut Cx, from: ObjectId, to: ObjectId, kind: CounterKind, n: i32) -> i32 {
    move_among(cx, &[(from, to, kind, n)])
}

/// "Move all counters from `from` onto `to`" (CR 122.5): `move_among` with a move of each kind `from` has, all of it - one
/// instruction, so what moves is one placement on `to`. How many came off `from`, every kind together.
pub fn move_all(cx: &mut Cx, from: ObjectId, to: ObjectId) -> i32 {
    let on = cx.s().obj(from).counter_array();
    let moves: Vec<(ObjectId, ObjectId, CounterKind, i32)> =
        CounterKind::ALL.into_iter().filter(|&kind| on[kind as usize] > 0).map(|kind| (from, to, kind, on[kind as usize])).collect();
    move_among(cx, &moves)
}

/// Counters moved by one instruction (CR 122.5): each move `(from, to, kind, n)` takes up to `n` counters of `kind` off `from`
/// and puts them onto `to`. A move is both a removal and a putting, and if either isn't possible no counter is removed from
/// or put onto anything; each move is judged so here, against the state before any counter moves - the one copy of that
/// check: nothing moves onto the same object, from or onto an object that has left its zone (CR 400.7) or phased out
/// (CR 702.26b), onto one that can't have that kind put on it (CR 101.2: `counters_banned`, under its controller), or from
/// one with none of that kind. A move that can't happen leaves its counters where they are while the others go ahead.
///
/// What can move comes off each source, each kind its own `CountersRemoved`; moves drawing on one source's counters of one
/// kind share what it has, in the order given. Then everything that came off is put on by the player doing it
/// (CR 122.6a) as one placement on each recipient - moves onto one object are one placement on it, the replacement effects
/// of counters being put applying to it once (CR 614.1a: Hardened Scales adds one, not one for each source) - all put
/// together, one simultaneous event that "whenever one or more counters are put on one or more ..." sees once (CR 603.2c).
/// How many came off, every move together.
///
/// One onto several: Forgotten Ancient ("move any number of +1/+1 counters from this creature onto other creatures").
/// Several onto one, the counters coming from any number of permanents in one move (their rulings): Aetherborn Marauder
/// and Slippery Bogbonder. `mv` and `move_all` are its one-source, one-recipient cases.
pub fn move_among(cx: &mut Cx, moves: &[(ObjectId, ObjectId, CounterKind, i32)]) -> i32 {
    let here = |cx: &Cx, id: ObjectId| live(cx.s(), id) && !cx.s().obj(id).zone.is(ZoneKind::PhasedOut);
    // Every move judged before any counter moves; `drawn` is what each (source, kind) gives, `shares` each move's part of it.
    let mut drawn: Vec<(ObjectId, CounterKind, i32)> = Vec::new();
    let mut shares: Vec<(ObjectId, ObjectId, CounterKind, i32)> = Vec::with_capacity(moves.len());
    for &(from, to, kind, n) in moves {
        if n <= 0
            || from == to
            || !here(cx, from)
            || !here(cx, to)
            || crate::static_rules::counters_banned(cx, cx.cards(), to, cx.s().obj(to).controller, kind)
        {
            continue;
        }
        let at = match drawn.iter().position(|&(id, k, _)| id == from && k == kind) {
            Some(at) => at,
            None => {
                drawn.push((from, kind, 0));
                drawn.len() - 1
            }
        };
        let share = n.min(cx.s().obj(from).counters(kind) - drawn[at].2);
        if share > 0 {
            drawn[at].2 += share;
            shares.push((from, to, kind, share));
        }
    }
    if shares.is_empty() {
        return 0;
    }
    // Off each source, once for each kind: all a source's moves of one kind are one removal. Each takes what was judged
    // there, as taking counters off one object changes no other's.
    for &(from, kind, n) in &drawn {
        remove(cx, from, kind, n);
    }
    // Onto the recipients: one placement on each, whatever sources its counters came from.
    let by = cx.doer();
    let mut placements: Vec<Placement> = Vec::new();
    let mut moved = 0;
    for (_, to, kind, share) in shares {
        moved += share;
        match placements.iter_mut().find(|p| p.object == to) {
            Some(p) => p.counts[kind as usize] += share,
            None => {
                let mut counts = [0; CounterKind::COUNT];
                counts[kind as usize] = share;
                placements.push(Placement { object: to, counts, by });
            }
        }
    }
    put_together(cx, &placements, How::Effect);
    moved
}

/// "Remove up to `maximum` counters from target creature" as an effect resolves (CR 608.2d, 122.1): `player` chooses
/// which of the counters on `id`, of any kinds and how many of each, from none to `maximum` in all, and they come off
/// together. Nothing is asked of an object that has changed zones (CR 400.7) or that has no counters. How many came off:
/// "for each counter removed this way". Heartless Act, Hex Parasite, Price of Betrayal (its permanents).
pub fn remove_up_to(cx: &mut Cx, player: PlayerId, source: ObjectId, id: ObjectId, maximum: u32) -> crate::R<u32> {
    if maximum == 0 || !live(cx.s(), id) || cx.s().obj(id).zone.is(ZoneKind::PhasedOut) {
        return Ok(0);
    }
    let obj = cx.s().obj(id);
    let pools: Vec<CounterPool> = CounterKind::ALL
        .into_iter()
        .filter_map(|kind| {
            let count = obj.counters(kind);
            (count > 0).then_some(CounterPool { object: id, kind, count: count as u32 })
        })
        .collect();
    if pools.is_empty() {
        return Ok(0);
    }
    let Answer::Counters(taken) = cx.ask_core(player, RequestKind::RemoveCounters { source, pools, total: maximum, up_to: true, onto: None }, false)? else {
        return Ok(0);
    };
    let mut removed = 0u32;
    for (object, kind, n) in taken {
        let before = cx.s().obj(object).counters(kind);
        remove(cx, object, kind, n as i32);
        removed += (before - cx.s().obj(object).counters(kind)) as u32;
    }
    Ok(removed)
}

/// Pays "remove `total` counters from among [permanents]" (CR 118.3, 122.1; `Game::remove_counters_to_pay`): the counters on
/// `permanents`, of `kind` or of every kind, in their order, asked of `player` as `RequestKind::RemoveCounters`, always, even
/// when the choice is forced. Too few there (some gone since the action was offered) is a cost that can't be paid, and the
/// action is taken back (CR 601.2h, 734.1). The permanents counters came off, each once, in the order chosen.
pub fn remove_to_pay(cx: &mut Cx, player: PlayerId, source: ObjectId, permanents: &[ObjectId], kind: Option<CounterKind>, total: u32) -> crate::R<Vec<ObjectId>> {
    let mut pools: Vec<CounterPool> = Vec::new();
    for &id in permanents {
        if !live(cx.s(), id) || !cx.s().obj(id).zone.is(ZoneKind::Battlefield) {
            continue;
        }
        let obj = cx.s().obj(id);
        pools.extend(CounterKind::ALL.into_iter().filter(|&k| kind.is_none_or(|kind| kind == k)).filter_map(|k| {
            let count = obj.counters(k);
            (count > 0).then_some(CounterPool { object: id, kind: k, count: count as u32 })
        }));
    }
    if pools.iter().map(|p| p.count).sum::<u32>() < total {
        return Err(crate::Stop::Cancel);
    }
    let Answer::Counters(taken) = cx.ask_core(player, RequestKind::RemoveCounters { source, pools, total, up_to: false, onto: None }, true)? else {
        return Err(crate::Stop::Cancel);
    };
    let mut from = Vec::new();
    for (object, kind, n) in taken {
        remove(cx, object, kind, n as i32);
        if n > 0 && !from.contains(&object) {
            from.push(object);
        }
    }
    Ok(from)
}

/// "Remove a counter from a [permanent] you control" as an effect resolves (CR 608.2d, 122.1): `player` chooses one counter, of
/// any kind, on any of `permanents`, and it comes off. Nothing is asked when none of them has one (or they have changed zones,
/// CR 400.7); says whether one came off, for "if you do". Mister Hyde, Monster Within, Sanctuary Warden and Chisei, Heart of Oceans.
pub fn remove_one_from_among(cx: &mut Cx, player: PlayerId, source: ObjectId, permanents: &[ObjectId]) -> crate::R<bool> {
    let mut pools: Vec<CounterPool> = Vec::new();
    for &id in permanents {
        if !live(cx.s(), id) || cx.s().obj(id).zone.is(ZoneKind::PhasedOut) {
            continue;
        }
        let obj = cx.s().obj(id);
        pools.extend(CounterKind::ALL.into_iter().filter_map(|kind| {
            let count = obj.counters(kind);
            (count > 0).then_some(CounterPool { object: id, kind, count: count as u32 })
        }));
    }
    if pools.is_empty() {
        return Ok(false);
    }
    let Answer::Counters(taken) = cx.ask_core(player, RequestKind::RemoveCounters { source, pools, total: 1, up_to: false, onto: None }, false)? else {
        return Ok(false);
    };
    let mut removed = false;
    for (object, kind, n) in taken {
        let before = cx.s().obj(object).counters(kind);
        remove(cx, object, kind, n as i32);
        removed |= cx.s().obj(object).counters(kind) < before;
    }
    Ok(removed)
}

/// Chooses a kind of counter already on `object`, removing none (CR 122.1): the only kind it has with no question, or the
/// player's choice among several. For an effect (CR 608.2d; Dathon, His Heart Open), `cost` false: no kind is `None`, and
/// the question can't be cancelled. For a cost that removes "a counter of any kind" from its source (CR 118.3, 601.2b),
/// `cost` true: the question is asked as part of the cost, and the player may back out of it (`Stop::Cancel`).
pub fn choose_kind(cx: &mut Cx, player: PlayerId, source: ObjectId, object: ObjectId, cost: bool) -> crate::R<Option<CounterKind>> {
    let kinds: Vec<CounterKind> = CounterKind::ALL.into_iter().filter(|&kind| cx.s().obj(object).counters(kind) > 0).collect();
    if kinds.len() <= 1 {
        return Ok(kinds.first().copied());
    }
    let ask = RequestKind::ChooseModes {
        source,
        modes: kinds.iter().map(|&kind| Label::Counter(kind)).collect(),
        eligible: (0..kinds.len() as u8).collect(),
        count: 1,
        at_most: 0,
        affordable: Vec::new(),
        additional_cost: cost,
        repeat: false,
        pawprints: Vec::new(),
    };
    match cx.ask_core(player, ask, cost)? {
        Answer::Modes(chosen) => Ok(chosen.first().map(|&index| kinds[index as usize])),
        _ if cost => Err(crate::Stop::Cancel),
        _ => Ok(None),
    }
}

/// What a permanent enters with because of what it is (CR 614.1c), counters it enters with like any other (CR 122.6),
/// put on by its controller (CR 122.6a): a planeswalker its printed loyalty (CR 306.5b), a battle its printed defense
/// (CR 310.4b), a Saga a lore counter (CR 715.3a) - or, with read ahead, the number its controller chose as it entered
/// (`read_ahead`, CR 702.155b, 715.3b). One of the replacement effects that modify how it enters, ordered with the others (CR
/// 616.1, `ops::intrinsic_counters`, `replace::Origin::Intrinsic`), and applied before the replacements of counters being put
/// apply to all it enters with (`entering`). `def` is the definition it enters with, and `stated` the loyalty a copy effect's
/// exception gives it (CR 707.9b: "has starting loyalty X").
///
/// Each is an intrinsic ability of what the permanent is on the battlefield, never of its card: `would` is it as it would
/// exist there (CR 614.12), or `None` where nothing could make it other than what its definition prints. One that would be no
/// planeswalker, battle or Saga (the Grist and the Saga creature Supper for Spiders returns as Food artifacts) gets none, and
/// neither does one that would have lost its abilities, as it has no such ability to apply: all of them (CR 613.1f: a Saga
/// creature under Dress Down), or those a land loses as an effect sets its land types (CR 305.7), which take the intrinsic
/// ones too: "Urza's Saga will now enter with zero lore counters instead of one while Blood Moon is on the battlefield"
/// (Wizards' Secrets of Strixhaven Update Bulletin, on the rule that is now CR 715.3a).
pub(crate) fn intrinsic(def: &CardDef, stated: Option<i32>, would: Option<&Chars>, read_ahead: Option<u8>) -> [i32; CounterKind::COUNT] {
    let mut counts = [0; CounterKind::COUNT];
    if would.is_some_and(|c| c.lost_all || c.text_lost) {
        return counts;
    }
    let (types, subtypes) = would.map_or((def.types, def.subtypes), |c| (c.types, c.subtypes));
    if types.has(CardType::Planeswalker)
        && let Some(loyalty) = stated.or(def.loyalty)
    {
        counts[CounterKind::Loyalty as usize] = loyalty;
    }
    if types.has(CardType::Battle)
        && let Some(defense) = def.defense
    {
        counts[CounterKind::Defense as usize] = defense;
    }
    if subtypes.has(Subtype::Saga) {
        // One with read ahead has the number chosen in place of the one lore counter (CR 715.3a-b).
        counts[CounterKind::Lore as usize] = i32::from(read_ahead.unwrap_or(1));
    }
    counts
}

/// Whether a permanent that enters as `def` could have one of the abilities `intrinsic` applies: it prints a loyalty, a
/// defense or the Saga type, which nothing gives a card that has none. What nearly every entry stops at.
pub(crate) fn intrinsic_possible(def: &CardDef) -> bool {
    def.loyalty.is_some() || def.defense.is_some() || def.subtypes.has(Subtype::Saga)
}

/// The counters a permanent will enter with (CR 122.6, 614.1c), once the replacement effects of counters being put have
/// applied to them (CR 614.1a), the permanent judged as it would exist on the battlefield (the caller's `judged_entering`):
/// `by` puts them, its controller unless the effect giving them names another player (CR 122.6a). Placed by
/// `place_arrived` once it is there.
pub fn entering(cx: &mut Cx, id: ObjectId, controller: PlayerId, by: PlayerId, counts: [i32; CounterKind::COUNT]) -> [i32; CounterKind::COUNT] {
    replace::counters(cx, id, controller, by, true, true, counts)
}

/// Puts the counters an object arrives with on it as it arrives, before anything sees it (CR 614.1c: a permanent enters
/// with them), and announces them as counters `by` put on it (CR 122.6) into `events`, which the caller records after
/// the move's own event: a Saga's lore counter too, so its first chapter triggers (CR 715.3a, 715.2b), and all of them, so
/// "when the Nth ... counter is put" sees each it entered with. For a permanent, those `entering` worked out; for a card
/// arriving elsewhere, those a replacement effect gave it (Dauthi Voidwalker's void counter, CR 614.1a), which no
/// replacement of counters put on a permanent sees.
pub fn place_arrived(cx: &mut Cx, id: ObjectId, counts: [i32; CounterKind::COUNT], by: PlayerId, events: &mut Vec<Event>) {
    if counts.iter().all(|&n| n <= 0) {
        return;
    }
    let counts = counts.map(|n| n.max(0));
    cx.st().update_obj(id, |o| o.put_path_add(&counts));
    for kind in CounterKind::ALL {
        let amount = counts[kind as usize];
        if amount > 0 {
            let total = cx.s().obj(id).counters(kind);
            let types = if cx.s().obj(id).zone.is(ZoneKind::Battlefield) { cx.chars(id).types } else { TypeSet::default() };
            events.push(Event::CountersPut { object: id, kind, amount, total, by, types });
        }
    }
}

/// The permanent as it would exist on the battlefield with the counters it would enter with (CR 614.12): not counters
/// put, but a moment's hypothesis that `ops::as_it_would_exist` takes back (its journal mark) before anything happens.
pub(crate) fn hypothetical(o: &mut Obj, counts: &[i32; CounterKind::COUNT]) {
    o.clear_counters();
    o.put_path_add(&counts);
}

/// Counters of a player's kinds (CR 122.1): poison, energy, experience, rad (CR 122.1i).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerCounts {
    pub poison: u32,
    pub energy: u32,
    pub experience: u32,
    pub rad: u32,
}

/// Counters given to a player as one result (CR 122.6): all one player gives them in one event (`Batch::push_player`), the
/// poison counters of several sources' damage among them (CR 120.3b, 120.3g).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlayerPlacement {
    pub player: PlayerId,
    pub counts: PlayerCounts,
    pub by: PlayerId,
}

/// Counters put on `player` by `by` (CR 122.6): an event replacement effects can change (CR 614.1a). A player who can't
/// get counters of a kind gets none (CR 101.2: Melira, Sylvok Outcast; Solemnity), and no replacement effect of the event
/// that doesn't happen applies.
pub fn put_on_player(cx: &mut Cx, player: PlayerId, counts: PlayerCounts, by: PlayerId) {
    put_mixed_together(cx, &[], &[PlayerPlacement { player, counts, by }], How::Effect);
}

/// Counters put on several players at once by `by` (CR 122.6, 101.4): one simultaneous placement, as `put_on_player`'s for
/// each, the players' replacement effects scheduled as counters put together are (CR 616.1), announced as one batch.
pub fn put_on_players(cx: &mut Cx, players: impl IntoIterator<Item = (PlayerId, PlayerCounts)>, by: PlayerId) {
    let placements: Vec<PlayerPlacement> = players.into_iter().map(|(player, counts)| PlayerPlacement { player, counts, by }).collect();
    put_mixed_together(cx, &[], &placements, How::Effect);
}

/// Prepare, but do not give, one source's player counters (CR 120.4c, 614.6). Damage schedules this alongside every
/// other result for the affected player, never while its damage replacements are still being applied.
pub(crate) fn prepare_player(cx: &mut Cx, placement: &mut PlayerPlacement) {
    retain_players_allowed(cx, std::slice::from_mut(placement));
    if placement.counts != PlayerCounts::default() {
        placement.counts = replace::player_counters(cx, placement.player, placement.by, placement.counts);
    }
}

/// A later replacement may remove a recipient or change a prohibition (CR 800.4a, 101.2). Check all players before
/// applying any original result, as for permanent counters and life changes.
pub(crate) fn retain_players_allowed(cx: &Cx, placements: &mut [PlayerPlacement]) {
    for placement in placements {
        let player = placement.player;
        if !cx.s().in_game(player) {
            placement.counts = PlayerCounts::default();
            continue;
        }
        let banned = |n: u32, kind| n > 0 && crate::static_rules::player_counters_banned(cx, cx.cards(), player, kind);
        let counts = &mut placement.counts;
        if banned(counts.poison, PlayerCounter::Poison) {
            counts.poison = 0;
        }
        if banned(counts.energy, PlayerCounter::Energy) {
            counts.energy = 0;
        }
        if banned(counts.experience, PlayerCounter::Experience) {
            counts.experience = 0;
        }
        if banned(counts.rad, PlayerCounter::Rad) {
            counts.rad = 0;
        }
    }
}

/// Apply prepared player placements through the same put path used by `put_on_player`, and return what was put for the
/// caller to announce with the rest of its instruction (CR 122.1, 603.2c): for each placement, one
/// `Event::PlayerCountersPut` of each kind it put, as many as the replacements left and the player who gave them
/// (CR 608.2c, 701.34a, 120.3b), as `place_prepared` announces a permanent's. A kind none of which was put records nothing.
pub(crate) fn place_players_prepared(cx: &mut Cx, placements: &[PlayerPlacement]) -> Vec<Event> {
    let mut events = Vec::new();
    for placement in placements {
        let PlayerCounts { poison, energy, experience, rad } = placement.counts;
        if placement.counts == PlayerCounts::default() {
            continue;
        }
        let player = placement.player;
        cx.st().update_player(player, |p| p.put_path_add(poison, energy, experience, rad));
        let p = cx.s().player(player);
        for (kind, amount, total) in [
            (PlayerCounter::Poison, poison, p.poison()),
            (PlayerCounter::Energy, energy, p.energy()),
            (PlayerCounter::Experience, experience, p.experience()),
            (PlayerCounter::Rad, rad, p.rad()),
        ] {
            if amount > 0 {
                events.push(Event::PlayerCountersPut { player, kind, amount, total, by: placement.by });
            }
        }
    }
    events
}

/// How many counters of `kind` `player` has (CR 122.1).
pub fn player_has(player: &cantrip_state::Player, kind: PlayerCounter) -> u32 {
    match kind {
        PlayerCounter::Poison => player.poison(),
        PlayerCounter::Energy => player.energy(),
        PlayerCounter::Experience => player.experience(),
        PlayerCounter::Rad => player.rad(),
    }
}

/// `player` removes `amount` counters of `kind` from themselves, or loses them (CR 122.1): as many as they have, if fewer.
/// How many came off. Losing counters is not getting them: no replacement of counters being put applies, nothing stops it,
/// and no event records it (`Event::PlayerCountersPut`'s note) - no printed card asks about it.
pub fn remove_from_player(cx: &mut Cx, player: PlayerId, kind: PlayerCounter, amount: u32) -> u32 {
    let off = amount.min(player_has(cx.s().player(player), kind));
    if off == 0 {
        return 0;
    }
    let one = |k: PlayerCounter| if k == kind { off } else { 0 };
    let (poison, energy, experience, rad) = (one(PlayerCounter::Poison), one(PlayerCounter::Energy), one(PlayerCounter::Experience), one(PlayerCounter::Rad));
    cx.st().update_player(player, |p| p.take_off(poison, energy, experience, rad));
    off
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Game, Setup};

    const YOU: PlayerId = PlayerId(0);
    const THEM: PlayerId = PlayerId(1);

    static BEAR: CardDef = CardDef {
        name: "Counter Phasing Test Bear", types: TypeSet::of(&[CardType::Creature]),
        power: Some(2), toughness: Some(2), ..CardDef::BLANK
    };

    fn applies(_: &dyn Query, _: &Asker, proposal: &Proposal) -> bool {
        matches!(proposal, Proposal::Counters(c) if c.effect && c.putter == THEM)
    }

    fn twice(_: &dyn Query, _: &Asker, proposal: &mut Proposal) {
        if let Proposal::Counters(c) = proposal {
            for n in &mut c.counts { *n *= 2; }
        }
    }

    static DOUBLER: CardDef = CardDef {
        name: "Counter Phasing Test Doubler", types: TypeSet::of(&[CardType::Enchantment]),
        replacements: &[replacement(ReplacementKind::Counters, applies, twice, "double counters put by the other player")],
        ..CardDef::BLANK
    };

    fn cx(g: &mut Game) -> Cx<'_> {
        Cx { g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
    }

    #[test]
    fn phased_out_placement_does_nothing_but_existing_counters_and_other_zones_survive() {
        let table = Box::leak(Box::new(CardTable::new([&BEAR, &DOUBLER])));
        let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
        let object = |game: &mut Game, card: &'static CardDef, zone: Zone| {
            let id = game.state.push_obj(Obj::new(table.id_of(card), YOU, zone));
            game.state.zone_push(zone, id);
            id
        };
        let bear = object(&mut game, &BEAR, Zone::BATTLEFIELD);
        object(&mut game, &DOUBLER, Zone::BATTLEFIELD);
        let cards = [Zone::hand(YOU), Zone::graveyard(YOU), Zone::exile(YOU)].map(|z| object(&mut game, &BEAR, z));
        let mut context = cx(&mut game);
        put_all(&mut context, bear, {
            let mut c = [0; CounterKind::COUNT]; c[CounterKind::PlusOne as usize] = 1; c[CounterKind::Shield as usize] = 1; c
        }, THEM, How::Effect);
        assert_eq!(context.s().obj(bear).counters(CounterKind::PlusOne), 2);
        assert_eq!(context.s().obj(bear).counters(CounterKind::Shield), 2);
        crate::phasing::phase_out(&mut context, &[bear], None, false);
        let events = context.g.log.len();
        for how in [How::Effect, How::Cost, How::TurnBased] {
            put(&mut context, bear, CounterKind::PlusOne, 3, THEM, how);
        }
        remove(&mut context, bear, CounterKind::PlusOne, 1);
        assert_eq!(remove_up_to(&mut context, YOU, bear, bear, 3), Ok(0));
        assert_eq!(context.g.log.len(), events, "a nonexistent placement emitted an event");
        assert_eq!(context.s().obj(bear).counters(CounterKind::PlusOne), 2);
        assert_eq!(context.s().obj(bear).counters(CounterKind::Shield), 2);
        for card in cards {
            put(&mut context, card, CounterKind::PlusOne, 3, THEM, How::Effect);
            assert_eq!(context.s().obj(card).counters(CounterKind::PlusOne), 3, "card in another zone was rejected or doubled");
        }
        crate::phasing::untap_step(&mut context, YOU);
        put(&mut context, bear, CounterKind::PlusOne, 1, THEM, How::Effect);
        assert_eq!(context.s().obj(bear).counters(CounterKind::PlusOne), 4);
        assert!(matches!(context.g.log.last().unwrap().event, Event::CountersPut { object, amount: 2, total: 4, by: THEM, .. } if object == bear));
    }

    fn no_minus_one_counters(_: &dyn Query, _: &Asker, _: ObjectId, _: PlayerId, kind: CounterKind) -> bool {
        kind == CounterKind::MinusOne
    }

    static NO_MINUS: CardDef = CardDef {
        name: "Counter Move Test Ban", types: TypeSet::of(&[CardType::Enchantment]),
        counter_bans: &[no_minus_one_counters],
        ..CardDef::BLANK
    };

    fn effect_counters(_: &dyn Query, _: &Asker, proposal: &Proposal) -> bool {
        matches!(proposal, Proposal::Counters(c) if c.effect)
    }

    fn one_more_charge(_: &dyn Query, _: &Asker, proposal: &mut Proposal) {
        if let Proposal::Counters(c) = proposal {
            c.counts[CounterKind::Charge as usize] += 1;
        }
    }

    static ONE_MORE: CardDef = CardDef {
        name: "Counter Move Test One More", types: TypeSet::of(&[CardType::Enchantment]),
        replacements: &[replacement(ReplacementKind::Counters, effect_counters, one_more_charge, "one more charge counter on each placement")],
        ..CardDef::BLANK
    };

    /// CR 122.5: a counter moves only if it can come off the first object and go onto a second, other one that is still in
    /// play: the same object, a first with none, a phased-out second, and one that can't be put on by Solemnity-like rules
    /// move nothing; an ordinary move takes them off and puts them on, up to what is there. Moving several kinds judges each
    /// kind alone - one the second can't have stays, the rest move - and puts what moved as one placement, which a
    /// replacement of counters being put applies to once, each kind taken off its own removal.
    #[test]
    fn counters_move_only_when_both_halves_are_possible() {
        let table = Box::leak(Box::new(CardTable::new([&BEAR, &NO_MINUS, &ONE_MORE])));
        let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
        let bear = |game: &mut Game| {
            let id = game.state.push_obj(Obj::new(table.id_of(&BEAR), YOU, Zone::BATTLEFIELD));
            game.state.zone_push(Zone::BATTLEFIELD, id);
            id
        };
        let (a, b, c) = (bear(&mut game), bear(&mut game), bear(&mut game));
        let mut context = cx(&mut game);
        context.doer = Some(YOU);
        put(&mut context, a, CounterKind::PlusOne, 3, YOU, How::Effect);
        assert_eq!(mv(&mut context, a, a, CounterKind::PlusOne, 2), 0, "onto itself");
        assert_eq!(mv(&mut context, b, a, CounterKind::PlusOne, 2), 0, "none to move");
        assert_eq!(mv(&mut context, a, b, CounterKind::PlusOne, 0), 0, "none asked");
        crate::phasing::phase_out(&mut context, &[c], None, false);
        assert_eq!(mv(&mut context, a, c, CounterKind::PlusOne, 2), 0, "onto a phased-out permanent");
        assert_eq!(context.s().obj(a).counters(CounterKind::PlusOne), 3);
        assert_eq!(mv(&mut context, a, b, CounterKind::PlusOne, 5), 3, "as many as it has");
        assert_eq!(context.s().obj(a).counters(CounterKind::PlusOne), 0);
        assert_eq!(context.s().obj(b).counters(CounterKind::PlusOne), 3);

        let mut counts = [0; CounterKind::COUNT];
        counts[CounterKind::PlusOne as usize] = 2;
        counts[CounterKind::MinusOne as usize] = 1;
        counts[CounterKind::Charge as usize] = 1;
        put_all(&mut context, a, counts, YOU, How::Effect);
        let ban = context.g.state.push_obj(Obj::new(table.id_of(&NO_MINUS), YOU, Zone::BATTLEFIELD));
        context.g.state.zone_push(Zone::BATTLEFIELD, ban);
        assert_eq!(mv(&mut context, a, b, CounterKind::MinusOne, 1), 0, "a kind the second can't have");
        assert_eq!(move_all(&mut context, a, a), 0, "all onto itself");
        assert_eq!(move_all(&mut context, a, c), 0, "all onto a phased-out permanent");
        assert_eq!(context.s().obj(a).counter_array(), counts);
        let more = context.g.state.push_obj(Obj::new(table.id_of(&ONE_MORE), YOU, Zone::BATTLEFIELD));
        context.g.state.zone_push(Zone::BATTLEFIELD, more);
        let events = context.g.log.len();
        assert_eq!(move_all(&mut context, a, b), 3, "every kind but the banned one");
        assert_eq!(context.s().obj(a).counters(CounterKind::MinusOne), 1, "the banned kind stays");
        assert_eq!(context.s().obj(a).counters(CounterKind::PlusOne), 0);
        assert_eq!(context.s().obj(a).counters(CounterKind::Charge), 0);
        assert_eq!(context.s().obj(b).counters(CounterKind::MinusOne), 0);
        assert_eq!(context.s().obj(b).counters(CounterKind::PlusOne), 5);
        assert_eq!(context.s().obj(b).counters(CounterKind::Charge), 2, "one placement, replaced once");
        let removed = context.g.log[events..].iter().filter(|r| matches!(r.event, Event::CountersRemoved { object, .. } if object == a)).count();
        assert_eq!(removed, 2, "each kind taken off is its own removal");
    }

    /// CR 122.5, 614.1a, 603.2c: counters moved by one instruction (`move_among`). Each move is judged alone, against the state
    /// before any counter moves: onto the same object, from or onto an object that has left its zone (CR 400.7), or a kind
    /// the recipient can't have, that move's counters stay where they are and nothing is removed for it, while the other
    /// moves go ahead; moves drawing on one source's counters of one kind share what it has, in the order given. What comes
    /// off a source is one removal of each kind however many objects it goes to, what goes onto an object is one placement
    /// however many objects it came from (a replacement that adds one to each placement adds one), and every counter comes
    /// off before any goes on.
    #[test]
    fn counters_moved_by_one_instruction_are_one_removal_from_each_source_and_one_placement_on_each_recipient() {
        let table = Box::leak(Box::new(CardTable::new([&BEAR, &NO_MINUS, &ONE_MORE])));
        let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
        let bear = |game: &mut Game| {
            let id = game.state.push_obj(Obj::new(table.id_of(&BEAR), YOU, Zone::BATTLEFIELD));
            game.state.zone_push(Zone::BATTLEFIELD, id);
            id
        };
        let (a, b, c, d) = (bear(&mut game), bear(&mut game), bear(&mut game), bear(&mut game));
        let (left, came_back, returned) = (bear(&mut game), bear(&mut game), bear(&mut game));
        let mut context = cx(&mut game);
        context.doer = Some(YOU);
        let plus = CounterKind::PlusOne;
        put(&mut context, a, plus, 4, YOU, How::Effect);
        put(&mut context, a, CounterKind::MinusOne, 1, YOU, How::Effect);
        put(&mut context, d, plus, 2, YOU, How::Effect);
        put(&mut context, came_back, plus, 2, YOU, How::Effect);
        // `left` and `came_back` have changed zones: what they became is another object (CR 400.7).
        context.g.state.update_obj(left, |o| o.became = Some(returned));
        context.g.state.update_obj(came_back, |o| o.became = Some(returned));
        let ban = context.g.state.push_obj(Obj::new(table.id_of(&NO_MINUS), YOU, Zone::BATTLEFIELD));
        context.g.state.zone_push(Zone::BATTLEFIELD, ban);
        let more = context.g.state.push_obj(Obj::new(table.id_of(&ONE_MORE), YOU, Zone::BATTLEFIELD));
        context.g.state.zone_push(Zone::BATTLEFIELD, more);

        let events = context.g.log.len();
        assert_eq!(move_among(&mut context, &[(a, a, plus, 2)]), 0, "onto itself");
        assert_eq!(move_among(&mut context, &[(a, left, plus, 2)]), 0, "onto an object that has left");
        assert_eq!(move_among(&mut context, &[(came_back, b, plus, 1)]), 0, "from an object that has left");
        assert_eq!(move_among(&mut context, &[(a, b, CounterKind::MinusOne, 1)]), 0, "a kind the second can't have");
        assert_eq!(move_among(&mut context, &[(b, c, plus, 1)]), 0, "none to move");
        assert_eq!(context.g.log.len(), events, "a move that can't happen removes and puts nothing");
        assert_eq!(context.s().obj(a).counters(plus), 4);
        assert_eq!(context.s().obj(a).counters(CounterKind::MinusOne), 1);
        assert_eq!(context.s().obj(came_back).counters(plus), 2);

        // One source onto several and several onto one, in one instruction, beside moves that can't happen.
        let moves = [
            (a, b, plus, 1),
            (a, a, plus, 1),
            (a, c, plus, 2),
            (a, left, plus, 1),
            (a, b, CounterKind::MinusOne, 1),
            (a, c, plus, 5),
            (d, c, plus, 2),
        ];
        assert_eq!(move_among(&mut context, &moves), 6, "all but what can't move, a's four shared in order");
        assert_eq!(context.s().obj(a).counters(plus), 0);
        assert_eq!(context.s().obj(a).counters(CounterKind::MinusOne), 1, "the banned share stays");
        assert_eq!(context.s().obj(d).counters(plus), 0);
        assert_eq!(context.s().obj(b).counters(plus), 1);
        assert_eq!(context.s().obj(c).counters(plus), 5, "two of a's, then the one a had left, and d's two");
        assert_eq!(context.s().obj(b).counters(CounterKind::Charge), 1, "one placement on b");
        assert_eq!(context.s().obj(c).counters(CounterKind::Charge), 1, "one placement on c, from two sources");
        let happened: Vec<Event> = context.g.log[events..].iter().map(|r| r.event).collect();
        let removed: Vec<(ObjectId, CounterKind, i32)> = happened
            .iter()
            .filter_map(|e| match *e { Event::CountersRemoved { object, kind, amount, .. } => Some((object, kind, amount)), _ => None })
            .collect();
        assert_eq!(removed, vec![(a, plus, 4), (d, plus, 2)], "one removal from each source of each kind");
        let first_put = happened.iter().position(|e| matches!(e, Event::CountersPut { .. })).unwrap();
        assert!(happened[first_put..].iter().all(|e| matches!(e, Event::CountersPut { by: YOU, .. })), "every counter off before any goes on");
        assert_eq!(happened[first_put..].len(), 4, "b's and c's +1/+1 and charge counters");
    }

    fn phase_recipient(g: &mut dyn cantrip_api::Game, _: &Asker, parts: &[Replaced]) -> Vec<Together> {
        if let [Replaced { after: Proposal::Counters(c), .. }] = parts { g.phase_out(&[c.object]); }
        Vec::new()
    }

    static PHASER: CardDef = CardDef {
        name: "Counter Phasing Test Continuation", types: TypeSet::of(&[CardType::Enchantment]),
        replacements: &[ReplacementDef {
            then: Some(phase_recipient),
            ..replacement(ReplacementKind::Counters, applies, twice, "double counters and phase out recipient")
        }],
        ..CardDef::BLANK
    };

    #[test]
    fn replacement_continuation_phasing_out_recipient_prevents_the_remaining_placement() {
        let table = Box::leak(Box::new(CardTable::new([&BEAR, &PHASER])));
        let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
        let bear = game.state.push_obj(Obj::new(table.id_of(&BEAR), YOU, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, bear);
        let phaser = game.state.push_obj(Obj::new(table.id_of(&PHASER), YOU, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, phaser);
        put(&mut cx(&mut game), bear, CounterKind::PlusOne, 2, THEM, How::Effect);
        assert!(game.state.obj(bear).zone.is(ZoneKind::PhasedOut));
        assert_eq!(game.state.obj(bear).counters(CounterKind::PlusOne), 0);
        assert!(!game.log.iter().any(|r| matches!(r.event, Event::CountersPut { .. })));
    }

    /// The counter storage's adder is called from the put path alone: any other caller would put counters with no
    /// player putting them and no replacement applied (CR 122.6a, 614.1a). The privacy of the storage stops every other
    /// write; this stops a second caller of the one adder, which the compiler cannot, as it is in another crate.
    #[test]
    fn only_the_put_path_puts_counters() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut offenders = Vec::new();
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text = std::fs::read_to_string(&path).unwrap();
                    let normal = path.to_string_lossy().replace('\\', "/");
                    let allowed = normal.ends_with("cantrip-rules/src/counters.rs") || normal.ends_with("cantrip-state/src/object.rs");
                    if !allowed && text.contains(concat!("put_path", "_add")) {
                        offenders.push(normal);
                    }
                }
            }
        }
        assert!(offenders.is_empty(), "counters put outside the put path (crates/cantrip-rules/src/counters.rs): {offenders:?}");
    }
}
