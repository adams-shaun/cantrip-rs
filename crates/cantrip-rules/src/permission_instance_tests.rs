//! "Once each turn, you may ..." is each ability's own, and each instance's of it (CR 113.2c; Assemble the Players's ruling,
//! 2024-02-02: "each one has a different casting permission that may be used once each turn"): the permission or the alternative
//! cost is asked as the ability it is (`Asker::instance`), and the history says by which ability a card was cast
//! (`Event::ByInstance`). Over test cards, for what no scenario reaches: a copy effect that ends, an ability given again, a merged permanent with two, and an activation another ability triggers on.

use crate::{Cx, Game, Setup};
use cantrip_api::*;
use cantrip_mechanics::history;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);

static FILLER: CardDef = CardDef { name: "Once Test Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

static INSTANT: CardDef =
    CardDef { name: "Once Test Instant", cost: mana("{U}"), has_cost: true, types: TypeSet::of(&[CardType::Instant]), spell: spell(&[], nothing), ..CardDef::BLANK };

/// "Once each turn, you may cast an instant spell from your graveyard without paying its mana cost."
fn instant_once(q: &dyn Query, asker: &Asker, card: ObjectId, player: PlayerId) -> Option<Cost> {
    (player == asker.controller && q.chars(card).is(CardType::Instant) && !history::permission_used_this_turn(q, asker)).then_some(Cost::NONE)
}
const ONCE: GrantedWay =
    GrantedWay { text: "Once each turn, you may cast an instant spell from your graveyard.", cost: instant_once, ..GrantedWay::CAST };

static WELL: CardDef = CardDef { name: "Once Test Well", types: TypeSet::of(&[CardType::Creature]), power: Some(1), toughness: Some(1), granted_ways: &[ONCE], ..CardDef::BLANK };
static SPRING: CardDef = CardDef { name: "Once Test Spring", types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2), granted_ways: &[ONCE], ..CardDef::BLANK };
/// Gives a permanent the ability.
static LENDER: CardDef = CardDef { name: "Once Test Lender", types: TypeSet::of(&[CardType::Sorcery]), delayed: &[granted_way(ONCE)], ..CardDef::BLANK };
static BODY: CardDef = CardDef { name: "Once Test Body", types: TypeSet::of(&[CardType::Creature]), power: Some(0), toughness: Some(1), ..CardDef::BLANK };

static LEVER: CardDef = CardDef {
    name: "Once Test Lever",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(Cost::NONE, nothing, "{0}: Do nothing. Activate only once each turn.").once_each_turn()],
    ..CardDef::BLANK
};
fn any_activation(_: &dyn Query, _: ObjectId, _: &Event) -> Option<Fired> {
    Fired::PLAIN
}
static LISTENER: CardDef = CardDef {
    name: "Once Test Listener",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[triggered(when(EventMask::ABILITY_ACTIVATED, any_activation), nothing, "Whenever a player activates an ability, do nothing. This ability triggers only once each turn.").triggers_each_turn(1)],
    ..CardDef::BLANK
};

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// Your main phase with priority and an empty stack.
fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, &INSTANT, &WELL, &SPRING, &LENDER, &BODY, &LEVER, &LISTENER])));
    let deck = || vec![table.id_of(&FILLER); 20];
    let mut g = Game::new(table, &Setup { decks: vec![deck(), deck()], ..Default::default() });
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.update_turn(|t| {
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    g.state.frame_push(Frame::new(FrameKind::Priority));
    g
}

fn put(g: &mut Game, def: &'static CardDef, zone: Zone) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), YOU, zone));
    let stamp = g.state.timestamp();
    g.state.update_obj(id, |o| o.timestamp = stamp);
    g.state.zone_push(zone, id);
    g.state.see_statics();
    id
}

/// The casts of `card` offered at a fresh priority, with the ability each is by.
fn casts(g: &mut Game, card: ObjectId) -> Vec<AbilityRef> {
    crate::actions::priority_options(&mut cx(g), YOU)
        .into_iter()
        .filter(|o| o.kind == ActionKind::CastSpell && o.source == Some(card))
        .map(|o| o.granted_by.expect("no card here is cast by itself").ability)
        .collect()
}

/// Takes the one option `wanted` finds, pays nothing for it and passes until the stack is empty.
fn take(g: &mut Game, wanted: impl Fn(&ActionOption) -> bool) {
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.frame_push(Frame::new(FrameKind::Priority));
    let mut taken = false;
    for _ in 0..30 {
        g.run();
        let r = g.pending().cloned().expect("a question");
        let answer = match &r.kind {
            RequestKind::Priority { .. } if taken && g.state.stack.is_empty() => return,
            RequestKind::Priority { options } if !taken => {
                taken = true;
                Answer::Act(Action::of(options.iter().find(|o| wanted(o)).expect("the option is offered")))
            }
            RequestKind::Priority { .. } => Answer::Pass,
            RequestKind::PayCosts { options, .. } => Answer::Act(Action::of(options.iter().find(|o| o.kind == ActionKind::ConfirmCasting).expect("nothing to pay"))),
            other => panic!("unexpected {other:?}"),
        };
        g.answer(r.id, r.player, answer).expect("a legal answer");
    }
    panic!("the stack did not empty");
}

fn cast(g: &mut Game, card: ObjectId, by: AbilityRef) {
    take(g, |o| o.kind == ActionKind::CastSpell && o.source == Some(card) && o.granted_by.is_some_and(|g| g.ability == by));
}

fn become_copy(g: &mut Game, id: ObjectId, of: ObjectId) {
    let values = cx(g).copiable_values(of);
    cantrip_api::Game::become_copy(&mut cx(g), of, id, values, Duration::EndOfTurn);
}

/// A permanent that used its own "once each turn" has a new one as a copy of another card's, of another of its own card, and of
/// that one a second time (Lazav, the Multifarious's ruling, 2018-10-05); when the copy effects end it has its own again, which
/// it has used, whoever controlled it meanwhile (CR 602.5b).
#[test]
fn each_copy_effect_gives_an_unused_permission_and_the_end_of_them_the_used_one() {
    let mut g = game();
    let well = put(&mut g, &WELL, Zone::BATTLEFIELD);
    let [first, second, third, fourth, fifth] = [(); 5].map(|()| put(&mut g, &INSTANT, Zone::graveyard(YOU)));
    let own = AbilityRef::granted_way(g.cards.id_of(&WELL), 0);
    let springs = AbilityRef::granted_way(g.cards.id_of(&SPRING), 0);
    // Models to copy that give you no permission: the other player's.
    let [other_well, spring] = [&WELL, &SPRING].map(|def| put(&mut g, def, Zone::BATTLEFIELD));
    for id in [other_well, spring] {
        g.state.update_obj(id, |o| o.controller = PlayerId(1));
    }

    assert_eq!(casts(&mut g, first), [own]);
    cast(&mut g, first, own);
    assert!(casts(&mut g, second).is_empty(), "once each turn");

    become_copy(&mut g, well, spring);
    assert_eq!(casts(&mut g, second), [springs], "another card's ability");
    cast(&mut g, second, springs);
    assert!(casts(&mut g, third).is_empty());

    become_copy(&mut g, well, other_well);
    assert_eq!(casts(&mut g, third), [own], "the same card's, a new instance");
    cast(&mut g, third, own);
    assert!(casts(&mut g, fourth).is_empty());

    become_copy(&mut g, well, other_well);
    assert_eq!(casts(&mut g, fourth), [own], "each copy effect's own");
    cast(&mut g, fourth, own);

    g.state.effects_retain(|e| e.affected != well);
    for controller in [PlayerId(1), YOU] {
        g.state.update_obj(well, |o| o.controller = controller);
    }
    assert_eq!(g.chars(well).card, g.cards.id_of(&WELL));
    assert!(casts(&mut g, fifth).is_empty(), "its own again, which it used this turn");
    g.state.update_turn(|t| t.number += 2);
    assert_eq!(casts(&mut g, fifth), [own], "once each turn");
}

/// An ability an effect gave is that effect's (CR 602.5c, 113.2c): used once each turn while it lasts, and a new one when another
/// effect gives the same words after it ended. (Two at once are offered as one, `granted_ways_of`: no card gives two.)
#[test]
fn each_effect_that_gives_the_ability_gives_its_own_once() {
    let mut g = game();
    let body = put(&mut g, &BODY, Zone::BATTLEFIELD);
    let lender = put(&mut g, &LENDER, Zone::graveyard(YOU));
    let [first, second, third] = [(); 3].map(|()| put(&mut g, &INSTANT, Zone::graveyard(YOU)));
    let given = AbilityRef::delayed(g.cards.id_of(&LENDER), 0);
    let give = |g: &mut Game| {
        let stamp = g.state.timestamp();
        g.state.effects_retain(|e| e.affected != body);
        g.state.effect_push(ContinuousEffect { source: lender, controller: YOU, timestamp: stamp, affected: body, kind: EffectKind::AddAbility(given), duration: Duration::EndOfTurn, words: Words::NONE });
    };
    give(&mut g);
    assert_eq!(casts(&mut g, first), [given]);
    cast(&mut g, first, given);
    assert!(casts(&mut g, second).is_empty(), "once each turn");
    give(&mut g);
    assert_eq!(casts(&mut g, second), [given], "the second effect's is another ability");
    cast(&mut g, second, given);
    assert!(casts(&mut g, third).is_empty());
}

/// A merged permanent has the abilities of each of its cards (CR 702.140e): one once each turn from each.
#[test]
fn a_merged_permanent_has_each_components_own_once() {
    let mut g = game();
    let merged = put(&mut g, &WELL, Zone::BATTLEFIELD);
    let spring = g.cards.id_of(&SPRING);
    let under = g.state.merged_sources_push(&[Copiable::of(spring)]);
    let top = g.cards.id_of(&WELL);
    g.state.update_obj(merged, |o| o.copy = Some(Copiable { merged: under, ..Copiable::of(top) }));
    let [first, second, third] = [(); 3].map(|()| put(&mut g, &INSTANT, Zone::graveyard(YOU)));
    let (tops, unders) = (AbilityRef::granted_way(top, 0), AbilityRef::granted_way(spring, 0));
    assert_eq!(casts(&mut g, first), [tops, unders]);
    cast(&mut g, first, unders);
    assert_eq!(casts(&mut g, second), [tops]);
    cast(&mut g, second, tops);
    assert!(casts(&mut g, third).is_empty());
}

/// The instance an ability was activated as is recorded before anything its activation triggers is: a limited trigger's own record
/// (`Event::Triggered`) does not come between, so the activation is still that instance's, and "activate only once each turn" of
/// a copied ability holds.
#[test]
fn an_activation_another_ability_triggers_on_is_still_its_instances() {
    let mut g = game();
    let lever = put(&mut g, &LEVER, Zone::BATTLEFIELD);
    let model = put(&mut g, &LEVER, Zone::BATTLEFIELD);
    put(&mut g, &LISTENER, Zone::BATTLEFIELD);
    become_copy(&mut g, lever, model);
    let offered = |g: &mut Game| crate::actions::priority_options(&mut cx(g), YOU).iter().any(|o| o.kind == ActionKind::ActivateAbility && o.source == Some(lever));
    assert!(offered(&mut g));
    take(&mut g, |o| o.kind == ActionKind::ActivateAbility && o.source == Some(lever));
    assert!(g.log.iter().any(|r| matches!(r.event, Event::Triggered { .. })), "the listener triggered on it");
    assert!(!offered(&mut g), "activated this turn");
}
