//! What a spell or an ability costs (CR 601.2f): the costs its way of being cast is made of, the cost changes applied to them, and
//! the least the total can come to.

use cantrip_api::*;
use cantrip_state::XCost;

use crate::Cx;
use crate::activate::activated;
use crate::advice::Advice;
use crate::cast::CastBy;
use crate::cast::announce::{at_least_x, least_x, spell_x_mana, x_only_zero};
use crate::cast::as_cast::{AsFace, AsSpell, cast_face, face_of, spell_chars, WithWords};
use crate::cast::payable::{Announcing, Earlier, spell_covers, Watch, Watching};
use crate::cast::ways::Way;
use crate::layers;
use crate::mana::available::Available;
use crate::pay::offer::{can_pay_other, life_by_payment, spell_takes};
use crate::pay::bans::payable_life_for;
use crate::permissions::{Given, usable_cost};
use crate::special::turn_up_changes;

/// A cost with the static abilities that change it applied (CR 601.2f, 118.7): increases first, then reductions, a
/// reduction taking nothing below zero generic mana (CR 118.7c), and the life the changes add to the total cost as
/// additional costs (CR 118.8, 601.2f: "cost an additional 3 life to cast"). A reduction by hybrid mana is taken at its
/// first halves: what is paid announces and splits them first (`announce_hybrids`, `announce_reduction`).
#[cfg(test)]
pub fn apply_cost_changes_total(cx: &Cx, player: PlayerId, costed: Costed, cost: ManaCost, targets: &[Target]) -> (ManaCost, u32) {
    change_total(cx, &cost_change_sources(cx), player, costed, cost, None, targets)
}

/// A mana ability is an activated ability (CR 605.3a, 602.2b): advice reads its total cost, including any life added by
/// cost changes. Its X is still unannounced here; payment expands it before determining and locking the total.
pub(crate) fn mana_activation_cost(cx: &Cx, changers: &[ObjectId], player: PlayerId, costed: Costed, def: &ActivatedDef) -> Cost {
    let printed = &def.cost;
    if changers.is_empty() && def.cost_change.is_none() {
        return *printed;
    }
    let (mana, life) = change_total(cx, changers, player, costed, printed.mana, None, &[]);
    Cost { mana, ..*printed }.plus_life(life)
}

/// `apply_cost_changes_total` with the least the total may come to (`CostDelta::at_least`) not yet applied but returned, for
/// a cast whose own reductions (harmonize, emerge, a sacrifice for each) are still to come: that least is applied once they
/// are (CR 601.2f).
/// `split`: the halves the payer chose of the hybrid symbols the reductions are by (CR 118.7e, `announce_reduction`); `lost`:
/// the generic mana the order the payer chose applies them in takes off less than the cheapest (`announce_order`).
pub(super) fn apply_cost_changes_before_least(cx: &Cx, player: PlayerId, costed: Costed, cost: ManaCost, targets: &[Target], split: &[bool], lost: u32) -> (ManaCost, u32, u8) {
    change_parts_split(cx, &cost_change_sources(cx), player, costed, cost, None, targets, split, lost)
}

/// The total cost brought up to the least mana an effect says it costs (CR 601.2f, `CostDelta::at_least`): generic mana
/// makes up the difference, and the cost's own symbols are kept.
pub(crate) fn at_least(mut cost: ManaCost, least: u8) -> ManaCost {
    let value = cost.mana_value();
    if value < least as u32 {
        cost.add_generic(least as u32 - value);
    }
    cost
}

/// The objects whose static abilities change costs where they are (CR 601.2f, 113.6): the permanents on the battlefield
/// whose cards have such abilities there, then the objects in the command zone that have them there - an emblem, all of
/// whose abilities function there (CR 113.6p), or a card (a commander) whose cost changes say they function there (CR
/// 113.6b: eminence, `CardDef::cost_changes_function_in`). Found from the board and the command zone, not from the card
/// table (which holds every card), and empty, so unallocated, in nearly every game.
pub(crate) fn cost_change_sources(cx: &Cx) -> Vec<ObjectId> {
    cost_changers(cx.cards(), cx).collect()
}

/// `cost_change_sources`, asked of any view of the game.
pub(crate) fn cost_changers<'a>(cards: &'a CardTable, q: &'a dyn Query) -> impl Iterator<Item = ObjectId> + 'a {
    let s = q.state();
    let on_battlefield = s.battlefield().iter().copied().filter(move |&id| cards.texts(s, s.obj(id)).any(|c| cards.cost_changes[c.0 as usize]));
    let in_command_zone = s.zone(Zone::COMMAND).iter().copied().filter(move |&id| {
        let obj = s.obj(id);
        let emblem = cards.is_emblem(obj);
        cards.texts(s, obj).any(|c| cards.command_cost_changes[c.0 as usize] || (emblem && cards.cost_changes[c.0 as usize]))
    });
    on_battlefield.chain(in_command_zone).filter(move |&id| !q.lost_all_abilities(id))
}

/// Whether the cost changes and additions of `card`, one of the texts of `source` (a source `cost_changers` found), function
/// where `source` is: the command zone for a card there that says so, or for an emblem (CR 113.6b, 113.6p); else the
/// battlefield.
fn cost_changes_function(cx: &Cx, source: ObjectId, card: CardId) -> bool {
    let obj = cx.s().obj(source);
    let zone = match obj.zone.is(ZoneKind::Command) {
        true if cx.cards().is_emblem(obj) => return true,
        true => ZoneKind::Command,
        false => ZoneKind::Battlefield,
    };
    cx.card(card).cost_changes_function_in.contains(zone)
}

/// Whether a cost change of `source` is asked about `costed`: never about the spell `source` is itself as it is cast,
/// which has been moved to the stack (CR 601.2a) by the time its total cost is determined (CR 601.2f), so that the
/// abilities it has in the zone it was cast from (eminence's in the command zone, CR 113.6b) no longer function. Judged
/// before it is cast, from that zone, the offer agrees with the payment.
fn changes_cost_of(source: ObjectId, costed: Costed) -> bool {
    !matches!(costed, Costed::Spell(spell) if spell == source)
}

/// The additional costs of permanents the static abilities on the battlefield apply to `costed` paid by `player` (CR 118.8,
/// `CardDef::cost_additions`), each a part of the total cost of its own (CR 601.2f), paid apart from the rest (CR 601.2h) and
/// named by the permanent that applies it and asked as the static ability that does, of those the permanents `sources` apply
/// (`cost_change_sources`). Empty, so unallocated, in nearly every game.
pub(crate) fn cost_additions(cx: &Cx, sources: &[ObjectId], player: PlayerId, costed: Costed) -> Vec<(CostOrigin, Cost, Option<Asker>)> {
    cost_additions_as(cx, sources, cx, player, costed)
        .into_iter()
        .map(|(asker, cost)| (CostOrigin::Imposed(asker.source), cost, Some(asker)))
        .collect()
}

/// The permanents on the battlefield whose static abilities apply additional costs (`CardDef::cost_additions`): a part of
/// `cost_change_sources`, empty in nearly every game.
pub(crate) fn cost_addition_sources(cx: &Cx) -> Vec<ObjectId> {
    let mut sources = cost_change_sources(cx);
    sources.retain(|&id| cx.cards().texts(cx.s(), cx.s().obj(id)).any(|c| !cx.card(c).cost_additions.is_empty()));
    sources
}

/// The additional costs of `cost_additions` that the permanents `sources` apply (`cost_change_sources`, or a part of it
/// holding every one that has `cost_additions`), each with what it is asked as when paid: the static ability of the permanent
/// that applies it, by its place in that permanent's text (CR 118.8), under `player`, who pays it. Read through `q`: the game,
/// or the spell as it would be cast (`AsFace`).
pub(crate) fn cost_additions_as(cx: &Cx, sources: &[ObjectId], q: &dyn Query, player: PlayerId, costed: Costed) -> Vec<(Asker, Cost)> {
    let _others = (!sources.is_empty()).then(|| cx.others_text());
    let mut added = Vec::new();
    for &source in sources.iter().filter(|&&source| changes_cost_of(source, costed)) {
        // A merged permanent's other components' are its own (CR 702.140e), each read as its own card's.
        for (card, link) in cx.cards().texts_linked(cx.s(), source).filter(|&(card, _)| cost_changes_function(cx, source, card)) {
            for (k, addition) in cx.card(card).cost_additions.iter().enumerate() {
                let permanents = match link {
                    Some(link) => addition(&crate::merge::AsText { q, source, link }, source, player, costed),
                    None => addition(q, source, player, costed),
                };
                let asker = Asker::rule(cx.cards(), cx.s(), source, player, link, card, RuleList::CostAdditions, k);
                added.extend(permanents.map(|p| (asker, p)));
            }
        }
    }
    added
}

/// Whether a cost change a resolved spell or ability made still lasts (CR 611.2c, `EffectKind::SpellCostChange`): read from
/// the effects in play, which nearly never hold one.
pub(super) fn lasting_changes(cx: &Cx) -> bool {
    cx.s().effects.iter().any(|e| matches!(e.kind, EffectKind::SpellCostChange { .. }))
}

/// A cast option's costs before the changes, as `cast` reckons them (`Way::made_by`, `cast_way_costs`): the face it casts
/// (and its id where it is not the card), what it is made by, and the costs of its way.
pub(crate) struct CastParts {
    pub(crate) def: &'static CardDef,
    pub(crate) face: Option<CardId>,
    /// The cost a way a permanent gives (`granted`) or an alternative cost another object gives has it pay (CR 118.9).
    pub(crate) paid: Option<Cost>,
    pub(crate) granted: bool,
    /// Paid in life equal to the mana value rather than in mana (CR 118.9, 119.4): that life.
    pub(crate) for_life: Option<u32>,
    /// The life it pays whatever is announced: the way's, the life its terms pay, what every cast owes besides.
    pub(crate) life: u32,
    /// The mana the total starts from (`OptionCosts::base`).
    pub(crate) base: ManaCost,
    /// The cost of the way it is cast by (`WayCosts::cost`), and what every cast by it owes besides, each whole: the face's
    /// additional cost and what the permission adds (`WayCosts::extra` is their totals, without the permanents they take).
    pub(crate) way: Cost,
    pub(crate) owed: [Cost; 2],
}

pub(crate) fn cast_parts(advice: &Advice, player: PlayerId, option: &ActionOption, card: ObjectId) -> Option<CastParts> {
    let granted = |way: &Given<GrantedWay>, face: CardId| {
        advice.with(|cx| {
            let _face_up = layers::judged_face_up(cx.s(), card);
            granted_way_cost(cx, way, card, face, option.index, player)
        })
    };
    cast_parts_by(advice.game, advice.game.cards, player, option, card, granted)
}

/// `cast_parts`, read through `q`, with `granted` the cost of a way a permanent gives for the face cast (`granted_way_cost`).
pub(super) fn cast_parts_by(
    q: &dyn Query,
    cards: &CardTable,
    player: PlayerId,
    option: &ActionOption,
    card: ObjectId,
    granted: impl FnOnce(&Given<GrantedWay>, CardId) -> Option<Cost>,
) -> Option<CastParts> {
    let (terms, by) = Way::named(q, cards, player, card, option.index, option.granted_by, option.paid_by)?.made_by(q, cards);
    let printed = q.state().obj(card).card;
    let whole = cards.get(printed);
    let def = cast_face(whole, option.index);
    // The card's own id where it is cast as itself; a face's is looked up.
    let id = if std::ptr::eq(def, whole) { printed } else { cards.id_of(def) };
    // An {X} the cost paid instead defines is the generic mana it comes to, as the cast pays it (`ManaCost::comes_to`).
    let WayCosts { life, cost, extra, .. } = cast_way_costs(option.index, whole, def, terms.instead.map(ManaCost::comes_to), terms.life, &by, |way| granted(way, id))?;
    let mut base = cost.mana;
    base.generic += terms.more;
    let base = base.plus(&extra.total_mana());
    let granted = by.way.is_some();
    Some(CastParts {
        def,
        face: (!std::ptr::eq(def, whole)).then_some(id),
        paid: (granted || by.alternative.is_some()).then_some(cost),
        granted,
        for_life: by.life_for_mana_value.then_some(u32::from(life)),
        life: cost.life() + u32::from(life) + extra.life(),
        base,
        way: cost,
        // A waterbend cost among them is paid with the mana, which `base` has (`Cost::bends`), and no step of its own.
        owed: [def.additional_cost.unwrap_or(Cost::NONE).without_bends(), by.additional.without_bends()],
    })
}

/// Whether anything could change what casting `card` as `def` costs (CR 601.2f): a cost changer in play, one of the face's
/// own, the commander tax (CR 903.8).
pub(crate) fn cast_changes(advice: &Advice, card: ObjectId, def: &CardDef) -> bool {
    advice.spell_changers() || !def.own_cost_changes.is_empty() || commander_taxed(advice.game, card)
}

/// The cost a way a permanent gives (`way`, CR 118.9: escape, mayhem, Iroh's flashback) has a cast of `card` its way `index`
/// made for, judged on the face it casts (`face`, CR 709.3a) where it casts one, as the offer judged it; None where it can no
/// longer be paid. `cast` and the menu row (`cast_parts`) read it alike.
pub(super) fn granted_way_cost(cx: &Cx, way: &Given<GrantedWay>, card: ObjectId, face: CardId, index: u8, player: PlayerId) -> Option<Cost> {
    let view = AsFace { cx, spell: card, face };
    let q: &dyn Query = if index == 0 { cx } else { &view };
    usable_cost(way.what, q, &way.asker(), card, player)
}

/// What a cast is made for by its way and what it is made by (`cast_way_costs`).
#[derive(Clone, Copy)]
pub(super) struct WayCosts {
    /// What is paid rather than the mana cost (CR 118.9): its terms', an alternative cost another object gives, or nothing
    /// for life equal to the mana value.
    pub(super) instead: Option<ManaCost>,
    /// The life paid with the cost rather than mana (CR 118.9, 119.4: Bolas's Citadel's mana value).
    pub(super) life: u8,
    /// The cost of the way it is cast by: the alternative's, a way a permanent gives, the card's own way, the face's mana cost.
    pub(super) cost: Cost,
    /// What every cast by it owes besides (CR 118.8): the face's additional cost and what the permission adds.
    pub(super) extra: Cost,
}

/// The costs a cast of a card (`whole`) by its way `way`, as the face `def`, is made for (CR 601.2b-f, 118.8, 118.9), from
/// what it is made by (`by`) and its terms' `instead` and `life`: what `cast` pays, and what a menu row reckons (`cast_parts`).
/// `granted` is the cost of a way a permanent gives (`granted_way_cost`). None where that can no longer be paid, or where
/// the way names none of the card's.
#[inline]
#[allow(clippy::too_many_arguments)]
pub(super) fn cast_way_costs(
    way: u8,
    whole: &'static CardDef,
    def: &'static CardDef,
    instead: Option<ManaCost>,
    life: u8,
    by: &CastBy,
    granted: impl FnOnce(&Given<GrantedWay>) -> Option<Cost>,
) -> Option<WayCosts> {
    // An alternative cost another object gives is paid rather than the mana cost (CR 118.9), its X 0 (CR 107.3b), and every
    // additional cost with it (CR 118.9d).
    let instead = instead.or(by.alternative.map(|a| a.mana));
    // Life equal to the face's mana value rather than its mana cost (CR 118.9, 119.4), of the face cast (CR 716.3a).
    let (instead, life) = if by.life_for_mana_value { (Some(ManaCost::ZERO), u8::try_from(life_for_mana_value(def).life()).unwrap_or(u8::MAX)) } else { (instead, life) };
    let cost = match (way, instead) {
        (_, Some(instead)) => Cost { mana: instead, ..by.alternative.unwrap_or(Cost::NONE) },
        // Judged on the face being cast, as the offer was.
        _ if let Some(given) = &by.way => granted(given)?,
        (0, _) => Cost::mana(def.cost),
        // Casting it prototyped is no alternative cost (the ruling): its mana cost is the prototyped face's (CR 719.3b).
        (WAY_ADVENTURE | WAY_OMEN | WAY_BACK_FACE | WAY_SPLIT_LEFT | WAY_SPLIT_RIGHT | WAY_PROTOTYPE, _) => Cost::mana(def.cost),
        // Both halves' mana costs (CR 702.102c), which the whole card's combined cost is (CR 709.4b).
        (WAY_FUSED, _) => Cost::mana(def.cost),
        // Bestow is an alternative cost (CR 702.103a, 118.9): the Aura keeps the card's mana cost.
        (WAY_BESTOW, _) => Cost::mana(whole.bestow_cost),
        (WAY_OVERLOAD, _) => Cost::mana(whole.overload.unwrap_or(def.cost)),
        // A way of the card's own; an offered action names only one it has.
        _ => match whole.ways.get(usize::from(way) - 1) {
            Some(own) => own.cost,
            None => {
                debug_assert!(false, "cast by way {way}, which {} does not have", whole.name);
                return None;
            }
        },
    };
    // CR 118.8: an additional cost is owed with every way of casting it, and what the permission adds (a permanent's
    // permission's, retrace's discard).
    let extra = add_extra_totals(def.additional_cost.unwrap_or(Cost::NONE), by.additional)?;
    Some(WayCosts { instead, life, cost, extra })
}

/// Whether casting `card` now would pay the commander tax (CR 903.8): a commander in the command zone that has been cast from
/// there before. A guard for the menu row's totals, which are worked out only where something could change them; the tax
/// itself is part of the cost changes those totals apply (`deltas_watched`).
fn commander_taxed(game: &crate::Game, card: ObjectId) -> bool {
    let obj = game.state.obj(card);
    game.state.commander
        && obj.zone.is(ZoneKind::Command)
        && obj.commander_id.is_some_and(|identity| game.history().commander_casts_from_command_zone(&game.state, identity) > 0)
}

/// The cost changes the spell `id` being cast carries itself (CR 601.2f): its card's, or a copy's. Asked only of a spell
/// (`deltas_watched`), which is never a merged permanent.
fn own_cost_changes(cx: &Cx, id: ObjectId) -> &'static [CostChange] {
    let obj = cx.s().obj(id);
    cx.card(cx.cards().cast_as(obj)).own_cost_changes
}

pub(crate) fn change_with(
    cx: &Cx,
    sources: &[ObjectId],
    player: PlayerId,
    costed: Costed,
    cost: ManaCost,
    face: Option<CardId>,
    targets: &[Target],
) -> ManaCost {
    change_total(cx, sources, player, costed, cost, face, targets).0
}

/// The cost changes applied (`change_with`), and the life they add (CR 118.8, 601.2f).
pub(crate) fn change_total(
    cx: &Cx,
    sources: &[ObjectId],
    player: PlayerId,
    costed: Costed,
    cost: ManaCost,
    face: Option<CardId>,
    targets: &[Target],
) -> (ManaCost, u32) {
    let (cost, life, least) = change_parts(cx, sources, player, costed, cost, face, targets);
    (at_least(cost, least), life)
}

/// The increases and reductions applied (CR 601.2f), the life the changes add (CR 118.8), and the least mana the total may
/// come to, which is applied last (`CostDelta::at_least`), once every reduction is. Where a reduction meets a hybrid symbol
/// not yet announced (`announcements`), the cost for the first announcement; a cast announces them first
/// (`announce_hybrids`), and the advice tries each (`change_any`).
fn change_parts(
    cx: &Cx,
    sources: &[ObjectId],
    player: PlayerId,
    costed: Costed,
    cost: ManaCost,
    face: Option<CardId>,
    targets: &[Target],
) -> (ManaCost, u32, u8) {
    change_parts_split(cx, sources, player, costed, cost, face, targets, &[], 0)
}

/// `change_parts` with the reductions by hybrid mana split as `split` says (CR 118.7e, `split_reduction`), applied in an
/// order that takes `lost` less generic mana off than the cheapest (`order_losses`, CR 601.2f; 0 for the cheapest).
#[allow(clippy::too_many_arguments)]
pub(crate) fn change_parts_split(
    cx: &Cx,
    sources: &[ObjectId],
    player: PlayerId,
    costed: Costed,
    cost: ManaCost,
    face: Option<CardId>,
    targets: &[Target],
    split: &[bool],
    lost: u32,
) -> (ManaCost, u32, u8) {
    change_parts_announced(cx, sources, player, costed, cost, face, targets, split, &ManaCost::ZERO, lost)
}

/// The symbols an ability's own cost change adds that are announced as it is proposed (`own_ways_of_paying`, CR 118.13a,
/// 601.2b) taken out of what the changes add (CR 601.2f): the cost they are added to holds them already, as announced.
fn without_announced(mut more: ManaCost, announced: &ManaCost) -> ManaCost {
    for i in 0..5 {
        more.phyrexian[i] -= announced.phyrexian[i].min(more.phyrexian[i]);
        more.twobrid[i] -= announced.twobrid[i].min(more.twobrid[i]);
    }
    for i in 0..10 {
        more.hybrid_phyrexian[i] -= announced.hybrid_phyrexian[i].min(more.hybrid_phyrexian[i]);
    }
    more
}

/// `change_parts_split` for a cost that holds, as announced, the symbols `announced` the ability's own change adds: they
/// are not added again, so the reductions and the least mana it may come to meet the cost as announced (CR 601.2f).
#[allow(clippy::too_many_arguments)]
pub(crate) fn change_parts_announced(
    cx: &Cx,
    sources: &[ObjectId],
    player: PlayerId,
    costed: Costed,
    cost: ManaCost,
    face: Option<CardId>,
    targets: &[Target],
    split: &[bool],
    announced: &ManaCost,
    lost: u32,
) -> (ManaCost, u32, u8) {
    let d = deltas(cx, sources, player, costed, face, targets);
    (apply_deltas(&d, cost, split, announced, lost), d.life, d.least)
}

/// `cost` with what the cost changes come to applied (`change_parts_announced`), but for the least it may come to.
pub(super) fn apply_deltas(d: &Deltas, cost: ManaCost, split: &[bool], announced: &ManaCost, lost: u32) -> ManaCost {
    let more = without_announced(d.more, announced);
    let less = split_reduction(&d.less, split);
    // An increase is not X's (Atalya's ruling): `plus` keeps its generic mana out of X's.
    let first = first_announcement(&cost.plus(&more), &less, &d.colored);
    reduced_in_order(first, &less, &d.colored, lost, d.discount)
}

/// The first of `announcements`: a cost whose symbols the cast announced already (CR 601.2b) is itself.
pub(super) fn first_announcement(cost: &ManaCost, less: &ManaCost, colored: &[u32; 5]) -> ManaCost {
    let mut first = *cost;
    any_announcement(cost, less, colored, &mut |c| {
        first = c;
        true
    });
    first
}

/// Whether `covered` holds for `change_parts` at some announcement of the hybrid symbols a reduction meets (CR 601.2b,
/// 601.2f): each total the cost could come to, with the least it may come to, as the advice judges it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn change_any(
    cx: &Cx,
    sources: &[ObjectId],
    player: PlayerId,
    costed: Costed,
    cost: ManaCost,
    face: Option<CardId>,
    targets: &[Target],
    announced: Option<&Obj>,
    covered: &mut dyn FnMut(ManaCost, u8) -> bool,
) -> bool {
    let d = deltas_as(cx, sources, player, costed, face, targets, announced);
    change_any_announced(cx, &d, sources, player, costed, cost, face, targets, announced, &ManaCost::ZERO, covered)
}

/// `change_any` for a cost that holds, as announced, the symbols `own` the ability's own change adds
/// (`change_parts_announced`), with `d`, what the changes come to (`deltas_as`), already found.
#[allow(clippy::too_many_arguments)]
pub(crate) fn change_any_announced(
    cx: &Cx,
    d: &Deltas,
    sources: &[ObjectId],
    player: PlayerId,
    costed: Costed,
    cost: ManaCost,
    face: Option<CardId>,
    targets: &[Target],
    announced: Option<&Obj>,
    own: &ManaCost,
    covered: &mut dyn FnMut(ManaCost, u8) -> bool,
) -> bool {
    let cost = cost.plus(&without_announced(d.more, own));
    // Each effect's reduction, where the order the player applies them in may change the total (CR 601.2f).
    let effects = if d.ordered { reduction_effects(cx, sources, player, costed, face, targets, announced) } else { Vec::new() };
    // Each way the payer could split a reduction by hybrid mana (CR 118.7e).
    let n = reduction_choices(&d.less).min(8);
    (0u32..1 << n).any(|mask| {
        let split: Vec<bool> = (0..n).map(|i| mask & (1 << i) != 0).collect();
        let less = split_reduction(&d.less, &split);
        any_announcement(&cost, &less, &d.colored, &mut |c| {
            if !d.ordered {
                return covered(reduced(c, &less, &d.colored, d.discount), d.least);
            }
            // Each order the reductions could be applied in (CR 601.2f).
            order_losses(&c, &effects, &split).into_iter().any(|lost| covered(reduced_in_order(c, &less, &d.colored, lost, d.discount), d.least))
        })
    })
}

/// How many symbols of a reduction the payer splits as it is applied (CR 118.7e): its hybrid symbols, two-color and {2/C}.
pub(super) fn reduction_choices(less: &ManaCost) -> usize {
    less.hybrid.len() as usize + less.twobrid.iter().map(|&n| n as usize).sum::<usize>()
}

/// A reduction with each of its hybrid symbols split into the half the payer chose (CR 118.7e): `split[i]`, for the `i`th of
/// them (`reduction_choices`, two-color symbols first), is the second half - of {U/R} {R}, of {2/R} the {2} of generic
/// mana - and an unchosen one, or one `split` does not reach, the first ({U}; {R}).
pub(super) fn split_reduction(less: &ManaCost, split: &[bool]) -> ManaCost {
    if reduction_choices(less) == 0 {
        return *less;
    }
    let mut out = ManaCost { hybrid: Hybrids::NONE, twobrid: [0; 5], ..*less };
    let mut at = 0;
    for (a, b) in less.hybrid.iter() {
        let half = if split.get(at).copied().unwrap_or(false) { b } else { a };
        out.symbols[half as usize] += 1;
        at += 1;
    }
    for (i, &n) in less.twobrid.iter().enumerate() {
        for _ in 0..n {
            if split.get(at).copied().unwrap_or(false) {
                out.generic += 2;
            } else {
                let m = Color::ALL[i].mana() as usize;
                out.symbols[m] += 1;
            }
            at += 1;
        }
    }
    out
}

/// What a reduction could take off of each type, its hybrid symbols counted at both halves: the types whose hybrid
/// symbols in the cost it could meet, however the payer splits it (`announce_hybrids`).
pub(super) fn reduction_reach(less: &ManaCost) -> ManaCost {
    let mut out = ManaCost { hybrid: Hybrids::NONE, twobrid: [0; 5], ..*less };
    for ((a, b), n) in less.hybrid.kinds() {
        out.symbols[a as usize] += n;
        out.symbols[b as usize] += n;
    }
    for (i, &n) in less.twobrid.iter().enumerate() {
        let m = Color::ALL[i].mana() as usize;
        out.symbols[m] += n;
    }
    out
}

/// Whether `f` holds for some cost of `announcements`, without listing them where no reduction meets a symbol whose
/// announcement it depends on: a hybrid, monocolored hybrid or Phyrexian symbol.
fn any_announcement(cost: &ManaCost, less: &ManaCost, colored: &[u32; 5], f: &mut dyn FnMut(ManaCost) -> bool) -> bool {
    let typed = less.symbols.iter().chain(&less.phyrexian).chain(colored).any(|&n| n > 0);
    let met = typed && (!cost.hybrid.is_empty() || cost.has_phyrexian())
        || (typed || less.generic > 0) && cost.twobrid != [0; 5];
    if !met {
        return f(*cost);
    }
    announcements(cost, less, colored).into_iter().any(f)
}

/// The reductions `less` and the "less to one" `discount` applied to a cost whose increases are (CR 601.2f), with `colored`,
/// the reductions of colored mana only (`CostDelta::less_colored`), first: CR 601.2f lets the player apply reductions in any
/// order, and only between those and a colored reduction that takes generic mana where the color is missing (CR 118.7c)
/// does the order change the total. Applied first, they take off what they can before the other could take that color
/// instead, which leaves the other more to take off the generic mana: of every order, the one that leaves the least to pay
/// (the colored mana left is the same in every order, and the generic mana is least). That is the default; the player may
/// choose another as the spell is cast (`announce_order`, `reduced_in_order`).
pub(super) fn reduced(cost: ManaCost, less: &ManaCost, colored: &[u32; 5], discount: u32) -> ManaCost {
    reduced_in_order(cost, less, colored, 0, discount)
}

/// `reduced` in an order the player chose that takes `lost` less generic mana off (`order_losses`, CR 601.2f).
pub(super) fn reduced_in_order(cost: ManaCost, less: &ManaCost, colored: &[u32; 5], lost: u32, discount: u32) -> ManaCost {
    let mut cost = reduce_losing(reduce_colored(cost, colored), less, lost);
    // "Can't reduce the mana in that cost to less than one mana": applied to the cost the other changes left (CR 601.2f).
    if discount > 0 {
        let room = cost.mana_value().saturating_sub(1);
        cost.generic -= discount.min(room).min(cost.generic);
    }
    cost
}

/// What the cost changes come to (CR 601.2f, `Deltas`).
pub(crate) fn deltas(cx: &Cx, sources: &[ObjectId], player: PlayerId, costed: Costed, face: Option<CardId>, targets: &[Target]) -> Deltas {
    deltas_as(cx, sources, player, costed, face, targets, None)
}

/// `deltas` with the spell as `announced` has it, where what comes before its targets is announced (`Announcing`): a change
/// may read its X or kicker (CR 601.2f).
pub(super) fn deltas_as(
    cx: &Cx,
    sources: &[ObjectId],
    player: PlayerId,
    costed: Costed,
    face: Option<CardId>,
    targets: &[Target],
    announced: Option<&Obj>,
) -> Deltas {
    deltas_watched(cx, sources, player, costed, face, targets, announced, None)
}

/// `deltas_as`, the cost changes reading the game through `watching` where it is given (`Watch`): whether any of them told
/// apart the objects it watches.
#[allow(clippy::too_many_arguments)]
pub(super) fn deltas_watched(
    cx: &Cx,
    sources: &[ObjectId],
    player: PlayerId,
    costed: Costed,
    face: Option<CardId>,
    targets: &[Target],
    announced: Option<&Obj>,
    watching: Option<&Watching>,
) -> Deltas {
    deltas_each(cx, sources, player, costed, face, targets, announced, watching, None)
}

/// Each cost change that applies (CR 601.2f), one `CostDelta` for each effect, in the order `deltas` adds them: for the
/// orders the player could apply the reductions in (`order_losses`), asked only where that order could matter
/// (`Deltas::ordered`).
pub(super) fn reduction_effects(cx: &Cx, sources: &[ObjectId], player: PlayerId, costed: Costed, face: Option<CardId>, targets: &[Target], announced: Option<&Obj>) -> Vec<CostDelta> {
    let mut each = Vec::new();
    deltas_each(cx, sources, player, costed, face, targets, announced, None, Some(&mut each));
    each
}

/// `deltas_watched`, each effect's change also put in `each` where it is given.
#[allow(clippy::too_many_arguments)]
fn deltas_each(
    cx: &Cx,
    sources: &[ObjectId],
    player: PlayerId,
    costed: Costed,
    face: Option<CardId>,
    targets: &[Target],
    announced: Option<&Obj>,
    watching: Option<&Watching>,
    mut each: Option<&mut Vec<CostDelta>>,
) -> Deltas {
    // The thing costed is its own source for the changes it carries itself (affinity; an ability's own, channel's).
    let (id, ability) = match costed {
        Costed::Spell(id) => (id, None),
        // A special action is no activated ability (CR 116.1): no discount on abilities, and no ability's own change.
        Costed::SpecialAction(id, _) => (id, None),
        Costed::Ability(id, ability, by) => (id, Some((ability, by))),
        Costed::PlayerAbility(_, ability, _) => (ObjectId::NONE, Some((ability, None))),
    };
    // A card's own changes are its spell's ("this spell costs {3} less to cast ...", CR 601.2f): asked only as it is cast,
    // however it is cast (from exile once foretold or plotted, by an alternative cost), never for activating an ability of
    // it or of the permanent it becomes, granted or printed (CR 602.2b: an ability's own reduction is that ability's,
    // `ActivatedDef::cost_change`), and never for a special action (CR 116.1): plotting or foretelling the card is not
    // made cheaper by what makes the spell cheaper. The one cost a card states a change of is the cost of turning it face up
    // (`turn_up_changes`), which is the way it is turned up by that keyword's and not the spell's.
    let own: &[CostChange] = match (face, costed) {
        (_, Costed::SpecialAction(id, ability)) => turn_up_changes(cx, id, ability),
        (_, Costed::Ability(..) | Costed::PlayerAbility(..)) => &[],
        (Some(face), Costed::Spell(_)) => cx.card(face).own_cost_changes,
        (None, Costed::Spell(_)) => own_cost_changes(cx, id),
    };
    // The ability's own change ("this ability costs ... less", power-up), asked for this ability alone.
    let ability_own = ability.and_then(|(a, by)| activated(cx, a).and_then(|d| d.cost_change).map(|change| (change, a, by)));
    // The cost changes resolved spells and abilities made (CR 611.2c): of spells only, as every one printed says.
    let lasting = matches!(costed, Costed::Spell(_)) && lasting_changes(cx);
    let commander_tax = if cx.s().commander {
        if let Costed::Spell(spell) = costed {
            let obj = cx.s().obj(spell);
            if obj.commander_id.is_some() && (obj.zone.is(ZoneKind::Command) || obj.cast_from == Some(ZoneKind::Command)) {
                // CR 903.8: {2} more for each time it was cast from the command zone before.
                obj.commander_id.map_or(0, |identity| {
                    cx.history().commander_casts_from_command_zone(cx.s(), identity) * 2
                })
            } else { 0 }
        } else { 0 }
    } else { 0 };
    if sources.is_empty() && own.is_empty() && ability_own.is_none() && !lasting && commander_tax == 0 {
        return Deltas::NONE;
    }
    let view;
    let as_face: &dyn Query = match (face, costed) {
        (Some(face), Costed::Spell(spell)) => {
            view = AsFace { cx, spell, face };
            &view
        }
        _ => cx,
    };
    // A change reads the characteristics of the spell it would be on the stack (`SpellsAsCast`): Herald's Horn's "creature
    // spells you cast of the chosen type" finds an opponent's creature card the caster's Arcane Adaptation makes that type as
    // their spell.
    let as_spell = match costed {
        Costed::Spell(spell) => spell_chars(cx, spell, face).map(|chars| AsSpell { q: as_face, spell, chars }),
        _ => None,
    };
    let as_face: &dyn Query = match &as_spell {
        Some(view) => view,
        None => as_face,
    };
    let patched;
    let announced_q: &dyn Query = match (announced, costed) {
        (Some(obj), Costed::Spell(spell)) => {
            patched = Announcing { q: as_face, spell, obj: *obj };
            &patched
        }
        _ => as_face,
    };
    let watch;
    let q: &dyn Query = match watching {
        Some(w) => {
            watch = Watch { q: announced_q, w, spell: match costed {
                Costed::Spell(id) => Some(id),
                _ => None,
            } };
            &watch
        }
        None => announced_q,
    };
    let mut more = ManaCost { generic: commander_tax, ..ManaCost::ZERO };
    let mut less = ManaCost::ZERO;
    let mut colored = [0u32; 5];
    let mut life = 0u32;
    let mut least = 0u8;
    let mut discount = 0u32;
    let (mut only, mut spilling) = (false, false);
    let mut add = |delta: CostDelta| {
        more = more.plus(&delta.more);
        less = less.plus(&delta.less);
        for (c, n) in colored.iter_mut().zip(delta.less_colored) {
            *c += n;
        }
        only |= delta.less_colored != [0; 5];
        spilling |= spills_colored(&delta.less);
        life += delta.life as u32;
        least = least.max(delta.at_least);
        discount += delta.less_to_one;
        if let Some(each) = each.as_deref_mut() {
            each.push(delta);
        }
    };
    for change in own {
        add(change(q, id, player, costed, targets));
    }
    // Asked as the ability it is (CR 607.5).
    if let Some((change, ability, by)) = ability_own {
        add(change(q, &Asker::ability(id, player, cx.cards().instance_of(cx.s(), id, by, ability), by), costed, targets));
    }
    // Every other static ability's change, read in its own text (`Query::others_text`).
    let _others = (!sources.is_empty() || lasting).then(|| cx.others_text());
    for &source in sources.iter().filter(|&&source| changes_cost_of(source, costed)) {
        // A merged permanent's other components' cost changes are its own (CR 702.140e), each read as its own card's.
        for (card, link) in cx.cards().texts_linked(cx.s(), source).filter(|&(card, _)| cost_changes_function(cx, source, card)) {
            for change in cx.card(card).cost_changes {
                match link {
                    Some(link) => add(change(&crate::merge::AsText { q, source, link }, source, player, costed, targets)),
                    None => add(change(q, source, player, costed, targets)),
                }
            }
        }
    }
    // "[Kind of] spells you cast this turn cost {1} less" (CR 611.2c, 601.2f): each such effect about the caster, whatever has
    // become of its source, asks the card that made it what it does to this spell.
    if lasting {
        for e in &cx.s().effects {
            if let EffectKind::SpellCostChange { card, index, player: whose, value } = e.kind
                && whose == player
            {
                let def = &cx.card(card).lasting_cost_changes[index as usize];
                // "The next noncreature spell" is none of the others: it changes the spell it would be used up by alone.
                if let (Some(next), Costed::Spell(spell)) = (def.next, costed)
                    && !next(q, spell)
                {
                    continue;
                }
                // In the words it was made with (CR 611.2c, 612.1), and a number it fixed then (Rowan, Scion of War, CR 608.2h)
                // read through `Query::replacement_value`.
                let reads = WithWords { q, source: e.source, words: e.words, into: Target::None, value, player: None };
                add((def.change)(&reads, e.source, player, costed, targets));
            }
        }
    }
    // Increases, then reductions (CR 601.2f), applied by the caller. Reductions of generic and colored mana commute, so the
    // order the player could apply them in changes nothing - but for a reduction of colored mana only beside a colored one
    // that takes generic mana where the color is missing (`ordered`, `order_losses`).
    Deltas { more, less, colored, life, least, discount, ordered: only && spilling }
}

/// Whether a reduction `less` takes colored mana that, where the cost lacks it, comes off generic mana instead (CR 118.7c,
/// 118.7e-f): a colored, hybrid with a colored half, monocolored hybrid or Phyrexian symbol.
fn spills_colored(less: &ManaCost) -> bool {
    less.symbols[..5].iter().chain(&less.phyrexian).chain(&less.twobrid).any(|&n| n > 0)
        || less.hybrid.find(|(a, b)| a != Mana::C || b != Mana::C).is_some()
}

/// What the cost changes come to (CR 601.2f, `CostDelta`, summed): the mana they add, the mana they take off, the colored
/// mana they take off that reduces only colored mana (`CostDelta::less_colored`), the life they add (CR 118.8), the least the
/// total may come to (`CostDelta::at_least`), and the "less to one" reduction. `ordered`: whether a reduction of colored mana
/// only and one that may take generic mana for a missing color both apply, so that the order the player applies them in
/// (CR 601.2f) may change the total (`order_losses`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Deltas {
    pub(super) more: ManaCost,
    pub(super) less: ManaCost,
    pub(super) colored: [u32; 5],
    pub(crate) life: u32,
    pub(super) least: u8,
    pub(super) discount: u32,
    pub(super) ordered: bool,
}

impl Deltas {
    const NONE: Deltas = Deltas { more: ManaCost::ZERO, less: ManaCost::ZERO, colored: [0; 5], life: 0, least: 0, discount: 0, ordered: false };
}

/// The generic mana each order the player could apply the cost reductions in (CR 601.2f: "If multiple cost reductions apply,
/// the player may apply them in any order") takes off less than the order `reduced` applies, for `cost` (its increases added
/// and its symbols announced, CR 601.2b) under the reductions `effects`, one for each effect (`reduction_effects`), their
/// hybrid symbols split by `split` (CR 118.7e). Each distinct amount once, least first; `[0]` where the order changes nothing.
///
/// Only the order between a reduction of colored mana only (`CostDelta::less_colored`) and a colored one that takes generic
/// mana where the color is missing (CR 118.7c) changes anything: every reduction takes off what it can of each color left,
/// so the colored mana left after all of them, and what each kind takes in all, is the same in every order; generic-only
/// reductions and the "less to one" are subtractions from the generic mana, which commute. What changes is how much of each
/// color the colored-only ones take, `T`: each unit they take is one the spilling ones then miss and take off the generic mana
/// instead. All of them first takes the most, which is `reduced`'s; every other order takes `T` less by some amount, which
/// comes off the generic mana. The amounts an order can make are not only "colored-only first" and "spilling first": with
/// Morophon's {W}{U}{B}{R}{G}, Eluge's {U} and Avatar Aang's {W}{U}{B}{R}{G} on {W}{U}, Eluge then Morophon then Aang takes
/// one, between Morophon first's two and Aang first's none (`order_losses` test). So every order is found: as a set of
/// reductions applied so far, each next one taking what it can of what that set leaves, whatever order the set was applied in.
/// Identical reductions are one kind counted, and a kind is counted at most as many times as the cost has colored symbols:
/// a reduction applied once they are gone takes nothing, wherever it is put.
pub(super) fn order_losses(cost: &ManaCost, effects: &[CostDelta], split: &[bool]) -> Vec<u32> {
    let symbols: [u32; 5] = std::array::from_fn(|c| cost.symbols[Color::ALL[c].mana() as usize]);
    let colored_symbols: u32 = symbols.iter().sum();
    // Each effect's colored reduction, split as the summed reduction is (`split_reduction`): two-color hybrid symbols in the
    // summed reduction's order - by kind, in the order the kinds came, each kind's in the order of the effects - then {2/C}
    // symbols color by color, each color's in the order of the effects.
    let summed = effects.iter().fold(Hybrids::NONE, |h, e| h.plus(&e.less.hybrid));
    let mut kind_at: Vec<((Mana, Mana), usize)> = Vec::new();
    let mut start = 0usize;
    for (pair, n) in summed.kinds() {
        kind_at.push((pair, start));
        start += n as usize;
    }
    let hybrids = start;
    let mut twobrid_at = [0usize; 5];
    let mut start = hybrids;
    for (c, at) in twobrid_at.iter_mut().enumerate() {
        *at = start;
        start += effects.iter().map(|e| e.less.twobrid[c] as usize).sum::<usize>();
    }
    // (colored only, the amount of each color it takes off at most), the amounts capped at the cost's symbols.
    let mut kinds: Vec<(bool, [u32; 5], u32)> = Vec::new();
    let mut put = |only: bool, amounts: [u32; 5]| {
        let capped: [u32; 5] = std::array::from_fn(|c| amounts[c].min(symbols[c]));
        if capped == [0; 5] {
            return;
        }
        match kinds.iter_mut().find(|(o, a, _)| *o == only && *a == capped) {
            Some((_, _, n)) => *n = (*n + 1).min(colored_symbols),
            None => kinds.push((only, capped, 1)),
        }
    };
    for e in effects {
        let mut bits = Vec::new();
        for (pair, n) in e.less.hybrid.kinds() {
            let Some((_, at)) = kind_at.iter_mut().find(|(p, _)| *p == pair) else { continue };
            for _ in 0..n {
                bits.push(split.get(*at).copied().unwrap_or(false));
                *at += 1;
            }
        }
        for c in 0..5 {
            for _ in 0..e.less.twobrid[c] {
                bits.push(split.get(twobrid_at[c]).copied().unwrap_or(false));
                twobrid_at[c] += 1;
            }
        }
        let less = split_reduction(&e.less, &bits);
        put(false, std::array::from_fn(|c| reduction_of_type(&less, Color::ALL[c].mana())));
        put(true, e.less_colored);
    }
    if !kinds.iter().any(|k| k.0) || !kinds.iter().any(|k| !k.0) {
        return vec![0];
    }
    // Every count of each kind applied so far, as a mixed-radix index, with the amounts of `T` some order of them makes.
    let radix: Vec<usize> = kinds.iter().map(|k| k.2 as usize + 1).collect();
    let states: usize = radix.iter().product();
    let mut reached: Vec<Vec<u32>> = vec![Vec::new(); states];
    reached[0].push(0);
    let mut used = vec![0u32; kinds.len()];
    for state in 0..states {
        let mut rest = state;
        for (u, &r) in used.iter_mut().zip(&radix) {
            *u = (rest % r) as u32;
            rest /= r;
        }
        if reached[state].is_empty() {
            continue;
        }
        let left: [u32; 5] = std::array::from_fn(|c| symbols[c].saturating_sub(kinds.iter().zip(&used).map(|(k, &u)| k.1[c] * u).sum()));
        let mut step = 1usize;
        for (k, (kind, &u)) in kinds.iter().zip(&used).enumerate() {
            if u < kind.2 {
                let took = if kind.0 { (0..5).map(|c| kind.1[c].min(left[c])).sum() } else { 0 };
                let next = state + step;
                let from = reached[state].clone();
                let to = &mut reached[next];
                for t in from {
                    if !to.contains(&(t + took)) {
                        to.push(t + took);
                    }
                }
            }
            step *= radix[k];
        }
    }
    let taken = &reached[states - 1];
    let most = taken.iter().copied().max().unwrap_or(0);
    let mut losses: Vec<u32> = taken.iter().map(|&t| most - t).collect();
    losses.sort_unstable();
    losses.dedup();
    losses
}

/// The two-color hybrid symbols of `cost` a reduction `less` meets: a symbol with a half of a type whose reduction the
/// cost's plain symbols of that type do not absorb (CR 118.7c), by kind - how many of it the cost has - with the types of
/// its halves so met. How such a symbol was announced (CR 601.2b) decides whether the reduction takes it off or takes
/// generic mana instead (or, a reduction of colored mana only, nothing: `reach_with_colored` counts those in `less`).
pub(super) fn met_hybrids(cost: &ManaCost, less: &ManaCost) -> Vec<((Mana, Mana), u32, Vec<Mana>)> {
    let left = |m: Mana| reduction_of_type(less, m).saturating_sub(cost.symbols[m as usize]);
    cost.hybrid
        .kinds()
        .filter_map(|((a, b), n)| {
            let halves: Vec<Mana> = [a, b].into_iter().filter(|&m| left(m) > 0).collect();
            (!halves.is_empty()).then_some(((a, b), n, halves))
        })
        .collect()
}

/// How much mana of type `m` a reduction takes off (CR 118.7c-f): its plain symbols of that type, and its Phyrexian ones
/// of that color.
fn reduction_of_type(less: &ManaCost, m: Mana) -> u32 {
    let i = m as usize;
    less.symbols[i] + if i < 5 { less.phyrexian[i] } else { 0 }
}

/// What the reductions `less` and `colored` (`CostDelta::less_colored`) take off of each type together, as one reduction's
/// symbols: what decides which symbols of a cost they meet (`met_hybrids`, `announcements`), not what they take off.
pub(super) fn reach_with_colored(less: &ManaCost, colored: &[u32; 5]) -> ManaCost {
    let mut reach = *less;
    for (c, &n) in colored.iter().enumerate() {
        reach.symbols[Color::ALL[c].mana() as usize] += n;
    }
    reach
}

/// A cost with the reductions of colored mana only (`CostDelta::less_colored`) applied: up to that many of each color's
/// mana symbols taken off, and nothing else - not its generic mana where the color is missing (the wording sets CR
/// 118.7b-c aside), and no symbol still hybrid, monocolored hybrid or Phyrexian, which a reduction meets only as the color
/// it is announced as (CR 601.2b; `announcements`, `announce_hybrids`). Nothing goes below zero (CR 601.2f).
fn reduce_colored(mut cost: ManaCost, colored: &[u32; 5]) -> ManaCost {
    for (c, &n) in colored.iter().enumerate() {
        let m = Color::ALL[c].mana() as usize;
        cost.symbols[m] -= n.min(cost.symbols[m]);
    }
    cost
}

/// The ways the symbols a reduction meets could be announced (CR 601.2b), as costs, each a cost the cast could come to;
/// with no symbol met, the cost itself. `colored` is the reduction of colored mana only (`CostDelta::less_colored`), beside
/// `less`.
///
/// - A two-color hybrid symbol a reduction meets (`met_hybrids`) is left a hybrid symbol - announced as a half the reduction
///   then does not take, which takes generic mana instead, or nothing for a reduction of colored mana only - or announced
///   as a half the reduction takes, no more of a type than the reduction has of it.
/// - Monocolored hybrid symbols {2/W} (CR 107.4e, 118.13a): as many of each color as the reductions could still take off
///   announced as that color, and the rest left; and, where a reduction may take generic mana, each number of them
///   announced as {2} and the others as the color, since a {2} announced is generic mana a reduction takes off (CR 118.7a).
///   A symbol left is paid either way, which is never less than one of these (the color unreduced, or {2} the reduction
///   did not reach).
/// - Phyrexian symbols (CR 107.4f) not yet announced (paid with 2 life or with their color's mana): up to as many of each
///   color as the reductions could still take off announced as that color, and the rest left, to be paid with life or
///   with that mana unreduced.
/// - Hybrid Phyrexian symbols (CR 107.4f) not yet announced, first of all: up to as many of each pair as the reductions
///   could still take off of either color announced as mana - the two-color hybrid symbol, which is then announced as a
///   half as any other is - and the rest left, to be paid with life or with mana unreduced.
///
/// The first is the one each symbol is announced the most as a color the reductions take off.
fn announcements(cost: &ManaCost, less: &ManaCost, colored: &[u32; 5]) -> Vec<ManaCost> {
    let reach = reach_with_colored(less, colored);
    let mut hybrids = if cost.hybrid_phyrexian != [0; 10] {
        announced_hybrid_phyrexian(*cost, &reach).iter().flat_map(|c| announced_hybrids(c, &reach)).collect()
    } else {
        announced_hybrids(cost, &reach)
    };
    let generic = less.generic > 0 || less.symbols.iter().chain(&less.phyrexian).any(|&n| n > 0);
    if cost.twobrid != [0; 5] {
        hybrids = hybrids.into_iter().flat_map(|c| announced_twobrids(c, &reach, generic)).collect();
    }
    if cost.phyrexian != [0; 5] {
        hybrids = hybrids.into_iter().flat_map(|c| announced_phyrexian(c, &reach)).collect();
    }
    hybrids
}

/// What a reduction `reach` could still take off of type `m` beyond the symbols of that type `cost` has.
pub(super) fn room_for(cost: &ManaCost, reach: &ManaCost, m: Mana) -> u32 {
    reduction_of_type(reach, m).saturating_sub(cost.symbols[m as usize])
}

/// `announcements`' monocolored hybrid symbols of `cost`: per color, first as many as `reach` could still take off as the
/// color and the rest left; then, where a reduction may take generic mana (`generic`), each number of them as the color
/// and the others as {2}.
fn announced_twobrids(cost: ManaCost, reach: &ManaCost, generic: bool) -> Vec<ManaCost> {
    let mut out = vec![cost];
    for c in 0..5 {
        let k = cost.twobrid[c];
        if k == 0 {
            continue;
        }
        let m = Color::ALL[c].mana();
        out = out
            .into_iter()
            .flat_map(|now| {
                let taken = k.min(room_for(&now, reach, m));
                let mut first = now;
                first.twobrid[c] -= taken;
                first.symbols[m as usize] += taken;
                let mut ways = vec![first];
                if generic {
                    for as_color in (0..=k).rev() {
                        let mut way = now;
                        way.twobrid[c] = 0;
                        way.symbols[m as usize] += as_color;
                        way.add_generic(2 * (k - as_color));
                        if way != first {
                            ways.push(way);
                        }
                    }
                }
                ways
            })
            .collect();
    }
    out
}

/// `announcements`' Phyrexian symbols of `cost`: per color, each number of them up to what `reach` could still take off
/// announced as the color, the most first, and the rest left.
fn announced_phyrexian(cost: ManaCost, reach: &ManaCost) -> Vec<ManaCost> {
    let mut out = vec![cost];
    for c in 0..5 {
        let k = cost.phyrexian[c];
        if k == 0 {
            continue;
        }
        let m = Color::ALL[c].mana();
        out = out
            .into_iter()
            .flat_map(|now| {
                let most = k.min(room_for(&now, reach, m));
                (0..=most).rev().map(move |j| {
                    let mut way = now;
                    way.phyrexian[c] -= j;
                    way.symbols[m as usize] += j;
                    way
                })
            })
            .collect();
    }
    out
}

/// `announcements`' hybrid Phyrexian symbols of `cost`: per pair, each number of them up to what `reach` could still take
/// off of either of its colors announced as mana - its two-color hybrid symbol - the most first, and the rest left.
fn announced_hybrid_phyrexian(cost: ManaCost, reach: &ManaCost) -> Vec<ManaCost> {
    let mut out = vec![cost];
    for i in 0..10 {
        let k = cost.hybrid_phyrexian[i];
        if k == 0 {
            continue;
        }
        let (a, b) = ManaCost::hybrid_phyrexian_pair(i);
        out = out
            .into_iter()
            .flat_map(|now| {
                let most = k.min(u8::try_from(room_for(&now, reach, a) + room_for(&now, reach, b)).unwrap_or(u8::MAX));
                (0..=most).rev().map(move |j| {
                    let mut way = now;
                    way.hybrid_phyrexian[i] -= j;
                    way.hybrid.add((a, b), u32::from(j));
                    way
                })
            })
            .collect();
    }
    out
}

/// `announcements`' two-color hybrid symbols of `cost` a reduction `less` meets (`met_hybrids`): of each kind met, each
/// number announced as each half the reduction still has room for, the most first (of the first half, then the second),
/// and the rest left. Symbols of a kind are alike, so each way is listed once, however many of them there are.
fn announced_hybrids(cost: &ManaCost, less: &ManaCost) -> Vec<ManaCost> {
    let met = met_hybrids(cost, less);
    if met.is_empty() {
        return vec![*cost];
    }
    fn go(less: &ManaCost, met: &[((Mana, Mana), u32, Vec<Mana>)], at: usize, now: ManaCost, out: &mut Vec<ManaCost>) {
        let Some((pair, n, halves)) = met.get(at) else {
            out.push(now);
            return;
        };
        let room = |cost: &ManaCost, m: Mana| reduction_of_type(less, m).saturating_sub(cost.symbols[m as usize]);
        let first = halves[0];
        for j in (0..=(*n).min(room(&now, first))).rev() {
            let mut as_first = now;
            as_first.hybrid.remove_n(*pair, j);
            as_first.symbols[first as usize] += j;
            let Some(&second) = halves.get(1) else {
                go(less, met, at + 1, as_first, out);
                continue;
            };
            for k in (0..=(n - j).min(room(&as_first, second))).rev() {
                let mut next = as_first;
                next.hybrid.remove_n(*pair, k);
                next.symbols[second as usize] += k;
                go(less, met, at + 1, next, out);
            }
        }
    }
    let mut out = Vec::new();
    go(less, &met, 0, *cost, &mut out);
    out
}

/// A cost reduced by an amount of mana (CR 118.7): its generic part takes generic mana off only (118.7a); each colored
/// or colorless symbol takes off one mana of that type, and one the cost has none of (118.7b), or has fewer of (118.7c-d),
/// takes off generic mana instead; a Phyrexian symbol takes off mana of its color (118.7f). Nothing goes below zero
/// (CR 601.2f). A hybrid symbol of the cost is announced as one of its halves before the reductions (CR 601.2b): one a
/// reduction meets is announced first (`announce_hybrids`, `announcements`), and one still a hybrid symbol here meets none.
#[cfg(test)]
fn reduce(cost: ManaCost, by: &ManaCost) -> ManaCost {
    reduce_losing(cost, by, 0)
}

/// `reduce`, with `lost` less generic mana taken off: what a colored reduction takes off generic mana for a missing color is
/// that much less where a reduction of colored mana only took the color first in an order the player chose (`order_losses`,
/// which never makes `lost` more than that).
fn reduce_losing(mut cost: ManaCost, by: &ManaCost, lost: u32) -> ManaCost {
    // A hybrid symbol in a reduction is split by the payer as the reduction is applied (CR 118.7e): the callers split it
    // (`split_reduction`); one that reaches here unsplit is taken at its first half.
    let by = &split_reduction(by, &[]);
    let mut excess = by.generic;
    for i in 0..6 {
        let mut n = by.symbols[i];
        if i < 5 {
            n += by.phyrexian[i];
        }
        let off = n.min(cost.symbols[i]);
        cost.symbols[i] -= off;
        excess += n - off;
    }
    cost.generic = cost.generic.saturating_sub(excess.saturating_sub(lost));
    cost
}

/// The least mana a spell could be cast for with this base cost, for the advice that a cast that cannot be paid is
/// not offered (CR 601.2, 118.3): X at the least it may be (0, or 1 where it can't be 0), no kicker, the cheapest modes it must choose, Phyrexian symbols paid with
/// life where the life total allows. `targets` are the candidate it would be announced with, where its target is announced
/// with the cast, or none (CR 601.2c, 601.2f). `earlier` is what is announced before them where it is not the cheapest
/// (`Earlier::NONE`): the modes, X, kicker, optional cost and splices of an announcement whose targets are judged with it.
///
/// One for each way the hybrid symbols a reduction meets could be announced (`announcements`): the cast may be paid if any is.
#[allow(clippy::too_many_arguments)]
pub(super) fn least_cost(
    cx: &Cx,
    available: &Available,
    player: PlayerId,
    card: ObjectId,
    def: &CardDef,
    base: ManaCost,
    share: Share,
    targets: &[Target],
    earlier: &Earlier,
    taking: &dyn Fn() -> bool,
    covered: &mut dyn FnMut(ManaCost) -> bool,
) -> bool {
    least_cost_parts(cx, available, player, card, def, base, share, targets, earlier, taking, &mut |cost, least| covered(at_least(cost, least)))
}

/// The share of a total that is the spell's mana cost (CR 601.2f) as the advice judges it, with what a rule its caster has
/// that reaches only it lets be spent on it (`mana_cost_share_judged`, CR 609.4b); `NO_SHARE` where the spell is not cast
/// for its mana cost or no such rule applies.
pub(crate) type Share = (AnyMana, ManaCost);
pub(crate) const NO_SHARE: Share = (AnyMana::No, ManaCost::ZERO);

/// `least_cost` with the least the total may come to (`CostDelta::at_least`, Trinisphere) not yet applied but returned, for a
/// cast whose own reductions (emerge, harmonize) are still to come: the least is applied after every reduction, as the cast
/// applies it (CR 601.2f).
#[allow(clippy::too_many_arguments)]
pub(super) fn least_cost_parts(
    cx: &Cx,
    available: &Available,
    player: PlayerId,
    card: ObjectId,
    def: &CardDef,
    base: ManaCost,
    share: Share,
    targets: &[Target],
    earlier: &Earlier,
    taking: &dyn Fn() -> bool,
    covered: &mut dyn FnMut(ManaCost, u8) -> bool,
) -> bool {
    // "X can't be 0" (CR 107.3a): X at 1, and no cast at all for a cost where X could only be 0 (CR 107.3b), as `cast`
    // refuses it.
    if !crate::x_rules::defines(def.x_rule) && x_only_zero(def.x_cant_be_zero, def.cost.x, base.x) {
        return false;
    }
    // "Spend only black mana on X" (CR 107.3, 601.2h): X's generic mana only that mana may pay (`ManaCost::plus_x`).
    let mut cost = at_least_x(base.with_x_mana(spell_x_mana(cx, card, def)), def.x_cant_be_zero);
    // The X announced, where it is more than the least (CR 107.3a, 601.2b).
    let more_x = u32::from(earlier.x.saturating_sub(least_x(def.x_cant_be_zero)));
    cost = cost.plus_x(more_x * u32::from(base.x), cost.x_mana);
    cost.add_generic(more_x * u32::from(def.additional_cost.map_or(0, |c| c.bends().x)));
    // The kicker, the optional additional cost and the cards spliced onto it, where they are announced (CR 601.2b, 601.2f).
    if let Some(k) = def.kicker.filter(|_| earlier.kicks > 0) {
        let Some(kicked) = kicker_total(cost, k, earlier.kicks) else { return false };
        cost = kicked;
    }
    if let Some(optional) = def.optional_cost.filter(|_| earlier.paid) {
        cost = cost.plus(&optional.cost.mana);
    }
    cost = cost.plus(&earlier.splice);
    if let Some(extra) = def.additional_cost {
        cost = cost.plus(&extra.mana);
        // A waterbend cost (CR 701.67a-b) is mana too, its X at the least X announced (CR 107.3a).
        let bend = extra.bends();
        cost.add_generic(bend.generic + u32::from(bend.x) * least_x(def.x_cant_be_zero));
    }
    // CR 601.2b: an additional cost that is one of several ("behold a Jace or pay {1}") costs at least the mana of the
    // cheapest of them that can be paid otherwise.
    if let Some(cheapest) = def
        .additional_choice
        .iter()
        .filter(|c| can_pay_other(cx, card, player, &c.cost))
        .map(|c| c.cost.mana)
        .min_by_key(|m| m.mana_value())
    {
        cost = cost.plus(&cheapest);
    }
    if let (Some(modal), Some(mask)) = (def.modal, earlier.modes) {
        // The modes announced, with their costs (CR 601.2b, 702.172a, 702.120a).
        let Some(moded) = modal_cost(modal, mask, cost) else { return false };
        cost = moded;
    } else if let Some(modal) = def.modal {
        let mut costs: Vec<ManaCost> = modal.modes.iter().map(|m| m.cost).collect();
        costs.sort_by_key(|c| c.mana_value());
        // One mode to choose: the cheapest the player could pay for - Three Steps Ahead's {3} when its {1}{U} would need
        // a second blue.
        if modal.min <= 1
            && let Some(i) = costs.iter().position(|&c| {
                finish(cx, available, player, card, def, cost.plus(&c), targets, earlier.spell.as_ref(), taking, &mut |total, least| spell_covers(cx, available, player, card, def, &at_least(total, least), share, earlier.x, taking))
            })
        {
            costs.swap(0, i);
        }
        for c in costs.into_iter().take(modal.min.max(1) as usize) {
            cost = cost.plus(&c);
        }
    }
    // "Costs {1} less for each permanent sacrificed this way": as little as sacrificing every permanent that could be.
    let off = match def.additional_cost {
        Some(c) if c.less_each() > 0 && c.parts.measures_x() => {
            crate::pay::offer::spell_measured_most(cx, card, player, c.parts.iter()) * u32::from(c.less_each())
        }
        _ => 0,
    };
    // "Costs {2} less for each card exiled this way" (`PayRule::less`): as little as exiling every card that could be.
    let off = off + def.additional_cost.map_or(0, |c| most_less(cx, player, card, &c));
    finish(cx, available, player, card, def, cost, targets, earlier.spell.as_ref(), taking, &mut |mut cost, least| {
        cost.generic = cost.generic.saturating_sub(off);
        covered(cost, least)
    })
}

/// `least_cost`'s Phyrexian symbols paid with life where the life total allows, and the cost changes applied.
/// Whether `covered` holds for one of the totals (with the least each may come to, not yet applied).
#[allow(clippy::too_many_arguments)]
fn finish(
    cx: &Cx,
    available: &Available,
    player: PlayerId,
    card: ObjectId,
    def: &CardDef,
    cost: ManaCost,
    targets: &[Target],
    announced: Option<&Obj>,
    taking: &dyn Fn() -> bool,
    covered: &mut dyn FnMut(ManaCost, u8) -> bool,
) -> bool {
    phyrexian_with_life(cx, player, cost, 0, Some(CostFor::Spell), &|| taking() || spell_takes(cx, player, card, def), &mut |cost, _| {
        // A face cast from the hand (an Adventure, an Omen, a half, a back face) is judged as that face (CR 716.4, 721.3a,
        // 709.3, 712.6a).
        change_any(cx, &available.changers, player, Costed::Spell(card), cost, face_of(cx, card, def), targets, announced, &mut *covered)
    })
}

/// Whether `f` holds for `cost` with as many of its Phyrexian symbols paid with 2 life each as `player`'s life total allows
/// beside `other_life` the rest of the cost pays (CR 107.4f, 119.4: a payment of life the life total covers, down to 0),
/// and the others paid with mana - a Phyrexian symbol with its color's, a hybrid Phyrexian one with either color's (its
/// two-color hybrid symbol): the least mana it could be announced to cost (advice; `announce_life` asks the real choice),
/// with the life its symbols take. Paying more of them with life never asks more mana, so only which are paid with life is
/// open: where the life covers some but not all and they are not all alike, each choice of how many of each kind is tried,
/// and `f` holds if it holds for one. `paid` is what the cost is paid for (`payable_life_for`).
///
/// The life is only announced as the cost is (CR 601.2b) and paid with the rest of it (601.2h), after the mana abilities'
/// window (601.2g) and, in the order the payer chooses, the cost's other parts: where what may be paid now falls short, the
/// life they could pay by then is counted (`life_by_payment`: a life gain, a ban or a life total that can't change taken
/// away, by a mana ability or by the cost's own taking of a permanent, `takes`).
pub(crate) fn phyrexian_with_life(cx: &Cx, player: PlayerId, cost: ManaCost, other_life: u32, paid: Option<CostFor>, takes: &dyn Fn() -> bool, f: &mut dyn FnMut(ManaCost, u32) -> bool) -> bool {
    if !cost.has_phyrexian() {
        return f(cost, 0);
    }
    let total = cost.phyrexian_symbols();
    let now = i64::from(payable_life_for(cx, player, paid)) - i64::from(other_life);
    let life = if now >= 2 * i64::from(total) { now } else { life_by_payment(cx, player, paid, takes) - i64::from(other_life) };
    let with_life = (life.max(0) / 2).min(i64::from(total)) as u32;
    // How many symbols of each kind: the five colors' Phyrexian symbols, then the ten pairs' hybrid ones.
    let counts: [u32; 15] = std::array::from_fn(|k| if k < 5 { cost.phyrexian[k] } else { u32::from(cost.hybrid_phyrexian[k - 5]) });
    // The cost once `life_of` of each kind are paid with life and the rest with mana.
    let announced = |life_of: &[u32; 15]| -> ManaCost {
        let mut out = cost;
        for c in 0..5 {
            out.symbols[Color::ALL[c].mana() as usize] += counts[c] - life_of[c];
        }
        out.phyrexian = [0; 5];
        out.hybrid_phyrexian = [0; 10];
        for i in 0..10 {
            out.hybrid.add(ManaCost::hybrid_phyrexian_pair(i), counts[5 + i] - life_of[5 + i]);
        }
        out
    };
    let kinds = counts.iter().filter(|&&n| n > 0).count();
    if with_life == 0 || with_life == total || kinds == 1 {
        let life_of: [u32; 15] = std::array::from_fn(|k| if with_life == 0 { 0 } else { counts[k].min(with_life) });
        return f(announced(&life_of), 2 * with_life);
    }
    // Each split of `left` symbols paid with life among the kinds from `k` on.
    fn split(counts: &[u32; 15], k: usize, left: u32, life_of: &mut [u32; 15], each: &mut dyn FnMut(&[u32; 15]) -> bool) -> bool {
        if k == 15 {
            return left == 0 && each(life_of);
        }
        let rest: u32 = counts[k + 1..].iter().sum();
        let least = left.saturating_sub(rest);
        (least..=counts[k].min(left)).rev().any(|here| {
            life_of[k] = here;
            split(counts, k + 1, left - here, life_of, each)
        })
    }
    split(&counts, 0, with_life, &mut [0; 15], &mut |life_of| f(announced(life_of), 2 * with_life))
}

/// "Pay life equal to its mana value rather than pay its mana cost" (CR 118.9, 119.4): the life, as a cost, for a card or the
/// face of it cast, its X counted as 0 (CR 107.3). Bolas's Citadel's rule and Inside Information's permission pay it.
pub(crate) fn life_for_mana_value(def: &CardDef) -> Cost {
    Cost::pay_life(def.cost.mana_value())
}

/// Totals for the extra costs a payment keeps apart (`Bill::extra`). Permanent selection and payment use the original costs;
/// combining their filters or actions here would lose their identity. `None` where the two can't be held as one total
/// (`Cost::try_and`: more parts between them than a cost holds, `PayParts::MOST`), which no cast of a card implemented
/// reaches (docs/known-issues.md, KI-129): the action can't be paid then, and is taken back, never judged by less than it asks.
pub(crate) fn add_extra_totals(mut a: Cost, mut b: Cost) -> Option<Cost> {
    // The aggregate is only advice and mana accounting. The costs scheduled apart retain each choice and its filter.
    a.parts = a.parts.without_chosen_permanents();
    b.parts = b.parts.without_chosen_permanents();
    a.try_and(b)
}

/// The cost of choosing these modes on top of `base` (CR 601.2f): each mode's own cost (spree, CR 702.172a), and the
/// escalate cost once for each mode beyond the first (CR 702.120a). `None` where a count kept in a byte would pass it
/// (`ManaCost::times`), which no printed mode or escalate cost comes to: never a smaller cost.
pub(super) fn modal_cost(modal: &ModalDef, mask: u32, base: ManaCost) -> Option<ManaCost> {
    let mut cost = base;
    for (i, mode) in modal.modes.iter().enumerate() {
        cost = cost.plus(&mode.cost.times(u32::from(modal.times(mask, i)))?);
    }
    Some(cost.plus(&escalate_cost(modal, mask)?.mana))
}

/// The escalate cost of a choice of modes (CR 702.120a): paid once for each mode beyond the first. `None` as `Cost::times`.
pub(super) fn escalate_cost(modal: &ModalDef, mask: u32) -> Option<Cost> {
    match modal.escalate {
        Some(escalate) => escalate.times(u32::from(modal.chosen(mask)).saturating_sub(1)),
        None => Some(Cost::NONE),
    }
}

/// A cost with a kicker with {X} paid for the X announced, `n` (CR 702.33a, 107.3): the rest of the kicker (`rest`) once
/// and `per` generic mana for each X, when `n` is not 0.
fn kicker_x_total(base: ManaCost, rest: ManaCost, per: u32, n: u32) -> ManaCost {
    if n == 0 {
        return base;
    }
    let total = base.plus(&rest);
    // The kicker's X, which what restricts the spell's X restricts (`ManaCost::x_mana`: Emblazoned Golem's).
    total.plus_x(n * per, total.x_mana)
}

/// The total cost once X is announced as `n` (CR 601.2b, 107.3a), before the targets and the cost changes (CR 601.2c,
/// 601.2f): what the cast, the activation and the special action take as their cost, and what the advice of how much X
/// could be paid starts from (`most_affordable_x`).
pub fn x_total(c: &XCost, n: u32) -> ManaCost {
    match c.kicker {
        Some(rest) => kicker_x_total(c.base, rest, c.per, n),
        None => {
            // What a cost paid instead was reduced by that its own generic mana could not take, off X's (CR 118.7a).
            let xs = n * c.per;
            c.base.plus_x(xs - xs.min(c.less), c.base.x_mana)
        }
    }
}

/// A cost with its kicker paid `n` times (CR 702.33, 601.2f): every symbol of the kicker `n` times over - hybrid, Phyrexian and
/// the rest alike, any number of them (`ManaCost::times`, `plus`). A kicker with {X} in it is paid once for the X announced,
/// which is `n`, so it adds that much generic mana (and its other symbols once, when n is not 0). `None` where a count kept
/// in a byte would pass it (`ManaCost::times`), which no printed kicker comes to: never a smaller cost.
pub(super) fn kicker_total(base: ManaCost, k: Kicker, n: u32) -> Option<ManaCost> {
    if k.cost.x > 0 {
        return Some(kicker_x_total(base, ManaCost { x: 0, ..k.cost }, u32::from(k.cost.x), n));
    }
    Some(base.plus(&k.cost.times(n)?))
}

/// The generic mana `player`'s total could most come down by for the parts of `cost` that take something off it (`PayRule::less`)
/// and take nothing a mana ability could have used first (not those that tap, `tapped_less`), right now, for casting `card`: of
/// what each may take, the most it may that are worth the most. What it comes down by is not known until the player has chosen,
/// so this is only what makes the cast look payable (advice).
pub(crate) fn most_less(cx: &Cx, player: PlayerId, card: ObjectId, cost: &Cost) -> u32 {
    let asker = Asker::spell(card, player);
    cost.parts.lessening().filter(|(_, p)| p.rule.does.act != pay::Act::Tap).map(|(_, part)| {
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
    cost.parts.lessening().filter(|(_, p)| p.rule.does.act == pay::Act::Tap).flat_map(|(_, part)| {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_generic_reduction_takes_only_generic_mana_off() {
        // CR 118.7a: {2} off {1}{W}{W} leaves {W}{W}, never touching the white.
        assert_eq!(reduce(mana("{1}{W}{W}"), &mana("{2}")), mana("{W}{W}"));
    }

    #[test]
    fn a_colored_reduction_takes_its_own_color_off_and_the_rest_from_generic() {
        // CR 702.193b, 118.7: {3}{W}{W} off {5}{W}{W} is {W}{W} off the white and {3} off the generic.
        assert_eq!(reduce(mana("{5}{W}{W}"), &mana("{3}{W}{W}")), mana("{2}"));
        // CR 118.7b: blue the cost does not have comes off its generic mana.
        assert_eq!(reduce(mana("{3}{R}"), &mana("{U}")), mana("{2}{R}"));
        // CR 118.7c: more white than the cost has; the excess comes off its generic mana.
        assert_eq!(reduce(mana("{2}{W}"), &mana("{W}{W}")), mana("{1}"));
        // CR 118.7d: colorless likewise.
        assert_eq!(reduce(mana("{2}{C}"), &mana("{C}{C}")), mana("{1}"));
        // CR 118.7f: a Phyrexian symbol takes off mana of its color.
        assert_eq!(reduce(mana("{1}{G}"), &mana("{G/P}")), mana("{1}"));
    }

    /// CR 118.7e: a reduction by hybrid mana is split by the payer, one half of each symbol: {2}{G/W} off {3}{G}{W} is
    /// {2}{G} or {2}{W} off, by the half chosen; {2/R} is {R} or {2} of generic mana.
    #[test]
    fn a_reduction_by_hybrid_mana_is_split_by_the_payer() {
        let by = mana("{2}{G/W}");
        assert_eq!(reduce(mana("{3}{G}{W}"), &split_reduction(&by, &[false])), mana("{1}{W}"));
        assert_eq!(reduce(mana("{3}{G}{W}"), &split_reduction(&by, &[true])), mana("{1}{G}"));
        assert_eq!(reduce(mana("{3}{R}"), &split_reduction(&mana("{2/R}"), &[false])), mana("{3}"));
        assert_eq!(reduce(mana("{3}{R}"), &split_reduction(&mana("{2/R}"), &[true])), mana("{1}{R}"));
        // Unsplit, the first half: never a panic.
        assert_eq!(reduce(mana("{3}{G}{W}"), &by), mana("{1}{W}"));
    }

    #[test]
    fn a_reduction_takes_nothing_below_zero() {
        // CR 601.2f: the mana is reduced to nothing, {0}, and no further.
        assert_eq!(reduce(mana("{1}{U}"), &mana("{3}{U}{U}")), ManaCost::ZERO);
    }

    const WUBRG: [u32; 5] = [1, 1, 1, 1, 1];

    /// "This effect reduces only the amount of colored mana you pay" (CostDelta::less_colored): up to one of each color off
    /// the cost's mana of that color, and what the cost has too little of is lost, never taken off its generic mana - the
    /// wording sets CR 118.7b-c aside.
    #[test]
    fn a_reduction_of_colored_mana_only_never_takes_generic_mana() {
        // Morophon's ruling: {4}{R}{W}{W} costs {4}{W}.
        assert_eq!(reduced(mana("{4}{R}{W}{W}"), &ManaCost::ZERO, &WUBRG, 0), mana("{4}{W}"));
        // Bard Class's ruling: {R}{G} less makes {2}{G} cost {2}; Edgewalker's {W}{B} makes {1}{W} cost {1}; Ragemonger's
        // {B}{R} makes {2}{R} cost {2}.
        assert_eq!(reduced(mana("{2}{G}"), &ManaCost::ZERO, &[0, 0, 0, 1, 1], 0), mana("{2}"));
        assert_eq!(reduced(mana("{1}{W}"), &ManaCost::ZERO, &[1, 0, 1, 0, 0], 0), mana("{1}"));
        assert_eq!(reduced(mana("{2}{R}"), &ManaCost::ZERO, &[0, 0, 1, 1, 0], 0), mana("{2}"));
        // The whole cost covered; nothing below zero (CR 601.2f); colorless mana is no color.
        assert_eq!(reduced(mana("{W}{U}{B}{R}{G}"), &ManaCost::ZERO, &WUBRG, 0), ManaCost::ZERO);
        assert_eq!(reduced(mana("{3}{C}"), &ManaCost::ZERO, &WUBRG, 0), mana("{3}{C}"));
        // Two of them take two of each (Edgewalker's ruling: cumulative).
        assert_eq!(reduced(mana("{1}{W}{W}{W}"), &ManaCost::ZERO, &[2, 2, 2, 2, 2], 0), mana("{1}{W}"));
        // An increase comes first (CR 601.2f): {1}{W} under "{B} more" is {1}{W}{B}, and both colors come off.
        assert_eq!(reduced(mana("{1}{W}").plus(&mana("{B}")), &ManaCost::ZERO, &WUBRG, 0), mana("{1}"));
        // X is generic mana (CR 107.4b): {X}{R} for X = 3 costs {3}.
        assert_eq!(reduced(mana("{R}").plus_x(3, XMana::ANY), &ManaCost::ZERO, &WUBRG, 0), mana("{3}"));
        // Beside a generic reduction, which takes generic mana as ever (CR 118.7a).
        assert_eq!(reduced(mana("{3}{W}"), &mana("{1}"), &WUBRG, 0), mana("{2}"));
    }

    /// CR 601.2f: the player applies cost reductions in any order. Only between a reduction of colored mana only and a
    /// colored one that takes generic mana where the color is missing (CR 118.7c: Avatar Aang's {W}{U}{B}{R}{G}) does the
    /// order change the total: {6}{W} is {1} with Morophon's applied first ({6}, then the other's five off the generic) and
    /// {2} the other way ({W} and four generic off, then nothing). The colored mana left is the same either way.
    #[test]
    fn a_reduction_of_colored_mana_only_is_applied_before_one_that_takes_generic_mana() {
        let aang = mana("{W}{U}{B}{R}{G}");
        assert_eq!(reduced(mana("{6}{W}"), &aang, &WUBRG, 0), mana("{1}"));
        assert_eq!(reduced(mana("{3}{W}{W}{U}"), &aang, &WUBRG, 0), ManaCost::ZERO);
        assert_eq!(reduced(mana("{W}{W}{W}"), &aang, &WUBRG, 0), mana("{W}"));
    }

    /// CR 601.2f: "If multiple cost reductions apply, the player may apply them in any order." The generic mana each order
    /// takes off less than the cheapest (`order_losses`), and the totals those make.
    #[test]
    fn the_orders_of_a_colored_only_and_a_spilling_reduction() {
        let morophon = CostDelta::less_colored_only(mana("{W}{U}{B}{R}{G}"));
        let aang = CostDelta::less_mana(mana("{W}{U}{B}{R}{G}"));
        let eluge = CostDelta::less_mana(mana("{U}"));
        let edgewalker = CostDelta::less_colored_only(mana("{W}{B}"));
        let generic = CostDelta::less(1);
        // Two orders, two totals: {6}{W} is {1} with Morophon first, {2} with Aang first.
        assert_eq!(order_losses(&mana("{6}{W}"), &[morophon, aang], &[]), [0, 1]);
        assert_eq!(reduced_in_order(mana("{6}{W}"), &aang.less, &WUBRG, 1, 0), mana("{2}"));
        // The order the effects were added in is no order of applying them.
        assert_eq!(order_losses(&mana("{6}{W}"), &[aang, morophon], &[]), [0, 1]);
        // Not only the two ends: on {W}{U}, Eluge then Morophon then Aang takes one between Morophon first's two and Aang
        // first's none.
        assert_eq!(order_losses(&mana("{5}{W}{U}"), &[morophon, eluge, aang], &[]), [0, 1, 2]);
        // Two Edgewalkers and Aang on {W}{W}: both first, or one first, or Aang first (one either way).
        assert_eq!(order_losses(&mana("{4}{W}{W}"), &[edgewalker, edgewalker, aang], &[]), [0, 1]);
        // Ten Edgewalkers count as many as the cost has colored symbols: the rest take nothing wherever they are.
        assert_eq!(order_losses(&mana("{4}{W}"), &[edgewalker; 10].iter().copied().chain([aang]).collect::<Vec<_>>(), &[]), [0, 1]);
        // Nothing to order: no colored-only reduction, no spilling one, or none of the colors they share in the cost; a
        // generic reduction commutes with every other.
        assert_eq!(order_losses(&mana("{6}{W}"), &[aang, generic], &[]), [0]);
        assert_eq!(order_losses(&mana("{6}{W}"), &[morophon, generic], &[]), [0]);
        assert_eq!(order_losses(&mana("{6}{C}"), &[morophon, aang], &[]), [0]);
        assert_eq!(order_losses(&mana("{6}{G}"), &[edgewalker, aang], &[]), [0]);
        // A reduction by hybrid mana is split by the payer (CR 118.7e): {W/U} split as {W}, its first half, meets Morophon on
        // {W}; as {U}, it doesn't.
        let hybrid = CostDelta::less_mana(mana("{W/U}"));
        assert_eq!(order_losses(&mana("{6}{W}"), &[morophon, hybrid], &[true]), [0]);
        assert_eq!(order_losses(&mana("{6}{W}"), &[morophon, hybrid], &[false]), [0, 1]);
        // Hybrid reductions of two kinds from three effects are split as the summed reduction lists them: by kind, in the
        // order the kinds came ({W/U}{W/U}{B/G}), the first {W/U} the first effect's.
        let other = CostDelta::less_mana(mana("{B/G}"));
        assert_eq!(order_losses(&mana("{6}{W}"), &[hybrid, other, hybrid, morophon], &[false, true, true]), [0, 1]);
        assert_eq!(order_losses(&mana("{6}{W}"), &[hybrid, other, hybrid, morophon], &[true, false, true]), [0, 1]);
        assert_eq!(order_losses(&mana("{6}{W}"), &[hybrid, other, hybrid, morophon], &[true, true, true]), [0]);
    }

    /// The totals a cost could come to under the reductions `less` and `colored`, each announcement reduced.
    fn totals(cost: &str, less: &ManaCost, colored: &[u32; 5]) -> Vec<String> {
        let mut out: Vec<String> = announcements(&mana(cost), less, colored).into_iter().map(|c| reduced(c, less, colored, 0).to_string()).collect();
        out.sort();
        out.dedup();
        out
    }

    /// CR 601.2b, 601.2f: the symbols whose payment the player announces are announced before the total cost is
    /// determined, so a reduction of colored mana only takes off the color each is announced as - Morophon's ruling:
    /// {2}{W/U}{W/U} announced as {2}{W}{U} costs {2}; a {2/W} announced as {W} (CR 107.4e, 118.13a) and a {W/P} paid with
    /// mana (CR 107.4f) are white mana of the total cost. What is announced otherwise is not reduced, and nothing comes
    /// off generic mana. The first announcement is the most reduced (the menu's total).
    #[test]
    fn a_reduction_of_colored_mana_only_meets_the_symbols_announced_as_its_colors() {
        let none = ManaCost::ZERO;
        assert_eq!(totals("{2}{W/U}{W/U}", &none, &WUBRG), ["{2}", "{2}{W/U}", "{2}{W/U}{W/U}"]);
        assert_eq!(reduced(announcements(&mana("{2}{W/U}{W/U}"), &none, &WUBRG)[0], &none, &WUBRG, 0), mana("{2}"));
        // Only one white: {W/U}{W/U} under {W} alone is {W/U} or both.
        assert_eq!(totals("{W/U}{W/U}", &none, &[1, 0, 0, 0, 0]), ["{W/U}", "{W/U}{W/U}"]);
        // {2/W}: as {W} it is reduced to nothing (as {2} it would not be reduced, which no one pays rather than nothing).
        assert_eq!(totals("{2/W}", &none, &WUBRG), ["{0}"]);
        assert_eq!(totals("{2/W}{2/W}", &none, &WUBRG), ["{2/W}"]);
        assert_eq!(reduced(announcements(&mana("{2/W}"), &none, &WUBRG)[0], &none, &WUBRG, 0), ManaCost::ZERO);
        // Reaper King, every symbol announced as its color: free.
        assert_eq!(reduced(announcements(&mana("{2/W}{2/U}{2/B}{2/R}{2/G}"), &none, &WUBRG)[0], &none, &WUBRG, 0), ManaCost::ZERO);
        // {W/P}: paid with mana it is white mana reduced to nothing; left, it is paid with 2 life (or unreduced).
        assert_eq!(totals("{1}{W/P}", &none, &WUBRG), ["{1}", "{1}{W/P}"]);
        // A plain {W} takes the reduction first; the Phyrexian symbol is then paid as ever.
        assert_eq!(totals("{W}{W/P}", &none, &[1, 0, 0, 0, 0]), ["{W/P}"]);
    }

    /// CR 601.2b, 118.7a: a {2/W} announced as {2} is generic mana a generic reduction takes off - {2/W} under "{1} less" can
    /// cost {1} - and one announced as {W} is white mana a colored one takes off.
    #[test]
    fn a_monocolored_hybrid_symbol_is_announced_as_what_a_reduction_takes() {
        let none = [0; 5];
        assert_eq!(totals("{2/W}", &mana("{1}"), &none), ["{1}", "{2/W}", "{W}"]);
        // Avatar Aang's {W}{U}{B}{R}{G}, which takes generic mana where a color is missing: Spectral Procession's
        // {2/W}{2/W}{2/W} announced {4}{W} is free.
        assert!(totals("{2/W}{2/W}{2/W}", &mana("{W}{U}{B}{R}{G}"), &none).contains(&"{0}".to_string()));
    }

    #[test]
    fn a_least_total_is_made_up_with_generic_mana_and_keeps_the_colored_symbols() {
        // CR 601.2f, Trinisphere: {B} comes to {2}{B}, {1}{B} to {2}{B}, {0} to {3}.
        assert_eq!(at_least(mana("{B}"), 3), mana("{2}{B}"));
        assert_eq!(at_least(mana("{1}{B}"), 3), mana("{2}{B}"));
        assert_eq!(at_least(ManaCost::ZERO, 3), mana("{3}"));
        // A total of three or more is left as it is, and no least (0) changes nothing.
        assert_eq!(at_least(mana("{W}{U}{B}"), 3), mana("{W}{U}{B}"));
        assert_eq!(at_least(mana("{5}{R}"), 3), mana("{5}{R}"));
        assert_eq!(at_least(mana("{U}"), 0), mana("{U}"));
    }

    /// CR 118.7c, 601.2b: a {U} reduction the cost's {U} symbols don't absorb meets a hybrid symbol with a blue half, which
    /// may be announced as blue - and then is reduced to nothing - or as its other half, and the reduction takes generic mana
    /// instead. The totals the cast could come to are each announcement's: Expansion's {U/R}{U/R} under two is free; with
    /// {U/R} and {U/B} under one, either may be the one taken off.
    #[test]
    fn a_colored_reduction_meets_a_hybrid_symbol_announced_as_that_color() {
        let less = |n: u32| ManaCost { symbols: [0, n, 0, 0, 0, 0], ..ManaCost::ZERO };
        let totals = |cost: &str, n: u32| {
            let mut out: Vec<String> = announcements(&cantrip_api::mana(cost), &less(n), &[0; 5]).into_iter().map(|c| reduce(c, &less(n)).to_string()).collect();
            out.sort();
            out.dedup();
            out
        };
        assert_eq!(totals("{U/R}{U/R}", 2), ["{0}", "{U/R}", "{U/R}{U/R}"]);
        assert_eq!(totals("{1}{U/R}", 2), ["{0}", "{U/R}"]);
        assert_eq!(totals("{2}{U}{U/R}", 2), ["{1}{U/R}", "{2}"]);
        assert_eq!(totals("{R}{W/B}", 1), ["{W/B}{R}"], "no symbol a blue half pays");
        assert_eq!(totals("{1}{U/R}{U/B}", 1), ["{1}{U/B}", "{1}{U/R}", "{U/R}{U/B}"], "either may be taken off, or neither");
        // A symbol still hybrid meets no reduction.
        assert_eq!(reduce(cantrip_api::mana("{U/R}{U/R}"), &less(2)), cantrip_api::mana("{U/R}{U/R}"));
    }

    /// Mind Spring with X = 254, {254}{U}{U}, under 300 flooded lands (Eluge: 255 {U} and the next 45 as generic): free.
    #[test]
    fn a_blue_reduction_past_255_takes_generic_mana() {
        let cost = ManaCost { generic: 254, symbols: [0, 2, 0, 0, 0, 0], ..ManaCost::ZERO };
        let less = ManaCost { generic: 45, symbols: [0, 255, 0, 0, 0, 0], ..ManaCost::ZERO };
        assert_eq!(reduce(cost, &less), ManaCost::ZERO);
        assert_eq!(reduce(cost, &ManaCost { symbols: [0, 255, 0, 0, 0, 0], ..ManaCost::ZERO }), ManaCost { generic: 1, ..ManaCost::ZERO });
    }
}
