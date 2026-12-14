//! Which of the abilities an effect gives an object are others than it gave it before (CR 607.5): the object lost those and has
//! them again (`cantrip_state::GivenAbility`). Present rules state, like a World's interval (`world`).
use crate::{Cx, layers, live};
use cantrip_api::*;
use cantrip_state::GivenAbility;

/// Something of the game remembers an ability of `text` that `holder` has or had as `name` says (`Acquired`): it was activated,
/// it triggered, or it exiled or chose something. From now on the game tells when `holder` loses it. Nothing for an ability of the
/// object's own text, which is the same one however it is lost (CR 607.1: what links it is being printed on the object).
pub(crate) fn used(cx: &mut Cx, holder: ObjectId, text: CardId, name: Acquired) {
    if name.by == AcquiredBy::Own || holder == ObjectId::NONE || !live(cx.s(), holder) || cx.s().is_given(holder, text, name) || !cx.s().still_gives(name) {
        return;
    }
    let mut given = cx.s().given.clone();
    let of = GivenAbility { holder, text, by: name, ability: None, since: 0, had: false };
    if name.by == AcquiredBy::Copy {
        let had = cx.s().copied_by(holder) == name;
        given.push(GivenAbility { had, since: if had { 0 } else { cx.st().timestamp() }, ..of });
    } else {
        let now = layers::given_now(cx.cards(), cx.s(), &cx.g.log, holder);
        let its = now.into_iter().filter(|&(ability, by)| by == name && cx.cards().linked_card(ability.card) == text);
        given.extend(its.map(|(ability, _)| GivenAbility { ability: Some(ability), had: true, ..of }));
        // What else of the text the effect gives it later, it lost before now or has not had yet: others than these. But what its own
        // ability gives it, phased out, is not told before it phases in, and is as it was (CR 702.26d): `synchronize` tells the rest then.
        let as_it_was = name.source == holder && cx.s().obj(holder).marks.phased.is_some();
        given.push(GivenAbility { since: if as_it_was { 0 } else { cx.st().timestamp() }, ..of });
    }
    cx.st().set_given(given);
}

/// `used`, of the ability `by` names.
pub(crate) fn linked(cx: &mut Cx, by: Linked) {
    used(cx, by.object, by.text, by.acquired);
}

/// A copy effect is about to apply to `id`. The text a card entered with as a copy of something (Clone's) it has only as long as it
/// copies that: "If it stops being a copy of that object and then becomes a copy again later, the link is lost" (Nascent
/// Metamorph's and Crystalline Resonance's rulings of 2020-04-17). What is printed on it, its other face too, and what a token was
/// made as ("the original characteristics of that token", Mirrorweave's ruling) is its own, and covered for a while it is the same.
pub(crate) fn covered(cx: &mut Cx, id: ObjectId) {
    let (s, cards) = (cx.s(), cx.cards());
    let (obj, merge) = (s.obj(id), s.merge_of(id));
    if obj.token || s.copied_by(id) != Acquired::OWN {
        return;
    }
    let part = merge.and_then(|m| m.parts.first());
    let Some(entered) = part.map_or(obj.copy, |p| p.prior) else { return };
    let name = |card: CardId| cards.get(cards.linked_card(card)).name;
    let text = cards.linked_card(entered.card);
    if name(entered.card) == name(merge.map_or(obj.card, |m| m.own_face)) || s.is_given(id, text, Acquired::OWN) {
        return;
    }
    let mut given = s.given.clone();
    given.push(GivenAbility { holder: id, text, by: Acquired::OWN, ability: None, since: 0, had: true });
    cx.st().set_given(given);
}

/// Whether the game asks which activation of `source`'s ability `def` was of which instance of it, or links anything to it: not of a
/// plain mana ability (Chromatic Lantern's, Cryptolith Rite's), which is not kept, but of one Locus of Enlightenment limits.
pub(crate) fn remembered(cx: &Cx, source: ObjectId, def: &ActivatedDef) -> bool {
    let limited = def.once_each_turn || def.times_each_turn > 0 || def.exhaust || def.once || def.power_up || def.boast;
    !def.is_mana_ability() || limited || cx.card(cx.chars(source).card).granted_once_each_turn.is_some() || def.mana.is_some() || def.condition.is_some() || def.cost_change.is_some()
}

/// Finds which of the abilities the game remembers (`used`) their objects have lost, after each instruction (CR 608.2c) and each
/// event outside one: those had again after it are others. What one instruction takes and gives back was never lost.
pub(crate) fn sync(cx: &mut Cx) {
    if cx.s().given.is_empty() {
        return;
    }
    let check = cx.g.check;
    if cx.s().settle_held.get() > 0 || check.depth > u8::from(check.resolving.is_some()) {
        return;
    }
    let s = cx.s();
    if s.given_checked.get().is_some_and(|(epoch, asked)| epoch == s.chars_epoch && asked.is_none_or(|len| len == cx.g.log.len())) {
        return;
    }
    crate::takeback::settled(cx, crate::takeback::Rule::Given, synchronize);
}

fn synchronize(cx: &mut Cx) {
    let asked = cantrip_api::history::reads_total();
    let mut given = cx.s().given.clone();
    let mut ended = None;
    let mut holders: Vec<ObjectId> = given.iter().map(|g| g.holder).collect();
    holders.sort_unstable();
    holders.dedup();
    for holder in holders {
        if !live(cx.s(), holder) {
            given.retain(|g| g.holder != holder);
            continue;
        }
        let copied = cx.s().copied_by(holder);
        let phased = cx.s().obj(holder).marks.phased.is_some();
        let now = if given.iter().any(|g| g.holder == holder && g.by.by == AcquiredBy::Grant) { layers::given_now(cx.cards(), cx.s(), &cx.g.log, holder) } else { Vec::new() };
        for at in 0..given.len() {
            let g = given[at];
            // While it is phased out nothing affects it (CR 702.26b), but what its own abilities and the effects on it gave it
            // is as it was (CR 702.26d, 702.26f).
            if g.holder != holder || (phased && (g.by.source == holder || g.by.source == ObjectId::NONE)) {
                continue;
            }
            let has = match g.ability {
                None if g.by.by == AcquiredBy::Grant => continue,
                None => copied == g.by,
                Some(ability) => now.contains(&(ability, g.by)),
            };
            if g.had && !has {
                given[at].since = *ended.get_or_insert_with(|| cx.st().timestamp());
            }
            given[at].had = has;
        }
        for (ability, by) in now {
            let text = cx.cards().linked_card(ability.card);
            let same = |g: &&GivenAbility| g.holder == holder && g.text == text && g.by == by;
            if let Some(&rest) = given.iter().filter(same).find(|g| g.ability.is_none())
                && !given.iter().filter(same).any(|g| g.ability == Some(ability))
            {
                given.push(GivenAbility { ability: Some(ability), had: true, ..rest });
            }
        }
        for g in given.iter_mut().filter(|g| g.holder == holder && g.ability.is_none() && g.by.by == AcquiredBy::Grant) {
            if g.since == 0 && !phased {
                g.since = cx.st().timestamp();
            }
        }
    }
    given.retain(|g| g.had || cx.s().still_gives(g.by));
    if given != cx.s().given {
        cx.st().set_given(given);
    }
    let asked = (cantrip_api::history::reads_total() != asked).then_some(cx.g.log.len());
    let s = cx.s();
    s.given_checked.set(Some((s.chars_epoch, asked)));
}
