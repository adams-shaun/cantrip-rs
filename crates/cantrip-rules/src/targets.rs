//! Targets (CR 115, 601.2c): the candidates for a slot, whether the slots and modes can be filled, and choosing them.

use cantrip_api::*;

use crate::{Cx, R, Stop};
use crate::cast::payable::{ANNOUNCEMENT_BUDGET, Found, some_announcement};
use crate::resolve::announced_x;

/// The candidates for one target slot (CR 601.2c), in a stable order: players in turn order, then objects on the
/// battlefield, the stack and in graveyards.
/// No X has been announced (`Query::announced_x`): what some announcement could target.
pub fn target_candidates(cx: &Cx, asker: &Asker, spec: &TargetSpec) -> Vec<Target> {
    target_candidates_given(cx, asker, spec, &[], Target::None, None, None)
}

/// The candidates for a slot of a spell as if its gift were promised (`Query::gift_assumed`), without promising it.
fn target_candidates_if_promised(cx: &Cx, asker: &Asker, spec: &TargetSpec) -> Vec<Target> {
    candidates(cx, asker, spec, &[], Target::None, [u32::MAX; 2], None, None, true, None)
}

/// The candidates for a slot after the slots before it chose `earlier` (CR 601.2c); `slot_player` is the opponent the slot
/// is for when it is one of a `TargetSpec::EACH_OPPONENT`, or the opponent who chooses a slot of an opponent's choice
/// (`StackItem::opponent_choosing`); `x` the X announced for the spell or ability they are for
/// (`resolve::announced_x`), none before it is.
pub fn target_candidates_given(
    cx: &Cx,
    asker: &Asker,
    spec: &TargetSpec,
    earlier: &[Target],
    subject: Target,
    slot_player: Option<PlayerId>,
    x: Option<u32>,
) -> Vec<Target> {
    candidates(cx, asker, spec, earlier, subject, [u32::MAX; 2], slot_player, x, false, None)
}

/// `target_candidates_given` with no X announced, judged by `text` (`resolve::Given::text`): a triggered ability's slots as it
/// is put on the stack with the words of the text that made it (`PendingTrigger::words`).
pub fn target_candidates_with_text(
    cx: &Cx,
    asker: &Asker,
    spec: &TargetSpec,
    earlier: &[Target],
    subject: Target,
    data: [u32; 2],
    slot_player: Option<PlayerId>,
    text: Option<(ObjectId, Words)>,
) -> Vec<Target> {
    candidates(cx, asker, spec, earlier, subject, data, slot_player, None, false, text)
}

/// The candidates for target `slot_player`'s slot of `item`, a spell or ability on the stack, after the slots before it chose
/// `earlier`, as its targets are changed or chosen anew (CR 115.7, 707.10c): judged by its own text - an ability's as it was
/// put on the stack (`resolve::item_text`, CR 113.7a) - with what it triggered on and the X it was announced with.
pub fn item_target_candidates(cx: &Cx, asker: &Asker, spec: &TargetSpec, earlier: &[Target], item: &StackItem, slot_player: Option<PlayerId>) -> Vec<Target> {
    candidates(cx, asker, spec, earlier, item.subject, item.data, slot_player, crate::resolve::announced_x(item), false, crate::resolve::item_text(item))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn candidates(
    q: &dyn Query,
    asker: &Asker,
    spec: &TargetSpec,
    earlier: &[Target],
    subject: Target,
    data: [u32; 2],
    slot_player: Option<PlayerId>,
    x: Option<u32>,
    gift: bool,
    text: Option<(ObjectId, Words)>,
) -> Vec<Target> {
    let mut out = Vec::new();
    each_candidate(q, asker, spec, earlier, subject, data, slot_player, x, gift, text, &mut |t| {
        out.push(t);
        true
    });
    out
}

/// Whether `spec` has at least `n` legal targets now, before X is announced (`target_candidates`): the candidates are looked
/// at only until the `n`th, as an offer asks only that a legal announcement exists (CR 601.2c).
fn has_candidates(cx: &Cx, asker: &Asker, spec: &TargetSpec, n: usize) -> bool {
    if n == 0 {
        return true;
    }
    let mut found = 0;
    !each_candidate(cx, asker, spec, &[], Target::None, [u32::MAX; 2], None, None, false, None, &mut |_| {
        found += 1;
        found < n
    })
}

/// Each distinct legal target of `spec` (`candidates`), in order, to `visit`, until it returns false: false when it stopped.
#[allow(clippy::too_many_arguments)]
fn each_candidate(
    q: &dyn Query,
    asker: &Asker,
    spec: &TargetSpec,
    earlier: &[Target],
    subject: Target,
    data: [u32; 2],
    slot_player: Option<PlayerId>,
    x: Option<u32>,
    gift: bool,
    text: Option<(ObjectId, Words)>,
    visit: &mut dyn FnMut(Target) -> bool,
) -> bool {
    // A slot of an opponent's choice before the opponent is decided (whether it has a legal choice at all): what any of
    // them could choose, each asked as the slot's opponent (CR 601.7a, 602.3a; `StackItem::opponent_choosing`).
    if spec.opponent_chooses && slot_player.is_none() {
        let opponents: Vec<PlayerId> = q.state().opponents(asker.controller).collect();
        let mut seen: Vec<Target> = Vec::new();
        for p in opponents {
            let going = each_candidate(q, asker, spec, earlier, subject, data, Some(p), x, gift, text, &mut |t| {
                if seen.contains(&t) {
                    return true;
                }
                seen.push(t);
                visit(t)
            });
            if !going {
                return false;
            }
        }
        return true;
    }
    let s = q.state();
    let cx = &crate::resolve::Given { q, earlier, subject, slot_player, gift, x, data, text, chosen: None };
    for p in s.seats() {
        let t = Target::Player(p);
        if (spec.filter)(cx, asker, t) && cx.can_target(asker, t) && !visit(t) {
            return false;
        }
    }
    let mut zones = vec![Zone::BATTLEFIELD, Zone::STACK];
    zones.extend(s.seats().map(Zone::graveyard));
    // Cards in exile are objects a spell or ability may target (CR 115.1, 400.2): "target exiled card with warp" (Blade of
    // the Swarm), "target face-up exiled card" (Pull from Eternity). A filter names the zone it reaches into.
    zones.extend(s.seats().map(Zone::exile));
    for zone in zones {
        for &id in s.zone(zone) {
            // A spell cannot target itself (CR 115.5); an ability may target its own source.
            if id == asker.source && zone.is(ZoneKind::Stack) {
                continue;
            }
            let t = Target::Object(id);
            if (spec.filter)(cx, asker, t) && cx.can_target(asker, t) && !visit(t) {
                return false;
            }
        }
    }
    // Abilities on the stack (CR 115.1), oldest first.
    for item in s.stack.iter().filter(|i| i.kind != StackKind::Spell) {
        let t = Target::Ability(item.serial);
        if (spec.filter)(cx, asker, t) && cx.can_target(asker, t) && !visit(t) {
            return false;
        }
    }
    true
}

/// Whether the targets are announced with the action (a single slot for one target), rather than asked slot by
/// slot once the spell or ability has begun to be put on the stack, as the C# engine does for anything else. A slot an
/// opponent chooses the targets of (CR 601.7, 602.3) is asked of them then.
pub fn targets_with_action(specs: &[TargetSpec]) -> bool {
    specs.len() == 1 && specs[0].max == 1 && !specs[0].opponent_chooses
}

/// Whether an activated ability's targets are announced with the action: one slot of one target, unless they wait for X
/// (`ActivatedDef::late_targets`, CR 601.2b-c by way of 602.2b) or are announced with their shares of a total
/// (`ActivatedDef::divide`, CR 601.2d).
pub(crate) fn targets_with_activation(def: &ActivatedDef) -> bool {
    !def.late_targets && def.divide.is_none() && targets_with_action(def.targets)
}

/// Whether every required slot has at least its minimum number of legal targets (CR 601.2c): fewer is no legal announcement, so the
/// spell or ability is not offered.
/// A slot whose targets together are judged (`TargetSpec::together`) needs that many the rule allows together, judged before X
/// is announced with its rule's `COUNTED` unread, so as large as any X could make it.
pub(crate) fn slots_satisfiable(cx: &Cx, asker: &Asker, specs: &[TargetSpec]) -> bool {
    if specs.len() > 1 && specs.iter().any(TargetSpec::required) {
        // Glyph of Delusion and Goblin Welder: a later slot may read the earlier choices. Asking each filter with
        // no earlier targets can both hide legal announcements and offer impossible ones. Reuse the ordered search.
        // This is before X: a COUNTED minimum may be zero, and a COUNTED maximum/together bound is not yet limited.
        // The payable-announcement search judges the actual X later. As there, exhausting the budget defers the
        // decision to announcement, rather than hiding a possibly legal action.
        let specs = specs.iter().map(|s| TargetSpec {
            min: if s.min == TargetSpec::COUNTED { 0 } else { s.min },
            ..*s
        }).collect();
        let mut budget = ANNOUNCEMENT_BUDGET;
        return some_announcement(cx, cx, asker, &[], &[specs], (u32::MAX, 0, false),
            &mut budget, &[], &|_, _| (), &mut |_| true) != Found::No;
    }
    specs.iter().all(|spec| {
        if !spec.required() {
            return true;
        }
        if spec.together.is_none() {
            has_candidates(cx, asker, spec, spec.min as usize)
        } else {
            let candidates = target_candidates(cx, asker, spec);
            select::first_targets(cx, spec.together.as_ref(), asker.controller, asker.source, &candidates, spec.min as usize).is_some()
        }
    })
}

/// Fills in an option's targets; false when a required slot has no candidate, so the option is not offered.
pub(crate) fn with_targets(cx: &Cx, asker: &Asker, specs: &[TargetSpec], option: &mut ActionOption) -> bool {
    if !targets_with_action(specs) {
        return slots_satisfiable(cx, asker, specs);
    }
    for spec in specs {
        // A target the rule of the slot's targets together refuses by itself is none (`TargetSpec::together`).
        let candidates = select::targets_allowed(cx, spec.together.as_slice(), asker.controller, asker.source, target_candidates(cx, asker, spec));
        if candidates.is_empty() && spec.required() {
            return false;
        }
        option.targets_required = option.targets_required.saturating_add(spec.max);
        option.targets_optional |= spec.min == 0;
        for c in candidates {
            if !option.target_candidates.contains(&c) {
                option.target_candidates.push(c);
            }
        }
    }
    true
}

/// The modes of `modal` that could be chosen now (CR 700.2a): those every one of whose target slots has a legal
/// target, or is optional.
pub(crate) fn eligible_modes(cx: &Cx, asker: &Asker, modal: &ModalDef) -> Vec<u8> {
    (0..modal.modes.len() as u8)
        .filter(|&i| {
            slots_satisfiable(cx, asker, modal.modes[i as usize].targets)
                && modal.allowed.is_none_or(|allowed| allowed(cx, asker, i))
        })
        .collect()
}

/// Whether enough modes could be chosen for the spell or ability to be announced at all (CR 700.2a).
pub(crate) fn modes_possible(cx: &Cx, asker: &Asker, modal: &ModalDef) -> bool {
    // A modal counted in pawprints may choose none at all (CR 700.2i), so it can always be announced.
    if modal.pawprints > 0 {
        return true;
    }
    // A mode that may be chosen more than once is enough for any number (CR 700.2d).
    eligible_modes(cx, asker, modal).len() >= if modal.repeat { 1 } else { modal.min.max(1) as usize }
}

/// Whether a spell's targets are announced with the action: one slot of one target, on a spell that is not modal and
/// does not choose its target after its kicker or X (CR 601.2b-c), nor how many by its kicker.
pub(crate) fn targets_with_cast(cards: &CardTable, def: &'static CardDef) -> bool {
    let specs = cards.spell_targets_of(def);
    def.modal.is_none() && !def.late_targets && def.gift.is_none() && def.divide.is_none() && targets_with_action(specs) && specs[0].if_paid.is_none()
}

/// Fills in a spell option's targets, or checks that its modes and targets could be announced: a modal spell needs
/// enough modes, one whose target waits on its kicker is offered if a target exists either way.
pub(crate) fn offer_spell(cx: &Cx, asker: &Asker, def: &'static CardDef, option: &mut ActionOption) -> bool {
    if let Some(modal) = def.modal {
        return modes_possible(cx, asker, modal);
    }
    let specs = cx.cards().spell_targets_of(def);
    // A gift is promised before the targets (CR 601.2b-c, 702.174m), so what may be targeted can depend on it: it is
    // offered if every required slot has a target without the gift, or with it.
    if def.late_targets || def.gift.is_some() || def.divide.is_some() {
        let met = |if_promised: bool| {
            specs.iter().all(|spec| {
                !spec.required()
                    || (if if_promised { target_candidates_if_promised(cx, asker, spec) } else { target_candidates(cx, asker, spec) }).len() >= spec.when_promised(if_promised).min as usize
            })
        };
        return def.has_kicker() || met(false) || (def.gift.is_some() && met(true));
    }
    // "If this spell was kicked, instead choose ..." (CR 702.33a, 601.2c): the targets wait for the kicker, and it may be
    // cast if it could be announced either unkicked or, with a kicker to pay, kicked.
    if (def.has_kicker() || def.optional_cost.is_some()) && specs.iter().any(|spec| spec.if_paid.is_some()) {
        return slots_satisfiable(cx, asker, specs) || slots_satisfiable(cx, asker, &specs.iter().map(|spec| spec.when_paid(1)).collect::<Vec<_>>());
    }
    with_targets(cx, asker, specs, option)
}

/// A slot whose targets together are judged (`TargetSpec::together`; CR 601.2c, 603.3d, 115.1), `counted` its count: the
/// candidates less any the rule refuses by itself, which no legal choice could include, and the rule with its numbers read
/// for the question (the core refuses an answer it does not call complete). A slot without one keeps its candidates and
/// asks nothing of them.
pub(crate) fn within_together(q: &dyn Query, asker: &Asker, spec: &TargetSpec, counted: u32, candidates: Vec<Target>) -> (Vec<Target>, Option<Part>) {
    if spec.together.is_none() {
        return (candidates, None);
    }
    let together = spec.together_at(counted);
    let kept = select::targets_allowed(q, together.as_slice(), asker.controller, asker.source, candidates);
    (kept, together)
}

/// Whether a slot judged by `together` has a legal choice of `least` targets among `candidates` (CR 601.2c): as many
/// candidates, and for a rule of its targets together, that many it allows together.
pub(crate) fn enough_together(q: &dyn Query, asker: &Asker, together: &Option<Part>, candidates: &[Target], least: u32) -> bool {
    candidates.len() >= least as usize
        && (together.is_none() || least == 0 || select::first_targets(q, together.as_ref(), asker.controller, asker.source, candidates, least as usize).is_some())
}

/// How many times the optional additional cost of a spell as announced was paid, as `TargetSpec::when_paid` reads it: the
/// times kicked (CR 702.33a), or 1 if its `optional_cost` was paid (bargained, CR 702.166a).
pub(crate) fn optional_cost_paid(item: &StackItem) -> u32 {
    item.kicked.max(u32::from(item.paid > 0))
}

/// Each target slot's targets, asked in slot order (CR 601.2c), each a target of the slot's own (a player may be
/// chosen for two slots). A slot that chose nothing ("up to") keeps its place with `Target::None` among the slots, so
/// every target stays at the index of its slot (CR 601.2c, 115.1), as far as the last one that chose. Each target comes
/// with the index of the spec it was chosen for (`StackItem::spec_of`), so a slot of several targets may stand anywhere.
/// `x` is the X announced for the spell or ability (`resolve::announced_x`), which its filters read. `ability` is the ability
/// being announced, none for the spell `source` (`Asker::targeting`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn choose_slots(cx: &mut Cx, player: PlayerId, source: ObjectId, ability: Option<AbilityInstance>, specs: &[TargetSpec], counted: u32, paid: u32, x: Option<u32>, by: Option<Linked>) -> R<(Vec<Target>, Vec<u8>)> {
    choose_slots_after(cx, player, source, ability, specs, counted, paid, x, by, &[], 0)
}

/// Announce slots after a divided slot, preserving the earlier targets for filters that read them.
#[allow(clippy::too_many_arguments)]
fn choose_slots_after(cx: &mut Cx, player: PlayerId, source: ObjectId, ability: Option<AbilityInstance>, specs: &[TargetSpec], counted: u32, paid: u32, x: Option<u32>, by: Option<Linked>, earlier: &[Target], first_spec: u8) -> R<(Vec<Target>, Vec<u8>)> {
    let spell = ability.is_none();
    let asker = Asker { instance: ability, source, controller: player, by, spell };
    let slots = crate::resolve::expand_specs(cx.s(), player, specs);
    let mut targets = earlier.to_vec();
    let start = targets.len();
    let mut of = vec![0; start];
    for (spec, slot_player, at) in &slots {
        // CR 702.33a, 601.2c: "if this spell was kicked, instead choose ...", the kicker announced by now; CR 702.174a,
        // 601.2c: "if the gift was promised, instead choose ...", the gift announced before the targets (CR 702.174m).
        let spec = &spec.when_paid(paid).when_promised(spell && cx.s().obj(source).gift.is_some());
        let before = targets.len();
        'slot: loop {
            // "Of an opponent's choice" (CR 601.7, 602.3): the opponent who chooses is decided first, and the slot's filter asks
            // about them ("they control", Preacher).
            let slot_player = if spec.opponent_chooses { Some(opponent_choosing(cx, &asker, spec, &targets, counted, x)?) } else { *slot_player };
            let candidates = target_candidates_given(cx, &asker, spec, &targets, Target::None, slot_player, x);
            let (candidates, together) = within_together(cx, &asker, spec, counted, candidates);
            let (least, most) = spec.bounds(counted);
            // Fewer legal targets than the slot's minimum is not a legal announcement (CR 601.2c, 602.2b): given up whole.
            if !enough_together(cx, &asker, &together, &candidates, least) {
                return Err(Stop::Cancel);
            }
            if candidates.is_empty() {
                if spec.required() {
                    return Err(Stop::Cancel);
                }
                break 'slot;
            }
            if most == 0 {
                break 'slot;
            }
            // A player who leaves the game as the slot is asked (CR 104.3a) takes what is theirs with them (CR 800.4a): whether
            // it can still be announced, and who chooses for it, is worked out again without them.
            if cx.concessions_here() {
                cx.still_casting()?;
                continue;
            }
            // No more than there are candidates to choose (CR 601.2c: each target is a different object or player).
            let count = most.min(cantrip_state::count_u32(candidates.len()));
            let ask = RequestKind::ChooseTarget { replacing: None, ability: None, label: spec.label, slot_player,
                source,
                purpose: Purpose::Targets,
                candidates,
                optional: least == 0,
                least: u32::from(least).min(count),
                count,
                // "Any number of targets" (CR 115.1d) is said so, not as "up to" the candidates there are.
                any_number: spec.is_any_number(),
                together,
            };
            // "Of an opponent's choice" (CR 601.7, 602.3): that opponent chooses them, and can't take back the controller's
            // announcement.
            let answer = if let Some(opponent) = slot_player.filter(|_| spec.opponent_chooses) {
                cx.ask_core(opponent, ask, false)?
            } else {
                cx.ask_core(player, ask, true)?
            };
            match answer {
                Answer::Targets(chosen) => targets.extend(chosen),
                _ => return Err(Stop::Cancel),
            }
            break;
        }
        if slots.len() > 1 && spec.max <= 1 && targets.len() == before {
            targets.push(Target::None);
        }
        of.resize(targets.len(), first_spec + at);
    }
    while targets.len() > start && targets.last() == Some(&Target::None) {
        targets.pop();
    }
    of.truncate(targets.len());
    Ok((targets.split_off(start), of.split_off(start)))
}

/// The opponent of the controller who chooses the targets of `spec`, a slot "of an opponent's choice" of the spell or
/// ability being announced (the top of the stack) (CR 601.7, 602.3): the one its controller already decided on for it, the
/// one opponent still in the game, or the one the controller decides on where there are more (CR 601.7a, 602.3a) - among
/// those the slot has a legal choice for, as no other makes a legal announcement (CR 601.2c). Kept with the item
/// (`StackItem::opponent_choosing`), where the slot's filter asks about them as its targets are judged again. One who has left
/// the game since chooses nothing, and another is decided on (CR 800.4g).
fn opponent_choosing(cx: &mut Cx, asker: &Asker, spec: &TargetSpec, earlier: &[Target], counted: u32, x: Option<u32>) -> R<PlayerId> {
    if let Some(chosen) = cx.s().stack.last().ok_or(Stop::Cancel)?.opponent_choosing
        && cx.s().in_game(chosen)
    {
        return Ok(chosen);
    }
    let opponents: Vec<PlayerId> = cx.s().opponents(asker.controller).collect();
    let (least, _) = spec.bounds(counted);
    let able = |cx: &Cx, p: PlayerId| {
        let candidates = target_candidates_given(cx, asker, spec, earlier, Target::None, Some(p), x);
        let (candidates, together) = within_together(cx, asker, spec, counted, candidates);
        enough_together(cx, asker, &together, &candidates, least)
    };
    let candidates: Vec<PlayerId> = if opponents.len() > 1 { opponents.iter().copied().filter(|&p| able(cx, p)).collect() } else { opponents };
    let chosen = match candidates.as_slice() {
        [] => return Err(Stop::Cancel),
        [one] => *one,
        _ => {
            let ask = RequestKind::ChoosePlayer { source: asker.source, candidates: candidates.clone(), verb: "chooses its targets", amount: 0, subject: None };
            match cx.ask_core(asker.controller, ask, true)? {
                Answer::Player(p) if candidates.contains(&p) => p,
                _ => return Err(Stop::Cancel),
            }
        }
    };
    let top = cx.s().stack.len() - 1;
    let mut item = cx.s().stack[top];
    item.opponent_choosing = Some(chosen);
    cx.st().stack_set(top, item);
    Ok(chosen)
}

/// What asking a divided slot came to.
pub(crate) enum Divided {
    /// Nothing to ask or nothing chosen: a total of nothing, or an optional slot with no candidate or no target chosen.
    Skipped,
    /// The targets, and each one's share of the total.
    Chosen(Vec<Target>, Vec<u32>),
    /// A required slot with nothing to aim at (CR 601.2c).
    Impossible,
}

/// The targets of a spell or activated ability being announced (the top of the stack) whose first slot divides a total
/// (CR 601.2c-d, 602.2b): the total read as the division is announced, the slot's targets and their shares in one question,
/// then the slots after it, which keep their own numbers and may reuse a target of the divided slot (CR 115.3). Set on the
/// item, and returned with the slot each target is of.
#[allow(clippy::too_many_arguments)]
pub(crate) fn announce_divided(cx: &mut Cx, player: PlayerId, source: ObjectId, spell: bool, divide: Divide, specs: &[TargetSpec], item: &StackItem, counted: u32, by: Option<Linked>) -> R<(Vec<Target>, Vec<u8>)> {
    let x = announced_x(item);
    let ability = (!spell).then_some(AbilityInstance { ability: item.ability, acquisition: item.instance });
    let total = divide.total_for(&*cx, &Asker { instance: ability, source, controller: player, by, spell }, item.x);
    let mut targets = Vec::new();
    match ask_divided(cx, player, source, ability, &specs[0], total, x, true, by, None)? {
        Divided::Chosen(chosen, shares) => {
            targets = chosen;
            set_item_targets(cx, &targets, &[]);
            set_item_shares(cx, &shares);
        }
        Divided::Skipped => {}
        // A total that needs a target and has none to give it, or none to give one, is not a legal announcement.
        Divided::Impossible => return Err(Stop::Cancel),
    }
    let mut of = vec![0; targets.len()];
    let (later, later_of) = choose_slots_after(cx, player, source, ability, &specs[1..], counted, optional_cost_paid(item), x, by, &targets, 1)?;
    targets.extend(later);
    of.extend(later_of);
    set_item_targets(cx, &targets, &of);
    Ok((targets, of))
}

/// A divided spell's or ability's slots as a total of `total` lets them be announced: the first slot, the divided one, has
/// no more targets than the total can give at least one each (CR 601.2d). A total of nothing has no target to give
/// anything, so a slot that requires one can't be announced with it: none.
pub(crate) fn divided_slots(specs: &[TargetSpec], total: u32) -> Option<Vec<TargetSpec>> {
    let mut slots = specs.to_vec();
    if let Some(first) = slots.first_mut() {
        if total == 0 && first.required() {
            return None;
        }
        first.max = first.max.min(total);
    }
    Some(slots)
}

/// How far the X of a divided total needs to be looked at for its legal announcements: until the total is large enough for
/// every candidate of the divided slot to be given one (CR 601.2d). 0 for a total X doesn't set.
pub(crate) fn divided_x_bound(cx: &Cx, asker: &Asker, divide: Option<Divide>, specs: &[TargetSpec]) -> u32 {
    let Some(divide) = divide.filter(|d| d.reads.is_some() || d.total == TargetSpec::COUNTED) else { return 0 };
    let Some(spec) = specs.first() else { return 0 };
    let there = cantrip_state::count_u32(target_candidates(cx, asker, spec).len());
    (0..=1000u32).find(|&x| divide.total_for(cx, asker, x) >= there).unwrap_or(1000)
}

/// Whether activating an ability that divides a total could be announced (CR 601.2c-d by way of 602.2b): its required slots
/// have targets, and, where the total is read now and not from an X yet to be announced, it has something to give a target
/// its slot requires. An X that comes to too little is taken back as it is announced.
pub(crate) fn divided_activation_possible(cx: &Cx, asker: &Asker, def: &ActivatedDef, divide: Divide) -> bool {
    let announces_x = def.cost.mana.x > 0 || def.cost.loyalty == Some(LOYALTY_MINUS_X) || def.cost.variable.is_some() || !def.cost_choice.is_empty();
    slots_satisfiable(cx, asker, def.targets)
        && (announces_x || !def.targets.first().is_some_and(TargetSpec::required) || divide.total_for(cx, asker, 0) > 0)
}

/// Asks for the targets of a slot that divides a total among them, and each target's share (CR 601.2d), in one
/// question, as the C# engine does: a total of nothing is not asked, and is no legal announcement of a slot that requires
/// a target, each of which must receive at least one; with no candidate an optional slot takes no target. `may_cancel` is
/// for a spell or ability still being announced; `x` is the X announced for it (`resolve::announced_x`); `ability` the
/// ability it is, none for the spell `source` (`Asker::targeting`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn ask_divided(cx: &mut Cx, player: PlayerId, source: ObjectId, ability: Option<AbilityInstance>, spec: &TargetSpec, total: u32, x: Option<u32>, may_cancel: bool, by: Option<Linked>, trigger: Option<(AbilityRef, Words)>) -> R<Divided> {
    if total == 0 {
        return Ok(if spec.required() { Divided::Impossible } else { Divided::Skipped });
    }
    let asker = Asker { instance: ability, source, controller: player, by, spell: ability.is_none() };
    let candidates = target_candidates_given(cx, &asker, spec, &[], Target::None, None, x);
    if candidates.is_empty() {
        return Ok(if spec.min == 0 { Divided::Skipped } else { Divided::Impossible });
    }
    // 0 is no limit but the candidates: a slot counted by X (the total divided is X too) or of any number of targets.
    let max_targets = if spec.max >= TargetSpec::ANY_NUMBER { 0 } else { spec.max };
    let ask = RequestKind::ChooseDividedTargets { source, candidates, total, max_targets, optional: spec.min == 0, trigger };
    match cx.ask_core(player, ask, may_cancel)? {
        Answer::Divided(shares) if shares.is_empty() => Ok(Divided::Skipped),
        Answer::Divided(shares) => Ok(Divided::Chosen(
            shares.iter().map(|s| s.0).collect(),
            shares.iter().map(|s| s.1).collect(),
        )),
        _ => Err(Stop::Cancel),
    }
}

/// Records the shares chosen for the item being announced, the top of the stack.
fn set_item_shares(cx: &mut Cx, shares: &[u32]) {
    let at = cx.s().stack.len() - 1;
    let mut with = cx.s().stack[at];
    cx.st().set_item_shares(&mut with, shares);
    cx.st().stack_set(at, with);
}

/// Records the targets chosen for the item being announced, the top of the stack, each with the spec it was chosen for
/// (`StackItem::spec_of`; none given is the first, a lone slot's).
pub(crate) fn set_item_targets(cx: &mut Cx, targets: &[Target], of: &[u8]) {
    let at = cx.s().stack.len() - 1;
    let mut with = cx.s().stack[at];
    let shares = cx.s().shares(&with).to_vec();
    cx.st().set_item_targets(&mut with, targets, of, &shares);
    cx.st().stack_set(at, with);
}

/// The target slots of the chosen modes, in printed order (CR 700.2c).
pub(crate) fn mode_specs(modal: &ModalDef, mask: u32) -> Vec<TargetSpec> {
    let mut specs = Vec::new();
    for (i, mode) in modal.modes.iter().enumerate() {
        for _ in 0..modal.times(mask, i) {
            specs.extend_from_slice(mode.targets);
        }
    }
    specs
}
