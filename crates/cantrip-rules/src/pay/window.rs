//! Mana abilities (CR 605): which a player may activate, the chance to while a cost is paid (CR 601.2g), activating one, and the
//! triggered mana abilities that resolve with it.

use cantrip_api::*;
use cantrip_state::XCosted;

use crate::{Cx, R, static_rules, Stop};
use crate::actions::stack_item;
use crate::activate::{
    ability_text, ability_words, acquired_nth, activated, activation_permitted, activation_source, cost_asker, granted_by,
    instance_nth, limit_reached, note_activation, reveal_if_hidden,
};
use crate::cast::announce::{
    announce, announce_hybrids, announce_life, announce_reduction, announce_symbol_life, announce_x, choose_cost_way,
    least_x, untargeted_x, x_mana, x_mana_as_paid,
};
use crate::cast::cost::{
    add_extra_totals, at_least, change_any, change_parts_split, cost_additions, cost_change_sources,
    mana_activation_cost, x_total,
};
use crate::layers;
use crate::mana::available::{
    activation_covered, Alternative, available, available_without, mana_trigger_holders, replaced_yields,
    sacrifice_triggers, Tap, tap_triggers, waiting_mana_triggers,
};
use crate::mana::search::any_types;
use crate::mana::yields::{advised_productions, producible_types};
use crate::pay::executor::{Bill, Deferred, pay_scheduled_costs, PaymentScope};
use crate::pay::mana::{
    ability_payment, activation_any, as_paid_on, Helpers, Paying, payment_for, quality_groups, quality_uncovered,
    restriction_from, spend_any_now, spendable, uncovered_as, uncovered_helps, with_as_though,
};
use crate::pay::offer::{
    activation_takes, can_pay_both, can_pay_other_as, imposed_payable, imposed_takes, Judged, life_payable_fed,
    mana_ability_payable, mana_feed, ManaFeed, takes_a_permanent,
};
use crate::pay::parts::{
    atomic_costs, can_pay_life, color_sacrifice_component, granter_pays, pays_permanents, source_counter_x_limit,
};
use crate::special::{granted_special_actions, mana_special_action, SPECIAL_ACTION_LIMIT, take_mana_special_action};

/// CR 304.5, 602.5e, 605.3a: a mana ability may be used while paying unless it explicitly requires priority.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ManaWindow {
    Priority,
    Payment,
}

impl ManaWindow {
    pub(crate) fn allows(self, def: &ActivatedDef) -> bool {
        !def.priority_only || self == Self::Priority
    }
}

pub(crate) fn mana_ability_options(cx: &Cx, player: PlayerId, window: ManaWindow, options: &mut Vec<ActionOption>) {
    mana_ability_options_as(cx, player, window, options, Judged::Activation);
}

/// The mana abilities `player` could activate now, their costs judged as `judged` says (`Judged::Nested` for the
/// question `tappable_for_mana` asks).
pub(crate) fn mana_ability_options_as(cx: &Cx, player: PlayerId, window: ManaWindow, options: &mut Vec<ActionOption>, judged: Judged) {
    let forbidders = static_rules::activation_forbidders(cx);
    // What changes the costs of the abilities judged, read once (empty, so unallocated, in nearly every game).
    let changers = if judged == Judged::Nested { Vec::new() } else { cost_change_sources(cx) };
    // The mana abilities under way: none is offered again until it has resolved, nor a {T} ability of a source whose {T}
    // one of them is to pay (`UnderWay`). Empty unless a mana ability with a mana cost is being paid.
    let under_way = UnderWay::of(cx);
    let given = layers::acquisition_possible(cx.cards(), cx.s());
    // While a card is played with the mana of lands alone (Word of Command, CR 724.7), only the player's lands' mana abilities.
    let lands_only = static_rules::land_mana_only(cx, player);
    for &id in cx.s().battlefield() {
        if !activation_source(cx, id, player, given) || lands_only && !static_rules::land_of(cx, id, player) {
            continue;
        }
        let chars = cx.chars(id);
        let givers = std::cell::OnceCell::new();
        for (index, ability) in chars.abilities().enumerate() {
            // Asked as the ability it is (CR 607.5): one an effect gave the source reads only its own links.
            let by = if given { cx.link_nth(id, &chars, index) } else { None };
            let Some(def) = activated(cx, ability) else { continue };
            if !activation_permitted(cx, id, player, ability, index, def, by) { continue; }
            if !def.is_mana_ability()
                || !window.allows(def)
                || def.from != ZoneKind::Battlefield
                || under_way.bars(cx, id, &chars, index, ability, def)
                || limit_reached(cx, id, &chars, index, def)
                || static_rules::activation_barred(cx, &forbidders, player, id, def)
            {
                continue;
            }
            let _text = ability_text(cx, id, index);
            let costed = Costed::Ability(id, ability, by);
            let cost = mana_activation_cost(cx, &changers, player, costed, def);
            let cost_asker = cost_asker(cx, player, id, &chars, index, ability, by, def, &cost);
            if !mana_ability_payable(cx, &cost_asker, def, &cost, judged) {
                continue;
            }
            // The additional costs static abilities apply to it (CR 118.8, 605.3a), judged where its cost changes are.
            if !imposed_payable(cx, &changers, cx, player, costed, Some(CostFor::ManaAbility), judged != Judged::Nested && !cost.mana.is_zero()) {
                continue;
            }
            // "Activate only if ..." (CR 602.5b), as Fanatic of Rhonas's ferocious mana.
            if let Some(condition) = def.condition
                && !condition(cx, &Asker { instance: Some(AbilityInstance {ability,acquisition:instance_nth(cx,id,&chars,index)}), source: id, controller: player, by, spell: false })
            {
                continue;
            }
            // A mana ability with a mana cost of its own (Sunken Ruins' {U/B}) is offered whether or not the other sources look
            // able to pay that cost, its own {T} not among them (CR 605.3a, 602.2b, 609.4b): that is how payable it looks
            // (`ActionOption::looks`), never judged where it is judged for what mana abilities could tap (`Judged::Nested`),
            // where asking what the player can pay would ask it again. Where it names a choice of ways, it looks payable if the
            // cost with some way that could be paid does (CR 118.3). The mana of each way that could be paid, worked out as it
            // is asked (no list kept per decision).
            let ways = || {
                def.cost_choice.iter()
                    .filter(|way| can_pay_both(cx, &cost_asker, &cost, &way.cost, judged, Some(CostFor::ManaAbility)))
                    .map(|way| way.cost.mana)
            };
            let mut option = ActionOption::on(ActionKind::ActivateAbility, id, index as u8);
            if def.cost.mana.x == 0 && judged != Judged::Nested && (cost.mana != ManaCost::ZERO || ways().any(|m| m != ManaCost::ZERO)) {
                let a = available_without(cx, player, def.cost.tap.then_some(id), ManaWindow::Payment);
                // Judged only for a cost with no {X} (above).
                let payer = ability_payment(cx, id, &chars, false, false);
                let purpose = SpendingFor::Activating(payer, AbilityInstance { ability, acquisition: instance_nth(cx, id, &chars, index) });
                let any = static_rules::spend_any_mana_for(cx, player, id, || purpose);
                let takes = || activation_takes(cx, &changers, player, costed, def);
                let covers = |way: ManaCost| change_any(cx, &changers, player, costed, def.cost.mana.plus(&way), None, &[], None, &mut |cost, least| {
                    activation_covered(cx, &a, player, id, &at_least(cost, least), &payer, purpose, any, &takes)
                });
                option.looks = a.looks(if def.cost_choice.is_empty() { covers(ManaCost::ZERO) } else { ways().any(covers) });
            }
            option.snow = chars.supertypes.snow;
            option.granted_by = granted_by(cx, id, Some(&chars), index, ability, &givers);
            option.restriction = def.restricted.map(|r| restriction_from(cx, id, r, by));
            // The permanents a cost takes come with the activation, as its option's candidates - but tapped ones are chosen
            // as the activation is made, once its mana is paid (`activate_mana`, CR 605.3a, 601.2g-h).
            if let Some(p) = def.cost.permanents.filter(|p| !p.tapped) {
                let asker = Asker { instance: None, source: id, controller: player, by, spell: false };
                option.target_candidates = cx
                    .permanents_of(player)
                    .into_iter()
                    .filter(|&o| pays_permanents(cx, &def.cost, &p, &asker, o, Some(CostFor::ManaAbility)))
                    .map(Target::Object)
                    .collect();
                option.targets_required = p.count;
                // A cost of separately specified parts, or one a cost change may rewrite, chooses its objects as each part
                // is paid (`activate_mana`), not with the activation.
                // So does one with too few of them now, payable only once its life is paid (`payable_after_life`, CR 601.2h).
                option.targets_optional = !def.cost.components.is_empty() || !changers.is_empty() || def.cost_change.is_some()
                    || option.target_candidates.len() < p.count as usize;
            }
            if def.colors_from_sacrifice {
                // Each sacrifice component has its own filter. Other permanent operations do not name the object
                // whose producible mana the ability refers to.
                let (mut colors, mut colorless) = (ColorSet::NONE, false);
                let mut parts = Vec::new();
                atomic_costs(&def.cost, &mut parts);
                let asker = Asker { instance: None, source: id, controller: player, by, spell: false };
                let mut candidates = Vec::new();
                let Some(color_component) = color_sacrifice_component(def) else { continue };
                for (component, part) in parts.into_iter().enumerate() {
                    if component != color_component { continue; }
                    if part.sacrifice_self { candidates.push(id); }
                    if part.sacrifice_granter {
                        if let Some(grant) = option.granted_by.and_then(|g| g.some()) { candidates.push(grant.object); }
                    }
                    if let Some(p) = part.permanents.filter(|p| p.action == PermanentAction::Sacrifice && !part.tap_permanents) {
                        let p = PermanentCost { tapped: false, ..p };
                        candidates.extend(cx.permanents_of(player).into_iter().filter(|&o|
                            pays_permanents(cx, part, &p, &asker, o, Some(CostFor::ManaAbility))));
                    }
                }
                for land in candidates {
                    let (c, n) = producible_types(cx, land);
                    colors = ColorSet(colors.0 | c.0);
                    colorless |= n;
                    option.names_nothing |= c.is_empty() && !n;
                }
                option.color_choices = colors;
                if colorless {
                    option.mana = Some(Mana::C);
                }
            } else if def.any_color {
                option.color_choices = match def.colors_from {
                    Some(from) => from(cx, &Asker { instance: None, source: id, controller: player, by, spell: false }),
                    None if def.colors.is_empty() => ColorSet(0b11111),
                    None => def.colors,
                };
                // With no color to choose it is still offered, and adds no mana (CR 106.5).
            }
            options.push(option);
        }
    }
    // The special actions effects let the player take at mana-ability times (CR 116.2c, 117.1d; Channel's): offered whenever
    // they could activate a mana ability, numbered among their own special actions. None while the player plays a card with
    // the mana of their lands alone (Word of Command, CR 724.7).
    if !lands_only {
        for (n, action) in granted_special_actions(cx.s(), player).take(SPECIAL_ACTION_LIMIT).enumerate() {
            if action.timing == SpecialActionTiming::ManaAbility
                && let Some(def) = activated(cx, action.ability)
                && can_pay_life(cx, player, def.cost.life)
            {
                options.push(ActionOption::on(ActionKind::ActivateAbility, action.source, PLAYER_SPECIAL_ACTION + n as u8));
            }
        }
    }
    // Mana abilities that function from the hand (CR 113.6, 605): Elvish Spirit Guide's exile-this-card - no land's.
    for &id in cx.s().zone(Zone::hand(player)).iter().filter(|_| !lands_only) {
        let def = cx.card(cx.s().obj(id).card);
        for (index, ability) in def.abilities.iter().enumerate() {
            let AbilityDef::Activated(a) = ability else { continue };
            if !a.is_mana_ability()
                || !window.allows(a)
                || a.from != ZoneKind::Hand
                || static_rules::activation_barred(cx, &forbidders, player, id, a)
            {
                continue;
            }
            let ability_ref = AbilityRef { card: cx.s().obj(id).card, index: index as u8 };
            if !under_way.abilities.is_empty() && under_way.bars(cx, id, &cx.chars(id), index, ability_ref, a) {
                continue;
            }
            let costed = Costed::Ability(id, ability_ref, None);
            let cost = mana_activation_cost(cx, &changers, player, costed, a);
            if !can_pay_other_as(cx, &cost_asker(cx, player, id, &cx.chars(id), index, ability_ref, None, a, &cost), &cost, judged, Some(CostFor::ManaAbility)) {
                continue;
            }
            if let Some(condition) = a.condition
                && !condition(cx, &Asker { instance: None, source: id, controller: player, by: None, spell: false })
            {
                continue;
            }
            // Offered whether or not its mana cost looks payable (above).
            let mut looks = Looks::Payable;
            if cost.mana.x == 0 && cost.mana != ManaCost::ZERO && judged != Judged::Nested {
                let available = available_without(cx, player, None, ManaWindow::Payment);
                let chars = cx.chars(id);
                // Judged only for a cost with no {X} (above).
                let payer = ability_payment(cx, id, &chars, false, false);
                let purpose = SpendingFor::Activating(payer, AbilityInstance { ability: ability_ref, acquisition: instance_nth(cx, id, &chars, index) });
                let any = static_rules::spend_any_mana_for(cx, player, id, || purpose);
                let takes = || activation_takes(cx, &changers, player, costed, a);
                looks = available.looks(change_any(cx, &changers, player, costed, a.cost.mana, None, &[], None, &mut |cost, least| {
                    activation_covered(cx, &available, player, id, &at_least(cost, least), &payer, purpose, any, &takes)
                }));
            }
            options.push(ActionOption {
                restriction: a.restricted.map(|r| restriction_from(cx, id, r, None)),
                looks,
                ..ActionOption::on(ActionKind::ActivateAbility, id, index as u8)
            });
        }
    }
}

/// Activating a mana ability (CR 605.3): its costs, then its effect, at once.
pub fn activate_mana(
    cx: &mut Cx,
    player: PlayerId,
    source: ObjectId,
    index: u8,
    color: Option<Color>,
    colorless: bool,
    sacrifice: &[Target],
) -> R<()> {
    // Only this activation's barrier ends before its immediate resolution
    // (CR 401.5, 605.3b). A surrounding cast or activation keeps its own barrier.
    let held = crate::library_visibility::hold(cx);
    // Asked as the ability it is (CR 607.5): one an effect gave the source reads only its own links - its colors, its
    // restriction, its costs and its effect.
    let by = if index < PLAYER_SPECIAL_ACTION { cx.link_of_nth(source, index as usize) } else { None };
    // Recorded for a take-back of the action it is activated during, which may not reverse it (`takeback`, CR 734.1).
    let run = crate::takeback::begin(cx.g, source);
    // A mana ability activated while an ability resolves (paying a cost it asks for) is its own text, its source's now, as are
    // the triggered mana abilities it triggers (`Cx::own_text`).
    // How many mana abilities the frame has under way (`Frame::mana_abilities`): this one is recorded as it begins, and is no
    // longer once it is activated or given up. One stopped at a question stays under way in the position while the question
    // waits (CR 602.2, 605.3a): the run is put back to the position the question was asked in (`Game::run`), and the answer's
    // re-run rolls it back with the rest of the run.
    let under_way = cx.s().agenda.get(cx.frame).map(|f| f.mana_abilities.len());
    let done = cx.with_mana_interval(source, |cx| {
        cx.own_text(false, |cx| activate_mana_as(cx, player, source, index, color, colorless, sacrifice, by, held))
    });
    if let Some(n) = under_way
        && cx.s().agenda[cx.frame].mana_abilities.len() > n
    {
        let frame = cx.frame;
        cx.st().update_frame(frame, |f| f.mana_abilities.truncate(n));
    }
    crate::takeback::end(cx.g, run, done.is_ok());
    done
}

/// The mana abilities being activated in the position, each with its player, source and ability (`Frame::mana_abilities`,
/// CR 605.3a): those of the frame running, or of the one waiting on a question asked during them.
pub(crate) fn mana_abilities_under_way(s: &GameState) -> impl Iterator<Item = (PlayerId, ObjectId, AbilityInstance)> + '_ {
    s.agenda.iter().flat_map(|f| f.mana_abilities.iter().copied())
}

/// Whether this instance of a mana ability of `source` has been begun and not yet resolved (CR 605.3c): it can't be
/// activated again until then.
fn under_way_already(cx: &Cx, source: ObjectId, instance: AbilityInstance) -> bool {
    mana_abilities_under_way(cx.s()).any(|(_, s, i)| s == source && i == instance)
}

/// The mana abilities under way (`mana_abilities_under_way`), read once for a judgment of which mana abilities could be
/// activated now - offered while a cost is paid, or counted for what a player could pay with: none of them can be activated
/// again until it has resolved (CR 605.3c), and a source whose {T} is in one of their costs stays untapped to pay it, so none
/// of its {T} abilities can be activated meanwhile (CR 605.3a, 602.2b) - tapping it would leave that cost unpayable. Empty,
/// so unallocated, unless a mana ability with a cost asked as it is paid is being activated.
pub(crate) struct UnderWay {
    pub(crate) abilities: Vec<(ObjectId, AbilityInstance)>,
    tapping: Vec<ObjectId>,
}

impl UnderWay {
    pub(crate) fn of(cx: &Cx) -> UnderWay {
        let abilities: Vec<(ObjectId, AbilityInstance)> = mana_abilities_under_way(cx.s()).map(|(_, source, i)| (source, i)).collect();
        let tapping = abilities
            .iter()
            .filter(|&&(_, i)| activated(cx, i.ability).is_some_and(|d| d.cost.tap))
            .map(|&(source, _)| source)
            .collect();
        UnderWay { abilities, tapping }
    }

    /// Whether the `index`th ability of `id`, `ability` (`def`), can't be activated now for what is under way. Its instance
    /// (CR 113.2c) is read only where an ability of the same words of the same source is under way.
    pub(crate) fn bars(&self, cx: &Cx, id: ObjectId, chars: &Chars, index: usize, ability: AbilityRef, def: &ActivatedDef) -> bool {
        !self.abilities.is_empty()
            && (def.cost.tap && self.tapping.contains(&id)
                || self.abilities.iter().any(|&(source, i)| source == id && i.ability == ability)
                    && self.abilities.contains(&(id, AbilityInstance { ability, acquisition: instance_nth(cx, id, chars, index) })))
    }
}

#[allow(clippy::too_many_arguments)]
fn activate_mana_as(
    cx: &mut Cx,
    player: PlayerId,
    source: ObjectId,
    index: u8,
    color: Option<Color>,
    colorless: bool,
    sacrifice: &[Target],
    by: Option<Linked>,
    held: bool,
) -> R<()> {
    if index >= PLAYER_SPECIAL_ACTION {
        let Some(action) = mana_special_action(cx.s(), player, index).filter(|action| action.source == source) else {
            return Err(Stop::Cancel);
        };
        return take_mana_special_action(cx, player, action.source, action.ability, held);
    }
    // Where the history of this activation begins (`activation_triggers`): its interval's (`activate_mana`), which begins here.
    let since = cx.g.mana_interval.as_ref().map_or(cx.g.log.len() as u32, |i| i.since);
    // Its text is fixed as it is announced (CR 605.3, 602.2, 113.7a): its costs, what its mana may be spent on and what it does
    // are read in its words (`ability_words`), whatever paying for it does to its source. What it triggers is another text.
    let words = ability_words(cx, source, index as usize);
    cx.as_ability(source, words, |cx| activate_mana_worded(cx, player, source, index, color, colorless, sacrifice, by, held))?;
    activation_triggers(cx, since)
}

/// `activate_mana_as` of a mana ability but for what it triggers, the ability's text read in its words (`ability_words`).
#[allow(clippy::too_many_arguments)]
fn activate_mana_worded(
    cx: &mut Cx,
    player: PlayerId,
    source: ObjectId,
    index: u8,
    color: Option<Color>,
    colorless: bool,
    sacrifice: &[Target],
    by: Option<Linked>,
    held: bool,
) -> R<()> {
    let ability = cx.chars(source).abilities().nth(index as usize).expect("ability");
    // Which instance of it this is (CR 113.2c, 602.5c), read before any cost moves the source.
    let instance = AbilityInstance { ability, acquisition: instance_nth(cx, source, &cx.chars(source), index as usize) };
    // "Once a player begins to activate a mana ability, that ability can't be activated again until it has resolved" (CR
    // 605.3c, 602.5): not while paying its own cost, nor the cost of another activated to pay it.
    if under_way_already(cx, source, instance) {
        return Err(Stop::Cancel);
    }
    // Under way from now until it is activated (`Frame::mana_abilities`), as it is begun (CR 602.2a).
    if cx.s().agenda.get(cx.frame).is_some() {
        let frame = cx.frame;
        cx.st().update_frame(frame, |f| f.mana_abilities.push((player, source, instance)));
    }
    let def = activated(cx, ability).expect("activated");
    if !activation_permitted(cx, source, player, ability, index as usize, def, by) { return Err(Stop::Cancel); }
    // A mana ability is activated by the rules for any activated ability (CR 605.3, 602.2a): from a hand, its card is
    // revealed first (Elvish Spirit Guide's, exiled as its cost is paid).
    reveal_if_hidden(cx, player, source);
    // How the source acquired the ability (CR 607.5), read before any cost moves it: what it is linked by.
    let acquired = acquired_nth(cx, source, index as usize);
    if crate::given::remembered(cx, source, def) {
        crate::given::used(cx, source, cx.g.cards.linked_card(ability.card), instance.acquisition.acquired);
    }
    // What restricts its mana, read from the source as it is activated, before a cost may take it away (CR 106.6).
    let restricted = def.restricted.map(|r| restriction_from(cx, source, r, by));
    // "When that mana is spent" (CR 603.7a): the delayed ability its mana will carry has the words of the ability as it
    // is activated, read before a cost may take the source away (CR 603.7, 113.7a).
    let rider_words = def.mana_rider.map(|_| Query::words(&*cx, source));
    // And what mana paying its own mana cost pays for: the source as it is activated, before {T} or "exile this" is paid
    // (CR 602.2a, 113.7a, 601.2h: those costs may be paid in any order).
    let chars = cx.chars(source);

    // What mana may pay for it (CR 609.4b), which the advice of each choice below reads as the payment will.
    let any = activation_any(cx, player, source, false, def.cost.mana.x > 0, instance);
    // CR 601.2b by way of 602.2b, 605.3a: the way of paying a cost that names a choice ("{T}, Forage") is chosen first, as
    // for any activated ability; its mana joins the total below and its other parts are paid with the rest of the cost.
    let chosen_cost = choose_cost_way(cx, &Asker::ability(source, player, instance, by), def, def.cost.mana, Some(CostFor::ManaAbility), any)?;
    let whole = chosen_cost.map_or(def.cost, |part| add_extra_totals(def.cost, part));
    // "Sacrifice a creature: Add ..." (Phyrexian Altar): the permanents come with the activation, as its option's
    // candidates (a mana ability never targets, CR 605.1a, so the slots are free for them), and are judged again as they
    // are paid. Tapped ones ("return a tapped creature you control") are chosen once the ability's own mana is paid, as a
    // spell's are (CR 605.3a, 601.2g-h): a mana ability activated while paying it may have tapped them. So are those of a
    // cost of separately specified parts, each as it is paid, and of one a cost change may rewrite.
    // Nor do any where the activation names none of them: none could pay it until another part of its cost is paid.
    let late = def.cost.permanents.is_some_and(|p| p.tapped || p.count > 0 && sacrifice.is_empty());
    let color_component = if def.colors_from_sacrifice { color_sacrifice_component(def) } else { None };
    // A color named for the source itself or the permanent that gave the ability, sacrificed for it (CR 106.7), is read
    // as that part of the cost is paid: no permanent comes with the activation for it.
    let by_itself = color_component.is_some_and(|at| {
        let mut parts = Vec::new();
        atomic_costs(&def.cost, &mut parts);
        parts.get(at).is_some_and(|part| part.sacrifice_self || part.sacrifice_granter)
    });
    let dynamic = late || by_itself || !def.cost.components.is_empty() || def.cost_change.is_some() || !cost_change_sources(cx).is_empty();
    let chosen: Vec<ObjectId> = if dynamic { Vec::new() } else { sacrifice.iter().filter_map(|t| t.object()).collect() };

    let mut adds_nothing = false;
    if def.colors_from_sacrifice && (!dynamic || color_component.is_none()) {
        adds_nothing = sacrificed_names(cx, &chosen, color, colorless)?;
    }
    // Mana and a variable counter cost refer to this activation's one X (CR 107.3k, 602.2b, 605.3a).
    // Its source retains the independent X chosen when it was cast, even if the cost moves it.
    let mut mana = def.cost.mana;
    if let Some(part) = chosen_cost { mana = mana.plus(&part.mana); }
    // Whether its cost contains {X} (CR 602.2b, 605.3a, 107.3): the ability's own or the way chosen, before X is announced.
    // Nothing has been paid yet: the source is where it was as the activation began.
    let paying = ability_payment(cx, source, &chars, false, mana.x > 0);
    let removes = match def.cost.variable {
        Some(VariableCost::RemoveAnyNumberOfCounters(kind)) => {
            let Some(cap) = source_counter_x_limit(cx, source, kind, &def.cost) else { return Err(Stop::Cancel) };
            let n = announce_x(cx, player, source, mana, None, None, u32::from(least_x(def.x_cant_be_zero)), cap, false, 0,
                VariableCost::RemoveAnyNumberOfCounters(kind).governs())?;
            Some((kind, n))
        }
        _ => None,
    };
    let paid_x = untargeted_x(mana.with_x_mana(x_mana(def.x_mana, || Query::words(&*cx, source))), XCosted::Ability(instance, by));
    let x = if let Some((_, n)) = removes {
        Some(n)
    } else if mana.x > 0 {
        Some(announce(cx, player, source, &paid_x, least_x(def.x_cant_be_zero), u32::MAX)?)
    } else { None };
    if let Some(n) = x {
        if mana.x > 0 {
            mana = ManaCost { x: 0, ..x_total(&paid_x, n) };
        }
        // X announced with the activation is local to it (CR 107.3a): a recipe-backed ability reads it through
        // `mana_ability_x()` as it resolves, even after the cost sacrificed the source, and the source's own X is
        // never replaced.
        cx.g.mana_activation_x = Some(n);
    }
    // The total is determined after announcing X and how its symbols are paid, before any cost changes the source
    // (CR 605.3a, 602.2b, 601.2b/f). Tapping or exiling it must not remove a discount from the locked total.
    let paid = Some(CostFor::ManaAbility);
    let life = announce_life(cx, player, source, &mut mana, any, paid)?;
    let costed = Costed::Ability(source, ability, by);
    announce_hybrids(cx, player, source, costed, &mut mana, &[], any)?;
    let split = announce_reduction(cx, player, source, costed, &mana, &[], any)?;
    let changers = cost_change_sources(cx);
    let (total, added_life, least) = change_parts_split(cx, &changers, player, costed, mana, None, &[], &split, 0);
    mana = at_least(total, least);
    let life = life + added_life;
    // Its life is paid with the rest of its cost (CR 601.2h by way of 602.2b, 605.3a), after the mana abilities activated
    // to pay its mana, which may gain life first (CR 601.2g: The Great Henge's for Standing Stones's {1}): taken back now
    // only where none of them could make it payable (CR 119.4, 118.3) - the offer's question (`life_payable_fed`) - and
    // otherwise left to the payment, which refuses it where the life total then can't cover it.
    // Its cost and the way chosen with it, each read on its own (`add_extra_totals` keeps no permanents), and the additional
    // costs static abilities apply.
    let takes = || takes_a_permanent(&def.cost) || chosen_cost.as_ref().is_some_and(takes_a_permanent) || imposed_takes(cx, &changers, cx, player, costed);
    if !life_payable_fed(cx, player, life + whole.life, paid, takes, || if mana.is_zero() { ManaFeed::NONE } else { mana_feed(cx, player) }) {
        return Err(Stop::Cancel);
    }
    // CR 118.8, 605.3a: the additional costs static abilities apply to it, part of the total (CR 601.2f, 602.2b).
    let mut imposed: Vec<_> = chosen_cost.into_iter().map(|part| (CostOrigin::CastingWay, part)).collect();
    imposed.extend(cost_additions(cx, &changers, player, costed));
    note_activation(cx, source, index as usize, def);
    // How it was given, read before any cost moves the source (CR 113.7a).
    let granted = Grant::of(granted_by(cx, source, None, index as usize, ability, &std::cell::OnceCell::new()));
    let granter = granted.some().map(|grant| grant.object).filter(|&id| granter_pays(cx, &whole, player, id));
    if whole.names_granter() && granter.is_none() { return Err(Stop::Cancel); }
    let colors = if def.colors_from_sacrifice && dynamic { color_component.map(|which| (which, color, colorless)) } else { None };
    let scope = PaymentScope::ManaAbility { linked: Linked { object: source, text: cx.g.cards.linked_card(ability.card), acquired }, asker: Asker::ability(source, player, instance, by), granter, colors };
    // The life its total asks besides its mana, paid once the mana abilities that pay its mana are done (CR 601.2g-h).
    // Its own cost's, the way chosen's and the additional costs' (`imposed` holds both).
    let life_owed = life + def.cost.life + imposed.iter().map(|(_, part)| part.life).sum::<u32>();
    // CR 601.2h by way of 602.2b, 605.3a: the symbols of its total a static ability lets the activator pay with life rather
    // than mana (K'rrik's), chosen before the window of the mana abilities that pay its mana, and paid with that mana.
    let symbol_life = announce_symbol_life(cx, player, source, &mut mana, Paying::Activating(paying, instance), paid, life_owed, true)?;
    let mut helpers = Helpers { purpose: Paying::Activating(paying, instance), mana_ability: true, life: life_owed + symbol_life.life, symbol_life, ..Helpers::NONE };
    if !mana.is_zero() {
        mana_activation_window(cx, player, source, mana, &helpers, 0)?;
    }
    helpers.abilities_closed = true;
    let bill = Bill { chosen: &chosen, extra: &imposed, life, x: x.unwrap_or(0), ..Bill::of(player, source, scope, &def.cost, mana, &helpers) };
    if let Some(nothing) = pay_scheduled_costs(cx, &bill, &mut Deferred::default())?.adds_nothing { adds_nothing = nothing; }

    // A mana ability is activated (CR 605.3) as any ability is, once its costs are paid (CR 602.2b, 601.2i, 605.3a), and the
    // history says so. It is emitted too: "whenever you activate an ability of a creature" (Elrond, Moon-Reader) triggers on a
    // mana ability's activation (its ruling), the trigger waiting for the next time a player would receive priority
    // (CR 603.3); the abilities that mean only the ones that use the stack ask `ActivatedDef::is_mana_ability` of it themselves.
    if held { crate::library_visibility::release(cx); }
    let activated = Event::AbilityActivated { source, ability, player, by: granted };
    if crate::settle::activation_watched(cx) {
        cx.emit_by(activated, instance.acquisition);
    } else {
        cx.record_by(activated, instance.acquisition);
    }
    let asker = Asker { instance: Some(instance), source, controller: player, by, spell: false };
    // What the ability itself produces (CR 106.12a), told from every pool before and after it - its tapper's, and another's
    // it adds to ("that player adds", Spectral Searchlight) - of whatever restriction, but not what the triggered mana
    // abilities it triggers add. Where a replacement effect could apply, the production says it instead (`produce`).
    let before = if def.cost.tap { mana_held_everywhere(cx) } else { ManaPool::default() };
    // A permanent tapped for mana produces it as one event a replacement effect may change (CR 106.12b): where one could, the
    // mana the effect adds is held, not added, and proposed whole once the effect is done.
    let replaceable = def.cost.tap && !adds_nothing && crate::replace::mana_may_be_replaced(cx);
    let mut replaced = None;
    // The mana it produces carries its delayed ability (`Adds::when_spent`), whatever replacement effects make of it.
    let rider = if def.mana_rider.is_some() && !adds_nothing { cx.s().new_mana_rider() } else { 0 };
    let outer_rider = std::mem::replace(&mut cx.g.mana_rider, rider);
    if !adds_nothing {
        // The mana is produced by the ability's source (CR 106.3), whatever has become of it paying the cost.
        let head = cx.g.log.len() as u32;
        if let Some(interval) = &mut cx.g.mana_interval {
            interval.resolution = head;
        }
        let outer = cx.mana_source.replace(source);
        // Held for this production alone: a mana ability activated inside another's effect has its own. An effect whose
        // ability's own `Adds` restricts its mana holds too, for the mana to be re-added with the restriction: the effect
        // adds through `add_mana`, which knows nothing of it (CR 106.6).
        let own_restriction = def.mana.is_some().then_some(restricted).flatten();
        let outer_held = if replaceable || own_restriction.is_some() { cx.producing.replace(Vec::new()) } else { cx.producing.take() };
        let added = match def.mana {
            // What the mana ability does, its activator does (CR 605.3b, 122.6a): the counters it puts are theirs.
            Some(effect) => cx.acting_as(player, |cx| effect(cx, &asker, color)),
            None => {
                let mut def = ActivatedDef { restricted, ..*def };
                if let Some(ManaCapability::FiniteBundles(bundles, first_label)) = def.mana_capability {
                    let modes = (0..bundles.len() as u8).map(|i| Label::Card(ability.card, first_label + i)).collect();
                    let eligible = (0..bundles.len() as u8).collect();
                    let request = RequestKind::ChooseModes { source, modes, eligible, count: 1, at_most: 0,
                        affordable: Vec::new(), additional_cost: false, repeat: false, pawprints: Vec::new() };
                    let Answer::Modes(chosen) = cx.ask_core(player, request, true)? else { return Err(Stop::Cancel) };
                    def.adds = bundles[chosen[0] as usize];
                }
                add_listed(cx, player, &def, if colorless { Some(Mana::C) } else { color.map(Color::mana) });
                Ok(())
            }
        };
        let mut held = std::mem::replace(&mut cx.producing, outer_held);
        cx.mana_source = outer;
        if added.is_err() {
            cx.g.mana_rider = outer_rider;
        }
        added?;
        // The ability's own restriction (CR 106.6) on the mana its effect added: what the effect did not restrict itself
        // takes it, and what it did keeps its own.
        if let Some(restriction) = own_restriction {
            for h in held.iter_mut().flatten() {
                h.restriction = h.restriction.or(Some(restriction));
            }
        }
        if let Some(held) = held.filter(|h| !h.is_empty()) {
            if replaceable {
                replaced = Some(produce(cx, player, source, &held));
            } else if own_restriction.is_some() {
                // Re-added as the effect added it, the ability's "when that mana is spent" rider with it (`Adds::when_spent`).
                for h in &held {
                    crate::takeback::add_mana(cx, h.to, h.mana, h.amount, source, h.restriction, h.lasts, h.kinds);
                }
            }
        }
    }
    cx.g.mana_rider = outer_rider;
    // The ability creates "when that mana is spent" as it resolves (CR 603.7a), about the mana it produced: none, none to
    // wait for. Its source is the mana ability's, its controller the player who activated it (CR 603.7e).
    if let (Some(index), true) = (def.mana_rider, rider != 0 && cx.s().mana_from.iter().any(|e| e.rider == rider)) {
        let since = cx.g.log.len() as u32;
        cx.st().delayed_push(cantrip_state::Delayed { chosen: None,
            when: DelayedWhen::ThatMana(rider),
            source,
            controller: player,
            ability: AbilityRef::delayed(ability.card, index),
            subject: Target::None,
            members: Default::default(),
            since,
            acquired,
            words: rider_words,
            unless: None,
        });
    }
    if def.cost.tap {
        let produced = match replaced {
            Some(produced) => produced,
            None => {
                let after = mana_held_everywhere(cx);
                ManaPool(std::array::from_fn(|m| after.0[m].saturating_sub(before.0[m])))
            }
        };
        tapped_for_mana(cx, player, source, produced)?;
    }
    Ok(())
}

/// Adds every unit of a color combination (CR 106.4, 608.2d), its full quantity in one question, in the order of the
/// answers. Wizard's Rockets and Vivi Ornitier use this same rules procedure. It executes normally even inside opaque
/// callbacks; only an outer generated terminal instruction can be summarized by the stack resolver for CR 106.7. All of it
/// is limited by `restriction`, if it has one (CR 106.6), and lasts as `lasts` says (CR 106.4, 500.5): Klauth, Unrivaled
/// Ancient's.
pub(crate) fn add_in_any_combination(
    cx: &mut Cx,
    asker: &Asker,
    colors: ColorSet,
    count: u32,
    restriction: Option<ManaRestriction>,
    lasts: ManaLasts,
) -> Result<(), Suspend> {
    if count == 0 {
        return Ok(());
    }
    let Answer::Colors(chosen) = Game::ask(cx, asker.controller, RequestKind::ChooseColors {
        source: asker.source, choices: colors, count, purpose: ColorUse::AddMana,
    })? else { unreachable!("the core answers a color choice with colors") };
    for color in chosen {
        Game::add_mana_with(cx, asker.controller, color.mana(), 1, restriction, lasts);
    }
    Ok(())
}

/// The mana `source`, tapped for mana by `player`, produces (CR 106.12b): what its mana ability's effect added (`held`),
/// proposed as one event to the replacement effects, and what they leave of it added to the pool it was going to, produced by
/// `source` (CR 106.3) - the tapper's, or another player's ("that player adds", Spectral Searchlight), whose mana the effects
/// keyed to the tapper ("if you tap a permanent for mana") still change. An ability that added nothing produced no mana: no
/// event. Mana the effect gave a rider (CR 106.6) or made last (CR 106.4) keeps it, however the effects change its type and
/// amount. What is produced, into every pool, for its tap (`tapped_for_mana`, CR 106.12a).
fn produce(cx: &mut Cx, player: PlayerId, source: ObjectId, held: &[crate::Produced]) -> ManaPool {
    let mut produced = ManaPool::default();
    // One event for each pool and rider the mana has. A mana ability's mana goes to one pool with one rider (every printed
    // one); one that gave some of its mana a rider and some another, or sent it to two pools, would leave the effects nothing
    // to say which rider or pool the mana they make has.
    let mut parts: Vec<(PlayerId, Option<ManaRestriction>, ManaLasts, SourceKinds)> = Vec::new();
    for h in held {
        if !parts.contains(&(h.to, h.restriction, h.lasts, h.kinds)) {
            parts.push((h.to, h.restriction, h.lasts, h.kinds));
        }
    }
    if crate::layers::verifying() {
        let riders: Vec<_> = parts.iter().map(|&(to, restriction, lasts, _)| (to, restriction, lasts)).collect();
        assert!(riders.iter().all(|r| *r == riders[0]), "{source:?}'s mana ability produced mana of two riders or to two pools in one production (CR 106.12b)");
    }
    for (to, restriction, lasts, kinds) in parts {
        let mut mana = ManaPool::default();
        for h in held.iter().filter(|h| (h.to, h.restriction, h.lasts, h.kinds) == (to, restriction, lasts, kinds)) {
            mana.0[h.mana as usize] += h.amount;
        }
        let result = crate::replace::mana_production(cx, ManaProduction { permanent: source, player, to, mana, restriction, lasts });
        for m in Mana::ALL {
            let n = result.mana.get(m);
            if n > 0 {
                crate::takeback::add_mana(cx, result.to, m, n, source, result.restriction, result.lasts, kinds);
                produced.0[m as usize] += n;
            }
        }
    }
    produced
}

/// Whether a mana ability that adds "any type the sacrificed permanent could produce" (CR 106.7) adds nothing, the land
/// it sacrifices producing no type: read before the land is gone. The type the activation named must be one it could
/// produce, or the activation is taken back.
pub(super) fn sacrificed_names(cx: &Cx, chosen: &[ObjectId], color: Option<Color>, colorless: bool) -> R<bool> {
    let (colors, can_colorless) = chosen.first().map_or((ColorSet::NONE, false), |&land| producible_types(cx, land));
    let adds_nothing = colors.is_empty() && !can_colorless;
    let fits = match (color, colorless) {
        (Some(c), false) => colors.has(c),
        (None, true) => can_colorless,
        (None, false) => adds_nothing,
        (Some(_), true) => false,
    };
    if fits { Ok(adds_nothing) } else { Err(Stop::Cancel) }
}

/// The mana in every player's pool, of every restriction and none, summed: what a mana ability adds to any of them is the
/// difference it makes.
fn mana_held_everywhere(cx: &Cx) -> ManaPool {
    let s = cx.s();
    let mut held = ManaPool::default();
    for p in s.seats() {
        for m in 0..6 {
            held.0[m] = held.0[m].saturating_add(s.player(p).pool.0[m]);
        }
    }
    for r in &s.restricted_mana {
        for m in 0..6 {
            held.0[m] = held.0[m].saturating_add(r.pool.0[m]);
        }
    }
    held
}

/// A permanent was tapped for mana (CR 106.12) and produced `produced`: the fact is recorded, and the triggered mana abilities
/// it triggers are left to `activation_triggers`, which looks at everything the activation did as it ends.
fn tapped_for_mana(cx: &mut Cx, player: PlayerId, source: ObjectId, produced: ManaPool) -> R<()> {
    let event = Event::TappedForMana { permanent: source, player, produced: ManaTally::of(produced) };
    // A "tapped for mana" trigger, ordinary or a mana ability, triggers only when the ability resolves and produces mana
    // (CR 106.12a): a production replaced by nothing is recorded in the history but triggers no observer.
    if !produced.is_empty() && crate::settle::mana_tap_watched(cx) { cx.emit(event); } else { cx.record(event); }
    Ok(())
}

/// The triggered mana abilities (CR 605.1b) that what a mana ability did, from the history since it began (`since`), triggers:
/// its being tapped for mana, and anything else its activation or its resolution did that they wait for - a sacrifice that
/// paid its cost ("whenever you sacrifice an artifact", Crime Novelist). They resolve at once, as part of the mana ability that
/// triggered them (CR 605.4a): "whenever you tap a Forest for mana, add an additional {G}", in the order the events happened.
/// One that may look back on its event (CR 603.10a) was found as the event happened, as any triggered ability is, among the
/// permanents as they were just before it (`settle::collect_batch`, `Cx::mana_trigger_found`) - Crime Novelist sees its own
/// sacrifice - and is resolved here; the others are looked for here among the permanents that could have one now
/// (`mana_trigger_holders`). One that asks (a type of the mana that land produced) suspends the activation, to be run again
/// with the answer. What a mana ability activated within this one triggered was looked at when it ended, and what a triggered
/// one's own resolution does is passed over here as well (each is a `ManaInterval::nested` span): no triggered mana ability
/// triggers another's.
fn activation_triggers(cx: &mut Cx, since: u32) -> R<()> {
    let holders = mana_trigger_holders(cx);
    // Only the delayed ones that are mana abilities, as `delayed_mana_abilities` asks: any other waits on the stack.
    let delayed = cx.s().delayed.iter().any(|d| delayed_mana_ability(cx, d));
    let found = cx.g.mana_interval.as_ref().is_some_and(|i| !i.found.is_empty());
    if holders.is_empty() && !delayed && !found {
        return Ok(());
    }
    let mut statics = crate::settle::TriggerStatics::new(None);
    let mut at = since as usize;
    loop {
        // Those found by the events before this one.
        while let Some(trigger) = cx.take_mana_trigger_found(at as u32) {
            let AbilityDef::Triggered(t) = cx.cards().ability(trigger.ability) else { continue };
            let mut item = stack_item(StackKind::Triggered, trigger.source, trigger.ability, trigger.controller, &[]);
            item.subject = trigger.subject;
            item.data = trigger.data;
            item.members = trigger.members;
            item.event_amount = trigger.event_amount;
            item.acquired = trigger.acquired;
            item.instance = trigger.asked().acquisition;
            item.words = trigger.words.unwrap_or_else(|| cantrip_api::words(cx.cards(), cx.s(), trigger.source));
            resolve_mana_trigger(cx, &item, t, 0)?;
        }
        if at >= cx.g.log.len() {
            break;
        }
        let index = at as u32;
        at += 1;
        if cx.g.mana_interval.as_ref().is_some_and(|i| i.nested.iter().any(|&(from, to)| from <= index && index < to)) {
            continue;
        }
        let event = cx.g.log[index as usize].event;
        // A production replaced by nothing is no tap that triggers (CR 106.12a).
        if matches!(event, Event::TappedForMana { produced, .. } if produced.0.iter().all(|&n| n == 0)) {
            continue;
        }
        for &id in &holders {
            if !cx.s().obj(id).zone.is(ZoneKind::Battlefield) {
                continue;
            }
            let controller = cx.s().obj(id).controller;
            let chars = cx.chars(id);
            for (nth, ability) in chars.abilities().collect::<Vec<_>>().into_iter().enumerate() {
                let AbilityDef::Triggered(t) = cx.cards().ability(ability) else { continue };
                // One that may look back on the event was asked as it happened (`settle::consider`).
                if !t.mana_ability || cx.cards().looks_back(ability, &event, true) {
                    continue;
                }
                // How it acquired the ability (CR 607.5): what the ability is linked by, and asked as.
                let acquired = acquired_nth(cx, id, nth);
                let asker = cx.triggered_asker(id, controller, &chars, nth, ability);
                // One an effect gave it is asked in the words of the giving text (CR 612.3).
                let slot = chars.abilities.iter().enumerate().filter(|(_, a)| a.is_some()).nth(nth).map_or(0, |(slot, _)| slot);
                let words = layers::granted_words_at(cx.cards(), cx.s(), &cx.g.log, id, &chars, slot);
                let given_text = crate::resolve::Given::worded(&*cx, words.map(|w| (id, w)));
                let own: &dyn Query = if words.is_some() { &given_text } else { &*cx };
                // An intervening "if" is asked as the event happens, and triggers it only if true (CR 603.4); it is asked
                // again as it resolves, at once (`resolve_mana_trigger`).
                if let Some(fired) = t.fires(own, &asker, &event)
                    && t.condition.is_none_or(|c| c(own, &asker))
                {
                    // Static abilities that stop it triggering or make it trigger again apply to it as to any triggered ability
                    // (CR 603.2, 603.2d): each triggering resolves at once. Its condition is asked again as it was here
                    // (`Triggering::on_sacrifice`).
                    let condition = |e: &Event| t.fires(own, &asker, e).is_some();
                    let triggering = Triggering { source: id, controller, def: t, permanent: true, looks_back: false, condition: Some(&condition) };
                    if statics.stop(cx, &event, &triggering) {
                        continue;
                    }
                    let mut again = crate::settle::Again::new();
                    statics.additional(cx, &event, &triggering, &mut again);
                    let mut item = stack_item(StackKind::Triggered, id, ability, controller, &[]);
                    item.subject = fired.subject;
                    item.data = fired.data;
                    item.acquired = acquired;
                    item.instance = asker.instance.unwrap_or(item.asked()).acquisition;
                    item.words = words.unwrap_or_else(|| cantrip_api::words(cx.cards(), cx.s(), id));
                    // Once for each occurrence the event contains (CR 603.2c, `TriggeredDef::occurrences`), each again for
                    // what makes it trigger an additional time.
                    for _ in 0..t.occurrences(&event) {
                        resolve_mana_trigger(cx, &item, t, again.len())?;
                    }
                }
            }
        }
        if delayed {
            delayed_mana_abilities(cx, &event, &mut statics)?;
        }
    }
    Ok(())
}

/// A triggered mana ability resolves at once (CR 605.4a), and once more for each static ability that made it trigger again
/// (`again`, CR 603.2d), as a mana ability of its own source, which produces its mana (CR 106.3): Mana Flare's additional
/// mana is Mana Flare's, not the land's. Its condition and its effect read the words it triggered with (`StackItem::words`:
/// its source's as it triggered, or those of the text that gave it, CR 612.3, 113.7a).
fn resolve_mana_trigger(cx: &mut Cx, item: &StackItem, t: &'static TriggeredDef, again: usize) -> R<()> {
    let outer = cx.mana_source.replace(item.object);
    let mut added = Ok(());
    for _ in 0..=again {
        // An intervening "if" no longer true as it resolves: it does nothing (CR 603.4), as one on the stack does. Asked as
        // its effect reads the game, which nothing is resolving it from.
        if !cx.as_ability(item.object, item.words, |cx| crate::settle::still_holds(cx, item)) {
            continue;
        }
        added = cx.with_mana_interval(item.object, |cx| {
            cx.acting_as(item.controller, |cx| cx.as_ability(item.object, item.words, |cx| crate::resolve::triggered_effect(cx, item, t, false)))
        });
        if added.is_err() {
            break;
        }
    }
    cx.mana_source = outer;
    Ok(added?)
}
/// Whether a delayed triggered ability is a triggered mana ability that an event resolves at once (CR 605.1b, 605.4a).
fn delayed_mana_ability(cx: &Cx, d: &cantrip_state::Delayed) -> bool {
    d.when.is_event() && d.when != DelayedWhen::AnyOfObjectsLeaves && matches!(cx.cards().ability(d.ability), AbilityDef::Triggered(t) if t.mana_ability)
}

/// The delayed triggered mana abilities a mana ability's tap triggers: "until end of turn, whenever you tap a Mountain for
/// mana, add an additional {R}" (Molten Tide, High Tide, Bubbling Muck). A delayed triggered ability that meets CR 605.1b is
/// a mana ability, so it resolves at once as one of a permanent does (CR 605.4a), never on the stack; settle's delayed
/// abilities leave it to this. "You" in its trigger event is its own controller, the player who controlled the spell or
/// ability that created it (CR 603.7d-e), and it is stopped from triggering as any delayed ability is (CR 603.2) but
/// never made to trigger an additional time (it is no ability of a permanent). Its mana is produced by its source, the
/// spell or the source of the ability that created it (CR 106.3, 603.7d-e), wherever that has gone.
pub(crate) fn delayed_mana_abilities(cx: &mut Cx, event: &Event, statics: &mut crate::settle::TriggerStatics) -> R<()> {
    let delayed: Vec<cantrip_state::Delayed> = cx
        .s()
        .delayed
        .iter()
        .filter(|d| delayed_mana_ability(cx, d))
        .cloned()
        .collect();
    for d in delayed {
        let AbilityDef::Triggered(t) = cx.cards().ability(d.ability) else { continue };
        // Asked as the ability that created it was acquired (CR 607.5).
        let asker = Asker { instance: None, source: d.watched(), controller: d.controller, by: layers::given_link(cx.cards(), cx.s(), d.source, d.ability, d.acquired), spell: false };
        let Some(fired) = crate::settle::delayed_fires(&*cx, &d, t, &asker, event) else { continue };
        if statics.stop(
                cx,
                event,
                &Triggering {
                    source: d.source,
                    controller: d.controller,
                    def: t,
                    permanent: false,
                    looks_back: cx.cards().looks_back(d.ability, event, false),
                    condition: Some(&|e: &Event| crate::settle::delayed_fires(&*cx, &d, t, &asker, e).is_some()),
                },
            )
        {
            continue;
        }
        // "When you next" and "when [event]" are used up by the event they trigger on (CR 603.7b).
        if d.when.once()
            && let Some(at) = cx.s().delayed.iter().position(|x| *x == d)
        {
            cx.st().delayed_remove(at);
        }
        let mut item = stack_item(StackKind::Triggered, d.source, d.ability, d.controller, &[]);
        // "When [event]" is about the object it was made for (CR 603.7c).
        item.subject = if d.when == DelayedWhen::WhenEvent { d.subject } else if d.when.watching() && fired.subject == Target::None { Target::Object(d.watched()) } else { fired.subject };
        item.data = fired.data;
        item.acquired = d.acquired;
        item.instance = AbilityInstance::new(d.ability, d.acquired).acquisition;
        // In the words of the text that created it (CR 603.7, 113.7a), as `delayed_fires` asked it.
        item.words = d.words.unwrap_or_else(|| cantrip_api::words(cx.cards(), cx.s(), d.source));
        let outer = cx.mana_source.replace(d.source);
        let added = cx.with_mana_interval(d.source, |cx| {
            cx.acting_as(d.controller, |cx| cx.as_ability(d.source, item.words, |cx| crate::resolve::triggered_effect(cx, &item, t, false)))
        });
        cx.mana_source = outer;
        added?;
    }
    Ok(())
}

/// The mana abilities `player` may activate while paying for `source` (CR 601.2g, 605.3a), each whose mana is restricted
/// so that none of it may pay this cost marked as paying nothing (CR 106.6).
pub(crate) fn mana_options_while_paying(cx: &Cx, player: PlayerId, source: ObjectId, purpose: Paying) -> Vec<ActionOption> {
    let mut options = Vec::new();
    mana_ability_options(cx, player, ManaWindow::Payment, &mut options);
    if options.iter().any(|o| o.restriction.is_some()) {
        let payment = payment_for(cx, player, source, purpose);
        for option in &mut options {
            option.pays_nothing = option.restriction.is_some_and(|r| !r.may_pay(&payment));
        }
    }
    options
}

/// Word of Command's "the player can activate mana abilities only if they're from lands that player controls and only if mana
/// they produce is spent to activate other mana abilities of lands the player controls and/or to play that card" (CR 724.7),
/// as the owner ruled it on 2026-11-27: a land's mana ability may be activated only if some of the mana it makes is spent on
/// what is being paid for - some spent and the rest left over is legal, the rest being ordinary mana. So of `options`, the mana
/// abilities offered while `due` is paid with `pool` there already, only those are kept one of whose yields covers some of
/// what the pool does not (`uncovered`), and of a choice of colors only the colors that do. What is paid for is the card, or
/// the mana cost of another land's mana ability being activated to pay for it: its own payment asks this again of that cost.
/// One whose yield can't be told (`effect_productions` finds no answer) is kept: its activation is then judged as it is
/// paid for, the cast being reversed if it pays nothing (CR 734.1).
#[cold]
#[inline(never)]
fn spent_on_what_is_owed(cx: &Cx, player: PlayerId, pool: &ManaPool, due: &ManaCost, as_though: &[u8; 6], options: &mut Vec<ActionOption>) {
    let owed = uncovered_as(pool, due, as_though);
    let helps = |made: &[u32; 6]| {
        let mut more = *pool;
        for m in 0..6 {
            more.0[m] += made[m];
        }
        uncovered_helps(&uncovered_as(&more, due, as_though), &owed, as_though)
    };
    // Tapped for mana, it makes what the replacement effects on its mana leave (CR 106.12b: Infernal Darkness's {B}), and what its
    // tap or its sacrifice triggers (CR 605.1b: Wild Growth's {G}) goes to the card as well.
    let replaceable = crate::replace::mana_may_be_replaced(cx);
    let waiting = waiting_mana_triggers(cx);
    let statics = std::cell::RefCell::new(crate::settle::TriggerStatics::new(None));
    let triggered_helps = |id: ObjectId, cost: &Cost, made: &[u32; 6]| {
        let mut a = Alternative { fixed: *made, ..Alternative::tapping(Tap::Bends) };
        let types = a.produces(None);
        if cost.tap && types != 0 {
            tap_triggers(cx, &waiting, &statics, id, player, types, &mut a);
        }
        if cost.sacrifice_self {
            sacrifice_triggers(cx, &waiting, &statics, id, &mut a);
        }
        (0..6).any(|m| {
            let mut one = [0u32; 6];
            one[m] = 1;
            a.units_of(1 << m) > made[m] && helps(&one)
        })
    };
    let helps = |id: ObjectId, cost: &Cost, made: &[u32; 6]| {
        let each = |made: &[u32; 6]| helps(made) || !waiting.is_empty() && triggered_helps(id, cost, made);
        match (replaceable && cost.tap).then(|| replaced_yields(cx, id, player, *made, 0, 0, None)).flatten() {
            Some(out) => out.iter().any(|o| each(&o.mana.0)),
            None => each(made),
        }
    };
    options.retain_mut(|o| {
        if o.kind != ActionKind::ActivateAbility {
            return true;
        }
        // Mana its own restriction keeps from paying for this at all (Mishra's Workshop's for a spell that is no artifact)
        // could never be spent on it (`mana_options_while_paying`, CR 106.6).
        if o.pays_nothing {
            return false;
        }
        let Some(id) = o.source else { return true };
        let chars = cx.chars(id);
        let Some(ability) = chars.abilities().nth(o.index as usize) else { return true };
        let Some(def) = activated(cx, ability) else { return true };
        let helps = |made: &[u32; 6]| helps(id, &def.cost, made);
        if !o.color_choices.is_empty() {
            let mut kept = ColorSet::NONE;
            for c in Color::ALL {
                let mut one = [0u32; 6];
                one[c.mana() as usize] = 1;
                if o.color_choices.has(c) && helps(&one) {
                    kept = kept.with(c);
                }
            }
            o.color_choices = kept;
            return !kept.is_empty();
        }
        let by = cx.link_nth(id, &chars, o.index as usize);
        let yields: Vec<[u32; 6]> = match def.mana_capability {
            Some(ManaCapability::FiniteBundles(bundles, _)) => bundles.iter().map(|b| b.0).collect(),
            _ if def.adds.0.iter().any(|&n| n > 0) || def.adds_any > 0 => {
                let mut made = def.adds.0;
                if def.adds_any > 0 {
                    // Of one color it is chosen: any of them.
                    let types = any_types(cx, id, player, def, by);
                    return (0..6).any(|m| {
                        let mut each = made;
                        each[m] += u32::from(def.adds_any);
                        types & (1 << m) != 0 && helps(&each)
                    }) || (types == 0 && helps(&made));
                }
                made = def.adds.0;
                vec![made]
            }
            _ => match advised_productions(cx, id, player, ability, o.index as usize, by) {
                Some(made) if made.terminal_types == 0 => made.pools,
                _ => return true,
            },
        };
        yields.iter().any(|y| helps(y))
    });
}

/// The chance to activate mana abilities before any payment (CR 601.2g).
pub(crate) fn mana_activation_window(cx: &mut Cx, player: PlayerId, source: ObjectId, mut total: ManaCost, helpers: &Helpers, life: u32) -> R<()> {
    loop {
        // What pays X as the spell's text says it now: a mana ability activated in the window may have changed it.
        x_mana_as_paid(cx, source, helpers, &mut total);
        // Advice for what more mana could help, as the mana would be spent now (`spend_any_now`). This does not spend the pool
        // or close the window.
        let (any, as_though) = spend_any_now(cx, player, source, helpers);
        let due = as_paid_on(any, helpers.mana_cost_any, &helpers.mana_cost, &total);
        // Mana the payer may spend as though it were another type covers what it could pay so (CR 609.4b), as a flow.
        let remaining = if helpers.no_mana { due } else if due.snow > 0 {
            quality_uncovered(&with_as_though(quality_groups(cx, player, source, helpers.purpose, &[]), &as_though), &due)
        } else { uncovered_as(&spendable(cx, player, source, helpers.purpose), &due, &as_though) };
        // The window is the player's until they close it, whether or not the mana they have already covers what is owed (CR
        // 601.2g): a mana ability activated in it may change what the pool's mana pays for, or how - a source sacrificed or
        // changed, a type taken away, life gained for the life the cost asks besides (The Great Henge's, CR 601.2h, 119.4).
        // Once the mana covers what is owed, a seat with auto-mana has it paid from the pool at once, nothing asked, whatever
        // its life total (owner rulings 2026-12-06, #3838: `Player::manual_mana`): where the life can't then be paid, the
        // payment refuses it and the action is taken back (CR 119.4, 734.1). A seat without auto-mana is asked.
        let covered = !helpers.no_mana && remaining.is_zero();
        if covered && !cx.s().player(player).manual_mana {
            return Ok(());
        }
        let mut options = mana_options_while_paying(cx, player, source, helpers.purpose);
        // Playing a card with the mana of lands alone (Word of Command), only a land's mana ability some of whose mana can go to
        // what is still owed may be activated (owner ruling 2026-11-27).
        if static_rules::land_mana_only(cx, player) {
            land_mana_options(cx, player, source, helpers, &due, &as_though, &mut options);
        }
        // A cast that must be made is given up here where no mana abilities could bring what is owed, whichever of them are
        // activated first (CR 734.1).
        if !covered && !helpers.mana_ability && !helpers.any() && crate::required::searching(cx.g, cx.frame) {
            let payment = payment_for(cx, player, source, helpers.purpose);
            let covered = available(cx, player).of_mana_alone().on_each(cx, &|elsewhere, a| match elsewhere {
                // What may be spent as though it were other mana is what is there by then (CR 609.4b, 611.3a).
                Some(cx) => {
                    let due = as_paid_on(spend_any_now(cx, player, source, helpers).0, helpers.mana_cost_any, &helpers.mana_cost, &total);
                    a.covers_here(&due, &payment_for(cx, player, source, helpers.purpose), &|cost| *cost, &|| false)
                }
                None => a.covers_here(&due, &payment, &|cost| *cost, &|| false),
            });
            if !covered {
                return Err(Stop::Cancel);
            }
        }
        // With nothing to activate it closes by itself: it is asked where there is a choice to make, a mana ability that can
        // be activated - one that works from the hand included (Simian Spirit Guide's). Whether it is asked then turns on
        // what the hand holds; the owner ruled on 2026-12-06 (#3838) that this is not treated as a leak of it.
        if options.is_empty() { return Ok(()); }
        // Closing the window with mana still owed is for paying the rest some other way (convoke, delve, improvise,
        // waterbend: CR 601.2h); with none, there is nothing to close it for. With the mana covered, it is closed when the
        // player is done, and the pool pays.
        if helpers.any() || covered {
            options.push(ActionOption::simple(ActionKind::ConfirmCasting));
        }
        // An action whose payment has made hidden information known is not given up (`takeback::may_take_back`).
        if crate::takeback::may_take_back(cx.g) {
            options.push(ActionOption::simple(ActionKind::CancelCasting));
        }
        let ask = RequestKind::PayCosts { source, total, remaining, options, mana_abilities: true, announcing: false, x: 0, most: 0, least: 0, loyalty: false, attackers: helpers.attackers.to_vec(), blockers: helpers.blockers_asked(), life: helpers.life + u32::from(life), governs: "", assist: helpers.assist, x_cost: None };
        let Some(answer) = cx.ask_paying(player, ask, true)? else { continue };
        match answer {
            Answer::Act(action) if action.kind == ActionKind::ConfirmCasting => return Ok(()),
            Answer::Act(action) if action.kind == ActionKind::ActivateAbility => {
                let from = action.source.expect("source");
                let (index, color, colorless) = (action.index, action.color, action.color.is_none() && action.mana == Some(Mana::C));
                activate_mana(cx, player, from, index, color, colorless, &action.targets)?;
                // A land's mana ability none of whose mana can go to what is owed may not have been activated while a card is
                // played with the mana of lands alone (owner ruling 2026-11-27): one whose yield showed only now is an illegal
                // activation, and the action is reversed (CR 734.1).
                if static_rules::land_mana_only(cx, player) && land_mana_paid_nothing(cx, player, source, helpers, &due, &as_though, &remaining) {
                    return Err(Stop::Cancel);
                }
            }
            _ => return Err(Stop::Cancel),
        }
    }
}

/// Of `options`, the mana abilities offered while `due` is paid as a card is played with the mana of lands alone, those some of
/// whose mana can go to what is owed (`spent_on_what_is_owed`): off the ordinary path.
#[cold]
#[inline(never)]
fn land_mana_options(cx: &Cx, player: PlayerId, source: ObjectId, helpers: &Helpers, due: &ManaCost, as_though: &[u8; 6], options: &mut Vec<ActionOption>) {
    let pool = if helpers.no_mana { ManaPool::default() } else { spendable(cx, player, source, helpers.purpose) };
    spent_on_what_is_owed(cx, player, &pool, due, as_though, options);
}

/// Whether the land's mana ability just activated as a card is played with the mana of lands alone paid none of what was owed,
/// `remaining` of `due` being uncovered before it (`mana_activation_window`): off the ordinary path.
#[cold]
#[inline(never)]
fn land_mana_paid_nothing(cx: &Cx, player: PlayerId, source: ObjectId, helpers: &Helpers, due: &ManaCost, as_though: &[u8; 6], remaining: &ManaCost) -> bool {
    !helpers.no_mana && due.snow == 0 && !uncovered_helps(&uncovered_as(&spendable(cx, player, source, helpers.purpose), due, as_though), remaining, as_though)
}

/// A resolving spell or ability has `player` activate a mana ability of one of `of`, permanents on the battlefield (CR
/// 117.2e, 605.3a): the player chooses which of them, which of its mana abilities and any color, mode or amount it asks,
/// and activates it by the activation every mana ability goes through (`activate_mana`: its whole cost, CR 602.2b, and the
/// triggers and replacement effects of tapping it for mana, CR 106.12), paying a mana cost with other mana abilities as
/// any payment may (CR 605.3a). Nobody has priority (CR 117.2e), so an ability that may be activated only as an instant
/// can't be (CR 602.5e); nor can one whose cost can't be paid (CR 118.3, 602.5). Activating it is what the effect says, so
/// nothing declines it. An activation given up, or whose payment fails, is taken back (CR 734.1) and the player asked again;
/// one refused without anything asked is not offered again, since the position would refuse it again. The permanent whose
/// ability was activated, or none where no mana ability of any of them can be activated (CR 609.3).
pub fn activate_mana_ability_of(cx: &mut Cx, player: PlayerId, source: ObjectId, of: &[ObjectId]) -> R<Option<ObjectId>> {
    let mut refused: Vec<ActionOption> = Vec::new();
    loop {
        let mut options = Vec::new();
        mana_ability_options(cx, player, ManaWindow::Payment, &mut options);
        options.retain(|o| o.index < PLAYER_SPECIAL_ACTION && o.source.is_some_and(|s| of.contains(&s)) && !refused.contains(o));
        if options.is_empty() {
            return Ok(None);
        }
        let Some(answer) = cx.ask_paying(player, RequestKind::ActivateManaAbility { source, options: options.clone() }, false)? else { continue };
        let Answer::Act(action) = answer else { return Ok(None) };
        let from = action.source.expect("source");
        let (mark, log_mark, since, asked) = (cx.s().mark(), cx.g.log.len(), crate::takeback::action_begins(cx.g), cx.cursor);
        match activate_mana(cx, player, from, action.index, action.color, action.color.is_none() && action.mana == Some(Mana::C), &action.targets) {
            Ok(()) => {
                crate::takeback::action_over(cx.g, since);
                cx.judge_if_due();
                return Ok(Some(from));
            }
            Err(Stop::Cancel) => {
                if cx.cursor == asked {
                    refused.extend(options.into_iter().filter(|o| crate::validate::fits(o, &action)));
                }
                crate::takeback::take_back(cx, mark, log_mark, since);
                cx.judge_if_due();
            }
            Err(stop) => return Err(stop),
        }
    }
}

#[cfg(test)]
#[path = "../priority_only_tests.rs"]
mod priority_only_tests;
