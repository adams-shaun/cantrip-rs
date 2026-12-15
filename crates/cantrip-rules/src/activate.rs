//! Activated abilities that aren't mana abilities (CR 602): which a player may activate now, how often, and activating one.

use cantrip_api::*;
use cantrip_state::{XCost, XCosted};

use crate::{Cx, ops, R, static_rules, Stop};
use crate::actions::{sorcery_timing, split_second, stack_item};
use crate::cast::announce::{
    announce, announce_hybrids, announce_life, announce_reduction, announce_symbol_life, announce_twobrids, announce_x,
    choose_cost_way, choose_modes, least_x, most_x, untargeted_x, x_mana, x_only_zero, x_target_cap,
};
use crate::cast::as_cast::as_though_flash;
use crate::cast::cost::{add_extra_totals, at_least, change_parts_announced, cost_additions, cost_change_sources, x_total};
use crate::layers;
use crate::mana::available::{Available, available_judged, available_without, claims_of, has_mana_source, TapFor, Untold};
use crate::pay::executor::{Bill, commit, Deferred, Later, Paid, pay_scheduled_costs, PaymentScope};
use crate::pay::mana::{ability_payment, activation_any, Helpers, Paying};
use crate::pay::offer::{
    activating, imposed_takes, life_payable_fed, mana_feed, most_by_then, permanents_at_most, takes_a_permanent, variable_most,
};
use crate::pay::parts::{
    granter_pays, mana_values, measured_candidates, measured_most, measured_most_fed, payable_life_for, source_counter_x_limit,
    tap_x_candidates, variable_candidates,
};
use crate::pay::window::{mana_activation_window, ManaWindow};
use crate::permissions::{cast_barred, cast_only_if_met, flash_if_met};
use crate::resolve::announced_x;
use crate::targets::{
    announce_divided, choose_slots, divided_activation_possible, mode_specs, modes_possible, set_item_targets,
    slots_satisfiable, targets_with_activation, with_targets,
};

pub(crate) fn activated(cx: &Cx, ability: AbilityRef) -> Option<&'static ActivatedDef> {
    match cx.cards().ability(ability) {
        AbilityDef::Activated(a) => Some(a),
        AbilityDef::Triggered(_) | AbilityDef::Static(_) | AbilityDef::PlayRule(_) | AbilityDef::RegenerationBan(_) | AbilityDef::BlockAllowance(_) | AbilityDef::BandsWithOthers(_) | AbilityDef::TriggersAgain(_) | AbilityDef::GrantedWay(_) => None,
    }
}

/// "Activate only once each turn" (CR 602.5b-c): whether the `index`th ability of this object has been activated this
/// turn, by anyone, as many times as it may be (an `ActivationAllowance` may allow more). Counted for the object (a new
/// object is a new count) and for each instance of an identically worded ability on its own.
pub(crate) fn limit_reached(cx: &Cx, id: ObjectId, chars: &Chars, index: usize, def: &ActivatedDef) -> bool {
    if !def.once && !def.once_each_turn && def.times_each_turn == 0 && cx.card(chars.card).granted_once_each_turn.is_none() {
        return false;
    }
    let Some(ability) = chars.abilities().nth(index) else { return false };
    let instance = instance_nth(cx, id, chars, index);
    // "Activate only once" (CR 602.5b; exhaust, 702.177a; power-up, 702.193a): this permanent has activated this
    // ability before, in any turn. A permanent that left and came back is another object, with the ability unused.
    if def.once {
        // Only asked once it has been activated, which is rare.
        let mut allowed = 1;
        let mut activations = cx
            .history()
            .select(EventQuery::kind(EventMask::ABILITY_ACTIVATED).object(id))
            .filter(|r| matches!(r.event, Event::AbilityActivated { ability: a, .. } if a == ability) && cx.history().instance_of(r) == instance);
        if activations.next().is_some() {
            // A power-up ability may be activated more times where a permanent says so (CR 702.193a, 602.5b).
            if LimitedAbilities::any_includes(def) {
                allowed = static_rules::activations_allowed(cx, id, def);
            }
            // An exhaust ability may be activated again, as though it had not been, where its controller's permanent says so
            // (CR 702.177b, 609.4): asked last, when the ability has been activated enough.
            if 1 + activations.count() >= allowed as usize
                && !(def.exhaust && static_rules::exhaust_as_though_unactivated(cx, cx.s().obj(id).controller))
            {
                return true;
            }
        }
    }
    if granted_limit_reached(cx, id, chars, index) {
        return true;
    }
    if def.times_each_turn > 0 && activated_this_turn(cx, id, chars, index) >= u32::from(def.times_each_turn) {
        return true;
    }
    if !def.once_each_turn {
        return false;
    }
    if cx.s().obj(id).activated_turn != cx.s().turn.number {
        return false;
    }
    let mut activations = cx
        .history()
        .select(EventQuery::kind(EventMask::ABILITY_ACTIVATED).object(id).this_turn())
        .filter(|r| matches!(r.event, Event::AbilityActivated { ability: a, .. } if a == ability) && cx.history().instance_of(r) == instance);
    if activations.next().is_none() {
        return false;
    }
    // A boast ability may be activated more times each turn where a permanent says so (CR 702.142a-b, 602.5b): asked only
    // once it has been activated this turn.
    !LimitedAbilities::any_includes(def) || 1 + activations.count() >= static_rules::activations_allowed(cx, id, def) as usize
}

/// How many times the `index`th ability of `id` has been activated this turn, by anyone, this instance of it alone (CR
/// 113.2c, 602.5c).
fn activated_this_turn(cx: &Cx, id: ObjectId, chars: &Chars, index: usize) -> u32 {
    let Some(ability) = chars.abilities().nth(index) else { return 0 };
    let instance = instance_nth(cx, id, chars, index);
    cantrip_state::count_u32(
        cx.history()
            .select(EventQuery::kind(EventMask::ABILITY_ACTIVATED).object(id).this_turn())
            .filter(|r| matches!(r.event, Event::AbilityActivated { ability: a, .. } if a == ability) && cx.history().instance_of(r) == instance)
            .count(),
    )
}

/// Whether the `index`th ability of `id` is one its own static ability gave it to be activated only once each turn
/// (`granted_limit_reached`).
fn granted_limited(cx: &Cx, id: ObjectId, chars: &Chars, index: usize) -> bool {
    let Some(limited) = cx.card(chars.card).granted_once_each_turn else { return false };
    let Some(ability) = chars.abilities().nth(index) else { return false };
    if limited(cx, id, ability) == 0 {
        return false;
    }
    let Some((slot, _)) = chars.abilities.iter().enumerate().filter(|(_, a)| a.is_some()).nth(index) else { return false };
    let giver = layers::ability_givers(cx.cards(), cx.s(), &cx.g.log, id)[slot];
    giver.static_grant && giver.from == id
}

/// How many times more the `index`th ability of `id` may be activated this turn (CR 602.5b), one `limit_reached` does not
/// stop: `None` where nothing but its cost limits it.
pub(crate) fn activations_left(cx: &Cx, id: ObjectId, chars: &Chars, index: usize, def: &ActivatedDef) -> Option<u32> {
    if def.once || def.once_each_turn || granted_limited(cx, id, chars, index) {
        return Some(1);
    }
    (def.times_each_turn > 0).then(|| u32::from(def.times_each_turn).saturating_sub(activated_this_turn(cx, id, chars, index)))
}

/// "You may activate each of those abilities only once each turn" (CR 602.5b, `CardDef::granted_once_each_turn`): the
/// `index`th ability of `id` is an instance its own static ability gave it with that limit. Another printed or granted
/// copy does not share its budget (CR 113.2c, 602.5c).
fn granted_limit_reached(cx: &Cx, id: ObjectId, chars: &Chars, index: usize) -> bool {
    granted_limited(cx, id, chars, index) && activated_this_turn(cx, id, chars, index) > 0
}

/// Notes that the `index`th ability of an object was activated this turn.
pub(crate) fn note_activation(cx: &mut Cx, id: ObjectId, index: usize, def: &ActivatedDef) {
    if !def.once_each_turn {
        return;
    }
    let turn = cx.s().turn.number;
    cx.st().update_obj(id, |o| {
        if o.activated_turn != turn {
            o.activated_turn = turn;
            o.activated_mask = 0;
        }
        o.activated_mask |= 1 << index;
    });
}

/// Whether the total of an activation whose cost starts from `base` waits on what is announced with it (CR 601.2b by way of
/// 602.2b): an {X} its controller announces, which an X the text defines (CR 107.3c) is not, or the mana of a way of paying it
/// the player chooses, which an alternative cost leaves unchosen (CR 118.9).
pub(crate) fn activation_total_waits(def: &ActivatedDef, base: ManaCost, paid_by: Option<Grant>) -> bool {
    (base.x > 0 && def.x_defined.is_none()) || (paid_by.is_none() && def.cost_choice.iter().any(|way| !way.cost.mana.is_zero()))
}

/// The cost an activation of `def` on `source` starts from (CR 602.2b), as `activate` pays it: the ability's own activation
/// cost - its mana, and the whole of it - or, for the alternative cost another permanent lets be paid rather than it
/// (`paid_by`, CR 118.9), that alternative's mana and nothing else. None where that permanent no longer offers one.
#[inline]
pub(crate) fn activation_cost(q: &dyn Query, player: PlayerId, source: ObjectId, def: &ActivatedDef, paid_by: Option<Grant>) -> Option<(ManaCost, Cost)> {
    match paid_by {
        None => Some((def.cost.mana, def.cost)),
        Some(g) => static_rules::named_activation_alternative(q, g, player, source, def).map(|alternative| (alternative, Cost::NONE)),
    }
}

/// Whether a battlefield source is worth inspecting for this player's abilities. Ordinary opposing permanents cost
/// no characteristics query; copies, merged components and granted abilities use the existing acquisition authority.
pub(crate) fn activation_source(cx: &Cx, id: ObjectId, player: PlayerId, given: bool) -> bool {
    let obj = cx.s().obj(id);
    obj.controller == player || given || cx.cards().texts(cx.s(), obj).any(|c| cx.cards().other_activators[c.0 as usize])
}

/// CR 602.2: an ability may name different activators. Permission is asked of the source's controller, while the
/// condition, costs and resulting ability use the actual activator (CR 602.2a, 113.8).
pub(crate) fn activation_permitted(cx: &Cx, id: ObjectId, player: PlayerId, ability: AbilityRef, index: usize, def: &ActivatedDef, by: Option<Linked>) -> bool {
    // A card in the command zone has no controller (CR 109.4): its owner is asked instead (CR 602.2).
    let obj = cx.s().obj(id);
    let controller = if obj.zone.is(ZoneKind::Command) { obj.owner } else { obj.controller };
    def.activators.map_or(controller == player, |allows| {
        let _text = ability_text(cx, id, index);
        allows(cx, &Asker {
            instance: Some(AbilityInstance { ability, acquisition: instance_nth(cx, id, &cx.chars(id), index) }),
            source: id, controller, by, spell: false,
        }, player)
    })
}

/// The activated abilities `player` may begin to activate now (CR 602.2), whatever they cost.
pub(crate) fn activated_options(cx: &Cx, player: PlayerId, options: &mut Vec<ActionOption>) {
    // A card in exile has no activated ability of its own that functions there (CR 113.6b): only one an effect gave it, and
    // said it functions there (Q, Stacking the Deck's). Taken from the effects that grant abilities, so a game where none
    // grants one pays nothing for the exile.
    let mut granted_in_exile: Vec<ObjectId> = Vec::new();
    for e in &cx.s().effects {
        if !matches!(e.kind, EffectKind::AddAbility(_)) || granted_in_exile.contains(&e.affected) {
            continue;
        }
        let obj = cx.s().obj(e.affected);
        if obj.controller == player && obj.zone.is(ZoneKind::Exile) {
            granted_in_exile.push(e.affected);
        }
    }
    // Abilities of permanents, then abilities that function from the hand (cycling) and the graveyard (unearth), then the
    // exile zone's granted ones, then those of the cards the player owns in the shared command zone (commander ninjutsu,
    // CR 702.49d): an object there has no controller, so its owner activates (CR 602.2). A game with an empty command zone
    // walks nothing more.
    let given = layers::acquisition_possible(cx.cards(), cx.s());
    let sources: Vec<ObjectId> = cx
        .s()
        .battlefield()
        .iter()
        .copied()
        .filter(|&id| activation_source(cx, id, player, given))
        .chain(cx.s().zone(Zone::hand(player)).iter().copied())
        .chain(cx.s().zone(Zone::graveyard(player)).iter().copied())
        .chain(granted_in_exile)
        .chain(cx.s().zone(Zone::COMMAND).iter().copied().filter(|&id| cx.s().obj(id).owner == player))
        .collect();
    let forbidders = static_rules::activation_forbidders(cx);
    // The permanents that let a player pay another cost for an ability (CR 118.9, 602.2b): none, nearly always.
    let alternative_sources = static_rules::activation_alternative_sources(cx);
    // Split second (CR 702.61a-b): no activated ability but a special action (turning a face-down creature face up, CR 116.2b).
    let split = split_second(cx);
    for id in sources {
        let zone = cx.s().obj(id).zone.kind();
        let chars = cx.chars_ref(id);
        let givers = std::cell::OnceCell::new();
        for (index, ability) in chars.abilities().enumerate() {
            // Asked as the ability it is (CR 607.5): one an effect gave the source reads only its own links.
            let by = if given { cx.link_nth(id, &chars, index) } else { None };
            let Some(def) = activated(cx, ability) else { continue };
            if !activation_permitted(cx, id, player, ability, index, def, by) { continue; }
            if def.is_mana_ability()
                || (split && !def.special_action)
                || !def.functions_from(zone)
                || limit_reached(cx, id, &chars, index, def)
                || static_rules::activation_barred(cx, &forbidders, player, id, def)
            {
                continue;
            }
            match def.timing {
                // Foretell (CR 702.143a): during your own turn.
                Timing::OwnTurn if cx.s().turn.active != player => continue,
                // Suspend (CR 702.62a): whenever the card could be cast.
                // "Could begin to cast this card by putting it onto the stack from your hand" (CR 702.62a): from the zone
                // the ability works from, which is the zone the card would be cast from, and only where nothing would stop
                // that cast - a spell limit already reached (Archon of Emeria), the card's own "cast this spell only", a
                // ban on spells like it (the suspend rulings: "any other effects that could stop you from casting it"), a
                // spell with split second on the stack (CR 702.61a: suspend is a special action, which split second lets be
                // taken, but the card could not be cast). It could be cast as an instant could where a permission lets it
                // be cast as though it had flash, judged on the spell it would be (`as_though_flash`: Valley Floodcaller's
                // "noncreature spells"); a ban on spells like it is judged there too (`casts_forbidden_on_the_stack`).
                Timing::AsCast
                    if split
                        || cast_barred(cx, player).contains(cx.s().obj(id).zone)
                        || !cast_only_if_met(cx, cx.card(cx.s().obj(id).card), &Asker { instance: None, source: id, controller: player, by, spell: true })
                        || !(chars.is(CardType::Instant)
                            || chars.has(Keyword::Flash)
                            || cx.card(cx.s().obj(id).card).cast_as_though_flash
                            || flash_if_met(cx, cx.card(cx.s().obj(id).card), id, player)
                            || sorcery_timing(cx, player)
                            || as_though_flash(cx, id, None)) =>
                {
                    continue;
                }
                _ => {}
            }
            let sorcery = def.timing == Timing::Sorcery || def.cost.is_loyalty();
            // A static ability, or an effect about the player, may lift the timing restriction of a loyalty ability (CR 606.3).
            if sorcery
                && !sorcery_timing(cx, player)
                && !(def.cost.is_loyalty() && static_rules::instant_loyalty(cx, player, id))
                && !static_rules::instant_activation(cx, player, id, index as u8)
            {
                continue;
            }
            // A loyalty ability once per turn per permanent (CR 606.3).
            if def.cost.is_loyalty() && !loyalty_available(cx, id) {
                continue;
            }
            let _text = ability_text(cx, id, index);
            let asker = Asker { instance: None, source: id, controller: player, by, spell: false };
            // Which instance of the ability it is (CR 113.2c) is worked out only for a condition that may ask it.
            if let Some(condition) = def.condition
                && !condition(cx, &Asker { instance: Some(AbilityInstance { ability, acquisition: instance_nth(cx, id, &chars, index) }), ..asker })
            {
                continue;
            }
            // A face-down permanent a static ability says can't be turned face up is offered none of the special actions
            // that would (CR 101.2, 116.2b): restored after "loses all abilities" (`layers::turn_face_up_actions`), they are
            // vetoed here.
            if def.special_action && cx.cards().turns_face_up(ability) && static_rules::cant_be_turned_face_up(cx, cx.cards(), id) {
                continue;
            }
            // An X that can't be 0 counting targets there are none of ("X target ...", CR 107.3a, 601.2c): nothing may be
            // announced, and the activation would only be taken back.
            if def.x_cant_be_zero && def.cost.mana.x > 0 && x_target_cap(cx, &asker, def) < least_x(true) {
                continue;
            }
            // Each cost a static ability lets the player pay rather than its activation cost (CR 118.9, 602.2b: Forge Anew's,
            // Kili's {0} equip), made by that permanent (`ActionOption::paid_by`). A special action is no activation, and takes none.
            let alternatives: Vec<Grant> = if alternative_sources.is_empty() || def.special_action {
                Vec::new()
            } else {
                // An alternative cost with no {X} for an ability whose X can't be 0 leaves no X to announce (CR 107.3a, 118.9).
                // One that is the very cost the ability's own is - mana alone, the same mana - is that activation again.
                let same = def.cost_choice.is_empty() && def.cost.is_mana_only();
                static_rules::activation_alternatives(cx, &alternative_sources, player, id, def)
                    .into_iter()
                    .filter(|&(_, c)| !(same && c == def.cost.mana) && !x_only_zero(def.x_cant_be_zero, def.cost.mana.x, c.x))
                    .map(|(g, _)| g)
                    .collect()
            };
            let mut option = ActionOption { granted_by: granted_by(cx, id, Some(&chars), index, ability, &givers), ..ActionOption::on(ActionKind::ActivateAbility, id, index as u8) };
            // Its targets are judged as the very ability it is (`Asker::targeting`): which instance, worked out only for one
            // that targets.
            let asker = if def.modal.is_some() || !def.targets.is_empty() {
                Asker { instance: Some(AbilityInstance { ability, acquisition: instance_nth(cx, id, &chars, index) }), ..asker }
            } else {
                asker
            };
            let possible = match def.modal {
                Some(modal) => modes_possible(cx, &asker, modal),
                None if def.late_targets => slots_satisfiable(cx, &asker, def.targets),
                None => match def.divide {
                    Some(divide) => divided_activation_possible(cx, &asker, def, divide),
                    None => with_targets(cx, &asker, def.targets, &mut option),
                },
            };
            if !possible {
                continue;
            }
            // The ability for its own cost, and for each alternative cost, each an option of its own, whatever they cost (the
            // owner's decision of 2026-12-14): whether it can be paid is the payment's to find (CR 602.2b, 601.2g-h, 734.1).
            let alternative = |paid_by: Grant| ActionOption { paid_by: Some(paid_by), ..option.clone() };
            let alternatives: Vec<ActionOption> = alternatives.into_iter().map(alternative).collect();
            options.push(option);
            options.extend(alternatives);
        }
    }
}

/// What gave `id` the ability `ability` it has `index`th (as `Chars::abilities()` counts them), where another object's effect
/// did (CR 113.2c, 613.1f): Chromatic Lantern for the mana ability it gives a land, an Equipment for the ability it gives the
/// creature. Asked only of an ability that is not of the object's own card (its face, the card it copies) nor a rule's
/// (a basic land type's), so nearly never; `givers` keeps the object's givers once worked out (`layers::ability_givers`).
pub(crate) fn granted_by(
    cx: &Cx,
    id: ObjectId,
    chars: Option<&Chars>,
    index: usize,
    ability: AbilityRef,
    givers: &std::cell::OnceCell<[layers::Giver; cantrip_state::MAX_ABILITIES]>,
) -> Option<Grant> {
    let obj = cx.s().obj(id);
    if ability.card == cx.cards().intrinsic || ability.card == obj.card || ability.card == cx.cards().current(obj) || obj.copy.is_some_and(|c| c.card == ability.card) {
        return None;
    }
    let worked_out;
    let chars = match chars {
        Some(chars) => chars,
        None => {
            worked_out = cx.chars(id);
            &worked_out
        }
    };
    if ability.card == chars.card {
        return None;
    }
    let slot = chars.abilities.iter().enumerate().filter(|(_, a)| a.is_some()).nth(index)?.0;
    let giver = givers.get_or_init(|| layers::ability_givers(cx.cards(), cx.s(), &cx.g.log, id))[slot].object;
    (giver != ObjectId::NONE && giver != id).then_some(Grant { object: giver, ability })
}

/// How `source` acquired its `index`th ability, as `Chars::abilities()` counts them (CR 607.5; `layers::acquired`).
pub(crate) fn acquired_nth(cx: &Cx, source: ObjectId, index: usize) -> Acquired {
    if !layers::acquisition_possible(cx.cards(), cx.s()) {
        return Acquired::OWN;
    }
    let chars = cx.chars(source);
    let slot = chars.abilities.iter().enumerate().filter(|(_, a)| a.is_some()).nth(index).map_or(0, |(slot, _)| slot);
    layers::acquired(cx.cards(), cx.s(), &cx.g.log, source, &chars, slot)
}

/// What `whole`, a cost of the ability `ability` - the `index`th `source` has in `chars` - and the ways of paying it are asked as,
/// as far as they can be told apart: which instance of the ability it is (CR 113.2c) is worked out only for a cost with a part
/// that is a rule of its own (`cantrip_api::pay`), which alone can ask it. For one an effect gave, that works the source's
/// characteristics out again (`layers::instance`), and this is asked of every ability on the table.
#[allow(clippy::too_many_arguments)]
pub(crate) fn cost_asker(cx: &Cx, player: PlayerId, source: ObjectId, chars: &Chars, index: usize, ability: AbilityRef, by: Option<Linked>, def: &ActivatedDef, whole: &Cost) -> Asker {
    let asks = !whole.parts.is_at_most_source_tap() || def.cost_choice.iter().any(|way| !way.cost.parts.is_at_most_source_tap());
    let acquisition = if asks { instance_nth(cx, source, chars, index) } else { AbilityAcquisition::OWN };
    Asker::ability(source, player, AbilityInstance { ability, acquisition }, by)
}

pub(crate) fn instance_nth(cx: &Cx, source: ObjectId, chars: &Chars, index: usize) -> AbilityAcquisition {
    let slot = chars.abilities.iter().enumerate().filter(|(_, a)| a.is_some()).nth(index).map_or(0, |(slot, _)| slot);
    layers::instance(cx.cards(), cx.s(), &cx.g.log, source, chars, slot)
}

/// The marker in the history of an effect having allowed one more loyalty activation this turn (CR 606.3): an
/// activation of this ability index, past any a card prints.
pub const EXTRA_LOYALTY_ALLOWED: u8 = AbilityRef::EXTRA_LOYALTY_ALLOWED;

/// What `player` has to pay for an activation of `def`, an ability of `id`, with, where that is not all they have to pay
/// anything with (`plain`, `available`): `None` where it is. Waterbend (CR 701.67a-b): each untapped artifact or creature
/// may be tapped to pay {1} of the waterbend cost's generic mana - `bend`, its {X} as announced - and together no more than
/// that, whatever the total has besides (Anointed Peacekeeper's tax); one that could make mana is either (`TapFor`). So may
/// each untapped creature pay {1} of the generic mana of an ability that says so (Heirloom Epic's). The source of a {T} cost is tapped for it, so its own mana abilities cannot pay (CR 602.2b, 605.3b), nor may it be spent for
/// mana by another's ability (sacrificed to an altar, tapped by Urza) while paying it. The priority menu offers the
/// activation by it, and the advice of how much X could be paid judges X by it (`x_available`), so they never part.
pub(crate) fn activation_available<'a>(cx: &Cx, player: PlayerId, id: ObjectId, def: &ActivatedDef, bend: u32, plain: impl FnOnce() -> &'a Available) -> Option<Available> {
    // The permanents its cost taps besides its source ("{2}, Tap an untapped creature you control") are kept for it out of
    // what pays its mana (`Claim`).
    let claims = claims_of(&[&def.cost], id, None);
    let skip = def.cost.taps().then_some(id);
    if def.waterbend {
        let tap = TapFor::bending(bend);
        return Some(available_judged(cx, player, skip, ManaWindow::Payment, false, Some(tap), Untold::Anything, &claims));
    }
    // "For each mana in this ability's activation cost, you may tap an untapped creature you control rather than pay that
    // mana" (Heirloom Epic): each untapped creature may be tapped to pay {1} of the generic mana, as the payment offers it
    // (`pay_candidates`), or make mana instead where it could (`TapFor`).
    if def.tap_creatures_for_mana {
        let tap = TapFor { artifacts: false, creatures: true, convoke: false, bend: 0 };
        return Some(available_judged(cx, player, skip, ManaWindow::Payment, false, Some(tap), Untold::Anything, &claims));
    }
    if !claims.is_empty() {
        let plain = plain();
        let own = (def.cost.taps() && (has_mana_source(cx, id, player) || plain.spent.contains(&id))).then(|| available_without(cx, player, Some(id), ManaWindow::Payment));
        let base = own.as_ref().unwrap_or(plain);
        return base.claiming(cx, player, &claims, false).or(own);
    }
    if !def.cost.taps() {
        // An ability of a card in their hand (cycling), or in a graveyard, is paid for without the mana that card could be taken for.
        return if matches!(cx.s().obj(id).zone.kind(), ZoneKind::Hand | ZoneKind::Graveyard) { plain().apart_from(cx, player, id) } else { None };
    }
    let own = has_mana_source(cx, id, player) || plain().spent.contains(&id);
    own.then(|| available_without(cx, player, Some(id), ManaWindow::Payment))
}

/// Whether a loyalty ability of `id` may be activated now (CR 606.3): none has been this turn, or effects have allowed
/// more than have been. Counted in the history, where the activations and the allowances are both recorded.
fn loyalty_available(cx: &Cx, id: ObjectId) -> bool {
    if cx.s().obj(id).loyalty_turn != cx.s().turn.number {
        return true;
    }
    let (mut allowed, mut used) = (1usize, 0usize);
    for r in cx.history().select(EventQuery::kind(EventMask::ABILITY_ACTIVATED).object(id).this_turn()) {
        if let Event::AbilityActivated { ability, .. } = r.event {
            if ability.index == EXTRA_LOYALTY_ALLOWED {
                allowed += 1;
            } else if matches!(cx.cards().ability(ability), AbilityDef::Activated(d) if d.cost.is_loyalty()) {
                used += 1;
            }
        }
    }
    used < allowed
}

/// The words of the text the `index`th ability of `source` (numbered as its options are) is (CR 612.1): the granting text's
/// for one an effect granted (`layers::granted_words_at`, CR 611.2c, 612.3), else `source`'s now. What it is asked in from the
/// menu of actions on (`ability_text`), and what its stack item keeps as it is put on the stack (CR 602.2, 113.7a;
/// `StackItem::words`).
pub(crate) fn ability_words(cx: &Cx, source: ObjectId, index: usize) -> Words {
    // Nothing is worked out until a text has been changed (`GameState::text_changed`).
    if !cx.s().text_changed {
        return Words::NONE;
    }
    layers::nth_ability_words(cx.cards(), cx.s(), &cx.g.log, source, &cx.chars(source), index)
}

/// The `index`th ability of `source` taken up to be judged: what is asked of it - its condition, its costs, its targets, what
/// its mana may be spent on - reads `source`'s words as that ability's text has them (`ability_words`) until the guard drops
/// (`Cx::ability_text`).
#[inline]
pub(crate) fn ability_text<'a>(cx: &'a Cx, source: ObjectId, index: usize) -> crate::AbilityText<'a> {
    cx.ability_text(source, || ability_words(cx, source, index))
}

/// Activating a non-mana ability (CR 602.2): on the stack, then its costs.
#[allow(clippy::too_many_arguments)]
pub(crate) fn activate(
    cx: &mut Cx,
    player: PlayerId,
    source: ObjectId,
    ability: AbilityRef,
    index: u8,
    targets: &[Target],
    granted: Option<Grant>,
    paid_by: Option<Grant>,
    by: Option<Linked>,
) -> R<()> {
    // Its text is fixed as it is announced (CR 602.2, 113.7a), and everything asked of it from here on - its modes, its
    // targets, its costs - is asked in its words.
    let words = ability_words(cx, source, index as usize);
    cx.as_ability(source, words, |cx| activate_worded(cx, player, source, ability, index, targets, granted, paid_by, by, words))
}

/// `activate`, the ability's text read in `words` (`ability_words`).
#[allow(clippy::too_many_arguments)]
fn activate_worded(
    cx: &mut Cx,
    player: PlayerId,
    source: ObjectId,
    ability: AbilityRef,
    index: u8,
    targets: &[Target],
    granted: Option<Grant>,
    paid_by: Option<Grant>,
    by: Option<Linked>,
    words: Words,
) -> R<()> {
    let def = activated(cx, ability).expect("activated");
    if !activation_permitted(cx, source, player, ability, index as usize, def, by) { return Err(Stop::Cancel); }
    let paid = activating(def);
    // CR 602.2a: announced, its card revealed if it is in a hand or a library, before any choice or cost - shown as the
    // activation is committed, first of what its payment would make known (`Later`), so that nothing is revealed of an
    // activation given up (the owner's ruling of 2026-11-21).
    let mut later = Deferred::default();
    let zone = cx.s().obj(source).zone;
    if zone.is(ZoneKind::Hand) || zone.is(ZoneKind::Library) {
        later.defer(cx, Later::Reveal { player, source });
    }
    // What gave the source this ability (CR 113.2c, 613.1f): the option names it; read now, before any cost moves it (a cost
    // may sacrifice the very permanent that gave it).
    let granted = granted.or_else(|| granted_by(cx, source, None, index as usize, ability, &std::cell::OnceCell::new()));

    // "Sacrifice [the card that gives this ability]" (CR 201.5a): that permanent, which the payer must control.

    let mut item = stack_item(StackKind::Activated, source, ability, player, targets);
    // How the source acquired the ability (CR 607.5), read before any cost moves it: what it is linked by.
    item.acquired = acquired_nth(cx, source, index as usize);
    item.instance = instance_nth(cx, source, &cx.chars(source), index as usize);
    crate::given::used(cx, source, cx.g.cards.linked_card(ability.card), item.instance.acquired);
    // Its text is fixed as it is announced (CR 602.2, 113.7a): the source's words now, which nothing that changes the
    // source's text later changes.
    // One an effect granted is the granting text's, with its words (`ability_words`, CR 611.2c).
    item.words = words;
    // The activation cost: the ability's own, its mana and the whole of it. CR 118.9, 602.2b: a static ability may let the
    // player pay another cost rather than the ability's activation cost - an activated ability's analog of a mana cost (CR
    // 602.2b) - so rather than all of it, its parts other than mana and any choice among ways of paying it with them: Forge
    // Anew's {0} rather than Dissection Tools' "Sacrifice a creature". The option it was offered as names which
    // (`ActionOption::paid_by`), and it is paid if it still applies (`activation_cost`, as the menu row reckons it).
    let Some((mut mana, base)) = activation_cost(&*cx, player, source, def, paid_by) else { return Err(Stop::Cancel) };
    // An alternative cost with no {X} leaves an X that can't be 0 nothing to be (CR 107.3a, 118.9).
    if paid_by.is_some() && x_only_zero(def.x_cant_be_zero, def.cost.mana.x, mana.x) {
        return Err(Stop::Cancel);
    }

    // What mana may pay for it (CR 609.4b), which the advice of each choice below reads as the payment will.
    let instance = AbilityInstance { ability, acquisition: item.instance };
    let any = activation_any(cx, player, source, def.equip, mana.x > 0, instance);
    // CR 602.2b, 601.2b: a modal ability's modes first, then X, then the Phyrexian symbols paid with life.
    let mut mask = 0u32;
    if let Some(modal) = def.modal {
        mask = choose_modes(cx, player, source, Some(item.instance), ability, modal, (modal.min, modal.max), mana, by, any)?;
        item.modes = mask;
    }
    // CR 601.2b by way of 602.2b: the way of paying a cost that names a choice is chosen before X and the targets - none
    // where an alternative cost is paid rather than that cost (CR 118.9).
    // Its mana is part of the activation cost (CR 602.2b), so of the total determined below, which the cost changes and the
    // announcements of how its symbols are paid meet (CR 601.2f).
    let chosen_cost = if paid_by.is_some() { None } else { choose_cost_way(cx, &Asker::ability(source, player, instance, by), def, mana, paid, any)? };
    let whole = match chosen_cost {
        Some(part) => add_extra_totals(base, part).ok_or(Stop::Cancel)?,
        None => base,
    };
    if let Some(part) = chosen_cost { mana = mana.plus(&part.mana); }
    let granter = if whole.names_granter() {
        match granted.map(|g| g.object).filter(|&g| granter_pays(cx, &whole, player, g)) {
            Some(g) => Some(g),
            None => return Err(Stop::Cancel),
        }
    } else { None };
    // Whether mana abilities may be activated before the cost is paid (CR 601.2g): its total may include mana.
    let payment = !mana.is_zero() || mana.x > 0 || !cost_change_sources(cx).is_empty();
    // A cost sized by X (`VariableCost::TapX`, `Measured`): the most X may be announced as, what its candidates could pay by then.
    let sized = match whole.variable {
        Some(variable @ VariableCost::TapX(filter)) => {
            let there = |cx: &Cx| count_u32(tap_x_candidates(cx, source, player, filter, whole.taps(), by).len());
            Some((variable, if payment { most_by_then(cx, player, there(cx), permanents_at_most(cx)) } else { there(cx) }))
        }
        Some(variable @ VariableCost::Measured(measured)) => {
            let there = |cx: &Cx| measured_most(measured.measure, &mana_values(cx, &measured_candidates(cx, source, player, measured, paid, by)));
            let permanents = matches!(measured.take, CostTake::Sacrifice | CostTake::ExilePermanents);
            let untold = if measured.measure == CostMeasure::Count { permanents_at_most(cx) } else { i32::MAX as u32 };
            let most = if payment && permanents { most_by_then(cx, player, there(cx), untold) } else { there(cx) };
            Some((variable, measured_most_fed(cx, player, measured, most, !mana.is_zero() || mana.x > 0)))
        }
        _ => None,
    };
    // An X the text defines is not announced (CR 107.3c): it is determined with the total cost, below.
    if mana.x > 0 && def.x_defined.is_none() {
        // "X target lands" cannot be announced past the legal targets there are (CR 601.2c, 602.2b).
        let cap = x_target_cap(cx, &Asker { instance: None, source, controller: player, by, spell: false }, def);
        let cap = sized.map_or(cap, |(_, most)| cap.min(most)).min(most_x(mana, u32::from(mana.x)));
        // "Pay X life" (CR 107.3a, 119.4, 118.3): X is announced up to the life there is to pay beside the cost's other life.
        let cap = if whole.pay_x_life { cap.min((payable_life_for(cx, player, paid) - i32::try_from(whole.life).unwrap_or(i32::MAX)).max(0) as u32) } else { cap };
        // "Spend only black mana on X" (CR 107.3, 601.2h by way of 602.2b): X's generic mana only that mana may pay.
        mana = mana.with_x_mana(x_mana(def.x_mana, || item.words));
        // What the total comes to at each X (`x_total`), with the targets still to be chosen and the cost changes they may
        // meet (CR 601.2c, 601.2f by way of 602.2b), for the advice of how much X could be paid.
        let paid = XCost {
            modes: Some(mask),
            targets: targets.to_vec(),
            targets_later: def.modal.is_some() || (!def.targets.is_empty() && (def.divide.is_some() || !targets_with_activation(def))),
            ..untargeted_x(mana, XCosted::Ability(instance, by))
        };
        let n = announce(cx, player, source, &paid, least_x(def.x_cant_be_zero), cap)?;
        mana = x_total(&paid, n);
        item.x = n;
    }
    // CR 606.4, 107.3, 601.2b by way of 602.2b: "−X" announces X, up to the loyalty counters there are to remove (CR 118.3).
    if whole.loyalty() == Some(LOYALTY_MINUS_X) {
        let cap = cx.s().obj(source).counters(CounterKind::Loyalty).max(0) as u32;
        item.x = announce_x(cx, player, source, mana, None, None, least_x(def.x_cant_be_zero), cap, true, 0, "")?;
    }
    // CR 118.3, 602.2b: "Remove any number of [kind] counters from this" announces how many, up to the counters there are; the
    // number is the ability's X (CR 107.3), which its effect reads as "that many".
    let _removes = match whole.variable {
        Some(VariableCost::RemoveAnyNumberOfCounters(kind)) => {
            // Fixed removals of the same kind beyond the counters there are leave no X to pay (CR 118.3).
            let Some(cap) = source_counter_x_limit(cx, source, kind, &whole) else { return Err(Stop::Cancel) };
            item.x = announce_x(cx, player, source, mana, None, None, 0, cap, false, 0, VariableCost::RemoveAnyNumberOfCounters(kind).governs())? ;
            Some((kind, item.x))
        }
        _ => None,
    };
    // CR 107.3a, 601.2b by way of 602.2b: "Sacrifice X [permanents]" announces how many, up to the permanents there are that
    // could be, once for every X of the ability (CR 107.3i: an {X} in its mana cost has announced it already); which ones
    // are chosen as the cost is paid (CR 601.2h). "Sacrifice one or more [permanents]" is the same with at least one. The
    // number is the ability's X, which its effect reads as "for each ... sacrificed this way".
    if let Some(variable @ (VariableCost::SacrificeX(_) | VariableCost::SacrificeOneOrMore(_))) = whole.variable
        && mana.x == 0
    {
        let least = if matches!(variable, VariableCost::SacrificeOneOrMore(_)) { 1 } else { u32::from(least_x(def.x_cant_be_zero)) };
        let cap = if payment { variable_most(cx, source, player, variable, paid, by) } else { count_u32(variable_candidates(cx, source, player, variable, paid, by).len()) };
        item.x = announce_x(cx, player, source, mana, None, None, least, cap, false, 0, variable.governs())?;
    }
    // CR 107.3a, 601.2b by way of 602.2b: "Tap X untapped [permanents] you control" announces X with the rest, once for every X
    // of the ability (CR 107.3i: an {X} in its mana cost has announced it already), and is then a cost that taps X of them,
    // chosen as the cost is paid (CR 601.2h). A measured cost ("Exile X artifact cards from your graveyard", "Sacrifice a creature
    // with mana value X") announces X the same way and takes what measures it as the cost is paid, so the targets chosen
    // next read the X announced (CR 601.2c).
    if let Some((variable, most)) = sized {
        if mana.x == 0 {
            item.x = announce_x(cx, player, source, mana, None, None, u32::from(least_x(def.x_cant_be_zero)), most, false, 0, variable.governs())?;
        }
    }
    // CR 118.13a, 601.2b by way of 602.2b: how each symbol that can be paid in more than one way is paid is announced as the
    // ability is proposed - those the ability's own cost change makes part of its activation cost among them (Merseine's
    // "Pay enchanted creature's mana cost"), which the change adds again as the total is determined and are taken out there.
    let own_ways = own_ways_of_paying(cx, player, source, ability, by, def, targets);
    mana = mana.plus(&own_ways);
    announce_twobrids(cx, player, source, &mut mana, any)?;
    let life = announce_life(cx, player, source, &mut mana, any, paid)?;
    // What the mana paying its cost pays for (CR 106.6): the source as the ability is activated, as it begins to be put on
    // the stack (CR 602.2a, 113.7a), before any cost is paid - a cost that sacrifices or exiles it, or a mana ability
    // activated while paying that does (CR 601.2g-h), leaves it the source it was.
    let chars = cx.chars(source);
    // Whether its activation cost contains {X} (CR 602.2b, 107.3): the {X} of the ability's cost, or of the cost paid rather
    // than it (CR 118.9) or a way of paying it chosen, still on `mana` (`ManaCost::plus_x` keeps it), announced or defined by
    // its text (CR 107.3c), at any X.
    let paying = ability_payment(cx, source, &chars, def.equip, mana.x > 0);
    // CR 602.2a, 701.27g: put on the stack now, before its costs are paid; a slot counted by X reads the X announced.
    item.counted = item.x;
    item.since = cx.g.log.len() as u32;
    item.tapped_since = item.since;
    cx.st().stack_push(item);

    let mut targets: Vec<Target> = targets.to_vec();
    if let Some(modal) = def.modal {
        let of;
        (targets, of) = choose_slots(cx, player, source, Some(AbilityInstance { ability, acquisition: item.instance }), &mode_specs(modal, mask), u32::from(item.x), 0, announced_x(&item), by)?;
        set_item_targets(cx, &targets, &of);
    } else if let Some(divide) = def.divide
        && !def.targets.is_empty()
    {
        // CR 601.2c-d by way of 602.2b: the targets and their shares of the total, the one read now, before the costs.
        (targets, _) = announce_divided(cx, player, source, false, divide, def.targets, &item, u32::from(item.x), by)?;
    } else if !targets_with_activation(def) && !def.targets.is_empty() {
        // CR 601.2c by way of 602.2b: slots that are not announced with the action are chosen now, after X (a slot
        // counted by X, as Candelabra of Tawnos's "untap X target lands", reads the X just announced).
        let of;
        (targets, of) = choose_slots(cx, player, source, Some(AbilityInstance { ability, acquisition: item.instance }), def.targets, u32::from(item.x), 0, announced_x(&item), by)?;
        set_item_targets(cx, &targets, &of);
    }
    // CR 107.3c, 601.2f by way of 602.2b: an X the text defines ("X is twice the mana value of that spell") is read as the
    // total cost is determined, once the targets are announced, and is the ability's X on the stack.
    if let Some(defined) = def.x_defined
        && mana.x > 0
    {
        let n = defined(&*cx, &Asker { instance: None, source, controller: player, by, spell: false }, &targets);
        let x_mana = x_mana(def.x_mana, || item.words);
        mana = mana.with_x_mana(x_mana).plus_x(n * u32::from(mana.x), x_mana);
        item.x = n;
        let at = cx.s().stack.len() - 1;
        let mut with = cx.s().stack[at];
        with.x = n;
        cx.st().stack_set(at, with);
    }
    // CR 601.2f by way of 602.2b: the total cost, with what increases or reduces it, once the targets are announced: a
    // change may read them ("equip abilities you activate that target this creature cost {2} less"). It is locked in
    // here, so nothing that happens to a target later changes what is paid. Life a change adds (CR 118.8) is paid with the
    // rest of the cost's (CR 601.2h), after the mana abilities that may gain life first (CR 601.2g): the activation is
    // taken back now where none of them could make the whole of it payable (CR 119.4, 118.3) - the offer's question
    // (`life_payable_fed`) - and otherwise the payment refuses it where the life total then can't cover it.
    announce_hybrids(cx, player, source, Costed::Ability(source, ability, by), &mut mana, &targets, any)?;
    let split = announce_reduction(cx, player, source, Costed::Ability(source, ability, by), &mana, &targets, any)?;
    let added_life;
    let changers = cost_change_sources(cx);
    (mana, added_life) = {
        // The own change's symbols are in `mana` as announced above, so they are not added again (`change_parts_announced`).
        let (cost, life, least) = change_parts_announced(cx, &changers, player, Costed::Ability(source, ability, by), mana, None, &targets, &split, &own_ways, 0);
        (at_least(cost, least), life)
    };
    // What may take a permanent first: its cost and the way chosen with it, each read on its own (their total keeps no
    // permanents, `add_extra_totals`), and the additional costs static abilities apply.
    let takes = || takes_a_permanent(&base) || chosen_cost.as_ref().is_some_and(takes_a_permanent) || imposed_takes(cx, &changers, cx, player, Costed::Ability(source, ability, by));
    if added_life > 0 && !life_payable_fed(cx, player, life + added_life + whole.life, paid, takes, || mana_feed(cx, player)) {
        return Err(Stop::Cancel);
    }
    let life = life + added_life;
    // CR 118.8: the additional costs static abilities apply to it are part of the total, determined and locked in with it
    // (CR 601.2f, 602.2b), and paid with the rest of it.
    let imposed = cost_additions(cx, &changers, player, Costed::Ability(source, ability, by));
    let x_life = if whole.pay_x_life { u32::from(item.x) } else { 0 };
    // The life its total asks besides its mana, paid once the mana abilities are done (CR 601.2g-h).
    let owed_life = life + whole.life + x_life + imposed.iter().map(|(_, part)| part.life).sum::<u32>();
    // CR 601.2h by way of 602.2b: the symbols of the total a static ability lets the activator pay with life rather than mana
    // (K'rrik's), chosen before the mana abilities' window and paid with the mana.
    let symbol_life = announce_symbol_life(cx, player, source, &mut mana, Paying::Activating(paying, instance), paid, owed_life, true)?;

    // CR 601.2g: mana abilities precede every payment operation. Other source-specific operations still need to
    // join the same scheduler; the common object, mana, life, energy, counter, reveal and zone costs use it now.
    let mut helpers = Helpers {
        life: owed_life + symbol_life.life,
        symbol_life,
        // An alternative cost is paid rather than the waterbend cost (CR 118.9, 701.67a).
        waterbend: if def.waterbend && paid_by.is_none() { def.cost.mana.generic + u32::from(item.x) * u32::from(def.cost.mana.x) } else { 0 },
        waterbends: u32::from(def.waterbend && paid_by.is_none()),
        creatures: def.tap_creatures_for_mana,
        purpose: Paying::Activating(paying, instance),
        ..Helpers::NONE
    };
    if !mana.is_zero() {
        mana_activation_window(cx, player, source, mana, &helpers, 0)?;
        helpers.abilities_closed = true;
    }
    let Some(serial) = cx.s().stack.last().map(|item| item.serial) else { return Err(Stop::Cancel) };
    let scope = PaymentScope::Ability { serial, linked: cx.linked(&item), paid, asker: Asker::ability(source, player, instance, by), granter };
    let mut extra: Vec<_> = chosen_cost.into_iter().map(|part| (CostOrigin::CastingWay, part)).collect();
    extra.extend(imposed);
    let bill = Bill { extra: &extra, life, x_life, x: item.x, ..Bill::of(player, source, scope, &base, mana, &helpers) };
    let Paid { members: chosen, attacking, .. } = pay_scheduled_costs(cx, &bill, &mut later)?;
    // The activation is committed (CR 602.2b, 601.2h-i).
    commit(cx, &mut later)?;

    let at = cx.s().stack.len() - 1;
    let mut with = cx.s().stack[at];
    if let Some(target) = attacking { with.subject = target; }
    if !chosen.is_empty() {
        let objects: Vec<ObjectId> = chosen.into_iter().chain(cx.s().members(with.members).iter().copied()).collect();
        with.members = cx.st().members_push(&objects);
    }
    cx.st().stack_set(at, with);

    note_activation(cx, source, index as usize, def);

    // CR 602.2b, 601.2i: its costs paid, the ability is activated; what happens after is no longer while it is being activated.
    cx.g.activation = None;
    cx.emit_by(Event::AbilityActivated { source, ability, player, by: Grant::of(granted) }, item.instance);

    ops::became_targets(cx, targets.iter().copied(), &with);
    ops::commit_crime(cx, player, source, &targets);
    Ok(())
}

/// The symbols of an activation cost that its own cost change makes (`ActivatedDef::cost_change`, CR 601.2f by way of
/// 602.2b) and that can be paid in more than one way, so are announced as the ability is proposed (CR 118.13a, 601.2b):
/// its Phyrexian symbols (CR 107.4f) and monocolored hybrid symbols with a generic half (CR 107.4e). Read with the
/// targets announced with the action. Nothing for an ability with no change of its own.
fn own_ways_of_paying(cx: &Cx, player: PlayerId, source: ObjectId, ability: AbilityRef, by: Option<Linked>, def: &ActivatedDef, targets: &[Target]) -> ManaCost {
    let Some(change) = def.cost_change else { return ManaCost::ZERO };
    let more = change(cx, &Asker { instance: None, source, controller: player, by, spell: false }, Costed::Ability(source, ability, by), targets).more;
    ManaCost { phyrexian: more.phyrexian, twobrid: more.twobrid, hybrid_phyrexian: more.hybrid_phyrexian, ..ManaCost::ZERO }
}

/// The first step of activating an ability (CR 602.2a): the player announces it, and if `source` is a card in a hidden zone
/// (a hand or a library, CR 400.2) that card is revealed (CR 701.20a) - once, by the player activating it. A mana ability's
/// card is revealed as it is announced; any other ability's as the activation is committed (`Later::Reveal`, the owner's
/// ruling of 2026-11-21), first of what its payment makes known, so a cost that discards or exiles the card (cycling,
/// channel, a Spirit Guide's) is paid after it is shown. The reveal is this one event: the card is not kept
/// revealed while the ability is on the stack (CR 701.20a's lasting reveal is RX-7 in `docs/rules-exceptions.md`).
/// A special action is no activation (CR 116.2: foretell, plot, suspend reveal nothing by this rule), and a spell cast from a
/// hand is moved to the stack (CR 601.2a), where all see it.
pub(crate) fn reveal_if_hidden(cx: &mut Cx, player: PlayerId, source: ObjectId) {
    let zone = cx.s().obj(source).zone;
    if zone.is(ZoneKind::Hand) || zone.is(ZoneKind::Library) {
        Game::reveal(cx, player, &[source]);
    }
}

#[cfg(test)]
#[path = "activation_players_tests.rs"]
mod activation_players_tests;

#[cfg(test)]
#[path = "activation_allowance_tests.rs"]
mod activation_allowance_tests;
