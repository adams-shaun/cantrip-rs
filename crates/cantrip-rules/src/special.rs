//! Special actions (CR 116.2): those of an ability, the player's own, and taking the companion - what they cost and taking them.

use cantrip_api::*;
use cantrip_state::{XCosted, seen};

use crate::{counters, Cx, ops, R, static_rules, Stop};
use crate::actions::stack_item;
use crate::activate::activated;
use crate::advice::Advice;
use crate::cast::announce::{
    announce, announce_hybrids, announce_life, announce_reduction, announce_twobrids, at_least_x, most_x, untargeted_x,
};
use crate::cast::cost::{at_least, change_parts_split, change_with, cost_change_sources, x_total};
use crate::layers::live;
use crate::mana::available::{Available, available};
use crate::pay::mana::{Helpers, pay_mana, pay_mana_with, Paying, payment_for};
use crate::pay::offer::{can_pay_other_as, Judged};
use crate::pay::parts::{
    behold_candidates, blight_candidates, can_pay_life, choose_behold, choose_blight, choose_counter_kind,
    choose_counters_among, choose_discards, choose_discards_mode, choose_exiles, choose_permanents, choose_tappers,
    life_paid, may_sacrifice_for, pay_behold, pay_blight, pay_counters_among, pay_discards, pay_exert_and_tappers,
    pay_exiles, pay_life_and_counters, pay_permanents, rest_payable, tap_source,
};
use crate::permissions::each_play_rule;

/// What taking a companion costs (CR 702.139a, 116.2g).
pub(crate) const COMPANION_COST: ManaCost = generic(3);

/// The companion `player` revealed before the game (CR 103.2b, 702.139a), while it is still outside the game, where it stays
/// revealed: once it has been put into their hand it is a new object (CR 400.7), so the special action is had once a game (CR
/// 116.2g).
pub fn revealed_companion(state: &GameState, player: PlayerId) -> Option<ObjectId> {
    let card = state.player(player).companion?;
    (live(state, card) && state.obj(card).zone == Zone::sideboard(player)).then_some(card)
}

/// Taking the companion (CR 702.139a, 116.2g): "any time you have priority and the stack is empty, but only during a main phase
/// of your turn" - sorcery timing, which the caller has judged - for {3}, offered only where the player could pay it, as a
/// special action whose cost they cannot meet is not (`activated_options`). It is no ability (CR 116.1): nothing that changes
/// or forbids activating abilities touches it, and mana that may only be spent on abilities or spells can't pay for it
/// (CR 106.6).
pub(crate) fn take_companion_option(cx: &Cx, player: PlayerId, available: &std::cell::OnceCell<Available>, options: &mut Vec<ActionOption>) {
    let Some(card) = revealed_companion(cx.s(), player) else { return };
    if available.get_or_init(|| self::available(cx, player)).covers_for(&COMPANION_COST, &ManaPayment::OTHER) {
        options.push(ActionOption::on(ActionKind::TakeCompanion, card, 0));
    }
}

/// The special action (CR 116.2g): {3} paid, and the card put into its owner's hand from outside the game (CR 400.11b), where
/// it stays in the game until it ends (CR 702.139c).
pub(crate) fn take_companion(cx: &mut Cx, player: PlayerId, card: ObjectId) -> R<()> {
    pay_mana(cx, player, card, COMPANION_COST)?;
    ops::bring_companion_into_hand(cx, card);
    Ok(())
}

/// The mana a special action costs (CR 116.2): the ability's own, except for the two the rules word as "pay the mana cost of
/// the object": turning a face-down creature card face up costs its mana cost, with X as 0 (CR 701.40b, 107.3b), and
/// unlocking a Room's door the mana cost of that door (CR 709.5e).
/// What a special action costs `player` to take (CR 116.2): its mana cost - a face-down permanent's card's mana cost to turn
/// it face up, a Room door's to unlock it, the printed cost otherwise - with the static abilities that change the cost of
/// that special action applied (`Costed::SpecialAction`: "plotting cards from your hand costs {2} less", CR 116.2k, 118.7),
/// increases first, then reductions, none below {0}.
pub(crate) fn special_action_cost(cx: &Cx, player: PlayerId, source: ObjectId, ability: AbilityRef, def: &ActivatedDef) -> ManaCost {
    let printed = special_action_printed_cost(cx, source, ability, def);
    change_with(cx, &cost_change_sources(cx), player, Costed::SpecialAction(source, ability), printed, None, &[])
}

/// Whether the special action `ability` is unlocking a door (CR 709.5e), which the mana limited to "unlock doors" may pay.
fn unlocks_a_door(cx: &Cx, ability: AbilityRef) -> bool {
    ability.card == cx.cards().intrinsic && matches!(ability.index, cantrip_api::intrinsic::UNLOCK_LEFT | cantrip_api::intrinsic::UNLOCK_RIGHT)
}

/// What paying for the special action `ability` is, as far as restricted mana is concerned (CR 116.2, 106.6): unlocking a
/// door, turning a face-down permanent face up (its morph, disguise or mana cost: `Cards::turn_up`), or any other special
/// action - each with whether its cost contains {X} (`special_action_x`).
pub(crate) fn special_action_paying(cx: &Cx, source: ObjectId, ability: AbilityRef, def: &ActivatedDef) -> Paying {
    if unlocks_a_door(cx, ability) {
        Paying::Unlocking
    } else if cx.cards().turn_up(ability).is_some() {
        Paying::TurningUp { x_cost: special_action_x(cx, source, ability, def) }
    } else {
        Paying::Other { x_cost: special_action_x(cx, source, ability, def) }
    }
}

/// Whether the cost of the special action `ability` of `source` contains {X} (CR 107.3; the rulings of Rosheen Meanderer and
/// Nexos: "a suspend cost", "costs for special actions (such as morph)"): its own mana's (a suspend {X}{R}, a disguise
/// {X}{3}{W}), or the mana cost of the card it pays (turning a manifested or cloaked card face up, CR 701.40b, 701.58b;
/// plotting the top of a library), whose {X} is there at X 0 (CR 107.3g-h).
fn special_action_x(cx: &Cx, source: ObjectId, ability: AbilityRef, def: &ActivatedDef) -> bool {
    let card = cx.s().obj(source).card;
    let pays_mana_cost = matches!(cx.cards().turn_up(ability), Some(TurnUp::ManaCost))
        || ability.card == cx.cards().intrinsic && ability.index == cantrip_api::intrinsic::PLOT_FROM_LIBRARY;
    if pays_mana_cost { cx.card(card).cost.x > 0 } else { special_action_printed_cost(cx, source, ability, def).x > 0 }
}

pub(crate) fn special_action_printed_cost(cx: &Cx, source: ObjectId, ability: AbilityRef, def: &ActivatedDef) -> ManaCost {
    let card = cx.s().obj(source).card;
    match cx.cards().turn_up(ability) {
        Some(TurnUp::ManaCost) => return ManaCost { x: 0, ..cx.card(card).cost },
        // The mana of its morph or disguise cost, X and all (CR 702.37f, 702.168e): the rest is `special_action_whole_cost`'s.
        Some(by) => return turn_up_cost(cx, source, by).mana,
        None => {}
    }
    if ability.card == cx.cards().intrinsic && ability.index == cantrip_api::intrinsic::PLOT_FROM_LIBRARY {
        // The plot cost is equal to the card's mana cost, X being 0 as in any zone but the stack (CR 107.3g-h, `PlayRule::LibraryTopPlot`).
        return ManaCost { x: 0, ..cx.card(card).cost };
    }
    if ability.card == cx.cards().intrinsic {
        // The Room the permanent is, which a copy of one is too (CR 709.5, 707.2).
        let room = cx.card(cx.chars(source).card);
        let door = match ability.index {
            cantrip_api::intrinsic::UNLOCK_LEFT => room.split.map(|h| h.0),
            cantrip_api::intrinsic::UNLOCK_RIGHT => room.split.map(|h| h.1),
            _ => None,
        };
        if let Some(door) = door {
            return door.cost;
        }
    }
    def.cost.mana
}

/// The morph or disguise cost a face-down permanent would have if it were face up (CR 702.37e, 702.168d), which turning it
/// face up `by` that keyword's special action costs: nothing where it would have none (the action is then not offered).
fn turn_up_cost(q: &dyn Query, source: ObjectId, by: TurnUp) -> Cost {
    q.turn_up_way(source, by).map_or(Cost::NONE, |w| w.turn_up)
}

/// What the card says changes the cost of turning the face-down permanent `source` face up by the special action `ability`
/// (`WayDef::turn_up_change`): "Disguise {5}{R}. This cost is reduced by {1} for each instant and sorcery card in your
/// graveyard" (CR 702.168a, 118.7). Asked of that cost alone, for the way the permanent would have if it were face up
/// (`turn_up_way`); no other special action has a change of its own (CR 116.1).
pub(crate) fn turn_up_changes(cx: &Cx, source: ObjectId, ability: AbilityRef) -> &'static [CostChange] {
    match cx.cards().turn_up(ability) {
        Some(by @ (TurnUp::Morph | TurnUp::Disguise)) => cx.turn_up_way(source, by).map_or(&[], |w| w.turn_up_change.as_slice()),
        _ => &[],
    }
}

/// The whole printed cost of a special action (CR 116.2): its mana (`special_action_printed_cost`), and for turning a
/// face-down permanent up by morph or disguise whatever else that cost asks - "Morph—Pay 5 life", "Morph—Discard a Zombie
/// card", "Morph—Return a Bird you control to its owner's hand" (CR 702.37e, 702.168d, 118.3). Paid as a cost is
/// (`special_action`), and judged as one before it is offered (`activated_options`).
pub(crate) fn special_action_whole_cost(q: &dyn Query, cards: &CardTable, source: ObjectId, ability: AbilityRef, def: &ActivatedDef) -> Cost {
    match cards.turn_up(ability) {
        Some(by @ (TurnUp::Morph | TurnUp::Disguise)) => turn_up_cost(q, source, by),
        _ => def.cost,
    }
}

/// What the special action `index` of `source` (numbered as its options are) costs `player` now, where a cost change makes
/// it differ from its printed cost (CR 116.2, 118.7): for the menu row, which says so ("costs {B}"). None otherwise, or for
/// anything that is not a special action.
pub fn special_action_costs(advice: &Advice, player: PlayerId, source: ObjectId, index: u8) -> Option<ManaCost> {
    let game = advice.game;
    let ability = game.chars(source).abilities().nth(index as usize)?;
    let AbilityDef::Activated(def) = game.cards.ability(ability) else { return None };
    if !def.special_action {
        return None;
    }
    // Or the card says what changes its cost as it is turned face up (`turn_up_changes`).
    let own = match game.cards.turn_up(ability) {
        Some(by @ (TurnUp::Morph | TurnUp::Disguise)) => game.turn_up_way(source, by).is_some_and(|w| w.turn_up_change.is_some()),
        _ => false,
    };
    if !(own || advice.changers()) {
        return None;
    }
    advice.with(|cx| {
        let printed = special_action_printed_cost(cx, source, ability, def);
        let cost = special_action_cost(cx, player, source, ability, def);
        (cost != printed).then_some(cost)
    })
}

/// What the plot action a rule gives `player` (`PlayRule::LibraryTopPlot`), the option numbered `index`, costs them: the mana
/// cost of the card it plots, with the static abilities that change the cost of plotting applied (CR 702.170a, 116.2k, 118.7).
/// None for any other of the player's own actions, whose cost is the ability's own.
pub fn own_special_action_cost(advice: &Advice, player: PlayerId, index: u8) -> Option<ManaCost> {
    let game = advice.game;
    let action = *own_special_actions(game, game.cards, player).get(usize::from(index.checked_sub(PLAYER_SPECIAL_ACTION)?))?;
    let def = match game.cards.ability(action.ability) {
        AbilityDef::Activated(def) if action.effect.is_none() => def,
        _ => return None,
    };
    Some(advice.with(|cx| special_action_cost(cx, player, action.source, action.ability, def)))
}

/// A special action (CR 116.2) from an ability: its mana cost is paid, and its effect done at once with no stack. The
/// effect asks no questions and has no targets: `about` is what an effect that allows the action named for it to act on
/// (`player_special_action`), which it reads as its targets, none of them chosen now.
pub(crate) fn special_action(cx: &mut Cx, player: PlayerId, source: ObjectId, ability: AbilityRef, by: Option<Linked>, about: &[Target]) -> R<()> {
    let def = activated(cx, ability).expect("activated");
    // Its cost changes applied as the payer announces and splits them (CR 601.2b, 118.7e), as a cast's are.
    let costed = Costed::SpecialAction(source, ability);
    let mut printed = special_action_printed_cost(cx, source, ability, def);
    // What else its cost asks (a morph cost's life, discards, permanents: CR 702.37e, 118.3), paid with the mana as an
    // activation's are (CR 601.2g-h by way of 602.2b); its mana is `printed`.
    let whole = Cost { mana: ManaCost::ZERO, ..special_action_whole_cost(&*cx, cx.cards(), source, ability, def) };
    // An X in a morph or disguise cost is chosen as the special action is taken (CR 702.37f, 702.168e, 107.3a): announced
    // first, and kept on the permanent for its other abilities to read.
    let mut x = None;
    if printed.x > 0 {
        let paid = untargeted_x(printed, XCosted::SpecialAction(ability));
        let n = announce(cx, player, source, &paid, 0, most_x(paid.base, paid.per))?;
        printed = ManaCost { x: 0, ..x_total(&paid, n) };
        x = Some(n);
    }
    // How each {2/C} and each Phyrexian symbol is paid is announced first, as for a cast or an activation (CR 601.2b, 107.4f,
    // 116.2b: a face-down Phyrexian Metamorph turned face up for {3}{U/P} may pay the {U/P} with 2 life).
    announce_twobrids(cx, player, source, &mut printed, AnyMana::No)?;
    // A special action is no activation (CR 116.2): what forbids paying life to activate abilities leaves it alone.
    let life = announce_life(cx, player, source, &mut printed, AnyMana::No, None)?;
    announce_hybrids(cx, player, source, costed, &mut printed, &[], AnyMana::No)?;
    let split = announce_reduction(cx, player, source, costed, &printed, &[], AnyMana::No)?;
    let (mana, _, least) = change_parts_split(cx, &cost_change_sources(cx), player, costed, printed, None, &[], &split, 0);
    let mana = at_least(mana, least);
    let counter = choose_counter_kind(cx, player, source, &whole)?;
    if mana != ManaCost::ZERO {
        pay_mana_with(cx, player, source, mana, &Helpers { purpose: special_action_paying(cx, source, ability, def), ..Helpers::NONE })?;
    }
    // The rest of the cost is chosen as it is paid (CR 601.2h by way of 602.2b), once the mana is: the permanents and the
    // creatures to tap, which a mana ability activated while paying (CR 601.2g) may have tapped or sacrificed, and the cards
    // to discard or exile, which one may have put in the hand or graveyard (`activate`).
    let chosen = choose_permanents(cx, player, source, &whole, None, None)?;
    let tappers = choose_tappers(cx, player, source, &whole)?;
    let discards = choose_discards(cx, player, source, &whole, None)?;
    let exiles = choose_exiles(cx, player, source, &whole, &[])?;
    if whole.blight > 0 && blight_candidates(cx, player).is_empty() {
        return Err(Stop::Cancel);
    }
    let blighted = choose_blight(cx, player, source, &whole, 0)?;
    let removed = choose_counters_among(cx, player, source, &whole)?;
    if whole.behold.is_some_and(|(n, _, _)| behold_candidates(cx, None, player, &whole, source, None).len() < n as usize) {
        return Err(Stop::Cancel);
    }
    let beheld = choose_behold(cx, player, source, &whole)?;
    // The energy and life, judged again once the mana is paid (CR 601.2g-h, 119.4): a mana ability may have spent it.
    if !rest_payable(cx, player, whole.energy, life + whole.life, None) || whole.sacrifice_self && !may_sacrifice_for(cx, player, source, None) {
        return Err(Stop::Cancel);
    }
    // Everything is chosen: the rest is paid at once, with nothing more asked (CR 601.2h by way of 602.2b). The one payment
    // that may yet fail, the permanents', goes before the life, which a replacement effect may make an exile of the top
    // of the library (Ashiok, Wicked Manipulator; CR 119.4, 614.1a) that no take-back may show and then hide again.
    let mut tapped = tap_source(cx, player, source, &whole, !tappers.is_empty());
    pay_blight(cx, player, &whole, blighted, 0);
    pay_counters_among(cx, &removed);
    if pay_permanents(cx, player, &whole, &chosen, None, &mut tapped).len() != chosen.len() { return Err(Stop::Cancel); }
    // From here the action is committed (the owner's ruling of 2026-11-21, as `commit` carries out a cast's or an
    // activation's deferred parts): the life, the behold, the discards and the hand exiles chosen above are carried out,
    // and no question they raise (a madness card's exile instead of the graveyard, CR 702.35a) may give the action up.
    crate::takeback::committing(cx.g, true);
    let paid = (|| -> R<()> {
        if life > 0 {
            ops::pay_life(cx, player, life_paid(life));
        }
        pay_behold(cx, player, source, false, &beheld);
        pay_discards(cx, &discards);
        pay_exiles(cx, &exiles);
        pay_life_and_counters(cx, player, source, &whole);
        if let Some(kind) = counter {
            counters::remove(cx, source, kind, 1);
        }
        pay_exert_and_tappers(cx, player, source, &whole, &tappers, &mut tapped);
        ops::tap_together_with(cx, &mut tapped, &[], player);
        if whole.sacrifice_self {
            ops::sacrifice(cx, player, &[source]);
        }
        if whole.discard_at_random > 0 {
            let random = choose_discards_mode(cx, player, source, &whole, None, &[], false, true)?;
            pay_discards(cx, &random);
        }
        Ok(())
    })();
    crate::takeback::committing(cx.g, false);
    paid?;
    if let Some(n) = x {
        cx.st().update_obj(source, |o| o.x = n);
    }
    let mut item = stack_item(StackKind::Activated, source, ability, player, about);
    // How the source acquired the ability (CR 607.5): what its effect is linked by.
    item.acquired = by.map_or_else(|| cx.s().copy_acquired(source), |by| by.acquired);
    // A special action's effect is done at once; a question it asked would have nowhere to be answered.
    let _ = (def.effect)(cx, &item);
    Ok(())
}

/// A special action of the player's own (CR 116.2): one that is not an ability of an object they could take it from, but the
/// player's, numbered `PLAYER_SPECIAL_ACTION + n` among their options (`own_special_actions`).
#[derive(Clone, Copy)]
pub struct OwnSpecialAction {
    /// What the option is on, and what pays and acts as the action's source: the card whose effect allowed it, or the card
    /// it is taken on.
    pub source: ObjectId,
    pub ability: AbilityRef,
    /// What an effect that allows it named for it to act on (`EffectKind::PlayerSpecialAction`).
    pub about: Target,
    pub timing: SpecialActionTiming,
    /// The effect that allows it, which taking it may end (CR 116.2c); none for one a rule gives (`PlayRule::LibraryTopPlot`).
    effect: Option<ContinuousEffect>,
}

pub(crate) const SPECIAL_ACTION_LIMIT: usize = (PLAYER_SPECIAL_ACTION_END - PLAYER_SPECIAL_ACTION) as usize;

pub(crate) fn granted_special_actions(s: &GameState, player: PlayerId) -> impl Iterator<Item = OwnSpecialAction> + '_ {
    s.effects.iter().filter(move |e| e.controller == player).filter_map(|&effect| match effect.kind {
        EffectKind::PlayerSpecialAction { ability, about, timing } => {
            Some(OwnSpecialAction { source: effect.source, ability, about, timing, effect: Some(effect) })
        }
        _ => None,
    })
}

/// The granted special action that this option takes at mana-ability times (CR 116.2c, 117.1d).
pub fn mana_special_action(s: &GameState, player: PlayerId, index: u8) -> Option<OwnSpecialAction> {
    if !(PLAYER_SPECIAL_ACTION..PLAYER_SPECIAL_ACTION_END).contains(&index) {
        return None;
    }
    granted_special_actions(s, player)
        .nth(usize::from(index - PLAYER_SPECIAL_ACTION))
        .filter(|action| action.timing == SpecialActionTiming::ManaAbility)
}

/// The actions `player` may take that no object of theirs has (CR 116.2c, 116.2k), in the order options number them: first
/// the effects that let them take an action at a later time (CR 116.2c), in the order they began; then the plot action a
/// rule gives them for the top card of their library, where it is not a land (CR 702.170a, `PlayRule::LibraryTopPlot`: "You
/// may plot nonland cards from the top of your library"), at sorcery timing, which no effect there gives its own timing.
pub fn own_special_actions(q: &dyn Query, cards: &CardTable, player: PlayerId) -> Vec<OwnSpecialAction> {
    let s = q.state();
    seen::read(Facets::RULES);
    let mut actions: Vec<OwnSpecialAction> = granted_special_actions(q.position(), player).collect();
    if cards.any_play_rules && s.turn.active == player && s.turn.step().is_main() && s.stack().is_empty() {
        let mut plots = false;
        each_play_rule(q, cards, player, false, |_, rule| plots |= matches!(rule, PlayRule::LibraryTopPlot));
        if plots && let Some(top) = s.library_top(player) && !q.chars(top).is(CardType::Land) {
            // A card with no mana cost has no plot cost equal to it: a cost based on a mana cost there is not can't be paid
            // (CR 118.6), so the rule's action is not offered for it (Lotus Bloom).
            let def = cards.get(q.state().obj(top).card);
            if def.has_cost {
                let ability = AbilityRef { card: cards.intrinsic, index: cantrip_api::intrinsic::PLOT_FROM_LIBRARY };
                actions.push(OwnSpecialAction { source: top, ability, about: Target::None, timing: SpecialActionTiming::Priority, effect: None });
            }
            // A card that has plot itself may be plotted for its own plot cost as well (the ruling on Fblthp): its plot ability
            // is the card's own in the hand only, so the library's action takes it up there, unless it asks what the rule's does.
            let printed = def.has_cost.then_some(ManaCost { x: 0, ..def.cost });
            for own in q.chars(top).abilities().filter(|&a| matches!(cards.ability(a), AbilityDef::Activated(d) if d.plot && Some(d.cost.mana) != printed)) {
                actions.push(OwnSpecialAction { source: top, ability: own, about: Target::None, timing: SpecialActionTiming::Priority, effect: None });
            }
        }
    }
    actions
}

/// The actions effects let `player` take at a later time (CR 116.2c), and the rules give them (`own_special_actions`),
/// offered any time they have priority while the effect lasts - with a spell with split second on the stack too, as every
/// special action is (CR 702.61b) - where they could pay for it, as a special action whose cost they cannot meet is not
/// (`activated_options`). Each is offered from the card whose effect it is, wherever that has gone; the plot action, on the
/// card plotted. As many as the options can number (`PLAYER_SPECIAL_ACTION_END - PLAYER_SPECIAL_ACTION`); a later one past
/// them is not offered.
pub(crate) fn player_special_action_options(cx: &Cx, player: PlayerId, options: &mut Vec<ActionOption>) {
    let mut available = None;
    for (n, action) in own_special_actions(cx, cx.cards(), player).into_iter().take(SPECIAL_ACTION_LIMIT).enumerate() {
        // The actions at mana-ability times are already offered in that window, including at priority.
        if action.timing == SpecialActionTiming::ManaAbility {
            continue;
        }
        let index = PLAYER_SPECIAL_ACTION + n as u8;
        let OwnSpecialAction { source, ability, .. } = action;
        let Some(def) = activated(cx, ability) else { continue };
        let whole = special_action_whole_cost(cx, cx.cards(), source, ability, def);
        if !can_pay_other_as(cx, source, player, &whole, Judged::Activation, None, None) {
            continue;
        }
        // An {X} is judged at the least it may be announced as (CR 107.3a); mana of any color pays for it where an effect
        // says so (CR 609.4b). A special action is no ability, so mana limited to abilities can't pay for it (CR 106.6).
        let owed = at_least_x(special_action_cost(cx, player, source, ability, def), def.x_cant_be_zero);
        let any = static_rules::spend_any_mana_for(cx, player, source, || SpendingFor::Other);
        // Mana for costs that contain {X} pays for one whose cost does (`special_action_paying`, CR 107.3).
        let payment = payment_for(cx, player, source, special_action_paying(cx, source, ability, def));
        if !owed.is_zero() && !available.get_or_insert_with(|| self::available(cx, player)).covers_viewed(&owed, &payment, &|owed| any.view(owed)) {
            continue;
        }
        options.push(ActionOption::on(ActionKind::ActivateAbility, source, index));
    }
}

/// Taking the action the `n`th of `own_special_actions` lets `player` take (CR 116.2c): a special action, its cost paid and
/// its effect done at once, about what the effect names (`EffectKind::PlayerSpecialAction`). An action that stops a delayed
/// triggered ability from triggering (CR 116.2c, `Delayed::unless`) then does: that ability is gone, and the effect that
/// allowed the action, having done what it allowed, ends with it.
pub(crate) fn player_special_action(cx: &mut Cx, player: PlayerId, n: u8) -> R<()> {
    let Some(&OwnSpecialAction { source, ability, about, effect, timing: SpecialActionTiming::Priority }) = own_special_actions(cx, cx.cards(), player).get(usize::from(n)) else { return Err(Stop::Cancel) };
    let named = [about];
    special_action(cx, player, source, ability, None, if about == Target::None { &[] } else { &named })?;
    if let Some(effect) = effect
        && let Some(at) = cx.s().delayed.iter().position(|d| d.unless == Some(effect.timestamp))
    {
        cx.st().delayed_remove(at);
        cx.st().effects_retain(|e| *e != effect);
    }
    Ok(())
}

/// Take a life-for-mana special action in the current mana window (CR 116.2c, 117.1d). Its payment
/// uses the ordinary life rules, and its mana uses the grant's original source (CR 106.3).
pub(crate) fn take_mana_special_action(cx: &mut Cx, player: PlayerId, source: ObjectId, ability: AbilityRef, held: bool) -> R<()> {
    if static_rules::land_mana_only(cx, player) {
        return Err(Stop::Cancel);
    }
    let Some(def) = activated(cx, ability).filter(|def| def.special_action && def.cost.life > 0) else {
        return Err(Stop::Cancel);
    };
    if !can_pay_life(cx, player, def.cost.life) {
        return Err(Stop::Cancel);
    }
    ops::pay_life(cx, player, life_paid(def.cost.life));
    if held {
        crate::library_visibility::release(cx);
    }
    let outer = cx.mana_source.replace(source);
    add_listed(cx, player, def, None);
    cx.mana_source = outer;
    Ok(())
}
