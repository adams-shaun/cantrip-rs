//! A player who has left a game of three (CR 800.4a) while a spell or ability goes on resolving: nothing enters the
//! battlefield or is put onto the stack under their control (CR 800.4b), and nothing they would own is created (CR 800.4d),
//! whichever verb would do it, and whether they left before it began or at a question it asks. Over test cards.

use crate::{ops, Cx, Game, Setup};
use crate::actions::stack_item;
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const P1: PlayerId = PlayerId(0);
const P2: PlayerId = PlayerId(1);
const P3: PlayerId = PlayerId(2);

static BEAR: CardDef = CardDef {
    name: "Departed Test Bear",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..CardDef::BLANK
};
static ROCK: CardDef = CardDef { name: "Departed Test Rock", types: TypeSet::of(&[CardType::Artifact]), ..CardDef::BLANK };
static CHARM: CardDef = CardDef {
    name: "Departed Test Charm",
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Aura]),
    enchant: Some(cantrip_mechanics::targets::CREATURE),
    ..CardDef::BLANK
};

fn may_copy(g: &mut dyn cantrip_api::Game, entry: &mut Entering) -> Result<(), Suspend> {
    cantrip_mechanics::copy::enter_as_copy(g, entry, |c| c.is(CardType::Creature), |_, copy| copy)
}
/// "You may have this creature enter as a copy of any creature on the battlefield."
static SHIFTER: CardDef = CardDef {
    name: "Departed Test Shifter",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(0),
    toughness: Some(5),
    enters_as_copy: Some(may_copy),
    ..CardDef::BLANK
};

fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}
fn creature(q: &dyn Query, _: &Asker, t: Target) -> bool {
    t.object().is_some_and(|id| q.is_on_battlefield(id) && q.chars(id).is(CardType::Creature))
}
static SPELL: CardDef = CardDef {
    name: "Departed Test Spell",
    types: TypeSet::of(&[CardType::Instant]),
    spell: spell(&[target(creature)], nothing),
    ..CardDef::BLANK
};
static TAPPER: CardDef = CardDef {
    name: "Departed Test Tapper",
    abilities: &[ability(Cost::NONE, nothing, "Target creature does nothing.").targets(&[target(creature)])],
    ..ROCK
};

/// A game of three with nothing in it and a frame running.
fn game() -> Game {
    let table = Box::leak(Box::new(CardTable::new([&BEAR, &ROCK, &CHARM, &SHIFTER, &SPELL, &TAPPER, &VOID, &TIDE, &MIND, &REVEL, &PAIR])));
    let mut g = Game::new(table, &Setup { decks: vec![vec![], vec![], vec![]], ..Default::default() });
    g.state.frame_push(Frame::new(FrameKind::Resolve { serial: 1 }));
    g
}

fn cx(g: &mut Game) -> Cx<'_> {
    let frame = g.state.agenda.len() - 1;
    Cx { g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

fn put(g: &mut Game, def: &'static CardDef, owner: PlayerId, zone: Zone) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), owner, zone));
    g.state.zone_push(zone, id);
    id
}

/// What is on the battlefield: each card's name with its controller.
fn battlefield(g: &Game) -> Vec<(&'static str, PlayerId)> {
    g.state.battlefield().iter().map(|&id| (g.cards.get(g.state.obj(id).card).name, g.state.obj(id).controller)).collect()
}

/// `P3` concedes at the `at`th question of the frame that is running (`Frame::conceded`), the questions before it answered.
fn p3_concedes_at(g: &mut Game, at: u32, answers: &[Answer]) {
    let frame = g.state.agenda.len() - 1;
    g.state.update_frame(frame, |f| {
        f.answers.extend(answers.iter().map(|a| (None, a.clone())));
        f.conceded.push((at, 0, P3));
    });
}

/// CR 800.4b: "If an object would ... enter the battlefield under the control of a player who has left the game, it remains
/// in its current zone": among cards entering together, each way a card is put there, and an Aura with nothing chosen for it.
#[test]
fn no_card_enters_under_a_player_who_has_left() {
    let mut g = game();
    let theirs = put(&mut g, &BEAR, P2, Zone::graveyard(P2));
    let mine = put(&mut g, &ROCK, P2, Zone::graveyard(P2));
    let charm = put(&mut g, &CHARM, P2, Zone::graveyard(P2));
    let host = put(&mut g, &BEAR, P1, Zone::BATTLEFIELD);
    put(&mut g, &BEAR, P2, Zone::BATTLEFIELD);
    ops::concede(&mut cx(&mut g), P3);
    let mut cx = cx(&mut g);
    ops::put_onto_battlefield(&mut cx, &[(theirs, P3, false), (mine, P1, false)], ZoneReason::Other).unwrap();
    assert_eq!(battlefield(cx.g), vec![(BEAR.name, P1), (BEAR.name, P2), (ROCK.name, P1)], "only P1's entered");
    assert_eq!(ops::put_onto_battlefield_face_down(&mut cx, theirs, P3, FaceDown::Manifested, false).unwrap(), None);
    assert!(!ops::could_enter_attached(&mut cx, charm, P3, host) && ops::could_enter_attached(&mut cx, charm, P1, host));
    assert_eq!(ops::put_onto_battlefield_attached(&mut cx, charm, P3, host).unwrap(), None);
    // Two creatures it could enchant, and no one is asked which.
    ops::put_onto_battlefield(&mut cx, &[(charm, P3, false)], ZoneReason::Other).expect("nothing is asked for a card that stays where it is");
    assert_eq!(cx.s().battlefield().len(), 3);
    assert_eq!(cx.s().zone(Zone::graveyard(P2)), &[theirs, charm], "both are the cards they were, where they were");
}

/// "If one or more tokens would be created, ...": asked of each creation, it finds none for a player who has left.
fn would_be_created(_: &dyn Query, _: &Asker, p: &Proposal) -> bool {
    matches!(p, Proposal::TokenCreation(t) if { assert_ne!(t.controller, P3, "a creation that can't happen is proposed"); false })
}
static REVEL: CardDef = CardDef {
    name: "Departed Test Revel",
    types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::TokenCreation, would_be_created, |_, _, _| (), "nothing changes")],
    ..CardDef::BLANK
};

/// CR 800.4b: "If a token would be created under the control of a player who has left the game, no token is created". The
/// tokens of the same creation for the players still here are, each attached to what it was to be attached to.
#[test]
fn no_token_is_created_under_a_player_who_has_left() {
    let mut g = game();
    let hosts: Vec<ObjectId> = (0..3).map(|_| put(&mut g, &BEAR, P1, Zone::BATTLEFIELD)).collect();
    put(&mut g, &REVEL, P1, Zone::BATTLEFIELD);
    ops::concede(&mut cx(&mut g), P3);
    let (rock, charm) = (g.cards.id_of(&ROCK), g.cards.id_of(&CHARM));
    let mut cx = cx(&mut g);
    let before = cx.g.log.len();
    assert_eq!(ops::create_tokens(&mut cx, rock, P3, 2, false).unwrap(), vec![]);
    assert_eq!(cx.g.log.len(), before, "nothing was created, and nothing said so");
    let made = ops::create_tokens_batch(&mut cx, &[(rock, P3), (rock, P1), (rock, P3), (rock, P2)], false, None, &[]).unwrap();
    assert_eq!(made.iter().map(|&t| cx.s().obj(t).controller).collect::<Vec<_>>(), vec![P1, P2]);
    let made = ops::create_tokens_attached(&mut cx, &[(charm, P3, hosts[0]), (charm, P1, hosts[1]), (charm, P3, hosts[0]), (charm, P2, hosts[2])]).unwrap();
    let attached: Vec<_> = made.iter().map(|&t| (cx.s().obj(t).controller, cx.s().obj(t).attached_to)).collect();
    assert_eq!(attached, vec![(P1, Some(hosts[1])), (P2, Some(hosts[2]))]);
}

/// CR 800.4d: "If an object that would be owned by a player who has left the game would be created in any zone, it isn't
/// created": an emblem (CR 114.2), and a copy of a card (CR 707.12).
#[test]
fn no_emblem_or_copy_of_a_card_is_created_for_a_player_who_has_left() {
    let mut g = game();
    let card = put(&mut g, &BEAR, P1, Zone::graveyard(P1));
    ops::concede(&mut cx(&mut g), P3);
    let rock = g.cards.id_of(&ROCK);
    let mut cx = cx(&mut g);
    let objects = cx.s().objects.len();
    assert_eq!(cantrip_api::Game::create_emblem(&mut cx, rock, P3), None);
    assert_eq!(cantrip_api::Game::create_copy_in_exile(&mut cx, card, P3), None);
    assert_eq!(cx.s().objects.len(), objects);
    assert!(cantrip_api::Game::create_emblem(&mut cx, rock, P1).is_some());
    assert!(cantrip_api::Game::create_copy_in_exile(&mut cx, card, P1).is_some());
}

/// CR 104.3a, 800.4a-b: P3 concedes at the question the second of two cards asks as they are put onto the battlefield
/// together, under P3's control and P1's. The first, which was to enter under P3, stays; a card of P3's that was to enter
/// under P1 has left the game. What P1 was to have enters.
#[test]
fn who_leaves_as_cards_are_about_to_enter_together_has_none_enter() {
    let mut g = game();
    put(&mut g, &BEAR, P1, Zone::BATTLEFIELD);
    let under_p3 = put(&mut g, &ROCK, P2, Zone::graveyard(P2));
    let of_p3 = put(&mut g, &ROCK, P3, Zone::graveyard(P3));
    let shifter = put(&mut g, &SHIFTER, P1, Zone::graveyard(P1));
    p3_concedes_at(&mut g, 0, &[Answer::No]);
    let mut cx = cx(&mut g);
    ops::put_onto_battlefield(&mut cx, &[(under_p3, P3, false), (of_p3, P1, false), (shifter, P1, false)], ZoneReason::Other).unwrap();
    assert!(cx.s().player(P3).lost, "P3 conceded at the Shifter's question");
    assert_eq!(battlefield(cx.g), vec![(BEAR.name, P1), (SHIFTER.name, P1)]);
    assert_eq!(cx.s().zone(Zone::graveyard(P2)), &[under_p3]);
}

fn would_die(q: &dyn Query, _: &Asker, p: &Proposal) -> bool {
    matches!(p, Proposal::ZoneChange(change) if change.to.is(ZoneKind::Graveyard) && q.chars(change.object).name == ROCK.name)
}
fn exile_instead(_: &dyn Query, _: &Asker, p: &mut Proposal) {
    if let Proposal::ZoneChange(change) = p {
        change.to = Zone::exile(change.to.player);
    }
}
fn hand_instead(_: &dyn Query, _: &Asker, p: &mut Proposal) {
    if let Proposal::ZoneChange(change) = p {
        change.to = Zone::hand(change.to.player);
    }
}
/// "If a Departed Test Rock would be put into a graveyard, exile it instead." - and one that puts it into a hand.
static VOID: CardDef = CardDef {
    name: "Departed Test Void",
    types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::ZoneChange, would_die, exile_instead, "exile it instead")],
    ..CardDef::BLANK
};
static TIDE: CardDef = CardDef {
    name: "Departed Test Tide",
    types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::ZoneChange, would_die, hand_instead, "put it into its owner's hand instead")],
    ..CardDef::BLANK
};

/// CR 104.3a, 800.4a: P3 concedes as P1 chooses which of two effects replaces one move of an action that is also to exile
/// P3's Bear and to put a card onto the battlefield under P3's control. The Bear left the game with P3: it isn't exiled, and
/// P1's Charm became unattached from it once; the card that was to enter stays (CR 800.4b).
#[test]
fn who_leaves_at_a_question_of_an_action_has_none_of_their_moves_made() {
    let mut g = game();
    let bear = put(&mut g, &BEAR, P3, Zone::BATTLEFIELD);
    let charm = put(&mut g, &CHARM, P1, Zone::BATTLEFIELD);
    g.state.update_obj(charm, |o| o.attached_to = Some(bear));
    let rock = put(&mut g, &ROCK, P1, Zone::BATTLEFIELD);
    let entering = put(&mut g, &BEAR, P2, Zone::graveyard(P2));
    put(&mut g, &VOID, P2, Zone::BATTLEFIELD);
    put(&mut g, &TIDE, P2, Zone::BATTLEFIELD);
    p3_concedes_at(&mut g, 0, &[Answer::Index(0)]);
    let mut cx = cx(&mut g);
    let enters = crate::entering_judged_tests::entering(entering, P3, false);
    let moves = [ops::Moving::to(bear, Zone::exile(P3)), ops::Moving { entering: Some(enters), ..ops::Moving::to(entering, Zone::BATTLEFIELD) }, ops::Moving::to(rock, Zone::graveyard(P1))];
    ops::move_together(&mut cx, &moves, ZoneReason::Other);
    assert!(cx.s().player(P3).lost, "P3 conceded at the Rock's question");
    assert!(cx.s().zone(Zone::exile(P3)).is_empty() && cx.s().obj(bear).zone.is(ZoneKind::Gone));
    assert_eq!(cx.s().zone(Zone::graveyard(P2)), &[entering]);
    assert_eq!(cx.s().zone(Zone::exile(P1)).len() + cx.s().zone(Zone::hand(P1)).len(), 1, "the Rock moved");
    let unattached = cx.g.log.iter().filter(|r| matches!(r.event, Event::Unattached { .. })).count();
    assert_eq!(unattached, 1, "the Charm became unattached once, as P3's Bear left");
}

/// The same of tokens created together: P3's, which came first, is not created once P3 has left at the question P1's asks.
#[test]
fn who_leaves_as_tokens_are_about_to_be_created_together_is_given_none() {
    let mut g = game();
    put(&mut g, &BEAR, P1, Zone::BATTLEFIELD);
    let (rock, shifter) = (g.cards.id_of(&ROCK), g.cards.id_of(&SHIFTER));
    p3_concedes_at(&mut g, 0, &[Answer::No]);
    let mut cx = cx(&mut g);
    let made = ops::create_tokens_batch(&mut cx, &[(rock, P3), (shifter, P1)], false, None, &[]).unwrap();
    assert!(cx.s().player(P3).lost, "P3 conceded at the Shifter's question");
    assert_eq!(made.len(), 1);
    assert_eq!(battlefield(cx.g), vec![(BEAR.name, P1), (SHIFTER.name, P1)]);
}

/// CR 707.10, 800.4b: a copy of a spell or ability whose copier leaves as they choose its new targets is not put onto the
/// stack.
#[test]
fn who_leaves_choosing_new_targets_puts_no_copy_on_the_stack() {
    for activated in [false, true] {
        let mut g = game();
        let first = put(&mut g, &BEAR, P1, Zone::BATTLEFIELD);
        put(&mut g, &BEAR, P2, Zone::BATTLEFIELD);
        let (kind, source, index) = if activated {
            (StackKind::Activated, put(&mut g, &TAPPER, P1, Zone::BATTLEFIELD), 0)
        } else {
            (StackKind::Spell, put(&mut g, &SPELL, P1, Zone::STACK), u8::MAX)
        };
        let card = g.state.obj(source).card;
        g.state.stack_push(stack_item(kind, source, AbilityRef { card, index }, P1, &[Target::Object(first)]));
        let serial = g.state.stack[0].serial;
        p3_concedes_at(&mut g, 0, &[Answer::Targets(Vec::new()), Answer::Targets(Vec::new())]);
        let mut cx = cx(&mut g);
        if activated {
            assert_eq!(ops::copy_ability(&mut cx, Target::Ability(serial), P3, true).unwrap(), None);
        } else {
            assert_eq!(ops::copy_spell(&mut cx, source, P3, true).unwrap(), None);
        }
        assert!(cx.s().player(P3).lost, "P3 conceded at the copy's question");
        assert_eq!(cx.s().stack.len(), 1, "only the original is on the stack");
    }
}

/// CR 800.4c: an effect that gives P2 control of a permanent P3 controls by default ends after P3 left. No effect gives
/// anyone control of it, so it is exiled, at once, and it never changes to P3's control (CR 800.4b); a phased-out one too (CR
/// 702.26n). One whose default controller is still here goes back to them.
#[test]
fn what_only_a_player_who_has_left_would_control_is_exiled_as_the_effect_ends() {
    for phased in [false, true] {
        let mut g = game();
        let bears: Vec<ObjectId> = if phased { vec![P3] } else { vec![P3, P1] }.into_iter().map(|default| {
            let bear = put(&mut g, &BEAR, P1, Zone::BATTLEFIELD);
            g.state.update_obj(bear, |o| o.controller = default);
            assert!(cantrip_api::Game::gain_control(&mut cx(&mut g), bear, bear, P2, Duration::EndOfTurn));
            bear
        }).collect();
        ops::concede(&mut cx(&mut g), P3);
        assert!(battlefield(&g).iter().all(|&b| b == (BEAR.name, P2)) && battlefield(&g).len() == bears.len(), "P2 keeps them while the effect lasts");
        let mut cx = cx(&mut g);
        if phased {
            crate::phasing::phase_out(&mut cx, &bears, None, false);
        }
        let start = cx.g.log.len();
        cx.st().effects_retain(|_| false);
        ops::settle_control(&mut cx);
        assert_eq!(battlefield(cx.g), if phased { vec![] } else { vec![(BEAR.name, P1)] }, "phased {phased}");
        assert_eq!(cx.s().zone(Zone::exile(P1)).len(), 1, "phased {phased}");
        assert!(cx.s().zone(Zone::PHASED_OUT).is_empty());
        assert!(!cx.g.log[start..].iter().any(|r| matches!(r.event, Event::ControlChanged { controller, .. } if controller == P3)), "it never was P3's again");
    }
}

fn enchanted(q: &dyn LayerQuery, source: ObjectId, affected: ObjectId, _: &Chars) -> bool {
    q.state().obj(source).attached_to == Some(affected)
}
/// "You control enchanted creature."
static MIND: CardDef = CardDef { name: "Departed Test Mind", statics: &[control_changing(enchanted, "")], ..CHARM };

/// CR 702.26g, 800.4c: a permanent P3 controls by default, which P2's Aura gives P2, phases out with the Aura on it after P3
/// left. The Aura's effect has not ended for it - it phases in with it - so it is not exiled, and phases in P2's.
#[test]
fn a_permanent_phased_out_with_the_aura_that_gives_its_control_is_not_exiled() {
    let mut g = game();
    let bear = put(&mut g, &BEAR, P1, Zone::BATTLEFIELD);
    g.state.update_obj(bear, |o| o.controller = P3);
    let mind = put(&mut g, &MIND, P2, Zone::BATTLEFIELD);
    g.state.update_obj(mind, |o| o.attached_to = Some(bear));
    g.state.see_statics();
    ops::settle_control(&mut cx(&mut g));
    ops::concede(&mut cx(&mut g), P3);
    assert_eq!(battlefield(&g), vec![(BEAR.name, P2), (MIND.name, P2)]);
    let mut cx = cx(&mut g);
    crate::phasing::phase_out(&mut cx, &[bear], None, false);
    ops::settle_control(&mut cx);
    assert_eq!(cx.s().zone(Zone::PHASED_OUT).len(), 2);
    crate::phasing::untap_step(&mut cx, P2);
    assert_eq!(battlefield(cx.g).len(), 2, "both phased in");
    assert_eq!(cx.s().obj(bear).controller, P2);
}

/// CR 800.4c: two effects, one over the other, give control of what P3 controls by default, and P3 has left. As the later ends, the
/// one under it still gives it to a player in the game, to whom it goes; only as that ends too is it exiled - with another permanent the same
/// effects' end leaves to no one, in one event.
#[test]
fn a_permanent_under_two_control_effects_is_exiled_only_as_the_last_one_ends() {
    let mut g = game();
    let bears: Vec<ObjectId> = (0..2).map(|_| {
        let bear = put(&mut g, &BEAR, P1, Zone::BATTLEFIELD);
        g.state.update_obj(bear, |o| o.controller = P3);
        for to in [P1, P2] {
            assert!(cantrip_api::Game::gain_control(&mut cx(&mut g), bear, bear, to, Duration::EndOfTurn));
        }
        bear
    }).collect();
    ops::concede(&mut cx(&mut g), P3);
    assert_eq!(battlefield(&g), vec![(BEAR.name, P2); 2]);
    let mut cx = cx(&mut g);
    cx.st().effects_retain(|e| e.kind != EffectKind::Control(P2));
    ops::settle_control(&mut cx);
    assert_eq!(battlefield(cx.g), vec![(BEAR.name, P1); 2], "the effect under it is P1's");
    let start = cx.g.log.len();
    cx.st().effects_retain(|e| e.kind != EffectKind::Control(P1));
    ops::settle_control(&mut cx);
    assert!(battlefield(cx.g).is_empty());
    assert_eq!(cx.s().zone(Zone::exile(P1)).len(), 2);
    let moved: Vec<ObjectId> = cx.g.log[start..].iter().filter_map(|r| match r.event {
        Event::ZoneChange { old, to, .. } if to.is(ZoneKind::Exile) => Some(old),
        _ => None,
    }).collect();
    assert_eq!(moved, bears);
    assert!(!cx.g.log[start..].iter().any(|r| matches!(r.event, Event::ControlChanged { .. })), "neither was P3's again");
}

/// The same where the effect that ends is the one under the other: nothing changes, and the later one goes on.
#[test]
fn the_earlier_of_two_control_effects_ending_exiles_nothing() {
    let mut g = game();
    let bear = put(&mut g, &BEAR, P1, Zone::BATTLEFIELD);
    g.state.update_obj(bear, |o| o.controller = P3);
    for to in [P1, P2] {
        assert!(cantrip_api::Game::gain_control(&mut cx(&mut g), bear, bear, to, Duration::EndOfTurn));
    }
    ops::concede(&mut cx(&mut g), P3);
    let mut cx = cx(&mut g);
    cx.st().effects_retain(|e| e.kind != EffectKind::Control(P1));
    ops::settle_control(&mut cx);
    assert_eq!(battlefield(cx.g), vec![(BEAR.name, P2)]);
}

/// "Target creature ... Another target creature ...": two instances of "target" (CR 115.3), which may hold one creature.
static PAIR: CardDef = CardDef { name: "Departed Test Pair", spell: spell(&[target(creature), target(creature)], nothing), ..SPELL };

/// P1's Pair on the stack, its two instances of "target" holding `targets`.
fn pair_on_the_stack(g: &mut Game, targets: [ObjectId; 2]) -> ObjectId {
    let pair = put(g, &PAIR, P1, Zone::STACK);
    let card = g.state.obj(pair).card;
    let mut item = stack_item(StackKind::Spell, pair, AbilityRef { card, index: u8::MAX }, P1, &[]);
    g.state.set_item_targets(&mut item, &targets.map(Target::Object), &[0, 1], &[]);
    g.state.stack_push(item);
    pair
}

fn targets_of(g: &Game, spell: ObjectId) -> Vec<Target> {
    g.state.stack.iter().find(|i| i.object == spell).map(|i| g.state.targets(i).to_vec()).expect("the spell is on the stack")
}

/// CR 115.7b, 800.4a: P3's spell under P1's leaves with P3, who concedes as P1 says which of two instances of "target" that hold
/// one creature becomes the new one: the one P1 says then is changed, of the spell where it is now.
#[test]
fn the_instance_of_a_target_changed_is_the_one_chosen_once_a_player_has_left() {
    let mut g = game();
    let (held, new) = (put(&mut g, &BEAR, P1, Zone::BATTLEFIELD), put(&mut g, &BEAR, P2, Zone::BATTLEFIELD));
    let under = put(&mut g, &SPELL, P3, Zone::STACK);
    let card = g.state.obj(under).card;
    g.state.stack_push(stack_item(StackKind::Spell, under, AbilityRef { card, index: u8::MAX }, P3, &[Target::Object(held)]));
    let pair = pair_on_the_stack(&mut g, [held, held]);
    p3_concedes_at(&mut g, 0, &[Answer::Modes(vec![1])]);
    ops::change_a_target_to(&mut cx(&mut g), Target::Object(pair), new, P1).unwrap();
    assert!(g.state.player(P3).lost && g.state.stack.len() == 1);
    assert_eq!(targets_of(&g, pair), [held, new].map(Target::Object));
}

/// CR 115.7d-e, 800.4a: P1 has chosen a new first target when P3 concedes, and the spell's second target goes with them. That
/// target, illegal now, may stay as it is, and the change of the first is made.
#[test]
fn a_target_that_left_as_new_ones_are_chosen_may_stay() {
    let mut g = game();
    let [first, new] = [P1, P2].map(|p| put(&mut g, &BEAR, p, Zone::BATTLEFIELD));
    let theirs = put(&mut g, &BEAR, P3, Zone::BATTLEFIELD);
    let pair = pair_on_the_stack(&mut g, [first, theirs]);
    p3_concedes_at(&mut g, 1, &[Answer::Targets(vec![Target::Object(new)]), Answer::Targets(Vec::new())]);
    ops::choose_new_targets(&mut cx(&mut g), Target::Object(pair), P1).expect("nothing more is asked");
    assert!(g.state.player(P3).lost);
    assert_eq!(targets_of(&g, pair), [new, theirs].map(Target::Object));
}

/// CR 800.4a: the cards of a player who has left are in no library: none is put on its bottom at random.
#[test]
fn nothing_is_put_at_random_in_the_library_of_a_player_who_has_left() {
    let mut g = game();
    let cards = [put(&mut g, &BEAR, P3, Zone::library(P3)), put(&mut g, &BEAR, P3, Zone::library(P3))];
    ops::concede(&mut cx(&mut g), P3);
    let seen = g.log.len();
    ops::bottom_in_random_order(&mut cx(&mut g), P3, &cards);
    assert!(g.state.zone(Zone::library(P3)).is_empty());
    assert_eq!(g.log.len(), seen, "cards that left the game were put at random");
}

/// CR 800.4a: P3, who has left, gains control of no player as a spell of theirs goes on resolving (CR 608.2m), neither until it
/// has resolved nor while a spell that player cast does (Word of Command's).
#[test]
fn a_player_who_has_left_gains_control_of_no_player() {
    for (leaves, effects) in [(false, 2), (true, 0)] {
        let mut g = game();
        let cast = put(&mut g, &SPELL, P2, Zone::STACK);
        let card = g.state.obj(cast).card;
        g.state.stack_push(stack_item(StackKind::Spell, cast, AbilityRef { card, index: u8::MAX }, P2, &[]));
        let theirs = put(&mut g, &SPELL, P3, Zone::STACK);
        let item = stack_item(StackKind::Spell, theirs, AbilityRef { card, index: u8::MAX }, P3, &[]);
        if leaves {
            ops::concede(&mut cx(&mut g), P3);
        }
        let mut cx = cx(&mut g);
        cantrip_api::Game::control_until_resolved(&mut cx, &item, P2);
        cantrip_api::Game::control_while_spell_resolves(&mut cx, &item, P2, cast);
        assert_eq!(cx.s().effects.len(), effects, "P3 left: {leaves}");
    }
}
