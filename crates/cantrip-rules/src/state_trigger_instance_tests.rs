//! An object with the same state-triggered ability twice (CR 603.8, 113.2c): each instance functions by itself, so each triggers,
//! and each is held back only until it has itself left the stack. Reached by Idris, Soul of the TARDIS, whose enters trigger
//! exiled two cards of one name (CR 607.3), over a test card that has the triggered abilities of every card exiled with it.

use crate::given_words_tests::{choose_for, cx, game_with, koh_with, nothing, put, real, to_priority, BEAR, YOU};
use crate::{settle, Game};
use cantrip_api::*;
use cantrip_mechanics::{lands, statics};
use cantrip_state::{Frame, FrameKind, PendingTrigger};

/// "When you control no Islands, [nothing]."
static WATCHER: CardDef = CardDef { name: "State Instance Watcher", abilities: &[state_triggered(lands::you_control_no_islands, nothing, "When you control no Islands, nothing.")], ..BEAR };
static ISLE: CardDef = CardDef { name: "State Instance Isle", types: TypeSet::of(&[CardType::Land]), subtypes: SubtypeSet::of(&[Subtype::Island]), ..CardDef::BLANK };

fn triggered_abilities_of_the_exiled_cards(view: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    for donor in view.exiled_with(view.linked_to(source)) {
        let card = view.state().obj(donor).card;
        for (index, ability) in view.cards().get(card).abilities.iter().enumerate() {
            if matches!(ability, AbilityDef::Triggered(_)) {
                chars.grant_ability_from(AbilityRef { card, index: index as u8 }, donor);
            }
        }
    }
}
/// "[This] has all triggered abilities of the exiled card."
static BORROWER: CardDef = CardDef {
    name: "State Instance Borrower",
    statics: &[static_ability(Layer::Ability, statics::itself, triggered_abilities_of_the_exiled_cards, "This creature has all triggered abilities of the exiled card.")],
    ..BEAR
};

/// Until a player would receive priority anew, the board having been changed (`to_priority` alone stays at a question asked).
fn priority_anew(g: &mut Game) {
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.frame_push(Frame::new(FrameKind::Priority));
    to_priority(g);
}

/// A Borrower with two Watchers exiled with it, and an Island that keeps their state from being true.
fn borrower() -> (Game, ObjectId, ObjectId) {
    let mut g = game_with(&[&WATCHER, &ISLE, &BORROWER]);
    let isle = put(&mut g, &ISLE);
    let borrower = put(&mut g, &BORROWER);
    let watchers = [put(&mut g, &WATCHER), put(&mut g, &WATCHER)];
    let mut cx = cx(&mut g);
    let by = cx.cards().linked_to(cx.s(), borrower);
    cantrip_api::Game::exile_with(&mut cx, &watchers, by, false);
    to_priority(&mut g);
    assert!(g.state.stack.is_empty(), "you control an Island");
    (g, borrower, isle)
}

/// The donors whose state triggers `source` has on the stack, from the bottom: each a different instance.
fn on_the_stack(g: &Game, source: ObjectId) -> Vec<ObjectId> {
    g.state.stack.iter().inspect(|i| assert_eq!(i.object, source)).map(|i| i.instance.acquired.donor).collect()
}

/// Both trigger, as the event that makes the state true is judged and as a player would receive priority after a change with no
/// event; neither again while it waits. With one countered, the other is still there once the state is no longer true, and
/// with the state still true only the one that left the stack triggers again.
#[test]
fn each_instance_of_a_state_trigger_triggers_and_waits_by_itself() {
    for (event, still_true) in [(true, false), (true, true), (false, false), (false, true)] {
        let (mut g, borrower, isle) = borrower();
        if event {
            cantrip_api::Game::return_to_hand(&mut cx(&mut g), &[isle]);
        } else {
            g.state.update_obj(isle, |o| o.controller = PlayerId(1));
        }
        priority_anew(&mut g);
        let both = on_the_stack(&g, borrower);
        assert_eq!(both.len(), 2, "event: {event}");
        assert_ne!(both[0], both[1]);
        settle::state_triggers_now(&mut cx(&mut g));
        assert!(g.state.triggers.is_empty(), "each waits already");

        if !still_true {
            put(&mut g, &ISLE);
        }
        cantrip_api::Game::counter_item(&mut cx(&mut g), borrower, 1);
        assert_eq!(on_the_stack(&g, borrower), both[..1]);
        priority_anew(&mut g);
        assert_eq!(on_the_stack(&g, borrower), if still_true { both } else { both[..1].to_vec() }, "event: {event}");
    }
}

/// A state trigger waiting holds back its own ability alone: one lost and had again is another (CR 603.8, 607.5), and triggers though
/// the one before has not left the stack, whether an event made the state true or a change with none, judged as it happened or as a
/// player would receive priority.
#[test]
fn a_waiting_state_trigger_does_not_hold_back_the_ability_had_again() {
    for (event, at_once) in [(true, false), (false, false), (false, true)] {
        let mut g = game_with(&[&WATCHER, &ISLE]);
        let isle = put(&mut g, &ISLE);
        let (koh, _) = koh_with(&mut g, &WATCHER);
        to_priority(&mut g);
        if event {
            cantrip_api::Game::return_to_hand(&mut cx(&mut g), &[isle]);
        } else {
            g.state.update_obj(isle, |o| o.controller = PlayerId(1));
            if at_once {
                cx(&mut g).state_changed();
                assert_eq!(g.state.triggers.len(), 1);
            }
        }
        priority_anew(&mut g);
        assert_eq!(on_the_stack(&g, koh).len(), 1);
        cantrip_api::Game::add_effect(&mut cx(&mut g), koh, koh, EffectKind::LoseAllAbilities, Duration::EndOfTurn);
        g.state.effects_retain(|e| e.duration != Duration::EndOfTurn);
        crate::ops::settle_lasting_and_control(&mut cx(&mut g));
        for _ in 0..2 {
            priority_anew(&mut g);
            assert_eq!(on_the_stack(&g, koh).len(), 2, "event: {event}, and it waits as the first does");
        }
    }
}

/// A copy of one instance's trigger, the trigger itself gone, holds back neither (CR 707.10: it was not triggered).
#[test]
fn a_copy_of_one_instances_state_trigger_holds_back_neither() {
    let (mut g, borrower, isle) = borrower();
    cantrip_api::Game::return_to_hand(&mut cx(&mut g), &[isle]);
    priority_anew(&mut g);
    let both = on_the_stack(&g, borrower);
    let serial = g.state.stack[1].serial;
    assert!(matches!(cantrip_api::Game::copy_ability(&mut cx(&mut g), Target::Ability(serial), YOU, false), Ok(Some(_))));
    cantrip_api::Game::counter_item(&mut cx(&mut g), borrower, 1);
    priority_anew(&mut g);
    let now: Vec<_> = g.state.stack.iter().map(|i| (i.instance.acquired.donor, i.copied)).collect();
    assert_eq!(now, [(both[0], false), (both[1], true), (both[1], false)]);
}

/// A take-back judges a kept trigger by its instance too: the other one waiting is not it.
#[test]
fn another_instance_waiting_does_not_stand_for_a_state_trigger() {
    let (mut g, _, isle) = borrower();
    g.state.update_obj(isle, |o| o.controller = PlayerId(1));
    settle::state_triggers_now(&mut cx(&mut g));
    let waiting: Vec<PendingTrigger> = g.state.triggers.to_vec();
    assert_eq!(waiting.len(), 2);
    let cx = cx(&mut g);
    assert!(!settle::state_not_met_anew(&cx, &waiting[0], &waiting[1..]));
    assert!(settle::state_not_met_anew(&cx, &waiting[0], &waiting[..1]));
}

/// A permanent that gets a new timestamp (it transforms, CR 613.7g; it becomes attached, CR 613.7e) has the abilities its own
/// static ability lends it as it had them: one waiting is still the one it has. So it is for Koh, the Face Stealer, and for a
/// permanent that became a copy of Koh.
#[test]
fn a_new_timestamp_makes_a_lent_state_trigger_no_other_ability() {
    for copy in [false, true] {
        let mut g = game_with(&[&WATCHER, &ISLE]);
        let isle = put(&mut g, &ISLE);
        let holder = if copy {
            let koh = real(&g, "Koh, the Face Stealer");
            let koh = put(&mut g, koh);
            g.state.update_obj(koh, |o| o.controller = PlayerId(1));
            let bear = put(&mut g, &BEAR);
            let watcher = put(&mut g, &WATCHER);
            let mut cx = cx(&mut g);
            let values = cx.copiable_values(koh);
            cantrip_api::Game::become_copy(&mut cx, koh, bear, values, Duration::Indefinite);
            choose_for(cx.g, bear, watcher);
            bear
        } else {
            koh_with(&mut g, &WATCHER).0
        };
        cantrip_api::Game::return_to_hand(&mut cx(&mut g), &[isle]);
        priority_anew(&mut g);
        assert_eq!(on_the_stack(&g, holder).len(), 1, "copy: {copy}");
        g.state.give_new_timestamp(holder);
        priority_anew(&mut g);
        assert_eq!(on_the_stack(&g, holder).len(), 1, "copy: {copy}");
    }
}
