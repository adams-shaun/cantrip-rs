//! What a prompt says of an action before it is taken, asked of the position or a copy of it (`Advice`): what it costs, what it
//! makes, the most an X could be, and the words of its menu row. Nothing here pays or changes anything.

use cantrip_api::*;
use cantrip_state::{XCost, XCosted};

use crate::{Cx, static_rules};
use crate::actions::priority_options;
use crate::activate::{activation_available, granted_by, ability_text, ability_words, activated, activation_cost, activation_total_waits, cost_asker, instance_nth};
use crate::cast::announce::{at_least_x, x_only_zero};
use crate::cast::announce::{with_defined_x, x_mana};
use crate::cast::as_cast::cast_face;
use crate::cast::cost::{cast_changes, cost_addition_sources, phyrexian_with_life, cast_parts, CastParts, change_total, cost_changers, deltas, life_for_mana_value};
use crate::cast::payable::{cast_looks_covered, LooksCast, raised_x, spell_may_tap, x_available, x_payable};
use crate::cast::as_cast::as_though_flash;
use crate::permissions::{flash_cost_needed, judging_cast};
use crate::cast::cost::NO_SHARE;
use crate::cast::ways::{By, Way};
use crate::layers;
use crate::mana::available::{available, claims_of, Available, replaced_yields, TapFor};
use crate::mana::search::any_types;
use crate::mana::yields::advised_productions;
use crate::pay::mana::{ability_payment, activation_any, mana_cost_share_judged, payment_for, restriction_from};
use crate::pay::offer::{activating, can_pay_other_now, imposed_payable, Judged};
use crate::pay::bans::may_sacrifice_for;
use crate::pay::bans::can_pay_life_for;
use crate::pay::offer::granter_pays;
use crate::pay::window::{mana_ability_options, ManaWindow};
use crate::permissions::{Allows, named_alternative, play_rule_at};
use crate::special::{COMPANION_COST, own_special_actions, special_action_cost, special_action_paying, special_action_whole_cost};
use crate::targets::targets_with_cast;

/// What activating the ability `index` of `source` (numbered as its options are) would cost `player` with each of
/// `candidates` as its one target, the total as it is determined once the target is announced (CR 601.2c, 601.2f,
/// 602.2b): for the menu row of an action whose cost depends on the target it would be announced with. With no candidates,
/// returns the untargeted total instead. Empty when
/// nothing could change that cost (no cost changer on the battlefield, none of the ability's own: a card's own "this
/// spell costs less" is never its abilities'), which is nearly always, or when it is no activated ability with a mana cost.
/// `paid_by`: the option is the activation for an alternative cost another permanent lets be paid rather than the
/// ability's activation cost (`ActionOption::paid_by`, CR 118.9, 602.2b), whose total is the alternative's, changed;
/// empty where that permanent no longer offers one (`activation_alternative`).
pub fn activation_costs(advice: &Advice, player: PlayerId, source: ObjectId, index: u8, candidates: &[Target], paid_by: Option<Grant>) -> Vec<(ManaCost, u32)> {
    let game = advice.game;
    let Some(ability) = game.chars(source).abilities().nth(index as usize) else { return Vec::new() };
    let AbilityDef::Activated(def) = game.cards.ability(ability) else { return Vec::new() };
    // What the total is made from: the ability's mana cost, or the alternative paid rather than its whole cost.
    let Some((base, _)) = activation_cost(game, player, source, def, paid_by) else { return Vec::new() };
    if def.special_action || activation_total_waits(def, base, paid_by) || !(advice.changers() || def.cost_change.is_some() || def.x_defined.is_some()) {
        return Vec::new();
    }
    advice.with(|cx| {
        let _text = ability_text(cx, source, index as usize);
        let row = ActivationRow::of(cx, advice, player, source, index, ability, def, base);
        if candidates.is_empty() { vec![row.total(&[])] } else { candidates.iter().map(|&t| row.total(&[t])).collect() }
    })
}

/// An activation's row asked of the advice copy: the ability as it is asked (CR 607.5, its own change reading its own
/// links), and its cost before the changes, an X its text defines read for the targets (CR 107.3c).
struct ActivationRow<'a> {
    cx: &'a Cx<'a>,
    sources: &'a [ObjectId],
    player: PlayerId,
    costed: Costed,
    asker: Asker,
    def: &'a ActivatedDef,
    x_mana: XMana,
    base: ManaCost,
}

impl<'a> ActivationRow<'a> {
    #[allow(clippy::too_many_arguments)]
    fn of(cx: &'a Cx<'a>, advice: &'a Advice, player: PlayerId, source: ObjectId, index: u8, ability: AbilityRef, def: &'a ActivatedDef, base: ManaCost) -> Self {
        let by = cx.link_of_nth(source, index as usize);
        let instance = AbilityInstance { ability, acquisition: instance_nth(cx, source, &cx.chars(source), index as usize) };
        let asker = Asker::ability(source, player, instance, by);
        let x_mana = x_mana(def.x_mana, || Query::words(cx, source));
        ActivationRow { cx, sources: advice.sources(), player, costed: Costed::Ability(source, ability, by), asker, def, x_mana, base }
    }

    /// The total with `targets` announced (CR 601.2f by way of 602.2b), and the life the changes add (CR 118.8).
    fn total(&self, targets: &[Target]) -> (ManaCost, u32) {
        let printed = with_defined_x(self.cx, &self.asker, self.def, self.x_mana, self.base, targets);
        change_total(self.cx, self.sources, self.player, self.costed, printed, None, targets)
    }

    /// The life alone the changes add with `targets` announced, for a total that waits on what is announced.
    fn added_life(&self, targets: &[Target]) -> u32 {
        deltas(self.cx, self.sources, self.player, self.costed, None, targets).life
    }
}

/// What the action `option` costs `player`, for its menu row and the seats that weigh it (`OptionCosts`), worked out on the
/// prompt's advice (`Advice`). Its `life` is as much of the life it costs (CR 118.3, 119.4) as is known before the action is
/// announced. It is what the cast or the activation pays whatever is announced - the
/// life of the cost it is made for (`cast`, `activate`, `special_action`, `activate_mana` read the same parts): an
/// activation's own, none where an alternative cost is paid rather than it (CR 118.9, 602.2b); a special action's whole cost
/// (a morph cost's "Pay 5 life", CR 702.37e); a cast's by the way it is made (Snuff Out's "Pay 4 life", an alternative cost
/// another object gives, life equal to the mana value a permission names, CR 118.9) and what every cast by it owes besides
/// (Fumarole's "pay 3 life", a permission's addition, CR 118.8) - and the life the cost changes in play add (CR 118.8, 601.2f:
/// War Room's own, Terror of the Peaks's), as the payment determines them (`deltas`), worked out only where something could
/// change the cost. Where they read the one target announced with the action (CR 601.2c), the least of what its candidates
/// make it (the row says each); targets chosen later are not known, and the changes are read without them. What is still to
/// be chosen as it is announced (CR 601.2b) is no part of it: Phyrexian symbols paid with life (CR 107.4f), "Pay X life", a
/// cost chosen among ways of paying it (Redirect Lightning's "pay 5 life or pay {2}"), an optional cost, a kicker. A change
/// adds no life to a special action (CR 116.1, `special_action`). Zero for any other option.
pub fn option_costs(advice: &Advice, player: PlayerId, option: &ActionOption) -> OptionCosts {
    let game = advice.game;
    let Some(source) = option.source else { return OptionCosts::default() };
    match option.kind {
        ActionKind::CastSpell => cast_option_costs(advice, player, option, source),
        // A special action of the player's own (CR 116.2c, `own_special_actions`): its whole cost's life.
        ActionKind::ActivateAbility if option.index >= PLAYER_SPECIAL_ACTION => {
            let life = own_special_actions(game, game.cards, player)
                .get(usize::from(option.index - PLAYER_SPECIAL_ACTION))
                .and_then(|action| match game.cards.ability(action.ability) {
                    AbilityDef::Activated(def) => Some(special_action_whole_cost(game, game.cards, action.source, action.ability, def).life()),
                    _ => None,
                })
                .unwrap_or(0);
            OptionCosts { life, ..OptionCosts::default() }
        }
        ActionKind::ActivateAbility => activation_option_costs(advice, player, option, source),
        _ => OptionCosts::default(),
    }
}

/// Whether `option` looks payable on the board as it stands: a naive guess, for a client to light up what looks playable and
/// for a seat to prune with. The engine never asks it: every play the rules let be begun is offered whatever it costs, and
/// the payment decides (CR 601.2g-h, 734.1). Each part of the cost is judged once, on its own (CR 118.3), with what there is
/// now: its mana - the least the menu row says it comes to (`option_costs`), any X at the least it may be announced as -
/// against the pool and what the player's mana abilities state they add (`available`), no order of activations searched; its
/// life against the life total; each other part (the source untapped, a creature to sacrifice, a card to discard) against
/// what there is to pay it with. No board after a payment, no "unsure": where it is wrong, the payment says so. True for
/// every option that pays nothing (a land played, a pass).
pub fn looks_payable(advice: &Advice, player: PlayerId, option: &ActionOption) -> bool {
    let Some(source) = option.source else { return true };
    match option.kind {
        ActionKind::CastSpell => cast_looks_payable(advice, player, option, source),
        ActionKind::ActivateAbility if option.index >= PLAYER_SPECIAL_ACTION => {
            let game = advice.game;
            let Some(action) = own_special_actions(game, game.cards, player).into_iter().nth(usize::from(option.index - PLAYER_SPECIAL_ACTION)) else { return false };
            let AbilityDef::Activated(def) = game.cards.ability(action.ability) else { return false };
            advice.with(|cx| special_action_looks_payable(cx, advice, player, action.source, action.ability, def))
        }
        ActionKind::ActivateAbility => activation_looks_payable(advice, player, option, source),
        // {3} (CR 702.139a), which mana for abilities or spells alone can't pay (CR 106.6).
        ActionKind::TakeCompanion => advice.with(|cx| advice.available(cx, player).covers_for(&COMPANION_COST, &ManaPayment::Other { x_cost: false })),
        _ => true,
    }
}

/// Whether one of `costs` - each a total's mana and the life it pays - looks payable: its life no more than the life total
/// allows (`can_pay_life_for`), and its mana, any X at the least it may be announced as (`x_least`), its Phyrexian symbols
/// paid with the life left as far as it goes (`phyrexian_with_life`, CR 107.4f), covered by what there is to pay with
/// (`covers`).
fn some_cost_covered(cx: &Cx, player: PlayerId, paid: Option<CostFor>, costs: &[(ManaCost, u32)], x_least: bool, covers: &dyn Fn(ManaCost) -> bool) -> bool {
    costs.iter().any(|&(mana, life)| {
        (life == 0 || can_pay_life_for(cx, player, life, paid))
            && phyrexian_with_life(cx, player, at_least_x(mana, x_least), life, paid, &|| false, &mut |cost, _| covers(cost))
    })
}

/// Whether what there is to pay with (`a`) covers `cost` for `payment`, the symbols mana of any color or type may pay viewed as
/// generic (`any`, CR 609.4b).
fn mana_covered(a: &Available, payment: &ManaPayment, any: AnyMana) -> impl Fn(ManaCost) -> bool {
    move |cost| a.covers_viewed(&cost, payment, &|c| any.view(c))
}

/// The totals `option_costs` says an action may come to: each with the candidate of its one target, else the one it comes
/// to before any target, else its base with the life it pays.
fn totals(costs: &OptionCosts) -> Vec<(ManaCost, u32)> {
    if !costs.each.is_empty() {
        costs.each.clone()
    } else {
        vec![costs.total.unwrap_or((costs.base, costs.life))]
    }
}

/// `looks_payable` of a cast (CR 601.2f-h): the parts of the cost of its way other than mana, and what every cast by it owes
/// besides (CR 118.8: the face's additional cost, one of its ways where it names a choice), each as it stands; then the least
/// it could be cast for (`cast_looks_covered`).
fn cast_looks_payable(advice: &Advice, player: PlayerId, option: &ActionOption, card: ObjectId) -> bool {
    let _face_up = layers::judged_face_up(&advice.game.state, card);
    let Some(parts) = cast_parts(advice, player, option, card) else { return false };
    let changes = cast_changes(advice, card, parts.def);
    // "X can't be 0" with a cost of the way that has no {X}: no X could be announced (CR 107.3a-b).
    if x_only_zero(parts.def.x_cant_be_zero, parts.def.cost.x, parts.way.mana.x) {
        return false;
    }
    advice.with(|cx| {
        let _face_up = layers::judged_face_up(cx.s(), card);
        let other = |cost: &Cost| can_pay_other_now(cx, &Asker::spell(card, player), cost, Judged::Cast, Some(CostFor::Spell));
        if !other(&parts.way) || !parts.owed.iter().all(other) {
            return false;
        }
        if !parts.def.additional_choice.is_empty() && !parts.def.additional_choice.iter().any(|c| other(&c.cost)) {
            return false;
        }
        // One of the ways of paying what the permission adds, where it names several (forage, CR 701.61a).
        let Some((terms, by)) = Way::named(cx, cx.cards(), player, card, option.index, option.granted_by, option.paid_by).map(|way| way.made_by(cx, cx.cards())) else { return false };
        if !by.additional_choice.is_empty() && !by.additional_choice.iter().any(|c| other(&c.cost)) {
            return false;
        }
        // What static abilities add to its cost (CR 118.8): permanents enough to pay it with.
        if !imposed_payable(cx, &cost_addition_sources(cx), cx, player, Costed::Spell(card), Some(CostFor::Spell), false) {
            return false;
        }
        // The life it pays whatever is announced (CR 119.4).
        if parts.life > 0 && !can_pay_life_for(cx, player, parts.life, Some(CostFor::Spell)) {
            return false;
        }
        let whole = cx.card(cx.s().obj(card).card);
        let own_way = option.paid_by.is_none() && by.way.is_none() && (1..=whole.ways.len()).contains(&usize::from(option.index));
        // Mana of any type or color the permission it is cast by, or a static ability, lets pay for it (CR 609.4b).
        let any = AnyMana::of(terms.any_type, terms.any_color).max(static_rules::spend_any_mana_for(cx, player, card, || SpendingFor::Casting));
        // A rule for paying its mana cost (CR 609.4b), where it is cast for it: no alternative cost, none the permission names,
        // no way of its own, bestow or overload (CR 118.9).
        let imposes = terms.instead.is_some() || by.life_for_mana_value || terms.flashback || terms.harmonize || terms.waterbend;
        let pays_mana_cost = option.paid_by.is_none() && !imposes && !own_way && !matches!(option.index, WAY_BESTOW | WAY_OVERLOAD);
        let share = if pays_mana_cost { mana_cost_share_judged(cx, player, card, parts.def, &parts.def.cost) } else { NO_SHARE };
        // The way's mana, what the permission adds; the face's additional cost is the least cost's own.
        let mut total = Cost { mana: parts.way.mana.plus(&parts.owed[1].mana), ..Cost::NONE };
        total.mana.generic += terms.more;
        // The cards they exile from the graveyard, which delve may not also exile (CR 118.3).
        let exiling = |c: &Cost| c.parts.retain(|p| p.rule.does.moves(pay::Zones::GRAVEYARD, pay::Zones::EXILE));
        total.parts = exiling(&parts.owed[1]);
        if own_way && let Some(both) = total.parts.try_and(exiling(&parts.way)) {
            total.parts = both;
        }
        let harmonize = Cost { parts: pay::PayParts::one(&pay::chosen::HARMONIZE, 1), ..Cost::NONE };
        let way = if terms.harmonize { Some(&harmonize) } else { own_way.then_some(&parts.way) };
        // The card's own "you may cast this spell as though it had flash if you pay {2} more" (CR 601.2b), owed where that
        // permission is all that lets it be cast now.
        let owed = option.index == 0 && by.flash_alternative.is_none() && flash_cost_needed(cx, parts.def, card, player) && !as_though_flash(cx, card, None);
        let plain = advice.available(cx, player);
        // The permanents its costs tap are kept for them out of what pays its mana (Sephara's fliers, `Claim`); the artifacts
        // and creatures a waterbend cost paid instead of its mana cost may tap (CR 701.67a-b).
        let claims = claims_of(&[&parts.way, &parts.owed[0], &parts.owed[1]], Asker::spell(card, player));
        let claimed = if claims.is_empty() { None } else { plain.claiming(cx, player, &claims, spell_may_tap(cx, &plain, player, card, parts.def)) };
        let bent = terms.waterbend.then(|| claimed.as_ref().unwrap_or(&plain).tapping(cx, player, TapFor::bending(total.mana.generic)));
        let a = bent.as_ref().or(claimed.as_ref()).unwrap_or(&plain);
        let cast = LooksCast { total, way, share, any, routed_x: terms.instead.is_some_and(|c| c.x_defined), owed, overload: option.index == WAY_OVERLOAD };
        // Judged as the spell it would be (CR 601.2f): what the way gives it as it is cast, read by the cost changes.
        // A cost its one target announced with the cast changes (CR 601.2c, 601.2f: "costs {3} less if it targets a tapped
        // creature") looks payable where it does for some candidate the option names, as its menu row says each.
        let each = changes && targets_with_cast(cx.cards(), parts.def) && option.targets_required == 1 && !option.target_candidates.is_empty();
        judging_cast(cx, card, option.granted_by, player, || {
            let judge = |targets: &[Target]| cast_looks_covered(cx, a, player, card, parts.def, &cast, targets);
            if each { option.target_candidates.iter().any(|&t| judge(&[t])) || option.targets_optional && judge(&[]) } else { judge(&[]) }
        })
    })
}

/// `looks_payable` of an activation (CR 602.2b): the parts of its cost other than mana as they stand - one of its ways of
/// paying where it names a choice - then its totals (`option_costs`). An ability's own {T} pays none of its mana.
fn activation_looks_payable(advice: &Advice, player: PlayerId, option: &ActionOption, source: ObjectId) -> bool {
    let game = advice.game;
    let chars = game.chars(source);
    let Some(ability) = chars.abilities().nth(usize::from(option.index)) else { return false };
    let AbilityDef::Activated(def) = game.cards.ability(ability) else { return false };
    if def.special_action {
        return advice.with(|cx| special_action_looks_payable(cx, advice, player, source, ability, def));
    }
    let Some((_, whole)) = activation_cost(game, player, source, def, option.paid_by) else { return false };
    let costs = option_costs(advice, player, option);
    advice.with(|cx| {
        let index = usize::from(option.index);
        // Its cost read in its own text (CR 612: a type it names, changed).
        let _text = ability_text(cx, source, index);
        let chars = cx.chars(source);
        let by = cx.link_nth(source, &chars, index);
        let asker = cost_asker(cx, player, source, &chars, index, ability, by, def, &whole);
        // A mana ability's cost is paid for a mana ability, which a ban on paying for "abilities that aren't mana abilities"
        // leaves alone (Karn's Sylex, CR 605.3a), as `mana_ability_payable` judges it where it is offered.
        let paid = if def.is_mana_ability() { Some(CostFor::ManaAbility) } else { activating(def) };
        let other = |cost: &Cost| can_pay_other_now(cx, &asker, cost, Judged::Activation, paid);
        // "Sacrifice [the card that gives this ability]", "Tap [it]" (CR 201.5a): the permanent that gave it, still there,
        // untapped where it is tapped, and the payer's to sacrifice (CR 701.21a, 101.2).
        if whole.names_granter() {
            let granted = granted_by(cx, source, None, index, ability, &std::cell::OnceCell::new());
            let Some(granter) = granted.map(|g| g.object).filter(|&g| granter_pays(cx, &whole, player, g)) else { return false };
            if whole.parts.any(pay::What::Giver, pay::Act::Tap, pay::Zones::NONE) && cx.s().obj(granter).tapped
                || whole.parts.any(pay::What::Giver, pay::Act::Remove, pay::Zones::GRAVEYARD) && !may_sacrifice_for(cx, player, granter, paid)
            {
                return false;
            }
        }
        // What static abilities add to its cost (CR 118.8): permanents enough to pay it with.
        if !imposed_payable(cx, &cost_addition_sources(cx), cx, player, Costed::Ability(source, ability, by), paid, false) {
            return false;
        }
        let ways: Vec<ManaCost> = if option.paid_by.is_some() || def.cost_choice.is_empty() {
            if !other(&whole) {
                return false;
            }
            vec![ManaCost::ZERO]
        } else {
            // Each judged whole: their total keeps none of the permanents they take (`add_extra_totals`).
            if !other(&whole) {
                return false;
            }
            def.cost_choice.iter().filter(|way| other(&way.cost)).map(|way| way.cost.mana).collect()
        };
        // What pays it as the payment has it (`activation_available`): not the source whose own {T} is in the cost (CR 602.2b,
        // 605.3b), nor what else the cost taps; the creatures or artifacts a waterbend cost or Heirloom Epic's taps.
        let plain = advice.available(cx, player);
        let bend = def.cost.mana.generic + u32::from(def.cost.mana.x) * u32::from(def.x_cant_be_zero);
        let instance = AbilityInstance { ability, acquisition: instance_nth(cx, source, &chars, index) };
        let own = activation_available(cx, player, source, instance, def, bend, || &plain);
        let a = own.as_ref().unwrap_or(&plain);
        let x_cost = def.cost.mana.x > 0;
        let payment = ability_payment(cx, source, &chars, def.equip, x_cost);
        let any = activation_any(cx, player, source, def.equip, x_cost, instance);
        let totals = totals(&costs);
        ways.iter().any(|way| {
            let with: Vec<(ManaCost, u32)> = totals.iter().map(|&(mana, life)| (mana.plus(way), life)).collect();
            some_cost_covered(cx, player, paid, &with, def.x_cant_be_zero, &mana_covered(a, &payment, any))
        })
    })
}

/// `looks_payable` of a special action (CR 116.2): its whole cost's parts other than mana (a morph cost's "Pay 5 life"), then
/// its mana as what changes it makes it (`special_action_cost`), which mana for abilities alone can't pay (CR 106.6).
fn special_action_looks_payable(cx: &Cx, advice: &Advice, player: PlayerId, source: ObjectId, ability: AbilityRef, def: &ActivatedDef) -> bool {
    let whole = special_action_whole_cost(cx, cx.cards(), source, ability, def);
    let asker = Asker::ability(source, player, AbilityInstance::new(ability, Acquired::OWN), None);
    if !can_pay_other_now(cx, &asker, &Cost { mana: ManaCost::ZERO, ..whole }, Judged::Activation, None) {
        return false;
    }
    let mana = special_action_cost(cx, player, source, ability, def);
    let payment = payment_for(cx, player, source, special_action_paying(cx, source, ability, def));
    let any = static_rules::spend_any_mana_for(cx, player, source, || SpendingFor::Other);
    let a = advice.available(cx, player);
    some_cost_covered(cx, player, None, &[(mana, whole.life())], def.x_cant_be_zero, &mana_covered(&a, &payment, any))
}

/// What a menu row says an action costs (`option_costs`), worked out on the prompt's advice (`Advice`).
#[derive(Clone, Default)]
pub struct OptionCosts {
    /// The life the action pays whatever is announced (CR 118.3, 119.4): its cost's own and what every cast owes besides,
    /// and the life the cost changes add - the least the candidates of the one target announced with it make it.
    pub life: u32,
    /// The life its cost asks of its own, before what the cost changes add: what `each` and `total` are told apart from.
    pub own_life: u32,
    /// The mana the total starts from before the cost changes (CR 601.2f): the cost the cast or activation is made for, with
    /// what every cast owes besides (its additional costs' mana, a permission's generic mana more).
    pub base: ManaCost,
    /// For a cast by a way a permanent gives or an alternative cost another object gives (CR 118.9): that cost, paid rather
    /// than the mana cost.
    pub paid: Option<Cost>,
    /// For a cast paid in life rather than its mana cost (CR 118.9, 119.4: Inside Information, Bolas's Citadel): that life,
    /// equal to the face's mana value (`life_for_cast`).
    pub for_life: Option<u32>,
    /// With each candidate of the one target announced with it (CR 601.2c, 601.2f), what the action then costs - its mana and
    /// the whole of the life it pays, its own (`own_life`) and what the changes add - where that is not `base` and `own_life`
    /// for some candidate; empty otherwise.
    pub each: Vec<(ManaCost, u32)>,
    /// What it costs before any target is announced, its mana and the whole of the life it pays, where `each` says nothing and
    /// something could change it - or for a cast by a cost another object gives, always; None otherwise, and where the total
    /// waits on what is announced (an {X} its caster announces, a way of paying chosen) or is paid in life.
    pub total: Option<(ManaCost, u32)>,
}

/// One copy of the position for the advice a prompt's menu rows ask (`advice_game`): made the first time a row asks what only
/// a frame's view can answer, and shared by every row of the prompt, so a prompt copies the game - its state and its log,
/// which grows with the game - at most once, and the layers are worked out once on that copy. What every row reads of the
/// position is found once too: the objects whose static abilities change costs (`cost_change_sources`). Where no row asks,
/// nothing is made: with no cost changer in play a prompt makes no copy for its rows' costs.
pub struct Advice<'g> {
    pub game: &'g crate::Game,
    copy: std::cell::RefCell<Option<crate::Game>>,
    sources: std::cell::OnceCell<Vec<ObjectId>>,
    pub(crate) spell_changers: std::cell::OnceCell<bool>,
    /// What the player asked of has to pay with (`available`), on the copy, found when `looks_payable` first asks.
    available: std::cell::OnceCell<(PlayerId, Available)>,
}

impl<'g> Advice<'g> {
    pub fn new(game: &'g crate::Game) -> Advice<'g> {
        Advice { game, copy: std::cell::RefCell::new(None), sources: std::cell::OnceCell::new(), spell_changers: std::cell::OnceCell::new(), available: std::cell::OnceCell::new() }
    }

    /// What `player` has to pay with on the copy (`available`): worked out once for the player first asked of, the one a
    /// prompt's rows are for; afresh for another.
    fn available(&self, cx: &Cx, player: PlayerId) -> std::borrow::Cow<'_, Available> {
        let (of, a) = self.available.get_or_init(|| (player, available(cx, player)));
        if *of == player { std::borrow::Cow::Borrowed(a) } else { std::borrow::Cow::Owned(available(cx, player)) }
    }

    /// The objects whose static abilities change costs where they are (`cost_change_sources`).
    fn sources(&self) -> &[ObjectId] {
        self.sources.get_or_init(|| cost_changers(self.game.cards, self.game).collect())
    }

    /// Whether anything in play changes costs.
    pub(crate) fn changers(&self) -> bool {
        !self.sources().is_empty()
    }

    /// Whether anything in play could change what a spell costs (CR 601.2f): an object with a cost change where it is
    /// (`cost_change_sources`), or a lasting effect a resolved spell or ability made.
    pub(crate) fn spell_changers(&self) -> bool {
        *self.spell_changers.get_or_init(|| {
            self.changers() || self.game.state.effects.iter().any(|e| matches!(e.kind, EffectKind::SpellCostChange { .. }))
        })
    }

    /// `f` asked of the copy through a frame's view. The copy is made outside any judgment of a card as another (a face-down
    /// card judged face up, CR 406.3a): a row that judges one says so on the copy for as long as it asks.
    pub(crate) fn with<T>(&self, f: impl FnOnce(&Cx) -> T) -> T {
        let ask = |g: &mut crate::Game| {
            let cx = Cx { g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
            f(&cx)
        };
        let fresh = || {
            let copy = advice_game(self.game);
            copy.state.judged_face_up.set(None);
            copy
        };
        match self.copy.try_borrow_mut() {
            Ok(mut slot) => ask(slot.get_or_insert_with(fresh)),
            // A row's question asked inside another's: none is, but a copy of its own is right where one would be.
            Err(_) => {
                debug_assert!(false, "a row's advice asked inside another's");
                ask(&mut fresh())
            }
        }
    }
}

/// `option_costs` of an activation (CR 602.2b): its cost as `activate` starts from it (`activation_cost`), and where
/// something could change it, the totals the changes make (CR 601.2f by way of 602.2b) - with each candidate of the one
/// target announced with it, else with none - and the life they add. A total that waits on what is announced
/// (`activation_total_waits`) is not said, but the life the changes add is (they read no X). A mana ability has no targets
/// (CR 605.1a): what its option carries as them are the permanents its cost takes. A special action's is its whole cost's
/// life, to which a change adds none (CR 116.1, `special_action`); what changes its mana is `special_action_costs`'.
fn activation_option_costs(advice: &Advice, player: PlayerId, option: &ActionOption, source: ObjectId) -> OptionCosts {
    let game = advice.game;
    let Some(ability) = game.chars(source).abilities().nth(usize::from(option.index)) else { return OptionCosts::default() };
    let AbilityDef::Activated(def) = game.cards.ability(ability) else { return OptionCosts::default() };
    if def.special_action {
        return OptionCosts { life: special_action_whole_cost(game, game.cards, source, ability, def).life(), base: def.cost.mana, ..OptionCosts::default() };
    }
    let Some((base, whole)) = activation_cost(game, player, source, def, option.paid_by) else { return OptionCosts::default() };
    let own = whole.life();
    let mut costs = OptionCosts { life: own, own_life: own, base, ..OptionCosts::default() };
    if !(advice.changers() || def.cost_change.is_some() || def.x_defined.is_some()) {
        return costs;
    }
    let waits = activation_total_waits(def, base, option.paid_by);
    let announced = !def.is_mana_ability() && option.targets_required == 1 && !option.target_candidates.is_empty();
    // Each total with the cost's own life and what the changes add: the life the activation pays.
    let whole_life = |(mana, added): (ManaCost, u32)| (mana, own + added);
    costs.life = advice.with(|cx| {
        let _text = ability_text(cx, source, usize::from(option.index));
        let row = ActivationRow::of(cx, advice, player, source, option.index, ability, def, base);
        if announced {
            let each: Vec<(ManaCost, u32)> = option
                .target_candidates
                .iter()
                .map(|&t| whole_life(if waits { (base, row.added_life(&[t])) } else { row.total(&[t]) }))
                .collect();
            let least = each.iter().map(|&(_, life)| life).min().unwrap_or(own);
            let least = if option.targets_optional { least.min(own + row.added_life(&[])) } else { least };
            if !waits && each.iter().any(|&(c, life)| c != base || life > own) {
                costs.each = each;
            }
            least
        } else if waits {
            own + row.added_life(&[])
        } else {
            let total = whole_life(row.total(&[]));
            costs.total = Some(total);
            total.1
        }
    });
    costs
}

/// `option_costs` of a cast (CR 601.2): what it pays whatever is announced, from what the option is made by as `cast` pays
/// it (`cast_parts`) - the life of the cost of its way (Snuff Out's "Pay 4 life", an alternative cost another object
/// gives), life equal to the mana value a permission names (Bolas's Citadel), what every cast owes besides (Fumarole's
/// "pay 3 life", a permission's addition) - and where something could change it, the totals the changes make once the target
/// announced with it is (CR 601.2c, 601.2f), else before any target, and the life they add.
fn cast_option_costs(advice: &Advice, player: PlayerId, option: &ActionOption, card: ObjectId) -> OptionCosts {
    let game = advice.game;
    // A card exiled face down is judged as the spell it would be (CR 406.3a).
    let _face_up = layers::judged_face_up(&game.state, card);
    let Some(CastParts { def, face, paid, for_life, life, base, .. }) = cast_parts(advice, player, option, card) else { return OptionCosts::default() };
    let given = paid.is_some();
    let own = life;
    let mut costs = OptionCosts { life: own, own_life: own, base, paid, for_life, ..OptionCosts::default() };
    // A total is said for what is paid in mana once announced; not for life paid rather than mana, nor an {X} not yet announced.
    let totals = for_life.is_none() && (base.x == 0 || given);
    if !cast_changes(advice, card, def) {
        costs.total = given.then_some((base, own));
        return costs;
    }
    let announced = targets_with_cast(game.cards, def) && option.targets_required == 1 && !option.target_candidates.is_empty();
    costs.life = advice.with(|cx| {
        let _face_up = layers::judged_face_up(cx.s(), card);
        // Each total with the cost's own life and what the changes add: the life the cast pays.
        let total = |targets: &[Target]| {
            let (mana, added) = change_total(cx, advice.sources(), player, Costed::Spell(card), base, face, targets);
            (mana, own + added)
        };
        let added = |targets: &[Target]| own + deltas(cx, advice.sources(), player, Costed::Spell(card), face, targets).life;
        let mut least = None;
        if announced {
            let each: Vec<(ManaCost, u32)> = option.target_candidates.iter().map(|&t| total(&[t])).collect();
            let fewest = each.iter().map(|&(_, life)| life).min().unwrap_or(own);
            least = Some(if option.targets_optional { fewest.min(added(&[])) } else { fewest });
            if each.iter().any(|&(c, life)| c != base || life > own) {
                costs.each = each;
            }
        }
        // A cost another object gives says what it comes to before any target, whatever its targets make it.
        if (costs.each.is_empty() || given) && totals {
            let untargeted = total(&[]);
            costs.total = Some(untargeted);
            least.get_or_insert(untargeted.1);
        }
        least.unwrap_or_else(|| added(&[]))
    });
    costs
}

/// The cost the alternative `grant` (`ActionOption::paid_by`) lets `player` pay rather than the activation cost of the
/// ability `index` of `source` (CR 118.9, 602.2b), before what changes it: what the activation's row is told apart from.
/// None where that permanent no longer offers one, or where it is no activated ability.
pub fn activation_alternative(game: &crate::Game, player: PlayerId, source: ObjectId, index: u8, grant: Grant) -> Option<ManaCost> {
    let ability = game.chars(source).abilities().nth(index as usize)?;
    let AbilityDef::Activated(def) = game.cards.ability(ability) else { return None };
    static_rules::named_activation_alternative(game, grant, player, source, def)
}

/// What `player` activating the mana ability `index` of `source` would add once the replacement effects on a permanent tapped
/// for mana have applied (CR 106.12b), for its menu row: for each type its chosen mana may be (None where it chooses none),
/// every outcome, in each order the player could apply them (`replace::mana_outcomes`) - the same judgment the tap itself and
/// what the player has to pay with (`available`) make. None where no replacement effect would change what it adds, which is
/// nearly always, or where it is no mana ability with {T} in its cost or its yield is not stated.
pub fn replaced_mana_yields(advice: &Advice, player: PlayerId, source: ObjectId, index: u8) -> Option<Vec<(Option<Mana>, Vec<ManaPool>)>> {
    let game = advice.game;
    if !crate::replace::mana_may_be_replaced_in(&game.state, game.cards) {
        return None;
    }
    let ability = game.chars(source).abilities().nth(index as usize)?;
    let AbilityDef::Activated(def) = game.cards.ability(ability) else { return None };
    if !def.is_mana_ability() || !def.cost.taps() || def.colors_from_sacrifice || def.adds.0.iter().all(|&n| n == 0) && def.adds_any == 0 && !matches!(def.mana_capability, Some(ManaCapability::FiniteBundles(..))) {
        return None;
    }
    advice.with(|cx| replaced_mana_yields_in(cx, player, source, ability, index, def))
}

fn replaced_mana_yields_in(cx: &Cx, player: PlayerId, source: ObjectId, ability: AbilityRef, index: u8, def: &ActivatedDef) -> Option<Vec<(Option<Mana>, Vec<ManaPool>)>> {
    let _text = ability_text(cx, source, index as usize);
    // Asked as the ability it is (CR 607.5): one an effect gave the source reads only its own links.
    let by = cx.link_of_nth(source, index as usize);
    if let Some(ManaCapability::FiniteBundles(bundles, _)) = def.mana_capability {
        let restriction = def.restricted.map(|r| restriction_from(cx, source, r, by));
        let mut changed = false;
        let mut pools = Vec::new();
        for bundle in bundles {
            let outcomes = replaced_yields(cx, source, player, bundle.0, 0, 0, restriction);
            changed |= outcomes.is_some();
            for pool in outcomes.map_or_else(|| vec![*bundle], |v| v.into_iter().map(|p| p.mana).collect()) {
                if !pools.contains(&pool) { pools.push(pool); }
            }
        }
        return changed.then_some(vec![(None, pools)]);
    }
    let types = if def.adds_any > 0 { any_types(cx, source, player, def, by, ability, index as usize) } else { 0 };
    let restriction = def.restricted.map(|r| restriction_from(cx, source, r, by));
    let choices: Vec<Option<Mana>> =
        if def.adds_any > 0 && types != 0 { Mana::ALL.into_iter().filter(|&m| types & (1 << m as u8) != 0).map(Some).collect() } else { vec![None] };
    let mut changed = false;
    let yields = choices
        .into_iter()
        .map(|chosen| {
            let mut made = def.adds.0;
            if let Some(m) = chosen {
                made[m as usize] = made[m as usize].saturating_add(u32::from(def.adds_any));
            }
            let outcomes = replaced_yields(cx, source, player, made, 0, 0, restriction).map_or_else(|| vec![ManaPool(made)], |o| {
                changed = true;
                o.into_iter().map(|p| p.mana).collect()
            });
            (chosen, outcomes)
        })
        .collect();
    changed.then_some(yields)
}

/// What `player` activating the mana ability `index` of `source` would add now where the ability states no yield of its own
/// (CR 106.7: Gaea's Cradle's "Add {G} for each creature you control"): each pool its effect could make, worked out by running
/// it on a copy of the position for every answer it asks (`effect_productions`), the judgment the payability advice makes of
/// such an ability (`worked_out_yields`, `spent_on_what_is_owed`). For a player's autotapper, which can't read the yield from
/// the ability. None where the yield is stated (`ActivatedDef::adds`, `adds_any`, its bundles, its source's power), where it is
/// no mana ability, where it meets what the player can't know (a card of a library, a chance), or where not every answer could
/// be judged - which under `CANTRIP_VERIFY` panics instead, naming the card and the gap (KI-124), as every judgment of such an ability does.
pub fn worked_out_mana_yields(game: &crate::Game, player: PlayerId, source: ObjectId, index: u8) -> Option<Vec<ManaPool>> {
    let ability = game.chars(source).abilities().nth(index as usize)?;
    let definition = game.cards.ability(ability);
    let AbilityDef::Activated(def) = definition else { return None };
    if !def.is_mana_ability() || def.mana.is_none() || def.adds.0.iter().any(|&n| n > 0) || def.adds_any > 0 || def.mana_capability.is_some() {
        return None;
    }
    let mut copy = advice_game(game);
    let cx = Cx { g: &mut copy, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
    // Asked as the ability it is (CR 607.5): one an effect gave the source reads only its own links.
    let by = cx.link_of_nth(source, index as usize);
    let made = advised_productions(&cx, source, player, ability, index as usize, by)?;
    (made.terminal_types == 0 && made.combined.is_none()).then(|| made.pools.into_iter().map(ManaPool).collect())
}

/// The face a cast option casts (CR 709.3, 716.3, 721.3, 712.6a): the card itself, or the face its way number names.
pub fn cast_face_of(game: &crate::Game, card: ObjectId, index: u8) -> &'static CardDef {
    cast_face(game.cards.get(game.state.obj(card).card), index)
}

thread_local! {
    /// How many copies of a position this thread has made for advice (`advice_game`): what a prompt costs is checked by it.
    static ADVICE_COPIES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many copies of a position this thread has made for advice (`advice_game`) - the state and the whole log each - so a
/// test can hold a prompt to the one copy its rows share (`Advice`).
pub fn advice_copies() -> u64 {
    ADVICE_COPIES.with(|n| n.get())
}

/// A copy of the position (no tree) to ask the rules of, through a frame's view, for a menu row's advice.
/// The ability whose own text is being read is being read on it too (`Cx::ability_text`), as on `Game::hypothetical`.
pub(crate) fn advice_game(game: &crate::Game) -> crate::Game {
    ADVICE_COPIES.with(|n| n.set(n.get() + 1));
    crate::Game { state: game.state.clone(), log: game.log.clone(), tree: crate::tree::Tree::new(), at: crate::tree::NodeId::ROOT, cards: game.cards, verify: false, max_events: game.max_events, history_end: None, check: crate::StateCheck::NONE, spells_as_cast: Default::default(), own_text: game.own_text.clone(), producible_path: game.producible_path.clone(), hypothetical_chance: None, effect_words: game.effect_words.clone(), afterward: None, mana_activation_x: None, mana_rider: 0, mana_interval: None, activation: None, takeback: Default::default(), effect_scope: None, choices_announced: false, casting: None, asking_anew: None, one_event: crate::OneEvent::NONE }
}

/// What `player` would be offered at this priority with a thousand mana of every type in their pool: what a script's refusal
/// of a cast or an activation is held against, so that one that holds only because the cost could not be paid (CR 601.2g,
/// 602.2b: such an action is not offered at all) is told from one the rules under test refuse. Nothing is paid; the pool
/// of a copy is all that changes.
pub fn options_with_mana_to_spare(game: &crate::Game, player: PlayerId) -> Vec<ActionOption> {
    let mut copy = advice_game(game);
    copy.state.update_player(player, |p| {
        for mana in Mana::ALL {
            p.pool.0[mana as usize] += 1000;
        }
    });
    let mut cx = Cx { g: &mut copy, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
    priority_options(&mut cx, player)
}

/// Whether `option`, one of `options_with_mana_to_spare` or `payment_mana_options_with_mana_to_spare`, looks payable there
/// (`looks_payable`): on a copy of the game with a thousand mana of every type in `player`'s pool, for the scenario harness to
/// tell a play refused for want of mana from one refused for anything else.
pub fn looks_payable_with_mana_to_spare(game: &crate::Game, player: PlayerId, option: &ActionOption) -> bool {
    let mut copy = advice_game(game);
    copy.state.update_player(player, |p| {
        for mana in Mana::ALL {
            p.pool.0[mana as usize] += 1000;
        }
    });
    looks_payable(&Advice::new(&copy), player, option)
}

/// For each type of mana, the other types `player` may spend a unit of it as though it were now, a bit for each `Mana` (CR
/// 609.4b: Sunglasses of Urza's white as though red) - what every payment reads as it spends a unit (`spend_any_now`), for
/// the scenario harness to tell whether a unit a payment spent without asking may have been spent as another type. Mana
/// spent as though it were mana of any color or any type (`AnyMana`: Mycosynth Lattice's, a permission's to cast one
/// spell) is not among them: such a payment views the cost's colored symbols as generic (`AnyMana::view`), and each unit is
/// spent as its own type. All zero, and nothing asked, while no permanent has such a rule. A copy of the game is read.
pub fn spend_as_though_now(game: &crate::Game, player: PlayerId) -> [u8; 6] {
    let mut copy = advice_game(game);
    let cx = Cx { g: &mut copy, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
    let spenders = static_rules::any_mana_spenders(&cx);
    if spenders.is_empty() { [0; 6] } else { static_rules::spend_as_though(&cx, &spenders, player) }
}

/// `options_with_mana_to_spare` for a payment: the mana abilities `player` could activate while paying a cost (CR 601.2g,
/// 605.3a) with a thousand mana of every type to spare, for the scenario harness to tell a mana ability refused at a payment
/// for want of mana from one refused for any other reason.
pub fn payment_mana_options_with_mana_to_spare(game: &crate::Game, player: PlayerId) -> Vec<ActionOption> {
    let mut copy = advice_game(game);
    copy.state.update_player(player, |p| {
        for mana in Mana::ALL {
            p.pool.0[mana as usize] += 1000;
        }
    });
    let cx = Cx { g: &mut copy, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
    let mut options = Vec::new();
    mana_ability_options(&cx, player, ManaWindow::Payment, &mut options);
    options
}

/// For a spell being cast whose additional cost sacrifices any number of permanents for a reduction each (CR 601.2b,
/// `Cost::less_each`): the generic mana each takes off, and how many its caster could sacrifice, for the announcement's prompt.
/// None for any other spell.
pub fn sacrifices_for_reduction(advice: &Advice, spell: ObjectId, player: PlayerId) -> Option<(u8, usize)> {
    let game = advice.game;
    let obj = game.state.obj(spell);
    let def = game.cards.get(game.cards.cast_as(obj));
    let cost = def.additional_cost.filter(|c| c.less_each() > 0 && c.parts.measures_x())?;
    Some((cost.less_each(), advice.with(|cx| crate::pay::offer::spell_measured_most(cx, spell, player, cost.parts.iter())) as usize))
}

/// For an announcement of an X paid in mana (CR 601.2b) - an {X} in a spell's mana cost or an activation cost, or a kicker
/// with {X} - that carries what the total is at each X (`paid`, `RequestKind::PayCosts::x_cost`) and lets X be at most
/// `most`: the most X the mana `player` has and could make could pay for (advice, CR 601.2g), or `None` when not even `least`
/// could be. Each X is judged by the total the cast or activation would then lock in (`x_payable`): the cost changes
/// applied as they are once the targets are announced (CR 601.2c, 601.2f), at some legal announcement of them. The total
/// keeps what restricts the mana that pays X ("Spend only black mana on X", `ManaCost::x_mana`), so the mana that could
/// pay either X or the rest is split between them as the payment would split it. Every X it answers was judged payable, so
/// it never says more could be paid than can.
pub fn most_affordable_x(advice: &Advice, player: PlayerId, source: ObjectId, paid: &XCost, least: u32, most: u32) -> Option<u32> {
    if paid.per == 0 {
        return None;
    }
    advice.with(|cx| {
        // An ability's own words, where the announcement waits for its X: the menu's copy of the game is not that run, which
        // reads them (`activate`).
        let _text = match paid.costed {
            XCosted::Ability(instance, _) => Some(cx.ability_text(source, || {
                let chars = cx.chars(source);
                let nth = chars.abilities().enumerate().position(|(nth, a)| a == instance.ability && instance_nth(cx, source, &chars, nth) == instance.acquisition);
                nth.map_or_else(|| Query::words(cx, source), |nth| ability_words(cx, source, nth))
            })),
            XCosted::Spell | XCosted::SpecialAction(_) => None,
        };
        most_affordable_x_in(cx, player, source, paid, least, most)
    })
}

fn most_affordable_x_in(cx: &Cx, player: PlayerId, source: ObjectId, paid: &XCost, least: u32, most: u32) -> Option<u32> {
    // What pays for it is the same at every X, unless a waterbend cost's {X} lets more be tapped for it.
    let bends = match paid.costed {
        XCosted::Ability(AbilityInstance { ability, .. }, _) | XCosted::SpecialAction(ability) => activated(cx, ability).is_some_and(|d| d.waterbend),
        XCosted::Spell => false,
    };
    let once = (!bends).then(|| x_available(cx, player, source, paid, least));
    let pays = |n: u32| match &once {
        Some(a) => x_payable(cx, a, player, source, paid, n),
        None => x_payable(cx, &x_available(cx, player, source, paid, n), player, source, paid, n),
    };
    if least > most {
        return None;
    }
    // Mana limited by the spell's mana value pays only from some X on, and a cost change may take more off from some X on
    // (`raised_x`): the search starts from the largest of those that is payable, or from the least.
    let raised = match (&once, paid.costed) {
        (Some(a), XCosted::Spell) => {
            let obj = cx.s().obj(source);
            raised_x(cx, a, player, source, cx.card(cx.cards().cast_as(obj)), paid.base.x)
        }
        _ => Vec::new(),
    };
    // Paying for more X rarely makes the total cheaper: the most is found by doubling past it, then halving back, and only an
    // X judged payable is ever kept.
    let start = raised.into_iter().rev().filter(|&n| n > least && n <= most).chain([least]).find(|&n| pays(n))?;
    let (mut good, mut step) = (start, 1u32);
    let mut bad = loop {
        let next = good.saturating_add(step).min(most);
        if next == good {
            return Some(good);
        }
        if !pays(next) {
            break next;
        }
        good = next;
        step = step.saturating_mul(2);
    };
    while bad - good > 1 {
        let mid = good + (bad - good) / 2;
        if pays(mid) { good = mid } else { bad = mid }
    }
    Some(good)
}

/// What casting a card by the cast option `option` costs `player` before any target is announced, with the cost changes in
/// play applied (CR 601.2f), wherever the card is cast from - a hand, the command zone with the commander tax (CR 903.8), a
/// graveyard, exile, the top of a library - by the rules or a permission (`cast_parts`, as `cast` reckons it): its mana cost, an alternative
/// cost of its own (a way, overload), or a face's mana cost (an Adventure, an Omen, a half, a back face, a bestowed Aura),
/// or what the permission names instead, with what the permission adds and the mana of its additional cost (CR 118.8), what
/// increases and reduces the total (Thalia, Helm of Awakening) and what sets its least (Trinisphere); and the life the
/// changes add. For the menu row, so a cast says what it will cost before it is paid: the total is the one the cast locks
/// in (`change_total`, as `apply_cost_changes_total`). `None` when nothing could change it (no cost changer in play, none
/// of the card's own, no commander tax), which is nearly always; for a cast another object gives the cost of
/// (`option_costs` says what those cost) or paid in life; and for a cost with {X}, whose total waits on the X announced.
/// The cost it starts from is returned with the total, so the row says something only where the changes make a difference.
pub fn cast_total(advice: &Advice, player: PlayerId, option: &ActionOption) -> Option<(ManaCost, ManaCost, u32)> {
    let card = option.source?;
    // A card exiled face down is judged as the spell it would be (CR 406.3a).
    let _face_up = layers::judged_face_up(&advice.game.state, card);
    let CastParts { def, face, paid, for_life, base, .. } = cast_parts(advice, player, option, card)?;
    if paid.is_some() || for_life.is_some() || base.x > 0 || !cast_changes(advice, card, def) {
        return None;
    }
    let (total, life) = advice.with(|cx| {
        let _face_up = layers::judged_face_up(cx.s(), card);
        change_total(cx, advice.sources(), player, Costed::Spell(card), base, face, &[])
    });
    // `cast_total` says the life the changes add (its callers read it so); `option_costs` says the whole life paid.
    Some((base, total, life))
}

/// What a cast by a way a permanent grants that is its cost (CR 604, 118.9: escape, mayhem, Iroh's flashback) costs `player`,
/// read for the face it casts as the offer and the cast read it (CR 709.3a, `granted_way_cost`), before cost changes. For
/// the menu row, since a way's text need not say it (Iroh's "the flashback cost is equal to that card's mana cost"). `None`
/// for any other cast.
pub fn granted_cast_cost(advice: &Advice, player: PlayerId, option: &ActionOption) -> Option<Cost> {
    let card = option.source?;
    let _face_up = layers::judged_face_up(&advice.game.state, card);
    let parts = cast_parts(advice, player, option, card)?;
    parts.paid.filter(|_| parts.granted)
}

/// The player a question is waiting on, or the one with priority: whose options a menu row describes.
fn asked_player(state: &GameState) -> PlayerId {
    state.agenda.iter().rev().find_map(|f| f.pending.as_ref().map(|r| r.player)).unwrap_or(state.turn.priority)
}

/// The life a cast pays instead of its mana cost (CR 118.9, 119.4), for the menu row and the seats that weigh it: a
/// permission's life equal to the face's mana value (Inside Information, Bolas's Citadel's for the top of the library). None
/// for a cast paid in mana.
pub fn life_for_cast(q: &dyn Query, cards: &CardTable, player: PlayerId, option: &ActionOption) -> Option<u8> {
    let card = option.source?;
    let way = Way::named(q, cards, player, card, option.index, option.granted_by, None)?;
    let By::Route(route) = way.by else { return None };
    route.life().then(|| u8::try_from(life_for_mana_value(way.face).life()).unwrap_or(u8::MAX))
}

/// The text an option is matched by and a menu row shows: an alternative cost's, a granted way's or an ability's. A cast a
/// standing permission lets a card have (CR 601.3) says what the permission changes: "Flashback {2}{R}" for a flashback granted
/// (Snapcaster Mage), "Cast without paying its mana cost", "Cast by paying {1}{U} instead". A cast another object makes
/// possible says which, where its cost does not already (`ActionOption::granted_by`): "Mystic Forge", "Pay {E} rather than its
/// mana cost (Lurrus of the Dream-Den)", so two permissions that would both let a card be cast read apart.
pub fn describe(cards: &'static CardTable, state: &GameState, log: &[Record], option: &ActionOption) -> std::borrow::Cow<'static, str> {
    let Some(source) = option.source else { return "".into() };
    match option.kind {
        ActionKind::CastSpell => {
            // A card exiled face down is described as the spell it would be (CR 406.3a).
            let _face_up = layers::judged_face_up(state, source);
            let text = describe_cast(cards, state, log, option, source);
            // A fused cast says so whatever it is paid with (CR 702.102a): "Fuse: both halves - Without paying its mana cost".
            match option.index {
                WAY_FUSED if !text.starts_with("Fuse") => format!("Fuse: both halves - {text}").into(),
                _ => text,
            }
        }
        // A land a way a permanent gives lets be played says the way (Serra Paragon's); one a rule or an effect lets be played
        // names it (Bolas's Citadel, Yawgmoth's Will), as a cast does, and so does a permission where another one would let
        // the land be played too.
        ActionKind::PlayLand => {
            let printed = describe_way(cards, state, log, option, source);
            match option.granted_by {
                Some(g) if let Some(way) = cards.way_of(g.ability) => way.text.into(),
                Some(g) if permission_named(cards, state, source, g) => match printed {
                    "" => permission_name(cards, state, g).into(),
                    printed => format!("{printed} ({})", permission_name(cards, state, g)).into(),
                },
                _ => printed.into(),
            }
        }
        // An ability activated for a cost another permanent lets be paid rather than its activation cost - all of it, what
        // is not mana too (CR 118.9, 602.2b) - so "rather than its cost": the ability's text, the cost and the permanent, so
        // it reads apart from the ability for its own cost.
        ActionKind::ActivateAbility if let Some(g) = option.paid_by => {
            let printed = describe_way(cards, state, log, option, source);
            let reader = crate::resolve::Reader { cards, state, events: log };
            let ability = layers::chars(cards, state, log, source).abilities().nth(option.index as usize);
            let cost = ability.and_then(|a| match cards.ability(a) {
                AbilityDef::Activated(def) => static_rules::named_activation_alternative(&reader, g, asked_player(state), source, def),
                _ => None,
            });
            match cost {
                Some(cost) => format!("{printed} - paying {cost} rather than its cost ({})", permission_name(cards, state, g)).into(),
                None => format!("{printed} ({})", permission_name(cards, state, g)).into(),
            }
        }
        // The special action of a companion (CR 116.2g): what it costs and which card it brings in.
        ActionKind::TakeCompanion => format!("{COMPANION_COST}: Put {} in hand.", cards.get(state.obj(source).card).name).into(),
        _ => describe_way(cards, state, log, option, source).into(),
    }
}

/// What made an action possible, as the player knows it: the permanent, the spell, retrace.
fn permission_name(cards: &CardTable, state: &GameState, g: Grant) -> String {
    if g.ability.is_retrace() { "Retrace".to_string() } else { cards.get(state.obj(g.object).card).name.to_string() }
}

/// What a cast's menu row names the permission `g` by: what made it possible (`permission_name`), unless it is one of several
/// ways one card gives to cast cards from the same zone (Muldrotha, the Gravetide's, one for each permanent type, CR 601.3) -
/// then the way's own words, which say which permission the row casts by, and so which type the card is cast as: two rows
/// that differ only in that read apart ("Impending 4—{1}{G}{G} (... an enchantment spell from your graveyard.)").
fn permission_label(cards: &CardTable, state: &GameState, g: Grant) -> String {
    let def = cards.get(g.ability.card);
    let given = def.delayed.iter().filter_map(|a| match a {
        AbilityDef::GrantedWay(w) => Some(w),
        _ => None,
    });
    if let Some(way) = cards.way_of(g.ability)
        && way.permission
        && def.granted_ways.iter().chain(given).filter(|w| w.permission && w.from == way.from).count() > 1
    {
        return way.text.to_string();
    }
    permission_name(cards, state, g)
}

/// Whether a menu row names what made it possible: always a rule of a permanent's, a way it gives, retrace or an effect's
/// say-so (Yawgmoth's Will); a play permission an effect gave only where another permission for the card would let it be
/// played or cast too, so the rows read apart.
fn permission_named(cards: &CardTable, state: &GameState, source: ObjectId, g: Grant) -> bool {
    play_rule_at(cards, g.ability).is_some()
        || cards.get(g.ability.card).permanent_way(g.ability).is_some()
        || g.ability.is_retrace()
        || !state.permissions.iter().any(|p| p.by == g && state.permission_covers(p, source))
        || state.permissions.iter().filter(|p| state.permission_covers(p, source)).count() > 1
}

fn describe_cast(cards: &'static CardTable, state: &GameState, log: &[Record], option: &ActionOption, source: ObjectId) -> std::borrow::Cow<'static, str> {
    let whole = cards.get(state.obj(source).card);
    let face = cast_face(whole, option.index);
    // A face other than the card itself is named by its name, the prototyped face, which has the card's, by its keyword
    // line (CR 719.3): "Prototype {2}{R} — 3/2".
    let face_label = if option.index == WAY_PROTOTYPE { whole.prototype.map_or(face.name, |p| p.text) } else { face.name };
    // A way a permanent gives names the face it casts wherever the card could be cast as more than one: "Unholy Annex: Once
    // during each of your turns, ...".
    let of_way = |text: &'static str| -> std::borrow::Cow<'static, str> {
        if std::ptr::eq(face, whole) && whole.inset_faces().next().is_none() && !whole.back.is_some_and(|b| b.has_cost) && whole.prototype.is_none() {
            text.into()
        } else {
            format!("{face_label}: {text}").into()
        }
    };
    let reader = crate::resolve::Reader { cards, state, events: log };
    let player = asked_player(state);
    let through = option.granted_by.and_then(|_| Way::named(&reader, cards, player, source, option.index, option.granted_by, None)).map(|way| way.by);
    let permission = |g: Grant| permission_label(cards, state, g);
    // An alternative cost another object gives (CR 118.9): its own words, after the face it casts where the card has more than
    // one, as a way a permanent gives says them ("Peter Parker: Web-slinging"), then the permission it is cast by, if any.
    if let Some(alternative) = option.paid_by.and_then(|g| named_alternative(&reader, cards, g)) {
        let text = of_way(alternative.what.text);
        return match option.granted_by {
            Some(g) => format!("{text} ({})", permission(g)).into(),
            None => text.into(),
        };
    }
    let printed = describe_way(cards, state, log, option, source);
    let face_cost = option.index == 0 || matches!(option.index, WAY_ADVENTURE | WAY_OMEN | WAY_SPLIT_LEFT | WAY_SPLIT_RIGHT | WAY_BACK_FACE | WAY_PROTOTYPE);
    match (through, option.granted_by) {
        (None, _) | (_, None) => printed.into(),
        // A way a permanent gives (CR 118.9): its words, after the face it casts where the card has more than one.
        (Some(By::Way(way)), _) => of_way(way.what.text),
        (Some(By::Route(route)), Some(g)) => {
            // A permission's own alternative cost, for the face cast (CR 118.9): life equal to its mana value, nothing, other
            // mana, or flashback.
            if face_cost && route.life() {
                let life = life_for_mana_value(face).life();
                return match option.index {
                    0 => format!("Cast by paying {life} life instead").into(),
                    _ => format!("{face_label}: cast by paying {life} life instead").into(),
                };
            }
            // A waterbend cost it names instead (Hama's), for the face cast: its {X} is that face's mana value (CR 601.2f).
            if face_cost
                && option.index != 0
                && route.terms.waterbend
                && let Some(cost) = route.instead(face)
            {
                return format!("{face_label}: cast by waterbending {cost} instead").into();
            }
            if option.index == 0 && (route.terms.instead.is_some() || route.terms.flashback || route.terms.harmonize) {
                // A flashback or harmonize granted costs the card's own mana cost unless the grant names another.
                let cost = route.instead(face).unwrap_or(whole.cost);
                return if route.terms.flashback {
                    format!("Flashback {cost}").into()
                } else if route.terms.harmonize {
                    format!("Harmonize {cost}").into()
                } else if route.terms.waterbend {
                    // Paid as a waterbend cost (CR 701.67a), even where it is {0}.
                    format!("Cast by waterbending {cost} instead").into()
                } else if cost == ManaCost::ZERO {
                    "Cast without paying its mana cost".into()
                } else {
                    format!("Cast by paying {cost} instead").into()
                };
            }
            // A permanent's permission to cast cards in exile (CR 601.3) says what it adds: "Cast by removing three counters
            // from among creatures you control"; cast for an alternative cost or as another face, the way says so too.
            if let Allows::Exile(_, cast) = route.allows {
                return if option.index == 0 { cast.text.into() } else { format!("{printed} ({})", lowercase_first(cast.text)).into() };
            }
            // A way a permanent gives that is a permission (Lurrus's): its words for a face's mana cost.
            if let Allows::Way(_, way) = route.allows
                && face_cost
            {
                return of_way(way.text);
            }
            // A play permission an effect gave names its source only where another one would let the card be cast too.
            let named = permission_named(cards, state, source, g);
            match (printed.is_empty(), named) {
                (_, false) => printed.into(),
                (true, true) => permission(g).into(),
                (false, true) => format!("{printed} ({})", permission(g)).into(),
            }
        }
    }
}

fn lowercase_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| c.to_lowercase().chain(chars).collect())
}

fn describe_way(cards: &'static CardTable, state: &GameState, log: &[Record], option: &ActionOption, source: ObjectId) -> &'static str {
    match option.kind {
        ActionKind::CastSpell if matches!(option.index, WAY_ADVENTURE | WAY_OMEN) => {
            cards.get(state.obj(source).card).inset_face(option.index).map_or("", |a| a.name)
        }
        _ if option.index == WAY_BACK_FACE => cards.get(state.obj(source).card).back.map_or("", |b| b.name),
        ActionKind::CastSpell if option.index == WAY_BESTOW => "Bestow",
        ActionKind::CastSpell if option.index == WAY_PROTOTYPE => cards.get(state.obj(source).card).prototype.map_or("", |p| p.text),
        ActionKind::CastSpell if option.index == WAY_SPLIT_LEFT => cards.get(state.obj(source).card).split.map_or("", |h| h.0.name),
        ActionKind::CastSpell if option.index == WAY_SPLIT_RIGHT => cards.get(state.obj(source).card).split.map_or("", |h| h.1.name),
        ActionKind::CastSpell if option.index == WAY_OVERLOAD => "Overload",
        ActionKind::CastSpell if option.index == WAY_FUSED => "Fuse: both halves",
        ActionKind::CastSpell if option.index > 0 => {
            cards.get(state.obj(source).card).ways.get(option.index as usize - 1).map_or("", |w| w.text)
        }
        ActionKind::ActivateAbility if option.index >= PLAYER_SPECIAL_ACTION => state
            .effects
            .iter()
            .find_map(|e| match e.kind {
                EffectKind::PlayerSpecialAction { ability, .. } if e.source == source => Some(cards.ability(ability).text()),
                _ => None,
            })
            // Else a plot action a rule gives the card on top of its owner's library: the one `own_special_actions` numbers so.
            .or_else(|| {
                let reader = crate::resolve::Reader { cards, state, events: log };
                let own = own_special_actions(&reader, cards, state.obj(source).owner);
                own.get(usize::from(option.index - PLAYER_SPECIAL_ACTION)).filter(|a| a.source == source).map(|a| cards.ability(a.ability).text())
            })
            .unwrap_or(""),
        ActionKind::ActivateAbility => {
            let chars = layers::chars(cards, state, log, source);
            chars.abilities().nth(option.index as usize).map(|a| cards.ability(a).text()).unwrap_or("")
        }
        _ => "",
    }
}
