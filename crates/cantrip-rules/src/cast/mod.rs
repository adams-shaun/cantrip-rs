//! Casting a spell (CR 601), with priority or as an effect resolves (CR 608.2g), and assist's window (CR 702.132a).

pub(crate) mod announce;
pub(crate) mod as_cast;
pub(crate) mod cost;
pub(crate) mod payable;
pub(crate) mod ways;

use cantrip_api::*;
use cantrip_state::{XCost, XCosted};

use crate::{Cx, ops, R, static_rules, Stop};
use crate::actions::stack_item;
use crate::cast::announce::{
    announce_cast_option, announce_hybrids_as, announce_life, announce_optional, announce_order, announce_reduction,
    announce_symbol_life_as, announce_twobrids_for, announce_x, cast_modes, cast_options, choose_additional,
    choose_one_additional, least_x, most_x, multikick_most, on_announced, paid_options_now, share_within, spell_x_mana,
    x_bound, x_only_zero, x_spent_as_the_text_says,
};
use crate::cast::as_cast::{cast_face, mutating_face_of, WithWords};
use crate::cast::cost::{
    add_extra_totals, apply_cost_changes_before_least, at_least, cast_way_costs, cost_additions, cost_change_sources,
    granted_way_cost, kicker_total, lasting_changes, WayCosts, x_total,
};
use crate::cast::payable::{pay_with, pay_with_grantors};
use crate::cast::ways::{
    By, cost_label, could_cast_face_down_during_resolution, could_cast_transformed_during_resolution, pays_its_own_costs,
    resolution_ways,
};
use crate::pay::executor::{Bill, commit, Deferred, Paid, pay_scheduled_costs, PaymentScope};
use crate::mana::spending::Spending;
use crate::pay::mana::{
    any_type_part, has_mana_cost_spend_rules, Helpers, mana_cost_spending, pay_mana_used, Paying, payment_now, spendable,
};
use crate::pay::offer::{
    can_pay_other, can_pay_other_known, Judged, life_payable_fed, mana_feed, takes_a_permanent,
};
use crate::cast::announce::{announce_less, Lessened};
use crate::pay::bans::payable_life_for;
use crate::cast::cost::settled_generic;
use crate::pay::offer::spell_measured_most;
use crate::pay::window::{activate_mana, mana_activation_window, mana_options_while_paying};
use crate::permissions::{
    flash_cost_needed, give_spell_gains, give_way_spell_effects, Given, named_exile_cast, named_way,
    other_flash_permissions, play_rule_asker, play_rule_at, use_up_permission,
};
use crate::resolve::announced_x;
use crate::targets::{
    announce_divided, choose_slots, mode_specs, optional_cost_paid, set_item_targets, targets_with_cast,
};

/// "The next spell you cast this turn can't be countered" (CR 611.2c, 601.2, 701.5a): each such effect of `player` marks
/// this spell as it is cast, before anyone has priority, and is used up; two before one spell both apply to it. So is each cost
/// change that says "the next ... spell" (`LastingCostChange::next`) this spell is one of: its cost was determined with them
/// (CR 601.2f), and they end with the cast (Don & Raph, Hard Science). So is each alternative cost a resolved spell or ability
/// gave the next spell (`EffectKind::SpellAlternative`) this spell is one of, offered to it while it was cast (World War Hulk).
fn apply_next_spell_effects(cx: &mut Cx, player: PlayerId, spell: ObjectId) {
    let uncounterable = |e: &cantrip_state::ContinuousEffect| e.kind == EffectKind::NextSpellCantBeCountered && e.controller == player;
    let costs_next = |e: &cantrip_state::ContinuousEffect| match e.kind {
        EffectKind::SpellCostChange { card, index, player: whose, .. } => {
            whose == player && cx.card(card).lasting_cost_changes[index as usize].next.is_some_and(|next| next(&*cx, spell))
        }
        // An alternative cost it gave the next spell is used up by the first it applies to, paid or not (CR 611.2c).
        EffectKind::SpellAlternative { card, index, player: whose, words } => {
            let instance = AbilityInstance::new(AbilityRef::lasting_spell_alternative(card, usize::from(index)), Acquired::OWN);
            let asker = Asker::ability(e.source, e.controller, instance, None);
            let reads = WithWords { q: &*cx, source: e.source, words, into: Target::None, value: 0, player: None };
            whose == player && (cx.card(card).lasting_spell_alternatives[index as usize].applies)(&reads, &asker, spell, player)
        }
        _ => false,
    };
    if !cx.s().effects.iter().any(|e| uncounterable(e) || costs_next(e)) {
        return;
    }
    let (counter, cost): (Vec<bool>, Vec<bool>) = cx.s().effects.iter().map(|e| (uncounterable(e), costs_next(e))).unzip();
    if counter.iter().any(|&b| b) {
        cx.st().update_obj(spell, |o| o.marks.cant_be_countered = true);
    }
    let keep: Vec<bool> = counter.iter().zip(&cost).map(|(a, b)| !a && !b).collect();
    let effects_before = cx.s().effects.len();
    cx.st().effects_keep(&keep);
    // An effect that ends changes the game with no event (CR 603.8).
    if cx.s().effects.len() < effects_before {
        cx.state_changed();
    }
}

/// The "if you cast a spell this way" replacement effect (CR 614.1a, 614.1c) that what a cast was made by (`g`) makes about
/// the spell, with the player who controls it: a granted way's (`GrantedWay::spell_replacement`) or a permission to cast
/// cards in exile's (`ExileCast::spell_replacement`), controlled by the granting permanent's controller, or a top-of-library
/// rule's (`PlayRule::LibraryTopSpells`), whose permission is only ever its caster's, controlled by `caster`. Read from the
/// card table, so it is the one the cast was offered by even if the permanent has left while the spell was paid for.
fn spell_replacement_by(cx: &Cx, g: Grant, caster: PlayerId) -> Option<(Grant, PlayerId, u8)> {
    if let Some(way) = named_way(&*cx, cx.cards(), g, caster) {
        return way.what.spell_replacement.map(|index| (g, way.controller, index));
    }
    if let Some(cast) = named_exile_cast(&*cx, cx.cards(), g) {
        return cast.what.spell_replacement.map(|index| (g, cast.controller, index));
    }
    match play_rule_at(cx.cards(), g.ability)? {
        PlayRule::LibraryTopSpells(_, Some(index)) => Some((g, caster, *index)),
        _ => None,
    }
}

/// What a cast is made by, beyond the terms an effect or a permission sets (`CastTerms`): read once, as the cast begins, from
/// the action's `Grant`s, so the cast keeps them if what gave them leaves while it is paid for (Dawnhand Dissident's ruling)
/// and is made exactly as it was offered.
#[derive(Clone, Copy)]
pub(crate) struct CastBy {
    /// What made the cast possible (`ActionOption::granted_by`), recorded with it (`Cast::granted_by`).
    by: Option<Grant>,
    /// Which instance of that ability it was (`grant_acquired`), recorded with the cast (`Event::ByInstance`).
    acquired: Acquired,
    /// A way a permanent gives that is the cast's cost (CR 118.9: escape, mayhem, Iroh's flashback), and its riders.
    pub(crate) way: Option<Given<GrantedWay>>,
    /// What the permission adds to every cast by it (CR 118.8): a permanent's permission's, retrace's discard.
    additional: Cost,
    /// The ways of paying what that adds where it is one of several (`GrantedWay::additional_choice`): the caster chooses one.
    pub(crate) additional_choice: &'static [ExtraCost],
    /// Life equal to the face's mana value rather than its mana cost (CR 118.9, 119.4): Inside Information, Bolas's Citadel.
    pub(crate) life_for_mana_value: bool,
    /// What an alternative cost another object gives has paid rather than the mana cost (CR 118.9, `ActionOption::paid_by`).
    alternative: Option<Cost>,
    /// The static ability that gave that alternative cost, and which instance of it, recorded with the cast
    /// (`Event::PaidAlternative`, `Event::ByInstance`).
    paid_by: Option<(Grant, Acquired)>,
    /// That alternative cost, where it lets the spell be cast as though it had flash (Primal Prayers): a permission of its own
    /// to cast it at a time a sorcery couldn't have been cast (CR 307.5).
    pub(crate) flash_alternative: Option<Grant>,
}

impl Default for CastBy {
    fn default() -> CastBy {
        CastBy { by: None, acquired: Acquired::OWN, way: None, additional: Cost::NONE, additional_choice: &[], life_for_mana_value: false, alternative: None, paid_by: None, flash_alternative: None }
    }
}

/// Whether `player` casts `spell` by its card's own "you may cast this spell as though it had flash" rather than by one of
/// `others` that would let it be cast now too (CR 601.3; Necromancy's 2022-12-08 ruling: only a cast by its own permission
/// has it sacrificed at the next cleanup step). Theirs to choose, as either may be what they want.
fn choose_own_flash(cx: &mut Cx, player: PlayerId, spell: ObjectId, others: &[Option<CardId>]) -> R<bool> {
    let modes: Vec<Label> =
        std::iter::once(Label::CastPermission { own: true, by: None }).chain(others.iter().map(|&by| Label::CastPermission { own: false, by })).collect();
    let ask = RequestKind::ChooseModes {
        source: spell,
        eligible: (0..modes.len() as u8).collect(),
        modes,
        count: 1,
        at_most: 0,
        affordable: Vec::new(),
        additional_cost: false,
        repeat: false,
        pawprints: Vec::new(),
    };
    Ok(match cx.ask_core(player, ask, false)? {
        Answer::Modes(chosen) => chosen.first().is_none_or(|&n| n == 0),
        _ => true,
    })
}

/// Casting a spell (CR 601.2): it moves to the stack, its costs are chosen and paid, and it becomes cast. Cast as an
/// effect resolves (`resolving`, CR 608.2g) its targets are chosen here, not announced with an action, and `instead`
/// is the cost it is cast for rather than its mana cost (CR 118.9). `way` is the card's own option it is cast by (its face,
/// its printed way), and `by` what else it is cast by.
#[allow(clippy::too_many_arguments)]
pub(crate) fn cast(
    cx: &mut Cx,
    player: PlayerId,
    card: ObjectId,
    way: u8,
    targets: &[Target],
    terms: CastTerms,
    by: CastBy,
    resolving: bool,
) -> R<()> {
    let CastTerms { instead, any_type, any_color, exile_instead, flashback, harmonize, life, discard: _, waterbend: bent, more, less, copy: _, way: _, caster: _, if_able: _, land_mana_only: _ } = terms;
    // An {X} the cost paid instead defines (`ManaCost::x_defined`, CR 107.3c: Hama, the Bloodbender's "where X is its mana
    // value") is announced by no one: the cast pays the generic mana it comes to, and the total contains {X} (below).
    let instead_x = instead.is_some_and(|c| c.x_defined);
    let instead = instead.map(ManaCost::comes_to);
    let any = AnyMana::of(any_type, any_color);
    // CR 406.3a: a card exiled face down is turned face up just before it is announced.
    ops::turn_up_to_play(cx, card);
    let printed = cx.s().obj(card).card;
    let whole = cx.card(printed);
    // Cast as its Adventure or its Omen (CR 716.3, 721.3), it is that spell and nothing else on the stack (CR 716.3b,
    // 721.3b).
    let inset = whole.inset_face(way);
    let granted = by.way;
    // Cast as its back face (CR 712.6a), a modal double-faced card is that face and nothing else on the stack.
    let back = if way == WAY_BACK_FACE || way == WAY_TRANSFORMED { whole.back } else { None };
    // Cast bestowed (CR 702.103b), it is an Aura spell and nothing else on the stack.
    let bestow = if way == WAY_BESTOW { whole.bestow } else { None };
    // Cast prototyped (CR 719.3b), it has only its alternative mana cost, power and toughness, and their color, on the stack.
    let prototyped = if way == WAY_PROTOTYPE { cantrip_api::prototyped_face(whole) } else { None };
    // Cast as one half of a split card (CR 709.3), it is that half and nothing else on the stack.
    let half = match (way, whole.split) {
        (WAY_SPLIT_LEFT, Some((left, _))) => Some(left),
        (WAY_SPLIT_RIGHT, Some((_, right))) => Some(right),
        _ => None,
    };
    let def = cast_face(whole, way);
    // The card's own id where it is cast as itself; a face's is looked up.
    let face = if std::ptr::eq(def, whole) { printed } else { cx.card_id(def) };
    // The cost of the way it is cast by and what every cast by it owes besides (CR 601.2b-f, 118.8, 118.9), as the menu row
    // reckons them (`cast_way_costs`): what is paid rather than the mana cost, and the life paid with it.
    let Some(WayCosts { instead, life, cost: way_cost, extra: owed }) =
        cast_way_costs(way, whole, def, instead, life, &by, |given| granted_way_cost(&*cx, given, card, face, way, player))
    else {
        return Err(Stop::Cancel);
    };
    // Flashback (CR 702.34a) a permission or a permanent gave, or aftermath (CR 702.127a): exiled instead of put anywhere
    // else as it leaves the stack. The way a permanent gave is read now: the spell keeps it if the permanent leaves.
    // Harmonize (CR 702.180a) exiles it as flashback does, and its cost taps a creature to reduce its mana (CR 702.180b).
    // Flashback a permission gives is an alternative cost though it is the mana cost (CR 702.34a), and so is harmonize (CR
    // 702.180a): a spell cast by either pays no mana cost.
    let alternative_by_permission = flashback || harmonize || bent;
    let flashback = flashback || harmonize || def.aftermath || granted.is_some_and(|w| w.what.flashback);
    let mut cost = way_cost;
    // The share of the total that is the face's mana cost (CR 601.2f), for a rule that reaches only it ("you may spend mana
    // as though it were mana of any type to pay that spell's mana cost", `EffectKind::ManaCostRuleForOneSpell`, CR 609.4b): paid
    // where the spell is cast for its mana cost - not for an alternative cost (CR 118.9), whatever that cost is - and not its
    // additional costs or what increases it (CR 118.8, 601.2f), which are still paid normally. It follows the mana cost's
    // symbols as they are announced (`on_announced`); what reduces the total takes the other symbols first
    // (`ManaCost::paid_with_any_on` reads it so), as a reduction may reduce an additional cost (Morophon's and Edgewalker's
    // rulings: "can reduce additional costs or alternative costs") and the player determines the total (CR 601.2f). Kept only
    // while its caster has such a rule.
    let pays_mana_cost = instead.is_none()
        && granted.is_none()
        && !alternative_by_permission
        && matches!(way, 0 | WAY_ADVENTURE | WAY_OMEN | WAY_BACK_FACE | WAY_SPLIT_LEFT | WAY_SPLIT_RIGHT | WAY_PROTOTYPE | WAY_FUSED);
    let mut mana_cost_share = if pays_mana_cost && has_mana_cost_spend_rules(cx.s(), player) { cost.mana } else { ManaCost::ZERO };
    // A permission to cast it by harmonize (Songcrafter Mage's, CR 702.180a) gives the way its creature to tap, once.
    if harmonize && !cost.parts.lessening().any(|(_, p)| std::ptr::eq(p.rule, &pay::chosen::HARMONIZE)) {
        cost.parts = cost.parts.and(pay::PayParts::one(&pay::chosen::HARMONIZE, 1));
    }
    // A waterbend cost an alternative cost is (CR 701.67a-b, 118.9: "by waterbending {X} rather than paying its mana cost") is
    // paid as one is: its generic mana is the waterbend cost's, which an artifact or creature may be tapped for, set apart
    // from the mana cost here and folded back into the total with the additional costs' (below).
    let bent_generic = if bent { std::mem::take(&mut cost.mana.generic) } else { 0 };
    // The {X} a granted way's cost has: the card's, where the cost is or includes its mana cost; none where it is cast
    // without paying its mana cost (CR 107.3b).
    let granted_x = granted.map(|_| cost.mana.x);
    // The {X} of the cost this way pays: the face's mana cost, or the card's own alternative cost (CR 118.9: flashback,
    // overload, bestow, a way of its own), X included (CR 107.3a).
    let way_x = cost.mana.x;
    cost = cost.try_plus_life(u32::from(life)).ok_or(Stop::Cancel)?;
    cost.mana.generic += more;

    // CR 601.2a: the card moves to the stack first. Its permanent remains prepared until the copy becomes cast
    // (CR 723.3c, 601.2i), including while its costs are paid.
    let prepared_from = cx.s().obj(card).prepared_from;
    let from = cx.s().obj(card).zone.kind();
    let cast_from = from;
    // "If you cast it any time a sorcery couldn't have been cast" (`CardDef::untimely_cleanup_rider`): whether a sorcery could
    // have been cast now (CR 307.1), read before the spell goes on the stack, and whether the card's own "you may cast this
    // spell as though it had flash" is what lets it be cast (Necromancy's 2022-12-08 ruling). A spell an effect casts as it
    // resolves is cast by that effect's permission, never by its own. Where another permission would let it be cast now as
    // well, its caster chooses which one they cast it by (CR 601.3), asked once it is on the stack (below), where the other
    // permissions are judged on the spell it is there (CR 601.2a, 601.3b).
    let untimely = !resolving
        && whole.untimely_cleanup_rider
        && whole.cast_as_though_flash
        && std::ptr::eq(def, whole)
        && !(cx.s().turn.active == player && matches!(cx.s().turn.step(), Step::PrecombatMain | Step::PostcombatMain) && cx.s().stack.is_empty());
    // Cast by morph or disguise (CR 702.37c, 702.168b), it is turned face down before it is put on the stack (CR 708.4): the
    // face-down values it is cast as (`cast_face`) are its copiable values (CR 708.2), and the spell is face down as it arrives
    // (`ops::move_together`), its controller alone able to look at it (CR 708.5).
    if def.face_down {
        cx.st().update_obj(card, |o| o.copy = Some(Copiable::of(face)));
    }
    if !cx.s().permissions.is_empty() {
        use_up_permission(cx, card, player, by.by);
    }
    // Whether the card's own "you may cast this spell as though it had flash if you pay {2} more" is needed now (CR 601.2b):
    // read before the spell goes on the stack. An effect that casts it as it resolves casts it by its own say-so (CR 608.2g),
    // and a way a permanent gives for any time an instant could be cast (Ninja Teen's sneak, CR 702.190a) by that way's.
    let flash_needed = !resolving && way == 0 && !granted.is_some_and(|w| w.what.instant_speed) && flash_cost_needed(cx, whole, card, player);
    let spell = ops::move_to_for(cx, card, Zone::STACK, ZoneReason::Cast);
    cx.st().update_obj(spell, |o| {
        o.controller = player;
        o.cast_from = Some(from);
    });
    cx.g.casting = Some(crate::Casting { player, spell });
    // Its cost is owed where that permission is all that lets it be cast now (CR 601.2b, 118.8): the other permissions are
    // judged on the spell it is on the stack.
    let flash_owed = flash_needed && other_flash_permissions(cx, player, spell, whole, way, by.flash_alternative).is_empty();
    if untimely {
        let other_permissions = other_flash_permissions(cx, player, spell, whole, way, by.flash_alternative);
        let by_own = other_permissions.is_empty() || choose_own_flash(cx, player, spell, &other_permissions)?;
        cx.st().update_obj(spell, |o| o.marks.untimely_by_own_flash = by_own);
    }
    // "If you cast a spell this way, ...": the replacement effect the way's static ability makes about the spell
    // (`GrantedWay::spell_replacement`, CR 614.1) or an exile permission's (`ExileCast::spell_replacement`), or the
    // top-of-library rule's (`PlayRule::LibraryTopSpells`, whose permission is its caster's), named with the card whose way
    // or rule it is, and lasting as long as the spell does (CR 400.7) - whatever becomes of the permanent that gave it, and
    // of what it is a copy of.
    if let Some((g, controller, index)) = by.by.and_then(|g| spell_replacement_by(cx, g, player)) {
        let timestamp = cx.st().timestamp();
        let kind = EffectKind::Replacement { card: g.ability.card, index, to: Target::None, into: Target::None, value: 0 };
        cx.st().effect_push(ContinuousEffect { source: g.object, controller, timestamp, affected: spell, kind, duration: Duration::Indefinite, words: Words::NONE });
        cx.state_changed();
    }
    // "If you cast a spell this way, it is a [subtype] in addition to its other types", "if you do, it gains [ability]" (Serra
    // Paragon), and the ability given to its card that it is cast by (CR 400.7g): as the offer judged it (`ops::as_cast`).
    if give_way_spell_effects(cx, by.by, player, card, spell) {
        cx.state_changed();
    }
    // A way a resolved ability gave for one card is used up by the cast (CR 611.2a), one effect of the source's at a time, and
    // only one that gave it to the caster.
    if let Some(g) = by.by
        && let Some(k) = g.ability.as_lasting_way()
    {
        let used = cx.s().effects.iter().position(|e| {
            matches!(e.kind, EffectKind::LastingWay { card, index, player: p, once: true, .. } if card == g.ability.card && usize::from(index) == k && p == player)
                && e.source == g.object
        });
        if let Some(at) = used {
            let keep: Vec<bool> = (0..cx.s().effects.len()).map(|i| i != at).collect();
            cx.st().effects_keep(&keep);
            cx.state_changed();
        }
    }
    // A permission for the card is used up by the cast (CR 400.7: the card is a new object).
    if !cx.s().permissions.is_empty() {
        cx.st().permissions_retain(|p| p.what != Playable::Card(card));
    }
    // Cast for its mutate cost, it is a mutating creature spell (CR 702.140a) until it ceases to be one or merges.
    let mutating = mutating_face_of(whole, way);
    if inset.is_some() || back.is_some() || bestow.is_some() || half.is_some() || prototyped.is_some() || mutating.is_some() {
        let cards = cx.cards();
        cx.st().update_obj(spell, |o| ops::put_as_face(cards, o, face));
    }
    // "[Such] spells you cast gain [ability] as you cast them" (CR 610.5): the spell is on the stack as what it is cast as.
    if give_spell_gains(cx, player, spell) {
        cx.state_changed();
    }
    let mut item = stack_item(StackKind::Spell, spell, AbilityRef { card: face, index: u8::MAX }, player, targets);
    item.way = way;
    item.exile_instead = ExileInsteads::of(exile_instead);
    item.flashback = flashback;
    // Overload (CR 702.96a): "each" for "target", so nothing is targeted.
    let specs: &[TargetSpec] = if way == WAY_OVERLOAD { &[] } else { cx.cards().spell_targets_of(def) };
    // CR 118.8: an additional cost is owed with every way of casting it; its mana joins the total.
    // What the permission adds (CR 118.8): a permanent's permission's, retrace's discard (CR 702.81a).
    // Preserve the independently announced costs before their totals are combined.
    let mut extra_parts: Vec<(CostOrigin, Cost)> = Vec::new();
    // A waterbend cost among them (CR 701.67a-b) is paid with the mana (`PayRule::for_mana`), no step of its own: its mana is
    // set apart (`Cost::bends`).
    if let Some(printed) = def.additional_cost { extra_parts.push((CostOrigin::PrintedAdditional, printed.without_bends())); }
    extra_parts.push((CostOrigin::PermissionAdditional, by.additional.without_bends()));
    // Their totals (`cast_way_costs`), as the menu row reckons them.
    let mut bend = owed.bends();
    let mut extra = owed.without_bends();
    bend.generic += bent_generic;
    cost.mana = cost.mana.plus(&extra.mana);
    // CR 701.67a-b: a waterbend cost is mana paid with the rest, its taps helping with its generic mana (below); its {X} is
    // announced with the spell's own (CR 107.3a).
    cost.mana.generic += bend.generic;

    // CR 601.2b: a modal spell's modes are chosen first (CR 700.2), each adding its cost (spree, escalate) - unless how
    // many it chooses is defined by whether its optional additional cost is paid or it is kicked, which is announced in
    // the same step: then that is announced first and the modes after it (below).
    let mut mask = 0u32;
    let modes_after_costs = def.modal.is_some_and(|modal| modal.when_paid.is_some());
    if let Some(modal) = def.modal
        && !modes_after_costs
    {
        mask = cast_modes(cx, player, spell, &mut item, modal, (modal.min, modal.max), &mut cost, &mut extra, any)?;
        if let Some(escalate) = modal.escalate {
            for i in 1..usize::from(modal.chosen(mask)) { extra_parts.push((CostOrigin::Modal(i - 1), escalate)); }
        }
    }

    // CR 601.2b: an additional cost that is one of several is chosen now, before X (as the C# engine asks it).
    if !def.additional_choice.is_empty() {
        let (picked, pick) = choose_additional(cx, player, spell, face, def)?;
        extra_parts.push((CostOrigin::AdditionalChoice(picked), pick));
        // With what is owed already (a permission's additional cost, CR 118.8), not instead of it.
        extra = add_extra_totals(extra, pick).ok_or(Stop::Cancel)?;
        cost.mana = cost.mana.plus(&pick.mana);
    }
    // The same for what a way of casting it adds (CR 118.8): Osteomancer Adept's forage.
    if let (false, Some(grant)) = (by.additional_choice.is_empty(), by.by) {
        let labels: Vec<Label> = (0..by.additional_choice.len() as u8).map(|i| Label::WayExtra(grant.ability, i)).collect();
        let (picked, pick) = choose_one_additional(cx, player, spell, by.additional_choice, &labels)?;
        extra_parts.push((CostOrigin::AdditionalChoice(picked), pick));
        extra = add_extra_totals(extra, pick).ok_or(Stop::Cancel)?;
        cost.mana = cost.mana.plus(&pick.mana);
    }

    // CR 601.2b: an optional cost that is not mana (teamwork) is announced like a kicker: paid or not, before any target.
    if let Some(optional) = def.optional_cost
        && announce_optional(cx, player, spell, face, def, &optional, flash_owed)?
    {
        extra_parts.push((CostOrigin::Optional, optional.cost));
        extra = add_extra_totals(extra, optional.cost).ok_or(Stop::Cancel)?;
        cost.mana = cost.mana.plus(&optional.cost.mana);
        if optional.kicker {
            // Kicker with a cost that is not mana (CR 702.33a): paying it is kicking the spell, once (CR 702.33d).
            item.kicked = 1;
            cx.st().update_obj(spell, |o| o.kicked = 1);
        } else {
            item.paid = 1;
            cx.st().update_obj(spell, |o| o.paid = 1);
        }
    }

    // CR 601.2b, 702.153b: the optional costs the spell's abilities offer (casualty an object gave it), each announced after the
    // printed one and paid on its own: each paid is kept with what gave the spell its ability, so the bit the cast sets is
    // that instance's however the spell's abilities change while its costs are paid (`TriggeredDef::cast_option`).
    let mut options_paid: Vec<(CostOrigin, Cost, (AbilityRef, ObjectId))> = Vec::new();
    // Each instance paid, once, with how many times its cost was: a cost that may be paid any number of times (CR 702.56a)
    // is paid separately for each instance, which triggers on its own payments (CR 702.56b, `Event::PaidRepeatedly`).
    let mut paid_instances: Vec<(AbilityRef, ObjectId, u32)> = Vec::new();
    for (option_index, (ability, giver, optional)) in cast_options(cx, spell).into_iter().enumerate() {
        let times = announce_cast_option(cx, player, spell, ability.card, &optional)?;
        // What each payment pays besides mana is scheduled with the other costs; a cost paid any number of times is mana
        // alone (`OptionalCost::repeated`), its payments all in the total, so it schedules one entry, its label's.
        for _ in 0..if optional.repeatable { times.min(1) } else { times } {
            options_paid.push((CostOrigin::GrantedOptional(option_index), optional.cost, (ability, giver)));
        }
        if times > 0 {
            // Each payment every symbol (`ManaCost::times`); one past what a count holds is taken back, never cheaper.
            cost.mana = cost.mana.plus(&optional.cost.mana.times(times).ok_or(Stop::Cancel)?);
            paid_instances.push((ability, giver, times));
        }
    }

    // CR 601.2b: what the parts that take something off the total take is chosen as their costs are, before X and any target
    // (`PayRule::less`): emerge's permanent (CR 702.119c), harmonize's creature (CR 702.180b), the cards a March exiles. What is
    // announced after them could still change the generic mana they come off (CR 601.2b-f): X, a kicker, the modes a payment
    // decides, splicing onto Arcane, a cost its targets define, and the targets themselves where a cost change could read them.
    let later = cost.mana.x > 0
        || def.kicker.is_some()
        || modes_after_costs
        || def.cost_of_targets.is_some()
        || cx.chars(spell).has_subtype(Subtype::Arcane);
    let targeted = !specs.is_empty() && (!cost_change_sources(cx).is_empty() || !def.own_cost_changes.is_empty() || lasting_changes(cx));
    let mut lessened: Vec<Lessened> = Vec::new();
    {
        let way_cost = cost;
        let mut settled = |cx: &mut Cx| settled_generic(cx, player, spell, &way_cost, later, targeted);
        announce_less(cx, player, spell, CostOrigin::CastingWay, &way_cost, &mut settled, &mut lessened)?;
        for (origin, part) in &extra_parts {
            announce_less(cx, player, spell, *origin, part, &mut settled, &mut lessened)?;
        }
        for (origin, part, _) in &options_paid {
            announce_less(cx, player, spell, *origin, part, &mut settled, &mut lessened)?;
        }
    }
    // What they take off as things stand before X is announced (CR 601.2f): what X's advice judges the total by. Where only how
    // many was announced ("{2} less for each card exiled this way", `Less::fixed`), the total the announcement shows has it off
    // already, and the X it pays for is where the announcement starts.
    let (mut fixed_off, mut reduced) = (0u32, 0u32);
    for l in &lessened {
        let off = l.off(cx, player, spell);
        if l.part.rule.less.is_some_and(|less| less.fixed) { fixed_off += off } else { reduced += off }
    }
    // The permanent such a part taps for the cost (harmonize's creature), which makes no mana for it (CR 601.2h): one at most, as
    // harmonize taps up to one (CR 702.180a).
    let tapped_less = lessened.iter().filter(|l| l.part.rule.does.act == pay::Act::Tap).flat_map(|l| l.objects.iter().copied()).next();

    // CR 601.2b: X, and how many times it is kicked, are announced, and the total cost follows (CR 601.2f).
    // CR 107.3a, 601.2b: X is announced for a cost that includes it. A way that casts the face itself (an Adventure,
    // CR 716.3b; an Omen, CR 721.3b; a back face, CR 712.6a; one half of a split card, CR 709.3) pays that face's own mana
    // cost, X included; a way of the card's own that is an alternative cost (CR 118.9) pays that cost, its {X} announced as
    // any cost's is (CR 107.3a), and one with no {X} has X 0 (CR 107.3b).
    // A way a permanent grants (Lurrus, Underworld Breach's escape, mayhem) casts the face for its mana cost, or a cost that
    // includes it, so X is announced (CR 107.3a); one that casts it without paying its mana cost leaves X 0
    // (CR 107.3b). Cast without paying its mana cost (`instead`, CR 118.9), X is 0 (CR 107.3b).
    // A cost paid instead that includes {X} (a miracle cost that is the card's mana cost reduced) announces it (CR 107.3a).
    let x_symbols = match (instead, granted_x) {
        (Some(instead), _) => instead.x,
        (None, Some(x)) => x,
        (None, None) => way_x,
    } + bend.x;
    // A part of an additional cost whose X measures what it takes ("sacrifice X creatures", Immoral Bargain; casualty X's "a
    // creature with power X or greater") announces X with the spell though its mana cost has none (CR 107.3a, 601.2b), up to
    // what could pay it (`spell_measured_most`). Read from each cost as it stands: the totals leave out the parts that take
    // permanents chosen (`add_extra_totals`).
    let measured: Vec<pay::PayPart> = extra_parts.iter().flat_map(|(_, c)| c.parts.iter()).filter(|p| p.measures_x()).collect();
    let measured_x = !measured.is_empty();
    // A part with X as its number other than life's (blight X: Soul Immolation) announces X with the spell though its mana
    // cost has none (CR 107.3a, 601.2b), as far as its text allows (`x_rule`).
    let parts_x = extra.parts.iter().any(|p| p.x) && !extra.pays_x_life();
    // "This spell costs {1} less to cast for each permanent sacrificed this way" (`Cost::less_each`): generic mana off for each
    // one announced.
    let less_each = extra_parts.iter().filter(|(_, c)| c.parts.measures_x()).map(|(_, c)| c.less_each()).max().unwrap_or(0);
    // How many permanents "sacrifice any number of" announces (Rottenmouth Viper): no X (its mana cost has none, CR
    // 107.3), up to every permanent that could be sacrificed (CR 601.2b), kept here for the reduction, and the number of the
    // part that sacrifices them.
    let mut sacrificed_any_number: u32 = 0;
    // "X can't be 0" (CR 107.3a): cast where X can only be 0 (CR 107.3b: without paying its mana cost, or for an
    // alternative cost with no {X}), there is no X it may be cast with, and it can't be cast (Mind Grind's ruling).
    if !crate::x_rules::defines(def.x_rule) && x_only_zero(def.x_cant_be_zero, def.cost.x, x_symbols) {
        return Err(Stop::Cancel);
    }
    if x_symbols > 0 || def.kicker.is_some() || extra.pays_x_life() || parts_x || measured_x || crate::x_rules::defines(def.x_rule) {
        // "Spend only black mana on X" (CR 107.3, 601.2h): the X announced, its mana cost's or its kicker's, is generic mana
        // only that mana may pay (`ManaCost::plus_x`).
        cost.mana = cost.mana.with_x_mana(spell_x_mana(cx, spell, def));
        let base = cost.mana;
        // X paid in life is announced up to the life there is (CR 119.4), and X creatures sacrificed up to the creatures there
        // could be once the mana is made (CR 601.2b, 601.2g-h).
        let cap: u32 = if extra.pays_x_life() {
            payable_life_for(cx, player, Some(CostFor::Spell)).max(0) as u32
        } else if measured_x {
            // What could pay it once the mana abilities have had their chance (CR 601.2g-h): as many permanents as there could be
            // then, the most power one could have then; the payment refuses an X what is there can't pay.
            spell_measured_most(cx, spell, player, measured.iter().copied())
        } else if parts_x {
            // A part's X has no bound of its own ("blight X" puts as many counters as X is, CR 701.68a): what its text says
            // (`x_rule`, below), the payment refusing what can't be paid.
            i32::MAX as u32
        } else if let Some(more) = def.kicker.and_then(|k| k.extra).filter(|_| def.kicker.is_some_and(|k| k.multi)) {
            // A multikicker whose cost is more than mana (Squad--Exile four cards from your graveyard): announced as many
            // times as its whole cost could be paid (CR 601.2b, 118.3), the kicker's mana apart, which the payment judges as it
            // does for any multikicker. What could be paid counts what the mana abilities activated before the costs are paid
            // could add (CR 601.2g-h, `can_pay_other`); the payment refuses a count that still can't be.
            //
            // The count is searched up to what the game holds for it (`multikick_most`), never past. Being payable is
            // monotone in the count for every such cost printed (Ruthless Radrat's squad: n + 1 kicks need every card n do,
            // and four more), so whatever pays n + 1 kicks pays n of them, and the most payable is found by halving, with
            // what the mana abilities could feed worked out once for the position. A cost would break that only if paying
            // more kicks made more of something else payable - a life part beside a permanent part whose filter reads a
            // characteristic that life sets (Death's Shadow's power, CR 604.3), where the life n + 1 kicks pay can be past
            // every total `payable_after_life` tries for n - and no printed multikicker or squad cost has one.
            let paid_with = extra;
            let feed = mana_feed(cx, player);
            let kicker_mana = def.kicker.map_or(ManaCost::ZERO, |k| k.cost);
            let bound = multikick_most(cx, player, spell, &more, &feed, most_x(base.plus(&kicker_mana), kicker_mana.mana_value()));
            let payable = |n: u32| {
                // Kicks whose parts and the rest's come to more than a cost holds can't be paid (`add_extra_totals`, which
                // takes such a cast back).
                more.times(n).and_then(|kicked| paid_with.try_and(kicked)).is_some_and(|both| {
                    can_pay_other_known(cx, &Asker::spell(spell, player), &both, Judged::Cast, Some(CostFor::Spell), true, Some(feed))
                })
            };
            // `low` is payable (none at all always is), and nothing past `high` is.
            let (mut low, mut high) = (0u32, bound);
            while low < high {
                let mid = low + (high - low).div_ceil(2);
                if payable(mid) { low = mid } else { high = mid - 1 }
            }
            low
        } else {
            // X paid in mana, a kicker paid any number of times, or permanents sacrificed for {1} less each: no bound play
            // can reach (CR 107.3, 601.2b), only what the total's 32-bit count holds (`most_x`).
            let per = match def.kicker {
                Some(k) if k.cost.x > 0 => u32::from(k.cost.x),
                Some(k) => k.cost.mana_value(),
                None if less_each > 0 => u32::from(less_each),
                None => u32::from(x_symbols),
            };
            let most = most_x(def.kicker.map_or(base, |k| base.plus(&ManaCost { x: 0, ..k.cost })), per);
            // A required cast's X paid in mana is no more than all that could pay it (`x_bound`), which no completed payment
            // passes: its search (`required`) has as many X to try as could be paid. One sacrificing permanents for {1} less
            // each is bounded by the permanents (`x_bound` counts them). Where a mana ability does something besides adding mana
            // as it is activated (`unsure::mana_abilities_act`), what the others make may be otherwise by then, which the board as
            // it stands doesn't tell: X is not bounded.
            let bounded = crate::required::searching(cx.g, cx.frame) && per > 0 && !crate::mana::unsure::mana_abilities_act(cx, player);
            match bounded.then(|| x_bound(cx, player, spell, base, per, targets, reduced + fixed_off + less)).flatten() {
                Some(bound) => most.min(bound),
                None => most,
            }
        };
        // An X its text bounds (CR 107.3a: "X can't be greater than ...", Winter's Chill) is announced no higher.
        let x_asker = Asker::spell(spell, player);
        let cap = cap.min(crate::x_rules::upper(cx, &x_asker, def.x_rule, targets));
        // An X that can't be 0 starts at 1 (CR 107.3a). A kicker with {X} announces 0 as not kicking it, so a kicked one
        // has X 1 or more as it is.
        let least = if def.kicker.is_none() && less_each == 0 { u32::from(least_x(def.x_cant_be_zero)) } else { 0 };
        // "One or more" (`PayRule::least`) where a part's X measures what it takes.
        let least = measured.iter().fold(least, |least, p| least.max(p.rule.least));
        // An X paid in mana - the {X} of the cost, or a kicker's - and what the total comes to at each X (`x_total`): what
        // the cost is once it is announced, and what the advice of how much X could be paid judges it by, with the
        // targets still to be chosen and the cost changes they may meet (CR 601.2c, 601.2f).
        let paid = match def.kicker {
            Some(k) if k.cost.x > 0 => Some((Some(ManaCost { x: 0, ..k.cost }), u32::from(k.cost.x))),
            None if x_symbols > 0 && less_each == 0 => Some((None, u32::from(x_symbols))),
            _ => None,
        }
        .map(|(kicker, per)| XCost {
            base,
            per,
            kicker,
            less,
            reduced,
            off: fixed_off,
            tapped: tapped_less,
            costed: XCosted::Spell,
            modes: (!modes_after_costs).then_some(mask),
            targets: targets.to_vec(),
            targets_later: def.modal.is_some() || (!specs.is_empty() && (def.divide.is_some() || resolving || !targets_with_cast(cx.cards(), def))),
            mana_cost: mana_cost_share,
            any,
            exiled: cost.parts.exiled_from_graveyard() + extra.parts.exiled_from_graveyard(),
            bent: bent_generic,
            takes: takes_a_permanent(&cost) || takes_a_permanent(&extra) || extra_parts.iter().any(|(_, c)| takes_a_permanent(c)),
        });
        let announced = match crate::x_rules::choose(cx, &x_asker, def.x_rule, least, cap, paid.as_ref())? {
            Some(n) => n,
            None => announce_x(cx, player, spell, base, def.kicker, paid.as_ref(), least, cap, false, less_each,
                // How many "sacrifice any number" takes is captioned by the reduction it buys (`advice::sacrifices_for_reduction`).
                if less_each > 0 { "" } else { measured.first().copied().or_else(|| extra.parts.iter().find(|p| p.x)).map_or("", |p| p.rule.governs) })?,
        };
        let n = announced;
        if let Some(k) = def.kicker {
            if k.cost.x > 0 {
                // Kicker {X} (CR 702.33a, 107.3): X is the number announced, and kicked when it is not 0.
                cost.mana = paid.as_ref().map_or_else(|| kicker_total(cost.mana, k, n), |c| Some(x_total(c, n))).ok_or(Stop::Cancel)?;
                item.kicked = u32::from(n > 0);
                item.x = n;
                cx.st().update_obj(spell, |o| {
                    o.kicked = u32::from(n > 0);
                    o.x = n;
                });
            } else {
                // Every symbol of the kicker once for each time it is kicked (CR 601.2f, 702.33c): one past what a count holds is
                // taken back, never cheaper.
                cost.mana = kicker_total(cost.mana, k, n).ok_or(Stop::Cancel)?;
                // What the kicker's cost is beside mana, once for each time it is kicked (Squad--Exile four cards, CR 702.157a),
                // chosen and paid with the rest of the additional costs.
                if let Some(more) = k.extra {
                    let kicked = more.times(n).ok_or(Stop::Cancel)?;
                    for i in 0..usize::try_from(n).map_err(|_| Stop::Cancel)? { extra_parts.push((CostOrigin::Kicker(i), more)); }
                    extra = add_extra_totals(extra, kicked).ok_or(Stop::Cancel)?;
                }
                item.kicked = n;
                cx.st().update_obj(spell, |o| o.kicked = n);
            }
        } else if less_each > 0 {
            // "Sacrifice any number of permanents" (Rottenmouth Viper) announces how many, which is no X: the spell's mana
            // cost has no {X} and nothing reads it as the value of X (CR 107.3, 601.2b). It is the number of the part that
            // sacrifices them, in the cost paid.
            sacrificed_any_number = announced;
            for (_, cost) in extra_parts.iter_mut().filter(|(_, c)| c.less_each() > 0) {
                cost.parts = cost.parts.at_x(announced);
            }
        } else {
            // What a cost paid instead was reduced by that its own generic mana could not take comes off X's (CR 118.7a,
            // `x_total`).
            if let Some(c) = &paid {
                cost.mana = x_total(c, n);
            }
            item.x = n;
            cx.st().update_obj(spell, |o| o.x = n);
        }
    }
    // CR 601.2b, 700.2a: the modes of a spell that chooses "both instead" when its additional cost was paid (or "any
    // number instead" when it was kicked), now that the intention to pay is announced.
    if let Some(modal) = def.modal
        && let Some(paid_range) = modal.when_paid
    {
        let range = if item.paid > 0 || item.kicked > 0 { paid_range } else { (modal.min, modal.max) };
        mask = cast_modes(cx, player, spell, &mut item, modal, range, &mut cost, &mut extra, any)?;
        if let Some(escalate) = modal.escalate {
            for i in 1..usize::from(modal.chosen(mask)) { extra_parts.push((CostOrigin::Modal(i - 1), escalate)); }
        }
    }
    // CR 702.47a-b: as an Arcane spell is cast, cards with splice onto Arcane may be revealed from the hand and their
    // cost paid; their spell abilities are added to this spell's, after its own, in the order chosen.
    if cx.chars(spell).has_subtype(Subtype::Arcane) {
        let hand = cx.s().zone(Zone::hand(player)).to_vec();
        let eligible: Vec<ObjectId> = hand
            .iter()
            .copied()
            .filter(|&c| cx.card(cx.s().obj(c).card).splice.is_some())
            .collect();
        if !eligible.is_empty() {
            // Any number of different cards, each once (CR 702.47a-b).
            let count = eligible.len() as u32;
            let ask = RequestKind::choose_cards(spell, Purpose::Splice, hand, eligible.clone(), count, true, "");
            let spliced = match cx.ask_core(player, ask, true)? {
                Answer::Cards(cards) => cards,
                _ => return Err(Stop::Cancel),
            };
            if !spliced.is_empty() {
                // Revealed from its announcement until the spell leaves the stack (CR 701.20a): the first objects its
                // announcement chose (`add_revealed_to_item`), in the order spliced, and how many (`resolve::spliced`).
                Game::reveal(cx, player, &spliced);
                item.members = cx.st().members_push(&spliced);
                item.data[0] = spliced.len() as u32;
            }
            for &c in &spliced {
                let splice_card = cx.s().obj(c).card;
                cost.mana = cost.mana.plus(&cx.card(splice_card).splice.expect("a splice card"));
            }
        }
    }
    let x_life = if extra.pays_x_life() { item.x } else { 0 };

    // CR 601.2b, 107.4f: which Phyrexian symbols are paid with life is announced before any target.
    let before = cost.mana;
    announce_twobrids_for(cx, player, spell, &mut cost.mana, any, None, Some(Costed::Spell(spell)))?;
    let life = announce_life(cx, player, spell, &mut cost.mana, any, Some(CostFor::Spell))?;
    if any_type_part(&mana_cost_share) {
        on_announced(&mut mana_cost_share, &before, &cost.mana, &[]);
    }
    // CR 601.2b, 702.174a: gift is an optional additional cost, announced, with the opponent it is promised to, before
    // the targets (CR 702.174m): what may be targeted can depend on it. The opponent is the only one without asking.
    if let Some(gift) = def.gift
        && cx.s().opponents(player).any(|p| !cx.s().player(p).lost)
        && matches!(cx.ask_core(player, RequestKind::May { source: spell, purpose: Purpose::PromiseGift(gift.kind) }, true)?, Answer::Yes)
    {
        let opponents: Vec<PlayerId> = cx.s().opponents(player).collect();
        let to = if opponents.len() == 1 {
            opponents[0]
        } else {
            let ask = RequestKind::ChoosePlayer { source: spell, candidates: opponents, verb: "Gift", amount: 0, subject: None };
            match cx.ask_core(player, ask, true)? {
                Answer::Player(p) => p,
                _ => return Err(Stop::Cancel),
            }
        };
        item.gift = Some(to);
        cx.st().update_obj(spell, |o| o.gift = Some(to));
    }
    // CR 601.2c: targets slot by slot, where they were not announced with the action; a slot counted by X or by the
    // times it was kicked is judged by what was announced.
    item.counted = if item.x > 0 { item.x } else { item.kicked };
    let counted = u32::from(item.counted);
    item.since = cx.g.log.len() as u32;
    item.tapped_since = item.since;
    cx.st().stack_push(item);

    let mut targets: Vec<Target> = targets.to_vec();
    let mut of: Vec<u8> = Vec::new();
    if let Some(modal) = def.modal {
        (targets, of) = choose_slots(cx, player, spell, None, &mode_specs(modal, mask), counted, optional_cost_paid(&item), announced_x(&item), None)?;
        set_item_targets(cx, &targets, &of);
    } else if let Some(divide) = def.divide
        && !specs.is_empty()
    {
        (targets, of) = announce_divided(cx, player, spell, true, divide, specs, &item, counted, None)?;
    } else if (resolving || !targets_with_cast(cx.cards(), def)) && !specs.is_empty() {
        (targets, of) = choose_slots(cx, player, spell, None, specs, counted, optional_cost_paid(&item), announced_x(&item), None)?;
        set_item_targets(cx, &targets, &of);
    }

    // CR 702.47c, 601.2c: the targets of spliced text are chosen after the spell's own, in the order the cards were spliced.
    let spliced = crate::resolve::spliced(cx.s(), &item);
    if !spliced.is_empty() {
        let mut all = targets.clone();
        // Targets announced with the cast are the lone slot's, the first.
        of.resize(targets.len(), 0);
        // A spliced card's slots are numbered on past the spell's own specs, in splice order (`resolve::slot_spec`), each
        // target recording its slot, so the spell's own slots need hold no set number of targets.
        let mut next = specs.len() as u8;
        for spliced in spliced {
            let specs = cx.card(spliced).spell.map_or(&[][..], |s| s.targets);
            if !specs.is_empty() {
                let (chosen, chosen_of) = choose_slots(cx, player, spell, None, specs, counted, optional_cost_paid(&item), announced_x(&item), None)?;
                of.extend(chosen_of.iter().map(|&s| next + s));
                all.extend(chosen);
            }
            next += specs.len() as u8;
        }
        if all.len() != targets.len() {
            targets = all;
            set_item_targets(cx, &targets, &of);
        }
    }

    // CR 601.6: the proposal (CR 601.2a-d) is complete; a spell with qualities a static ability forbids now (its X announced,
    // CR 202.3e), or a legendary instant or sorcery while its caster controls no legendary creature or planeswalker now (CR
    // 205.4e), may not be cast, and the cast is taken back. Once the proposal is legal, nothing that happens as its costs
    // are paid (a legend sacrificed for mana, CR 601.2g) takes it back.
    let forbidders = static_rules::spell_bans(cx, player);
    if !forbidders.is_empty() && static_rules::spell_forbidden(&*cx, &forbidders, player, spell) {
        return Err(Stop::Cancel);
    }
    // CR 601.6: so is a spell the top-of-library permission it is cast by allows no longer, its X announced (CR 202.3e: Glarb,
    // Calamity's Augur's "mana value 4 or greater", which an X could give it as it was begun, `allowed_with_some_x`).
    if let Some(g) = by.by
        && let Some(PlayRule::LibraryTopSpells(f, _)) = play_rule_at(cx.cards(), g.ability)
        && !f(&*cx, &play_rule_asker(&*cx, cx.cards(), player, g), spell)
    {
        return Err(Stop::Cancel);
    }

    // CR 601.2f: the total cost, with what increases or reduces it, once the targets are announced (CR 601.2c): a change may
    // read them ("costs {2} less if it targets ..."). It is locked in here, so nothing that happens to a target later changes
    // what is paid. A change may add life as an additional cost (CR 118.8: "cost an additional 3 life to cast"), part of the
    // total, which a player can pay only with at least that much life, the rest of the life the total asks included
    // (CR 119.4, 118.3, 601.2h: no partial payment): a cast that cannot is taken back.
    // CR 601.2f: an additional cost the targets define ("collect evidence X, where X is the total mana value of the
    // permanents this spell targets") joins the total now that they are announced. The chosen payment must satisfy it
    // at 601.2h or the cast is taken back.
    if let Some(of_targets) = def.cost_of_targets {
        let added = of_targets(cx, &Asker::spell(spell, player), &targets);
        // Another cost or a mana ability may change which objects can pay this part before 601.2h.
        // The scheduler checks it at payment and rolls back the whole cast if it cannot be paid.
        extra_parts.push((CostOrigin::Targets, added));
        extra = add_extra_totals(extra, added).ok_or(Stop::Cancel)?;
        cost.mana = cost.mana.plus(&added.mana);
    }
    // CR 601.2f, 107.3: whether the total cost contains {X}, for the mana that may be spent only on such costs (CR 106.6;
    // Rosheen Meanderer's ruling: "A spell's total cost includes either its mana cost ... or its alternative cost ..., as
    // well as any additional costs (such as kicker)"). The {X} of the mana cost or the alternative cost cast for, and of an
    // additional cost, a splice or a cost its targets define, is still in the total's (`ManaCost::plus`, `plus_x` keep it) at
    // any X, 0 included; a waterbend's {X} is set apart from it (`bend`), a kicker {X} is in it only kicked, and
    // an {X} a permission defines is its generic mana (`ManaCost::x_defined`). What reduces the total takes no symbol off.
    let x_cost = cost.mana.x > 0
        || bend.x > 0
        || (instead_x && !by.life_for_mana_value)
        || def.kicker.is_some_and(|k| k.cost.x > 0 && item.kicked > 0);
    // CR 118.8, 601.2f: an additional cost a static ability applies to the spell ("spells cost an additional 'Sacrifice a
    // Swamp' to cast", Drought) joins the total as one of its own parts, its permanents chosen as it is paid (CR 601.2h); a
    // cast that cannot pay it is taken back.
    // Each asked as the spell itself but those a static ability of another permanent adds, asked as that ability.
    let mut extra_parts: Vec<_> = extra_parts.into_iter().map(|(origin, cost)| (origin, cost, None)).collect();
    extra_parts.extend(cost_additions(cx, &cost_change_sources(cx), player, Costed::Spell(spell)));
    let before = cost.mana;
    let halves = announce_hybrids_as(cx, player, spell, Costed::Spell(spell), &mut cost.mana, &targets, any)?;
    if any_type_part(&mana_cost_share) {
        on_announced(&mut mana_cost_share, &before, &cost.mana, &halves);
    }
    let split = announce_reduction(cx, player, spell, Costed::Spell(spell), &cost.mana, &targets, any)?;
    // The total in the cheapest order of the reductions; the player may choose another once every reduction is known
    // (`announce_order`, below), and it is worked out again from `announced` then.
    let announced = cost.mana;
    let (added_life, least);
    (cost.mana, added_life, least) = apply_cost_changes_before_least(cx, player, Costed::Spell(spell), cost.mana, &targets, &split, 0);
    // Life a change adds (CR 118.8: Terror of the Peaks's "cost an additional 3 life") is paid with the rest of the cost's
    // (CR 601.2h), after the mana abilities that may gain life first (CR 601.2g): the cast is taken back now where none
    // of them could make the whole of it payable (CR 119.4, 118.3) - the offer's question (`life_payable_fed`) - and
    // otherwise the payment refuses it where the life total then can't cover it.
    cost = cost.try_plus_life(added_life).ok_or(Stop::Cancel)?;
    // What may take a permanent first is what this cast pays: the way's or alternative cost (emerge's), the additional and
    // optional costs chosen and what the permission adds (`extra`), the parts the targets and the static abilities add.
    let takes = || takes_a_permanent(&cost) || takes_a_permanent(&extra) || extra_parts.iter().any(|(_, c, _)| takes_a_permanent(c));
    if added_life > 0 && !life_payable_fed(cx, player, cost.life() + extra.life() + life + x_life, Some(CostFor::Spell), takes, || mana_feed(cx, player)) {
        return Err(Stop::Cancel);
    }
    // The generic mana the cast's own reductions take off after the cost changes', all of it known before the order is.
    // CR 601.2f, 118.7a: what the parts that take something off the total take off, read as the total cost is determined, after
    // what raises it (harmonize's creature's power, CR 702.180a; emerge's permanent's mana value, 702.119a; {2} for each card a
    // March exiles); colored mana never comes down.
    let mut off = 0u32;
    for l in &lessened {
        let reduction = l.off(cx, player, spell);
        off += reduction;
        cost.mana.generic = cost.mana.generic.saturating_sub(reduction);
    }
    // "This spell costs {1} less to cast for each permanent sacrificed this way" (CR 601.2f, 118.7a): a reduction by the
    // number announced, after what raises the cost.
    if less_each > 0 {
        off += sacrificed_any_number * u32::from(less_each);
        cost.mana.generic = cost.mana.generic.saturating_sub(sacrificed_any_number * u32::from(less_each));
    }
    // CR 601.2f: the order the reductions apply in, the player's where the orders lock in different totals - asked now that
    // every other reduction is known, so each option names the total it locks in. Generic reductions commute with every
    // other, so the cost changes' total in the order chosen less `off` is that order's.
    let lost = announce_order(cx, player, spell, Costed::Spell(spell), &announced, &targets, &split, any, off)?;
    if lost > 0 {
        cost.mana = apply_cost_changes_before_least(cx, player, Costed::Spell(spell), announced, &targets, &split, lost).0;
        cost.mana.generic = cost.mana.generic.saturating_sub(off);
    }
    // CR 601.2f: "once the total cost is determined, any effects that directly affect the total cost are applied" - the least
    // it may come to (Trinisphere), after every increase and reduction, before the total is locked in and paid.
    cost.mana = at_least(cost.mana, least);
    // CR 701.67b: the tapping pays only the generic mana of the waterbend cost, whatever else the total has.
    let waterbend = def.kicker.filter(|k| k.waterbend).map_or(0, |k| k.cost.generic * item.kicked)
        + bend.generic
        + u32::from(bend.x) * u32::from(item.x);
    let life_owed = cost.life() + extra.life() + life + u32::from(x_life);
    // CR 601.2f-h: what besides mana may pay for it, its own convoke, delve and improvise and what a permanent gives the spell.
    let with = pay_with(cx, &pay_with_grantors(cx), player, spell, def, None);
    let no_mana = def.keywords.has(Keyword::CantSpendManaToCast);
    // CR 601.2h: the symbols of the total locked in that a static ability lets the caster pay with life rather than mana
    // (K'rrik's), chosen before any mana ability's window - assist's included - and paid with the mana. The total, and the
    // spell's mana value, stay what they are (K'rrik's ruling).
    let mut payable = cost.mana;
    let symbol_life = announce_symbol_life_as(cx, player, spell, &mut payable, Paying::Casting { x_cost }, Some(CostFor::Spell), life_owed, true, any)?;
    // CR 702.132a: with assist, another player the caster chooses may pay generic mana of the total cost before they do.
    let assisted = if with.assist && !no_mana && payable.generic > 0 { assist(cx, player, spell, payable, Paying::Casting { x_cost })? } else { None };
    let mut owed = payable;
    if let Some(a) = &assisted {
        owed.generic -= a.generic;
    }
    // Each waterbend cost paid is one waterbend (CR 701.67c): the additional costs', a waterbend kicker's each time, and the alternative
    // cost a permission names as a waterbend (Hama, the Bloodbender's) apart from them, its {0} included (CR 118.5).
    let waterbends = u32::from(bend.generic > bent_generic || bend.x > 0) + u32::from(bent) + if def.kicker.is_some_and(|k| k.waterbend) { item.kicked } else { 0 };
    // What the caster's rules for paying mana costs let be spent on the mana cost's share, asked of the spell as it is paid
    // for (CR 609.4b, 601.2h).
    let mana_cost_any = if any_type_part(&mana_cost_share) {
        let judged: &Cx = cx;
        mana_cost_spending(judged, judged, player, spell)
    } else {
        AnyMana::No
    };
    let mut helpers = Helpers {
        // Its delve, convoke and improvise, and the waterbend cost's taps of its own generic mana (CR 701.67b): the parts that pay
        // for its mana beside the mana (`PayRule::for_mana`).
        for_mana: pay::for_mana::of(with, waterbend),
        waterbends,
        no_mana,
        purpose: Paying::Casting { x_cost },
        attackers: &[],
        blockers: &[],
        life: life_owed + symbol_life.life,
        any,
        // A permanent's (or an emblem's) permission to cast cards in exile is a static ability (CR 604.1): what it lets be spent
        // is asked again as the mana is (`spend_any_now`). The card's own (CR 113.6e) is the spell's, and an effect's lasts.
        any_by: by.by.filter(|g| any != AnyMana::No && g.object != card && g.ability.as_exile_cast().is_some()),
        // Less the symbols announced to be paid with life, where some were (`announce_symbol_life`).
        mana_cost: if mana_cost_any == AnyMana::No {
            ManaCost::ZERO
        } else if symbol_life.symbols.is_zero() {
            mana_cost_share
        } else {
            share_within(mana_cost_share, &payable)
        },
        mana_cost_any,
        abilities_closed: assisted.is_some(),
        assist: if assisted.is_some() { AssistStep::CasterPays } else { AssistStep::None },
        mana_ability: false,
        exiled_with_source: &[],
        x_mana: def.x_mana,
        symbol_life,
    };
    // "Spend only black mana on X" applies as the spell's text says it when the mana is paid (CR 611.3a, 601.2h; the
    // owner's ruling of 2026-12-05, #3450): read as each unit is spent (`x_mana_as_paid`), and the mana spent on X checked
    // against it again as the cast is committed (`x_spent_as_the_text_says`), since a part of the cost paid after the mana -
    // a permanent whose effect changed the spell's color words sacrificed - may change it. A payment it no longer allows is
    // refused and taken back to where the paying began, what may not be undone kept (CR 734.1, RX-9: `takeback::take_back`),
    // and the player pays again or gives the cast up. Only a restriction named by color words can change so.
    let mut begun = (helpers.x_mana.color_words && owed.x_part() > 0).then(|| (cx.s().mark(), cx.g.log.len(), crate::takeback::action_begins(cx.g), cx.cursor));
    let closed = helpers.abilities_closed;
    // What the payment chose that would make hidden information known, carried out once nothing more may give the cast up.
    let mut later;
    let paid = loop {
        helpers.abilities_closed = closed;
        // Mana abilities precede payment (CR 601.2g-h); harmonize's tap is an operation after this window.
        if !helpers.abilities_closed && !owed.is_zero() {
            mana_activation_window(cx, player, spell, owed, &helpers, 0)?;
            helpers.abilities_closed = true;
        }
        later = Deferred::default();
        let bill = Bill {
            extra: &extra_parts,
            options: &options_paid,
            permission: by.by,
            life,
            x: u32::from(item.x),
            lessened: &lessened,
            ..Bill::of(player, spell, PaymentScope::Spell, &cost, owed, &helpers)
        };
        let paid = pay_scheduled_costs(cx, &bill, &mut later)?;
        let Some((mark, log_mark, since, asked)) = begun else { break paid };
        if x_spent_as_the_text_says(cx, player, spell, &helpers, log_mark) {
            crate::takeback::action_over(cx.g, since);
            break paid;
        }
        // Nothing was asked of the player: the same payment would be made again, and refused again.
        if cx.cursor == asked {
            return Err(Stop::Cancel);
        }
        crate::takeback::take_back(cx, mark, log_mark, since);
        begun = Some((cx.s().mark(), cx.g.log.len(), crate::takeback::action_begins(cx.g), cx.cursor));
    };
    // A player who left as it was paid for (CR 104.3a) took the spell with them: nothing of it is left to write down.
    cx.still_casting()?;
    let Paid { attacking: way_attacking, mut spent, mut restrictions, beheld_type, .. } = paid;
    if let Some(announced) = beheld_type { item.choice = StackItem::announce_type(announced); }
    // The mana the assisting player spent was spent to cast it too (CR 601.2h, 106.6).
    if let Some(a) = assisted {
        for m in Mana::ALL {
            spent.0[m as usize] += a.paid.0[m as usize];
        }
        restrictions |= a.restrictions;
    }
    // CR 106.6: a creature spell paid for with mana that gives it haste gains haste until end of turn, and so has the
    // permanent it becomes (CR 400.7a; Arena of Glory's ruling: "each of those spells (and resulting creatures)"); a spell
    // paid for with mana that makes it uncounterable can't be countered.
    if restrictions & MANA_GIVES_HASTE != 0 && cx.chars(spell).is(CardType::Creature) {
        let timestamp = cx.st().timestamp();
        let kind = EffectKind::AddKeywords(Keywords::of(&[Keyword::Haste]));
        cx.st().effect_push(ContinuousEffect { source: spell, controller: player, timestamp, affected: spell, kind, duration: Duration::EndOfTurn, words: Words::NONE });
        cx.state_changed();
    }
    if restrictions & MANA_MAKES_UNCOUNTERABLE != 0 {
        cx.st().update_obj(spell, |o| o.marks.cant_be_countered = true);
    }
    apply_next_spell_effects(cx, player, spell);


    // The cast is committed (CR 601.2h): nothing asked from here on gives it up, so what its payment chose to discard,
    // exile or reveal from a hidden zone is carried out now, all of it, in the order it was paid.
    commit(cx, &mut later)?;
    cx.still_casting()?;
    // Sneak (CR 702.190b): the permanent the spell becomes attacks what the creature its cost returns to hand is attacking
    // as the cost is paid, kept on the spell for its resolution. An instant or sorcery becomes no permanent, and keeps none.
    // The way is the card's own, or one a permanent gave it (Ninja Teen's).
    let enters_attacking = match granted {
        Some(granted) => granted.what.enters_attacking,
        None => instead.is_none() && way >= 1 && whole.ways.get(way as usize - 1).is_some_and(|w| w.enters_attacking),
    };
    cx.st().update_obj(spell, |o| {
        o.spent = spent;
        o.cast_way = way;
        o.x = item.x;
    });

    if enters_attacking && !cx.chars(spell).is(CardType::Instant) && !cx.chars(spell).is(CardType::Sorcery) {
        let at = cx.s().stack.len() - 1;
        let mut with = cx.s().stack[at];
        with.attacking = true;
        if let Some(target) = way_attacking { with.subject = target; }
        cx.st().stack_set(at, with);

    }
    let targets = &targets[..];

    // What the way cast for leaves behind to happen at the next end step is created as the permanent the spell becomes enters,
    // not now (CR 608.3g, `resolve::end_step_riders`).

    // CR 601.2i: it becomes cast.
    let as_cast = cx.chars(spell);
    // Its mana value on the stack (`Query::mana_value`): X counted once for each {X} in its mana cost (CR 202.3e), none for an
    // X a cost defined without one (Immoral Bargain's, a number of permanents sacrificed), and a spell cast transformed its front
    // face's (CR 712.6b).
    let value = cx.mana_value(spell);
    // "As you cast this spell": the board once the costs are paid (CR 601.2i), asked of the face being cast.
    let fact = def.cast_fact.map_or(0, |f| f(cx, &Asker::spell(spell, player)));
    // The row keeps it, which `Cast::value` reads.
    let known = LastKnown { mana_value: value, ..ops::last_known_from(cx, spell, &as_cast) };
    let known = cx.st().last_known_push(known);
    if let Some(at) = cx.s().stack.iter().rposition(|i| i.kind == StackKind::Spell && i.object == spell) {
        let item = cx.s().stack[at];
        cx.st().stack_set(at, StackItem { cast_known: known, ..item });
    }
    if let Some((by, acquired)) = by.paid_by {
        cx.record_by(Event::PaidAlternative { spell, by }, AbilityInstance::new(by.ability, acquired).acquisition);
    }
    // The Phyrexian symbols its caster chose to pay 2 life for (CR 107.4f, 601.2b), each 2 of the life `announce_life`
    // returned: what compleated reads (CR 702.150a), apart from any other life paid while casting it.
    if life > 0 {
        cx.record(Event::PaidPhyrexianLife { spell, symbols: life / 2 });
    }
    let made = Grant::of(by.by);
    cx.record_by(
        Event::Cast(Cast { spell, player, types: as_cast.types, from: cast_from, way, by: made, fact }),
        AbilityInstance::new(made.ability, by.acquired).acquisition,
    );
    // CR 723.3c, 601.2i: as-cast facts read the completed casting first; cast triggers see preparation consumed.
    if let Some(from) = prepared_from {
        ops::become_unprepared(cx, from);
    }
    // "Until this card is cast from exile" (CR 611.2a, 400.7) ends now, as the card that was in exile becomes cast: the
    // effects about it were there while its costs were paid.
    if cast_from == ZoneKind::Exile && cx.s().effects.iter().any(|e| e.duration == Duration::UntilCastFromExile(card)) {
        let effects_before = cx.s().effects.len();
        cx.st().effects_retain(|e| e.duration != Duration::UntilCastFromExile(card));
        // An effect that ends changes the game with no event (CR 603.8).
        if cx.s().effects.len() < effects_before {
            cx.state_changed();
        }
    }
    let nth = count_u32(cx.history().casts_by(player).count());
    let (options, repeated) = paid_options_now(cx, spell, paid_instances);
    for (place, times) in repeated {
        cx.record(Event::PaidRepeatedly { spell, place, times });
    }
    cx.emit(Event::SpellCast { spell, player, nth, options });
    // Each target becomes the target of this spell's own stack item (CR 601.2c, 115.10).
    if !targets.is_empty()
        && let Some(&item) = cx.s().stack.iter().rfind(|i| i.kind == StackKind::Spell && i.object == spell)
    {
        ops::became_targets(cx, targets.iter().copied(), &item);
    }
    ops::commit_crime(cx, player, spell, targets);
    Ok(())
}

/// What the player who assisted with a spell's cost paid (CR 702.132a): how much of its generic mana, the mana, and what that
/// mana does to the spell (`ManaRestriction::effects`).
struct Assisted {
    generic: u32,
    paid: ManaPool,
    restrictions: u8,
}

/// Assist (CR 702.132a), before any mana ability is activated while casting `spell`, whose total cost `total` has generic
/// mana: its caster may choose another player in the game; that player has a chance to activate mana abilities, then the
/// caster has theirs; then, before the caster begins to pay, the chosen player may pay any amount of the generic mana, from
/// their own pool (the mana abilities are over for both, CR 601.2g). None where the caster chooses no one. Only the generic
/// mana: colored mana is the caster's to pay whatever the helper's mana is (the ruling), and a cost change already in
/// `total` changes how much that is (the ruling). `paying` is casting the spell, with whether its total cost contains {X}: the
/// helper's mana is spent on that cost (CR 106.6).
fn assist(cx: &mut Cx, caster: PlayerId, spell: ObjectId, total: ManaCost, paying: Paying) -> R<Option<Assisted>> {
    let others: Vec<PlayerId> = cx.s().turn_order_from(caster).filter(|&p| p != caster && cx.s().in_game(p)).collect();
    if others.is_empty() {
        return Ok(None);
    }
    if !matches!(cx.ask_core(caster, RequestKind::May { source: spell, purpose: Purpose::Assist }, true)?, Answer::Yes) {
        return Ok(None);
    }
    let helper = if others.len() == 1 {
        others[0]
    } else {
        let ask = RequestKind::ChoosePlayer { source: spell, candidates: others, verb: "Assist", amount: 0, subject: None };
        match cx.ask_core(caster, ask, true)? {
            Answer::Player(p) => p,
            _ => return Err(Stop::Cancel),
        }
    };
    let generic = ManaCost { generic: total.generic, ..ManaCost::ZERO };
    assist_window(cx, helper, spell, generic, AssistStep::HelperActivates, paying)?;
    assist_window(cx, caster, spell, total, AssistStep::CasterActivates, paying)?;
    // Any amount of the generic mana, as much as their pool could pay of it (any mana, restricted mana that may pay for this
    // spell, CR 106.6): announced, then paid from the pool.
    let most = total.generic.min(spendable(cx, helper, &Spending::of(payment_now(cx, helper, spell, paying))).total());
    let mut n: u32 = 0;
    if most > 0 {
        loop {
            let mut options = Vec::new();
            if n < most {
                options.push(ActionOption::simple(ActionKind::IncreaseX));
            }
            if n > 0 {
                options.push(ActionOption::simple(ActionKind::DecreaseX));
            }
            options.push(ActionOption::simple(ActionKind::ConfirmCasting));
            let ask = RequestKind::PayCosts {
                source: spell,
                total: generic,
                remaining: generic,
                options,
                mana_abilities: false,
                announcing: true,
                x: n,
                most,
                least: 0,
                loyalty: false,
                attackers: Vec::new(),
                blockers: None,
                life: 0,
                governs: "",
                assist: AssistStep::HelperAnnounces,
                x_cost: None,
            };
            match cx.ask_core(helper, ask, false)? {
                Answer::Announce(value) if value <= most => {
                    n = value;
                    break;
                }
                Answer::Act(a) => match a.kind {
                    ActionKind::IncreaseX if n < most => n += 1,
                    ActionKind::DecreaseX if n > 0 => n -= 1,
                    ActionKind::ConfirmCasting => break,
                    _ => return Err(Stop::Cancel),
                },
                _ => return Err(Stop::Cancel),
            }
        }
    }
    // `most` is at most the generic mana.
    let generic_paid = n;
    if generic_paid == 0 {
        return Ok(Some(Assisted { generic: 0, paid: ManaPool::default(), restrictions: 0 }));
    }
    let helpers = Helpers { purpose: paying, abilities_closed: true, assist: AssistStep::HelperPays, ..Helpers::NONE };
    let (paid, restrictions) = pay_mana_used(cx, helper, spell, ManaCost { generic: generic_paid, ..ManaCost::ZERO }, &helpers, PaymentScope::Spell, None)?;
    Ok(Some(Assisted { generic: generic_paid, paid, restrictions }))
}

/// A player's chance to activate mana abilities while a spell with assist is cast (CR 702.132a), ended by `ConfirmCasting`:
/// asked only while they have one to activate. `owed` is what the question shows: the generic mana for the player chosen to
/// help, the whole total for the caster.
fn assist_window(cx: &mut Cx, player: PlayerId, spell: ObjectId, owed: ManaCost, step: AssistStep, paying: Paying) -> R<()> {
    loop {
        let mut options = mana_options_while_paying(cx, player, spell, paying);
        if options.is_empty() {
            return Ok(());
        }
        options.push(ActionOption::simple(ActionKind::ConfirmCasting));
        let caster = step == AssistStep::CasterActivates;
        if caster && crate::takeback::may_take_back(cx.g) {
            options.push(ActionOption::simple(ActionKind::CancelCasting));
        }
        let ask = RequestKind::PayCosts {
            source: spell,
            total: owed,
            remaining: owed,
            options,
            mana_abilities: true,
            announcing: false,
            x: 0,
            most: 0,
            least: 0,
            loyalty: false,
            attackers: Vec::new(),
            blockers: None,
            life: 0,
            governs: "",
            assist: step,
            x_cost: None,
        };
        match cx.ask_core(player, ask, caster)? {
            Answer::Act(action) => match action.kind {
                ActionKind::ActivateAbility => {
                    let from = action.source.expect("source");
                    activate_mana(cx, player, from, action.index, action.color, action.color.is_none() && action.mana == Some(Mana::C), &action.targets)?;
                }
                ActionKind::ConfirmCasting => return Ok(()),
                _ => return Err(Stop::Cancel),
            },
            _ => return Err(Stop::Cancel),
        }
    }
}

/// Casts `card` as an effect resolves (CR 608.2g), by the player the terms name (`CastTerms::caster`) or else the effect's
/// controller: they announce it, make its choices, pay its costs (CR 601.2) and control it (CR 405.4). A cast given up
/// (CR 734.1) is undone, and nothing happens.
pub fn cast_during_resolution(cx: &mut Cx, card: ObjectId, terms: CastTerms) -> R<bool> {
    let held = crate::library_visibility::hold(cx);
    // "While doing so, the player can activate mana abilities only if they're from lands that player controls and only if mana
    // they produce is spent to activate other mana abilities of lands the player controls and/or to play that card" (CR 724.7):
    // a rule of the cast for as long as it is being made, which ends as it is made or given up.
    let limited = match (terms.land_mana_only, cx.resolving().copied()) {
        (true, Some(item)) => Some(land_mana_begins(cx, &item, terms.caster.unwrap_or(item.controller), card)),
        _ => None,
    };
    let result = cast_during_resolution_required(cx, card, terms);
    if let (Some(kind), Ok(_)) = (limited, &result) {
        cx.st().effects_retain(|e| e.kind != kind);
    }
    if result.is_ok() && held {
        crate::library_visibility::release(cx);
    }
    result
}

/// `cast_during_resolution_inner`, made again for a cast the effect requires (`CastTerms::if_able`): "the player casts it if
/// able" leaves its caster no choice to give it up (CR 608.2g), so one that can't be completed for a choice they made - a
/// target, an X, a land tapped for the wrong mana - is reversed (CR 734.1) and made again, as the effect still says (CR
/// 734.2), until it is made. Only a cast whose failure no choice of theirs caused, one that asked them nothing, is not:
/// the card can't be cast, and nothing happens. While the cast is being made, nothing asked may give it up
/// (`takeback::require`).
fn cast_during_resolution_required(cx: &mut Cx, card: ObjectId, terms: CastTerms) -> R<bool> {
    if !terms.if_able {
        return cast_during_resolution_inner(cx, card, terms);
    }
    crate::required::begin(cx.g, cx.frame);
    loop {
        crate::required::attempt(cx.g);
        crate::takeback::require(cx.g, true);
        let made = cast_during_resolution_inner(cx, card, terms);
        crate::takeback::require(cx.g, false);
        match made {
            // Reversed (CR 734.1): made again, but by no path an attempt has failed by (`required`).
            Ok(false) if crate::required::failed(cx.g) => continue,
            // A question waits: the search stays, for the answer to be judged against (`Game::answer`).
            Err(Stop::Suspend) => return Err(Stop::Suspend),
            other => {
                crate::required::end(cx.g);
                return other;
            }
        }
    }
}

/// `player` begins to play `card` with the mana of their lands alone (`EffectKind::LandManaOnly`, CR 724.7), as the effect
/// `item` has them: the effect it makes, to end as the play is made or given up.
fn land_mana_begins(cx: &mut Cx, item: &StackItem, player: PlayerId, card: ObjectId) -> EffectKind {
    let timestamp = cx.st().timestamp();
    let kind = EffectKind::LandManaOnly { player, card };
    cx.st().effect_push(ContinuousEffect { source: item.object, controller: item.controller, timestamp, affected: item.object, kind, duration: Duration::Indefinite, words: Words::NONE });
    kind
}

fn cast_during_resolution_inner(cx: &mut Cx, card: ObjectId, terms: CastTerms) -> R<bool> {
    let Some(player) = terms.caster.or_else(|| cx.resolving().map(|i| i.controller)) else { return Ok(false) };
    let pays_mana_cost = terms.instead.is_none() && terms.life == 0 && terms.discard == 0;
    let (ways, costs) = resolution_ways(cx, card, player, &terms);
    // CR 709.3, 716.3, 712.6a: which face is cast is chosen as it is cast, before it goes on the stack.
    let mut way = match (terms.way, ways.len()) {
        (_, 0) => return Ok(false),
        (Some(way), _) if ways.iter().any(|w| w.way == way) => way,
        (Some(_), _) => return Ok(false),
        (None, 1) => ways[0].way,
        (None, _) => {
            let printed = cx.s().obj(card).card;
            let modes = ways.iter().map(|w| w.label(printed, cx.card(printed))).collect();
            let ask = RequestKind::ChooseModes {
                source: card,
                modes,
                eligible: (0..ways.len() as u8).collect(),
                count: 1,
                at_most: 0,
                affordable: Vec::new(),
                additional_cost: false,
                repeat: false,
                pawprints: Vec::new(),
            };
            match cx.ask_core(player, ask, false)? {
                Answer::Modes(chosen) => ways[chosen.first().copied().unwrap_or(0) as usize % ways.len()].way,
                _ => ways[0].way,
            }
        }
    };
    // CR 601.2b, 118.9: the cost it is cast for is announced as it is cast, where the effect has it cast paying its costs -
    // neither "without paying its mana cost" nor for another cost, nor with flashback (CR 118.9a): its mana cost, an
    // alternative cost the card has (evoke, Force of Will's) or a permanent gives it (Tannuk's warp) - no flashback or escape,
    // each a permission of its own where this effect is the one it is cast by (CR 702.34a, 702.138a) - or one another object
    // gives the spells its caster casts (Jodah's, Primal Prayers'). A face with no
    // mana cost is cast only for an alternative cost (CR 118.6a), so its mana cost is no choice then, and without one it is
    // not cast at all.
    let whole = cx.card(cx.s().obj(card).card);
    let face = cast_face(whole, way);
    let mut by = CastBy::default();
    if pays_its_own_costs(&terms) {
        // The costs of the face chosen (`resolution_ways`): a face has one at least, or it is no way to cast the card.
        let choices: Vec<_> = costs.iter().filter(|w| w.face_index == way).collect();
        // Its mana cost alone is no choice to ask about; an alternative cost is announced, even the only one (CR 601.2b).
        let chosen = match choices.len() {
            0 => return Ok(false),
            1 if choices[0].paid_by.is_none() && matches!(choices[0].by, By::Route(_)) && choices[0].index == way => 0,
            _ => {
                let ask = RequestKind::ChooseModes {
                    source: card,
                    eligible: (0..choices.len() as u8).collect(),
                    modes: choices.iter().map(|w| cost_label(cx, card, player, w)).collect(),
                    count: 1,
                    at_most: 0,
                    affordable: Vec::new(),
                    additional_cost: false,
                    repeat: false,
                    pawprints: Vec::new(),
                };
                match cx.ask_core(player, ask, false)? {
                    Answer::Modes(chosen) => chosen.first().map_or(0, |&n| n as usize).min(choices.len() - 1),
                    _ => 0,
                }
            }
        };
        // Cast for a cost a permanent gives it, it is cast that way as it is with priority: what the way makes of the spell
        // and leaves behind is read by its grant (warp's exile at the next end step, CR 702.185a).
        way = choices[chosen].index;
        by = choices[chosen].made_by(&*cx, cx.cards()).1;
    } else if pays_mana_cost && !face.has_cost {
        return Ok(false);
    } else if terms.discard > 0 {
        // CR 118.9: the cards discarded are the cost paid rather than the mana cost, announced with the cast; where the hand
        // has too few, the cast is not made (CR 601.2h).
        let cost = cantrip_api::discard_cards(u32::from(terms.discard));
        if !can_pay_other(cx, card, player, &cost) {
            return Ok(false);
        }
        by.alternative = Some(cost);
    }
    cast_as_it_resolves(cx, player, card, way, terms, by)
}

/// Casts `card` as a spell or ability resolves (CR 608.2g), its way and cost chosen: whether it was cast. One given up is
/// undone, and nothing happens (CR 734.1). A player who leaves the game while they cast it casts it no further
/// (`Cx::still_casting`): as with a spell cast with priority (`Game::concede`) what they did stands, and the spell left with
/// them or was exiled as what they controlled (CR 800.4a).
fn cast_as_it_resolves(cx: &mut Cx, player: PlayerId, card: ObjectId, way: u8, terms: CastTerms, by: CastBy) -> R<bool> {
    // One who left as they were asked how to cast it, before the cast began: it stays where it is (CR 800.4b).
    if !cx.s().in_game(player) {
        return Ok(false);
    }
    let mark = cx.s().mark();
    let log_mark = cx.g.log.len();
    let since = crate::takeback::action_begins(cx.g);
    // CR 707.12: it is a copy of the card that is cast, and the card stays where it is. A cast given up reverts the copy too.
    let card = match terms.copy {
        true => ops::copy_card(cx, card, player).expect("its caster is in the game"),
        false => card,
    };
    let outer = cx.g.casting;
    let done = cast(cx, player, card, way, &[], terms, by, true);
    cx.g.casting = outer;
    if !cx.s().in_game(player) && cx.s().agenda[cx.frame].pending.is_none() {
        crate::takeback::abandoned(cx.g, since);
        return Ok(false);
    }
    // A dead end of a required cast's search (`required::narrow`) met in a card's code - the colors a mana ability adds, each of
    // which has failed - comes out of it as a stop (`Suspend` is all that code can return) with nothing asked: a dead end all the same.
    let dead_end = crate::required::searching(cx.g, cx.frame) && cx.s().agenda[cx.frame].pending.is_none();
    match done {
        Ok(()) => {
            crate::takeback::finished(cx.g, since);
            Ok(true)
        }
        Err(stop) if stop == Stop::Cancel || dead_end => {
            crate::takeback::take_back(cx, mark, log_mark, since);
            Ok(false)
        }
        Err(stop) => Err(stop),
    }
}

/// Casts `card` transformed as an effect resolves, for nothing (CR 608.2g, 712.8a, 118.9). A cast given up (CR 734.1)
/// is undone, and nothing happens.
pub fn cast_transformed_during_resolution(cx: &mut Cx, card: ObjectId) -> R<bool> {
    if !could_cast_transformed_during_resolution(cx, card) {
        return Ok(false);
    }
    let Some(player) = cx.resolving().map(|i| i.controller) else { return Ok(false) };
    cast_as_it_resolves(cx, player, card, WAY_TRANSFORMED, CastTerms { instead: Some(ManaCost::ZERO), ..CastTerms::default() }, CastBy::default())
}

/// Casts `card` face down as a 2/2 creature spell without paying its mana cost as an effect resolves (CR 608.2g, 708.4,
/// 118.9): it is turned face down before it is put on the stack, the face-down values its copiable values (CR 708.2a), and
/// resolves into a face-down permanent (CR 708.4). Turned up only as a face-down permanent may be (CR 708.7): by morph or
/// disguise where it would have it face up (`Query::turn_up_way`), or by an effect. A cast given up (CR 734.1) is undone,
/// and nothing happens. The spell, or none where it was not cast.
pub fn cast_face_down_during_resolution(cx: &mut Cx, card: ObjectId) -> R<Option<ObjectId>> {
    if !could_cast_face_down_during_resolution(cx, card) {
        return Ok(None);
    }
    let Some(player) = cx.resolving().map(|i| i.controller) else { return Ok(None) };
    let cast = cast_as_it_resolves(cx, player, card, WAY_FACE_DOWN, CastTerms { instead: Some(ManaCost::ZERO), ..CastTerms::default() }, CastBy::default())?;
    Ok(cx.s().obj(card).became.filter(|_| cast))
}
