//! What a player can do with priority, and doing it: the options are listed here (`priority_options`), and the one taken is
//! handed to what carries it out (`act`): a land played (`lands`), a spell cast (`cast`), an ability (`activate`) or a mana
//! ability (`pay::window`) activated, a special action taken (`special`).
//!
//! The options are listed in the C# engine's order: mana abilities, other activated abilities and instant-speed
//! casts, then (at sorcery timing) land plays and the remaining casts. A scenario that names "the Forest" means the
//! first one offered.

use cantrip_api::*;
use cantrip_state::Span;

use crate::{Cx, Flow, ops, R, Stop};
use crate::activate::{activate, activated, activated_options, instance_nth};
use crate::cast::cast;
use crate::cast::as_cast::{casts_forbidden_on_the_stack, casts_judged_on_the_stack, judge_spells_as_cast, SpellsAsCast};
use crate::cast::ways::Way;
use crate::cast::ways::castable_ways;
use crate::lands::land_plays;
use crate::pay::window::{activate_mana, mana_ability_options, ManaWindow};
use crate::permissions::{give_ability, grant_acquired, named_way, use_up_permission, way_timestamp, way_words};
use crate::special::{
    mana_special_action, player_special_action, player_special_action_options, special_action, take_companion,
    take_companion_option,
};

pub fn sorcery_timing(cx: &Cx, player: PlayerId) -> bool {
    let s = cx.s();
    s.turn.active == player && s.turn.step().is_main() && s.stack.is_empty()
}

/// Whether `option` looks payable to `player` (`advice::looks_payable`): what a client lights up. Every play the rules let be
/// begun is offered whatever it costs; a test that a play is not offered for its cost says it of these.
#[cfg(test)]
pub(crate) fn looks(game: &crate::Game, player: PlayerId, option: &ActionOption) -> bool {
    crate::advice::looks_payable(&crate::advice::Advice::new(game), player, option)
}

/// What a client lights up of `priority_options` (`looks`).
#[cfg(test)]
pub(crate) fn payable_options(cx: &mut Cx, player: PlayerId) -> Vec<ActionOption> {
    let options = priority_options(cx, player);
    let advice = crate::advice::Advice::new(cx.g);
    options.into_iter().filter(|o| crate::advice::looks_payable(&advice, player, o)).collect()
}

/// Everything `player` may do now beyond passing.
pub fn priority_options(cx: &mut Cx, player: PlayerId) -> Vec<ActionOption> {
    // The spells the cards would be are judged as the offer asks (`SpellsAsCast`): where an answer it took for granted turns
    // out otherwise, it is made again with what is now known, until it asks nothing new.
    let outer = cx.g.spells_as_cast.replace(SpellsAsCast::open(cx, player));
    let mut options = options_offered(cx, player);
    while judge_spells_as_cast(cx) {
        options = options_offered(cx, player);
    }
    cx.g.spells_as_cast.replace(outer);
    casts_forbidden_on_the_stack(cx, player, &mut options);
    casts_judged_on_the_stack(cx, player, &mut options);
    options
}

/// Everything `player` may do now beyond passing, a spell not yet cast judged where its card is (`priority_options`) but for
/// what reads the spell it would be (`SpellsAsCast`).
fn options_offered(cx: &Cx, player: PlayerId) -> Vec<ActionOption> {
    let mut options = Vec::new();
    mana_ability_options(cx, player, ManaWindow::Priority, &mut options);
    // Split second (CR 702.61a-b): with such a spell on the stack, mana abilities and special actions are all anyone may do
    // (`activated_options` offers only the special actions then).
    activated_options(cx, player, &mut options);
    player_special_action_options(cx, player, &mut options);
    if split_second(cx) {
        return options;
    }
    castable_ways(cx, player, true, &mut options);
    if sorcery_timing(cx, player) {
        land_plays(cx, player, &mut options);
        castable_ways(cx, player, false, &mut options);
        take_companion_option(cx, player, &mut options);
    }
    options
}

/// Whether a spell with split second is on the stack (CR 702.61a): asked of each spell's characteristics, which is nothing
/// at all for nearly every priority pass.
pub(crate) fn split_second(cx: &Cx) -> bool {
    cx.s().stack.iter().any(|i| i.kind == StackKind::Spell && has_split_second(cx, i.object))
}

/// Whether the spell `spell` has split second, by its characteristics (CR 702.61a, 613.1f): its printed card's, or the
/// one it copies, or one a static ability grants it - Samut, Tyrant of Naktamun's "Instant and sorcery spells you control
/// have split second" applies in layer 6.
pub(crate) fn has_split_second(cx: &Cx, spell: ObjectId) -> bool {
    cx.chars(spell).keywords.has(Keyword::SplitSecond)
}

// --- Taking an action ----------------------------------------------------------------------------------------------

/// The `Act` frame: the action chosen with priority is its first answer.
pub fn act(cx: &mut Cx, player: PlayerId) -> R<Flow> {
    let Answer::Act(action) = cx.ask_core(player, RequestKind::Priority { options: Vec::new() }, false)? else {
        unreachable!("an Act frame starts with its action");
    };
    // Whether the seat has auto-mana, where its action says (`Player::manual_mana`, #3838): written in the action's run, so
    // its every replay, the game-log tree and a take-back carry it with the action.
    if let Some(manual) = action.manual_mana
        && cx.s().player(player).manual_mana != manual
    {
        cx.st().update_player(player, |p| p.manual_mana = manual);
    }
    let source = action.source.expect("an action names its source");
    match action.kind {
        ActionKind::PlayLand => {
            crate::library_visibility::hold(cx);
            // The land play is counted as the land is played (CR 305.1), before anything that watches it triggers:
            // Fastbond's "if it wasn't the first land you played this turn" counts this one.
            cx.st().update_player(player, |p| p.lands_played = p.lands_played.saturating_add(1));
            // CR 406.3a: a card exiled face down is turned face up just before it is played.
            ops::turn_up_to_play(cx, source);
            // The land is played by what the action names (CR 305.1): a permission that says it enters tapped makes it, and
            // no other permission for the card has any say, as every one ends as it leaves (CR 400.7).
            if !cx.s().permissions.is_empty() {
                use_up_permission(cx, source, player, action.granted_by);
                cx.st().permissions_retain(|p| p.what != Playable::Card(source) || Some(p.by) == action.granted_by);
            }
            let way = action.granted_by.and_then(|g| named_way(&*cx, cx.cards(), g, player));
            let by = Grant::of(action.granted_by);
            let instance = AbilityInstance::new(by.ability, action.granted_by.map_or(Acquired::OWN, |g| grant_acquired(&*cx, cx.cards(), g)));
            let land = if action.index == WAY_BACK_FACE {
                // A modal double-faced card played as its back face enters as that face (CR 712.11a).
                Some(ops::put_onto_battlefield_as(cx, source, player, false, true, ZoneReason::PlayLand, &[])?)
            } else {
                ops::put_onto_battlefield(cx, &[(source, player, false)], ZoneReason::PlayLand)?.first().copied()
            };
            // The play is an event of its own, beside the land's entering, which abilities trigger on ("whenever you play a
            // land", CR 305.1, 603.2). It names the land as the object it became wherever that is (a replacement may have sent
            // it elsewhere, CR 614.1; it was still played and the permission used), and what it was played by: "once during
            // each of your turns" asks (Serra Paragon).
            if let Some(land) = land.filter(|&land| land != source) {
                cx.emit_by(Event::LandPlayed { land, player, way: action.index, granted_by: by }, instance.acquisition);
            }
            if let Some(land) = land.filter(|&land| cx.s().obj(land).zone.is(ZoneKind::Battlefield)) {
                // "If you do, it gains ...": what the way grants is the land's from the moment it is on the battlefield.
                if let Some(way) = way
                    && let Some(n) = way.what.gains
                {
                    let (timestamp, words) = (way_timestamp(cx, &way), way_words(cx, &way));
                    give_ability(cx, way.source, player, land, AbilityRef::delayed(way.grant.ability.card, n), timestamp, words);
                    cx.state_changed();
                }
            }
        }
        ActionKind::CastSpell => {
            crate::library_visibility::hold(cx);
            // The cast is made by what the option offered it by (CR 601.2b, 601.3): that permission, on its terms - from where
            // it lets the card be cast, for what it names instead of the mana cost or with what it adds - and for the
            // alternative cost the option names, if any (CR 118.9).
            let (terms, by) = Way::named(&*cx, cx.cards(), player, source, action.index, action.granted_by, action.paid_by)
                .expect("an offered cast names what it is made by")
                .made_by(&*cx, cx.cards());
            cast(cx, player, source, action.index, &action.targets, terms, by, false)?
        }
        ActionKind::ActivateAbility if action.index >= PLAYER_SPECIAL_ACTION_END => return Err(Stop::Cancel),
        ActionKind::ActivateAbility if action.index >= PLAYER_SPECIAL_ACTION => {
            if mana_special_action(cx.s(), player, action.index).is_some() {
                activate_mana(cx, player, source, action.index, None, false, &[])?;
            } else {
                crate::library_visibility::hold(cx);
                player_special_action(cx, player, action.index - PLAYER_SPECIAL_ACTION)?;
            }
        }
        ActionKind::ActivateAbility => {
            let ability = cx.chars(source).abilities().nth(action.index as usize).expect("ability");
            let def = activated(cx, ability).expect("an activated ability");
            if def.is_mana_ability() {
                activate_mana(cx, player, source, action.index, action.color, action.color.is_none() && action.mana == Some(Mana::C), &action.targets)?;
            } else {
                crate::library_visibility::hold(cx);
                // Asked as the ability it is (CR 607.5): one an effect gave the source reads only its own links, from its
                // costs and targets to its effect.
                let by = cx.link_of_nth(source, action.index as usize);
                if def.special_action {
                    let instance = AbilityInstance { ability, acquisition: instance_nth(cx, source, &cx.chars(source), action.index as usize) };
                    special_action(cx, player, source, instance, by, &[])?;
                } else {
                    // CR 602.2: under way from its being put on the stack to its costs being paid, the mana abilities
                    // activated to pay them among it (`Query::activation_under_way`), restored however it ends.
                    let outer = cx.g.activation.replace(ActivationUnderWay { player, source, ability });
                    let activated = activate(cx, player, source, ability, action.index, &action.targets, action.granted_by, action.paid_by, by);
                    cx.g.activation = outer;
                    activated?;
                }
            }
        }
        ActionKind::TakeCompanion => {
            crate::library_visibility::hold(cx);
            take_companion(cx, player, source)?;
        }
        _ => unreachable!("not a priority action"),
    }
    // Whoever acted receives priority again, and the run of passes is broken (CR 117.3c).
    cx.st().update_turn(|t| {
        t.priority = player;
        t.passes = 0;
    });
    Ok(Flow::Done)
}

pub(crate) fn stack_item(kind: StackKind, object: ObjectId, ability: AbilityRef, controller: PlayerId, targets: &[Target]) -> StackItem {
    let mut item = StackItem { chosen: None, instance: AbilityAcquisition::OWN, event_amount: None,
        kind,
        object,
        ability,
        controller,
        inline_targets: [Target::None; cantrip_state::INLINE_TARGETS],
        target_count: 0,
        inline_spec_of: [0; cantrip_state::INLINE_TARGETS],
        x: 0,
        kicked: 0,
        counted: 0,
        paid: 0,
        modes: 0,
        way: 0,
        choice: 0,
        subject: Target::None,
        data: [0; 2],
        members: Span::default(),
        serial: 0,
        gift: None,
        shares: StackItem::NO_SHARES,
        opponent_choosing: None,
        spill: 0,
        exile_instead: ExileInsteads::NONE,
        flashback: false,
        attacking: false,
        since: 0,
        tapped_since: 0,
        copied: false,
        cast_known: u32::MAX,
        acquired: Acquired::OWN,
        words: Words::NONE,
    };
    // Targets announced with the action are one at most (`targets_with_action`); more are set by `set_item_targets`.
    assert!(targets.len() <= cantrip_state::INLINE_TARGETS, "a stack item made with more targets than it holds");
    item.target_count = targets.len() as u32;
    item.inline_targets[..targets.len()].copy_from_slice(targets);
    item
}
