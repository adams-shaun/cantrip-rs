//! An ability that triggers on a spell or ability resolving (`Event::Resolved`, CR 608.2n), over test cards of the shape of Tom
//! Bombadil and Narci, Fable Singer: "whenever the final chapter ability of a Saga you control resolves". When it triggers
//! (after every instruction, the ability gone from the stack, before any state-based action), what is no resolution (CR
//! 608.2b, 701.6a), which Saga and which chapter ability it is about (CR 715.2d-e, 603.10, 608.2h), and that a game with no
//! such ability records the same history and looks for nothing.

use crate::{Cx, Game, Setup};
use cantrip_api::*;
use cantrip_mechanics::triggers::FINAL_CHAPTER_ABILITY_OF_YOUR_SAGA_RESOLVES;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);

static FILLER: CardDef = CardDef { name: "Resolved Test Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

/// "You gain X life, where X is that Saga's mana value." (Narci's, without the loss.)
fn gain_its_mana_value(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let saga = item.subject.object().expect("the Saga is the subject");
    g.gain_life(item.controller, g.mana_value(saga) as i32);
    Ok(())
}

/// Narci, Fable Singer's last ability: the life gained says how often it triggered, and for which Saga.
static NARCI: CardDef = CardDef {
    name: "Resolved Test Narci",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(3),
    toughness: Some(3),
    abilities: &[triggered(FINAL_CHAPTER_ABILITY_OF_YOUR_SAGA_RESOLVES, gain_its_mana_value, "Whenever the final chapter ability of a Saga you control resolves, you gain X life, where X is that Saga's mana value.")],
    ..CardDef::BLANK
};

fn four_lore_counters(q: &dyn LayerQuery, source: ObjectId, object: ObjectId, _: &Chars) -> bool {
    let s = q.state();
    let yours = |&&id: &&ObjectId| s.obj(id).controller == s.obj(source).controller;
    source == object && s.battlefield().iter().filter(yours).map(|&id| s.obj(id).counters(CounterKind::Lore)).sum::<i32>() >= 4
}

fn give_indestructible(_: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    chars.keywords = chars.keywords.with(Keyword::Indestructible);
}

/// "Put a Saga card from your hand onto the battlefield."
fn put_a_saga(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let saga = g.state().zone(Zone::hand(item.controller)).iter().copied().find(|&id| g.chars(id).has_subtype(Subtype::Saga));
    if let Some(saga) = saga {
        g.put_onto_battlefield(saga, item.controller, false)?;
    }
    Ok(())
}

/// Tom Bombadil: indestructible with four lore counters among your Sagas, and a Saga for each final chapter, once a turn.
static TOM: CardDef = CardDef {
    name: "Resolved Test Tom",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(4),
    toughness: Some(4),
    statics: &[static_ability(Layer::Ability, four_lore_counters, give_indestructible, "As long as there are four or more lore counters among Sagas you control, this has indestructible.")],
    abilities: &[triggered(FINAL_CHAPTER_ABILITY_OF_YOUR_SAGA_RESOLVES, put_a_saga, "Whenever the final chapter ability of a Saga you control resolves, put a Saga card from your hand onto the battlefield. This ability triggers only once each turn.").triggers_each_turn(1)],
    ..CardDef::BLANK
};

fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

/// Returns Tom from your graveyard to the battlefield (Elspeth Conquers Death's last chapter).
fn return_tom(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let tom = g.state().zone(Zone::graveyard(item.controller)).iter().copied().find(|&id| g.chars(id).name == TOM.name);
    if let Some(tom) = tom {
        g.put_onto_battlefield(tom, item.controller, false)?;
    }
    Ok(())
}

fn creature(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if q.is_on_battlefield(id) && q.chars(id).is(CardType::Creature))
}

fn destroy_target(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(it) = item.target(0).object() {
        g.destroy(it);
    }
    Ok(())
}

/// "I / II / III - Nothing." Mana value 3.
static SAGA: CardDef = CardDef {
    name: "Resolved Test Saga",
    cost: mana("{2}{B}"),
    has_cost: true,
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Saga]),
    abilities: &[chapter(1, nothing, "I \u{2014} Nothing."), chapter(2, nothing, "II \u{2014} Nothing."), chapter(3, nothing, "III \u{2014} Nothing.")],
    ..CardDef::BLANK
};
/// "I, II - Nothing. / III, IV - Nothing either." Mana value 5.
static LONG_SAGA: CardDef = CardDef {
    name: "Resolved Test Long Saga",
    cost: mana("{4}{B}"),
    abilities: &[
        chapter(1, nothing, "I, II \u{2014} Nothing."),
        chapter(2, nothing, "I, II \u{2014} Nothing."),
        chapter(3, nothing, "III, IV \u{2014} Nothing either."),
        chapter(4, nothing, "III, IV \u{2014} Nothing either."),
    ],
    ..SAGA
};
/// Its third chapter isn't the test Saga's.
static OTHER_SAGA: CardDef = CardDef { name: "Resolved Test Other Saga", abilities: &[SAGA.abilities[0], SAGA.abilities[1], chapter(3, return_tom, "III \u{2014} Return Tom.")], ..SAGA };
static SHORT_SAGA: CardDef = CardDef { name: "Resolved Test Short Saga", abilities: &[chapter(1, nothing, "I \u{2014} Nothing."), chapter(2, nothing, "II \u{2014} Nothing.")], ..SAGA };
static TARGETING_SAGA: CardDef = CardDef {
    name: "Resolved Test Targeting Saga",
    abilities: &[SAGA.abilities[0], SAGA.abilities[1], chapter(3, destroy_target, "III \u{2014} Destroy target creature.").targets(&[target(creature)])],
    ..SAGA
};
fn saga(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, chars: &Chars) -> bool {
    chars.has_subtype(Subtype::Saga)
}
fn be_no_saga(_: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    chars.subtypes = SubtypeSet::NONE;
}
/// "Sagas lose all subtypes" - and keep their abilities.
static TYPE_TAKER: CardDef = CardDef {
    name: "Resolved Test Type Taker",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::Type, saga, be_no_saga, "Sagas lose all subtypes.")],
    ..CardDef::BLANK
};
static BEAR: CardDef = CardDef { name: "Resolved Test Bear", types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2), ..CardDef::BLANK };

/// An instant for {0} that does nothing.
static TRICK: CardDef = CardDef { name: "Resolved Test Trick", cost: ManaCost::ZERO, has_cost: true, types: TypeSet::of(&[CardType::Instant]), spell: spell(&[], nothing), ..CardDef::BLANK };

/// "Counter each chapter ability."
fn counter_the_chapter(g: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    let chapter = g.state().stack[0].object;
    g.counter_item(chapter, 0);
    Ok(())
}
static STIFLE: CardDef = CardDef { name: "Resolved Test Stifle", spell: spell(&[], counter_the_chapter), ..TRICK };

/// "Copy the chapter ability." (Strionic Resonator's.)
fn copy_the_chapter(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let chapter = Target::Ability(g.state().stack[0].serial);
    g.copy_ability(chapter, item.controller, false)?;
    Ok(())
}
static RESONATE: CardDef = CardDef { name: "Resolved Test Resonate", spell: spell(&[], copy_the_chapter), ..TRICK };

/// "Exile each Bear."
fn exile_bears(g: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    for id in g.state().battlefield().to_vec() {
        if g.chars(id).name == BEAR.name {
            g.exile(id);
        }
    }
    Ok(())
}
static EXILE_BEAR: CardDef = CardDef { name: "Resolved Test Exile Bear", spell: spell(&[], exile_bears), ..TRICK };

/// What resolved is no longer on the stack (CR 608.2n), and a spell is in its graveyard.
fn it_has_left_the_stack(q: &dyn Query, _: ObjectId, event: &Event) -> Option<Fired> {
    let Event::Resolved { serial, .. } = *event else { return None };
    if q.state().stack.iter().any(|i| i.serial == serial) { None } else { Fired::PLAIN }
}

fn gain_one(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.gain_life(item.controller, 1);
    Ok(())
}

/// "The first time each turn a spell or ability has resolved and left the stack, you gain 1 life."
static WITNESS: CardDef = CardDef {
    name: "Resolved Test Witness",
    abilities: &[triggered(when(EventMask::RESOLVED, it_has_left_the_stack), gain_one, "Whenever a spell or ability resolves, you gain 1 life.").triggers_each_turn(1)],
    ..BEAR
};

fn a_spell(_: &dyn Query, _: ObjectId, event: &Event) -> Option<Fired> {
    matches!(event, Event::Resolved { ability, .. } if ability.is_spell()).then_some(Fired::default())
}

/// "Whenever a spell resolves, you gain 1 life."
static SPELL_WITNESS: CardDef = CardDef {
    name: "Resolved Test Spell Witness",
    abilities: &[triggered(when(EventMask::RESOLVED, a_spell), gain_one, "Whenever a spell resolves, you gain 1 life.")],
    ..BEAR
};

fn a_chapter_ability(_: &dyn Query, _: &Asker, _: &Event, t: &Triggering) -> bool {
    t.def.chapter > 0
}

/// "Chapter abilities trigger an additional time."
static DOUBLER: CardDef = CardDef { name: "Resolved Test Doubler", additional_triggers: &[a_chapter_ability], ..BEAR };

const CARDS: [&CardDef; 21] = [&GIVER, &BLINK_TOM, &WHOLE_NARCI, &ASKING_SAGA, &SPELL_WITNESS, &TYPE_TAKER, &STIFLE, &RESONATE, &EXILE_BEAR, &FILLER, &NARCI, &TOM, &SAGA, &LONG_SAGA, &OTHER_SAGA, &SHORT_SAGA, &TARGETING_SAGA, &BEAR, &TRICK, &WITNESS, &DOUBLER];

fn game() -> Game {
    game_of(Box::leak(Box::new(CardTable::new(CARDS))))
}

/// A game whose table holds every card of the engine too.
fn game_with_real_cards() -> Game {
    game_of(Box::leak(Box::new(CardTable::new(cantrip_cards::all().into_iter().chain(CARDS)))))
}

fn real(g: &Game, name: &str) -> &'static CardDef {
    g.cards.get(g.cards.find(name).expect("the card"))
}

fn game_of(table: &'static CardTable) -> Game {
    let deck = || vec![table.id_of(&FILLER); 20];
    let mut g = Game::new(table, &Setup { decks: vec![deck(), deck()], ..Default::default() });
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.update_turn(|t| {
        t.number = 3;
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    g.state.frame_push(Frame::new(FrameKind::Priority));
    g.verify = true;
    g
}

fn cx(g: &mut Game) -> Cx<'_> {
    Cx { g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: Some(YOU), producing: None, reached: None }
}

fn put_for(g: &mut Game, def: &'static CardDef, zone: Zone, player: PlayerId) -> ObjectId {
    let mut obj = Obj::new(g.cards.id_of(def), player, zone);
    obj.timestamp = g.state.timestamp();
    let id = g.state.push_obj(obj);
    g.state.zone_push(zone, id);
    if !def.statics.is_empty() {
        g.state.see_statics();
    }
    id
}

fn put(g: &mut Game, def: &'static CardDef) -> ObjectId {
    put_for(g, def, Zone::BATTLEFIELD, YOU)
}

/// `def` on your battlefield with `lore` lore counters that nothing saw put there.
fn saga_at(g: &mut Game, def: &'static CardDef, lore: i32) -> ObjectId {
    let saga = put(g, def);
    let mut counts = [0; CounterKind::COUNT];
    counts[CounterKind::Lore as usize] = lore;
    crate::counters::place_arrived(&mut cx(g), saga, counts, YOU, &mut Vec::new());
    saga
}

/// Puts `n` lore counters on `saga`: the chapters they reach are on the stack, with you to act.
fn reach(g: &mut Game, saga: ObjectId, n: i32) {
    reach_then(g, saga, n, |_| ());
}

/// `reach`, with `meddle` done once the chapters have triggered.
fn reach_then(g: &mut Game, saga: ObjectId, n: i32, meddle: impl FnOnce(&mut Cx)) {
    let mut cx = cx(g);
    cantrip_api::Game::add_counters(&mut cx, saga, CounterKind::Lore, n);
    meddle(&mut cx);
    to_priority(g);
}

/// Answers whatever is asked until a player may act.
fn to_priority(g: &mut Game) {
    loop {
        g.run();
        let r = g.pending().cloned().expect("a question");
        let answer = match &r.kind {
            RequestKind::Priority { .. } => return,
            RequestKind::OrderTriggers { sources, .. } => Answer::Order((0..sources.len() as u32).collect()),
            // The chapter that destroys a creature: the first on the battlefield.
            RequestKind::ChooseTarget { candidates, .. } => Answer::Targets(vec![candidates[0]]),
            other => panic!("unexpected {other:?}"),
        };
        g.answer(r.id, r.player, answer).expect("a legal answer");
    }
}

/// Both players pass: the top of the stack resolves, and what it triggered is on the stack.
fn resolve_top(g: &mut Game) {
    let count = g.state.stack.len();
    assert!(count > 0, "something to resolve");
    let top = g.state.stack[count - 1].serial;
    while g.state.stack.iter().any(|i| i.serial == top) {
        let r = g.pending().cloned().expect("a question");
        g.answer(r.id, r.player, Answer::Pass).expect("a legal answer");
        to_priority(g);
    }
}

fn resolve_all(g: &mut Game) {
    while !g.state.stack.is_empty() {
        resolve_top(g);
    }
}

fn life(g: &Game, player: PlayerId) -> i32 {
    i32::from(g.state.player(player).life)
}

fn sources_on_stack(g: &Game) -> Vec<ObjectId> {
    g.state.stack.iter().map(|i| i.object).collect()
}

fn resolutions(g: &Game) -> usize {
    g.log.iter().filter(|r| matches!(r.event, Event::Resolved { .. })).count()
}

/// CR 715.2e: the third of three chapters is the final one; the first and second are not. The Saga is the subject, and its mana
/// value what the ability reads, though it was sacrificed before the ability went on the stack (CR 715.4, 608.2h).
#[test]
fn only_the_final_chapter_ability_triggers_it_and_it_is_about_that_saga() {
    for (lore, gained) in [(0, 0), (1, 0), (2, 3)] {
        let mut g = game();
        let narci = put(&mut g, &NARCI);
        let saga = saga_at(&mut g, &SAGA, lore);
        reach(&mut g, saga, 1);
        assert_eq!(sources_on_stack(&g), [saga]);
        assert_eq!(life(&g, YOU), 20);
        resolve_top(&mut g);
        assert_eq!(sources_on_stack(&g), if gained > 0 { vec![narci] } else { vec![] }, "after chapter {}", lore + 1);
        if gained > 0 {
            assert_eq!(g.state.stack[0].subject, Target::Object(saga));
            assert!(g.state.obj(saga).became.is_some(), "the Saga was sacrificed first");
        }
        resolve_all(&mut g);
        assert_eq!(life(&g, YOU), 20 + gained);
    }
}

/// CR 608.2n, Tom Bombadil's ruling: it triggers once the ability has been removed from the stack, not while it is still there;
/// a spell's resolution is over once it is in the graveyard.
#[test]
fn it_triggers_once_the_spell_or_ability_has_left_the_stack() {
    let mut g = game();
    let witness = put(&mut g, &WITNESS);
    let saga = saga_at(&mut g, &SAGA, 0);
    reach(&mut g, saga, 1);
    resolve_top(&mut g);
    assert_eq!(sources_on_stack(&g), [witness]);

    let mut g = game();
    let witness = put(&mut g, &WITNESS);
    let trick = put_for(&mut g, &TRICK, Zone::hand(YOU), YOU);
    to_priority(&mut g);
    cast(&mut g, trick);
    resolve_top(&mut g);
    assert_eq!(sources_on_stack(&g), [witness]);
    assert_eq!(g.state.zone(Zone::graveyard(YOU)).len(), 1);
}

/// Casts `card`, which costs {0}, from your hand.
fn cast(g: &mut Game, card: ObjectId) {
    loop {
        let r = g.pending().cloned().expect("a question");
        let option = match &r.kind {
            RequestKind::Priority { .. } if !g.state.zone(Zone::hand(YOU)).contains(&card) => return,
            RequestKind::Priority { options } => options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(card)).expect("it may be cast").clone(),
            RequestKind::PayCosts { options, .. } => options.iter().find(|o| matches!(o.kind, ActionKind::ConfirmCasting | ActionKind::AssignMana)).expect("it costs nothing").clone(),
            other => panic!("unexpected {other:?}"),
        };
        g.answer(r.id, r.player, Answer::Act(Action::of(&option))).expect("a legal answer");
        g.run();
    }
}

/// Tom Bombadil's ruling: "if Tom Bombadil is returned to the battlefield by the final chapter ability of Elspeth Conquers
/// Death, it will be on the battlefield in time to see that final chapter ability finish resolving". One that chapter took
/// off the battlefield is not there after it (CR 603.10: no look-back ability).
#[test]
fn a_permanent_the_chapter_put_onto_the_battlefield_sees_it_and_one_it_removed_does_not() {
    let mut g = game();
    let tom = put_for(&mut g, &TOM, Zone::graveyard(YOU), YOU);
    let saga = saga_at(&mut g, &OTHER_SAGA, 2);
    reach(&mut g, saga, 1);
    resolve_top(&mut g);
    let returned = g.state.obj(tom).became.expect("returned");
    assert_eq!(sources_on_stack(&g), [returned]);

    let mut g = game();
    let narci = put(&mut g, &NARCI);
    let saga = saga_at(&mut g, &TARGETING_SAGA, 2);
    reach(&mut g, saga, 1);
    resolve_top(&mut g);
    assert!(g.state.obj(narci).became.is_some(), "destroyed by the chapter");
    assert_eq!(sources_on_stack(&g), []);
}

/// Tom Bombadil's ruling: with 4 damage on him and a single Saga with four lore counters, he is destroyed as that Saga leaves
/// as a result of its final chapter ability leaving the stack: "state-based actions will be checked before Tom Bombadil's
/// triggered ability could get you another Saga" - which it still does (CR 113.7a).
#[test]
fn state_based_actions_come_between_the_resolution_and_the_triggered_ability() {
    let mut g = game();
    let tom = put(&mut g, &TOM);
    let saga = saga_at(&mut g, &LONG_SAGA, 3);
    let next = put_for(&mut g, &LONG_SAGA, Zone::hand(YOU), YOU);
    reach_then(&mut g, saga, 1, |cx| cx.st().update_obj(tom, |o| o.damage = 4));
    assert_eq!(sources_on_stack(&g), [saga]);
    assert!(g.state.obj(tom).became.is_none(), "indestructible while the Saga is there");
    resolve_top(&mut g);
    assert!(g.state.obj(saga).became.is_some() && g.state.obj(tom).became.is_some(), "the Saga is sacrificed, and Tom destroyed");
    assert_eq!(sources_on_stack(&g), [tom], "his ability had triggered");
    assert!(g.state.obj(next).became.is_none());
    resolve_top(&mut g);
    assert!(g.state.obj(next).became.is_some(), "and gets another Saga");
}

/// CR 701.6a, 608.2b: a chapter ability that is countered, or whose only target has become illegal, doesn't resolve.
#[test]
fn a_chapter_ability_that_does_not_resolve_triggers_nothing() {
    let mut g = game();
    put(&mut g, &NARCI);
    let saga = saga_at(&mut g, &SAGA, 2);
    let stifle = put_for(&mut g, &STIFLE, Zone::hand(YOU), YOU);
    reach(&mut g, saga, 1);
    cast(&mut g, stifle);
    resolve_top(&mut g);
    assert!(g.state.stack.is_empty() && g.state.obj(saga).became.is_some(), "countered, and the Saga sacrificed");
    assert_eq!((resolutions(&g), life(&g, YOU)), (1, 20), "the instant alone resolved");

    for leaves in [false, true] {
        let mut g = game();
        let bear = put(&mut g, &BEAR);
        let narci = put_for(&mut g, &NARCI, Zone::BATTLEFIELD, YOU);
        let saga = saga_at(&mut g, &TARGETING_SAGA, 2);
        let trick = put_for(&mut g, if leaves { &EXILE_BEAR } else { &TRICK }, Zone::hand(YOU), YOU);
        reach(&mut g, saga, 1);
        assert_eq!(g.state.targets(&g.state.stack[0]), [Target::Object(bear)]);
        cast(&mut g, trick);
        resolve_top(&mut g);
        assert_eq!(g.state.obj(bear).became.is_some(), leaves);
        resolve_top(&mut g);
        assert_eq!(sources_on_stack(&g), if leaves { vec![] } else { vec![narci] });
        assert_eq!(resolutions(&g), if leaves { 1 } else { 2 });
    }
}

/// CR 113.7a, 608.2h: a chapter ability whose Saga has left the battlefield resolves all the same, and is that Saga's final one as
/// the Saga last was there; one that moves its own Saga as it resolves too, whatever the Saga became.
#[test]
fn a_saga_that_has_left_counts_as_it_last_was() {
    let mut g = game();
    put(&mut g, &NARCI);
    let saga = saga_at(&mut g, &LONG_SAGA, 3);
    reach_then(&mut g, saga, 1, |cx| cantrip_api::Game::destroy(cx, saga));
    assert_eq!(sources_on_stack(&g), [saga]);
    assert!(g.state.obj(saga).became.is_some());
    resolve_all(&mut g);
    assert_eq!(life(&g, YOU), 25);

    // Its second chapter was not, however it left.
    let mut g = game();
    put(&mut g, &NARCI);
    let saga = saga_at(&mut g, &LONG_SAGA, 1);
    reach_then(&mut g, saga, 1, |cx| cantrip_api::Game::destroy(cx, saga));
    resolve_all(&mut g);
    assert_eq!(life(&g, YOU), 20);

    // "Exile this Saga, then return it to the battlefield transformed under your control."
    let mut g = game_with_real_cards();
    let narci = put(&mut g, &NARCI);
    let fable = real(&g, "Fable of the Mirror-Breaker");
    let saga = saga_at(&mut g, fable, 2);
    reach(&mut g, saga, 1);
    resolve_top(&mut g);
    assert!(g.state.battlefield().iter().any(|&id| g.name(id) == "Reflection of Kiki-Jiki"));
    assert_eq!(sources_on_stack(&g), [narci]);
    assert_eq!(g.state.stack[0].subject, Target::Object(saga), "about the Saga that was, not what it became");
    resolve_all(&mut g);
    assert_eq!(life(&g, YOU), 23);
}

/// CR 702.26b: a Saga that is phased out as its final chapter ability resolves is treated as though it doesn't exist, so it is not a
/// Saga you control and nothing triggers, though it was one as it last was phased in. The ability resolves all the same (CR 113.7a).
#[test]
fn a_phased_out_saga_is_not_a_saga_you_control() {
    let mut g = game();
    put(&mut g, &NARCI);
    let saga = saga_at(&mut g, &SAGA, 2);
    reach_then(&mut g, saga, 1, |cx| cantrip_api::Game::phase_out(cx, &[saga]));
    assert!(g.state.obj(saga).zone.is(ZoneKind::PhasedOut));
    assert_eq!(sources_on_stack(&g), [saga]);
    resolve_top(&mut g);
    assert_eq!(resolutions(&g), 1, "the chapter ability resolved");
    assert!(sources_on_stack(&g).is_empty(), "and nothing triggered");
    assert_eq!(life(&g, YOU), 20);
}

/// "A Saga you control": the Saga's controller as the ability has resolved, or as the Saga last was (CR 603.10, 608.2h), not
/// the player who controls the ability (CR 603.3a).
#[test]
fn the_sagas_controller_decides_not_the_abilitys() {
    for leaves in [false, true] {
        let mut g = game();
        put(&mut g, &NARCI);
        put_for(&mut g, &NARCI, Zone::BATTLEFIELD, THEM);
        let saga = saga_at(&mut g, &SAGA, 2);
        reach_then(&mut g, saga, 1, |cx| {
            cantrip_api::Game::add_effect(cx, saga, saga, EffectKind::Control(THEM), Duration::Indefinite);
            if leaves {
                cantrip_api::Game::destroy(cx, saga);
            }
        });
        assert_eq!(g.state.obj(saga).became.is_some(), leaves);
        assert_eq!(g.state.stack[0].controller, YOU);
        resolve_all(&mut g);
        assert_eq!((life(&g, YOU), life(&g, THEM)), (20, 23));
    }
}

/// CR 715.2d-e: the chapter abilities are those the Saga has as the ability has resolved, or had as it left. With none, its final
/// chapter number is 0 and nothing that resolves is its final chapter ability.
#[test]
fn a_saga_that_lost_its_chapter_abilities_has_no_final_one() {
    for leaves in [false, true] {
        let mut g = game();
        put(&mut g, &NARCI);
        let saga = saga_at(&mut g, &SAGA, 2);
        reach_then(&mut g, saga, 1, |cx| {
            cantrip_api::Game::add_effect(cx, saga, saga, EffectKind::LoseAllAbilities, Duration::Indefinite);
            if leaves {
                cantrip_api::Game::destroy(cx, saga);
            }
        });
        assert_eq!(g.state.obj(saga).became.is_some(), leaves);
        resolve_all(&mut g);
        assert_eq!((resolutions(&g), life(&g, YOU)), (1, 20));
    }
}

/// CR 715.2d-e: a Saga that became a copy of another has that one's chapter abilities. The third chapter ability it had is not
/// its final one where it now has a fourth, or has none past a second; nor where it has another third, the one that resolved not
/// being among those it has; nor once it is no Saga. A copy of a Saga with the same abilities has it still. That a Saga with
/// another third chapter ability (`OTHER_SAGA`) triggers nothing is a reading the owner is asked about, not a settled rule.
#[test]
fn a_saga_that_became_a_copy_is_judged_by_the_chapter_abilities_it_has_now() {
    for (copied, gained) in [(&LONG_SAGA, 0), (&SHORT_SAGA, 0), (&OTHER_SAGA, 0), (&BEAR, 0), (&SAGA, 3)] {
        let mut g = game();
        put(&mut g, &NARCI);
        let saga = saga_at(&mut g, &SAGA, 2);
        let values = Copiable::of(g.cards.id_of(copied));
        reach_then(&mut g, saga, 1, |cx| cantrip_api::Game::become_copy(cx, saga, saga, values, Duration::Indefinite));
        assert_eq!((g.name(saga), sources_on_stack(&g)), (copied.name, vec![saga]));
        resolve_all(&mut g);
        assert_eq!(life(&g, YOU), 20 + gained, "as a copy of {}", copied.name);
    }
}

/// CR 715.2d: a chapter ability the Saga was given counts among those it has. With a fourth, its third is not the final one, the
/// fourth is, once it is reached.
#[test]
fn a_saga_that_was_given_a_later_chapter_ability_has_that_one_as_its_final_one() {
    let mut g = game();
    put(&mut g, &NARCI);
    let saga = saga_at(&mut g, &SAGA, 2);
    let fourth = AbilityRef { card: g.cards.id_of(&LONG_SAGA), index: 3 };
    reach_then(&mut g, saga, 1, |cx| cantrip_api::Game::add_effect(cx, saga, saga, EffectKind::AddAbility(fourth), Duration::Indefinite));
    resolve_all(&mut g);
    assert_eq!((resolutions(&g), life(&g, YOU)), (1, 20), "III");
    assert!(g.state.obj(saga).became.is_none(), "it has a chapter to come (CR 715.4)");

    let mut g = game();
    put(&mut g, &NARCI);
    let saga = saga_at(&mut g, &SAGA, 3);
    cantrip_api::Game::add_effect(&mut cx(&mut g), saga, saga, EffectKind::AddAbility(fourth), Duration::Indefinite);
    reach(&mut g, saga, 1);
    resolve_all(&mut g);
    assert_eq!((resolutions(&g), life(&g, YOU)), (2, 23), "IV");
}

/// "A Saga you control": one that is no Saga as its last chapter ability has resolved is none.
#[test]
fn a_permanent_that_is_no_saga_any_more_has_no_final_chapter_ability() {
    let mut g = game();
    put(&mut g, &NARCI);
    put(&mut g, &TYPE_TAKER);
    let saga = saga_at(&mut g, &SAGA, 2);
    reach(&mut g, saga, 1);
    assert_eq!((g.chars(saga).ability_count(), sources_on_stack(&g)), (3, vec![saga]));
    resolve_all(&mut g);
    assert_eq!((resolutions(&g), life(&g, YOU)), (1, 20));
}

/// CR 715.2c: "III, IV" is two abilities, and IV is the final one, also where one event triggers both (CR 715.2b).
#[test]
fn of_iii_and_iv_printed_together_only_iv_is_final() {
    for (lore, n, resolved, gained) in [(2, 1, 1, 0), (3, 1, 2, 5), (2, 2, 3, 5)] {
        let mut g = game();
        put(&mut g, &NARCI);
        let saga = saga_at(&mut g, &LONG_SAGA, lore);
        reach(&mut g, saga, n);
        resolve_all(&mut g);
        assert_eq!((resolutions(&g), life(&g, YOU)), (resolved, 20 + gained), "{n} on {lore}");
    }
}

/// A copy of the final chapter ability (CR 707.10) and an additional triggering of it (CR 603.2d) each resolve, and each is the
/// trigger event; "only once each turn" counts them together. The triggered ability's own resolution is no chapter's.
#[test]
fn a_copy_and_an_additional_triggering_each_resolve() {
    let mut g = game();
    put(&mut g, &NARCI);
    let saga = saga_at(&mut g, &SAGA, 2);
    let resonate = put_for(&mut g, &RESONATE, Zone::hand(YOU), YOU);
    reach(&mut g, saga, 1);
    cast(&mut g, resonate);
    resolve_top(&mut g);
    assert_eq!(sources_on_stack(&g), [saga, saga]);
    resolve_all(&mut g);
    assert_eq!((resolutions(&g), life(&g, YOU)), (5, 26), "the instant, the chapter, its copy and an ability for each");

    let mut g = game();
    put(&mut g, &NARCI);
    put(&mut g, &TOM);
    put(&mut g, &DOUBLER);
    let saga = saga_at(&mut g, &SAGA, 2);
    let hand = [put_for(&mut g, &SAGA, Zone::hand(YOU), YOU), put_for(&mut g, &SAGA, Zone::hand(YOU), YOU)];
    reach(&mut g, saga, 1);
    assert_eq!(sources_on_stack(&g), [saga, saga]);
    resolve_all(&mut g);
    assert_eq!(life(&g, YOU), 26, "twice");
    assert_eq!(hand.iter().filter(|&&id| g.state.obj(id).became.is_some()).count(), 1, "once each turn");
}

/// With nothing in the game that listens, whatever the card table holds, nothing is looked for; the history is the same with
/// and without a listener, each resolution one record, of the same cause.
#[test]
fn nothing_is_looked_for_without_a_listener_and_the_record_is_the_same() {
    let play = |def: &'static CardDef| {
        let mut g = game();
        put(&mut g, def);
        let cards = g.cards;
        let saga = saga_at(&mut g, &SAGA, 1);
        reach(&mut g, saga, 1);
        let listened = crate::settle::listened(&cx(&mut g), &cards.resolved);
        resolve_all(&mut g);
        let at = g.log.iter().position(|r| matches!(r.event, Event::Resolved { .. })).expect("it resolved");
        (listened, g.log.clone(), g.log[at].cause, saga)
    };
    let (quiet, log, cause, saga) = play(&BEAR);
    let (loud, with, _, _) = play(&SPELL_WITNESS);
    assert_eq!((quiet, loud), (false, true));
    assert!(log == with, "a chapter is no spell and triggers nothing: the same history");
    assert!(matches!(cause, Cause::Ability { source, ability } if source == saga && ability.index == 1));
}

/// A listener counts wherever its ability came from: a copy effect, or a resolved effect that gave it (CR 613.1a, 613.1f).
#[test]
fn a_listener_is_found_however_it_has_the_ability() {
    let mut g = game();
    let bear = put(&mut g, &BEAR);
    let values = Copiable::of(g.cards.id_of(&WITNESS));
    cantrip_api::Game::become_copy(&mut cx(&mut g), bear, bear, values, Duration::Indefinite);
    let saga = saga_at(&mut g, &SAGA, 0);
    reach(&mut g, saga, 1);
    resolve_all(&mut g);
    assert_eq!(life(&g, YOU), 21, "a copy");

    let mut g = game();
    let bear = put(&mut g, &BEAR);
    let given = AbilityRef { card: g.cards.id_of(&WITNESS), index: 0 };
    cantrip_api::Game::add_effect(&mut cx(&mut g), bear, bear, EffectKind::AddAbility(given), Duration::Indefinite);
    let saga = saga_at(&mut g, &SAGA, 0);
    reach(&mut g, saga, 1);
    resolve_all(&mut g);
    assert_eq!(life(&g, YOU), 21, "given by an effect");
}

/// "Whenever you sacrifice an enchantment, draw a card" (CR 603.10a): Narci, Fable Singer's other ability.
fn you_sacrifice_an_enchantment(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    let sacrificed = cantrip_mechanics::triggers::sacrificed_by(q, me.controller, event)?;
    if q.chars(sacrificed).is(CardType::Enchantment) { Fired::PLAIN } else { None }
}

fn draw_a_card(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.draw(item.controller, 1);
    Ok(())
}

/// "Each opponent loses X life and you gain X life, where X is that Saga's mana value."
fn drain_its_mana_value(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let x = g.mana_value(item.subject.object().expect("the Saga is the subject")) as i32;
    g.each_opponent_loses_life(item.controller, x);
    g.gain_life(item.controller, x);
    Ok(())
}

/// Both triggered abilities of Narci, Fable Singer.
static WHOLE_NARCI: CardDef = CardDef {
    name: "Resolved Test Whole Narci",
    abilities: &[
        triggered(when_asked(EventMask::ZONE_CHANGE, you_sacrifice_an_enchantment), draw_a_card, "Whenever you sacrifice an enchantment, draw a card."),
        triggered(FINAL_CHAPTER_ABILITY_OF_YOUR_SAGA_RESOLVES, drain_its_mana_value, "Whenever the final chapter ability of a Saga you control resolves, each opponent loses X life and you gain X life, where X is that Saga's mana value."),
    ],
    ..NARCI
};

/// CR 704.3, 603.3b, 715.4: the state-based action that sacrifices the Saga is performed before the ability its final chapter
/// triggered is put on the stack, so "whenever you sacrifice an enchantment" has triggered too by then, and the player orders the
/// two together.
#[test]
fn the_sacrifice_of_the_saga_triggers_before_either_ability_is_put_on_the_stack() {
    for order in [vec![0, 1], vec![1, 0]] {
        let mut g = game();
        let narci = put(&mut g, &WHOLE_NARCI);
        let hand = g.state.zone(Zone::hand(YOU)).len();
        let saga = saga_at(&mut g, &SAGA, 2);
        reach(&mut g, saga, 1);
        for _ in 0..2 {
            let r = g.pending().cloned().expect("a question");
            g.answer(r.id, r.player, Answer::Pass).expect("a legal answer");
            g.run();
        }
        let r = g.pending().cloned().expect("a question");
        let RequestKind::OrderTriggers { sources, .. } = &r.kind else { panic!("the two abilities are ordered together, not {:?}", r.kind) };
        assert_eq!(*sources, [narci, narci]);
        assert!(g.state.stack.is_empty() && g.state.obj(saga).became.is_some(), "sacrificed, and nothing on the stack yet");
        g.answer(r.id, r.player, Answer::Order(order.clone())).expect("a legal answer");
        to_priority(&mut g);
        let on_stack: Vec<u8> = g.state.stack.iter().map(|i| i.ability.index).collect();
        resolve_all(&mut g);
        assert_eq!(on_stack.len(), 2, "{order:?}");
        assert_eq!((life(&g, YOU), life(&g, THEM), g.state.zone(Zone::hand(YOU)).len()), (23, 17, hand + 1));
    }
}

/// "I, II - Nothing. / III - You may gain 1 life."
fn may_gain_one(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    if cantrip_mechanics::effects::ask_may(g, item.controller, item.object, Purpose::Optional)? {
        g.gain_life(item.controller, 1);
    }
    Ok(())
}
static ASKING_SAGA: CardDef = CardDef { name: "Resolved Test Asking Saga", abilities: &[SAGA.abilities[0], SAGA.abilities[1], chapter(3, may_gain_one, "III \u{2014} You may gain 1 life.")], ..SAGA };

/// CR 608.2n: a chapter ability that waits for an answer has not resolved; it has, once, when the answer has been followed.
#[test]
fn a_chapter_that_asks_a_question_resolves_once_when_it_is_answered() {
    for (answer, total) in [(Answer::Yes, 24), (Answer::No, 23)] {
        let mut g = game();
        let narci = put(&mut g, &NARCI);
        let saga = saga_at(&mut g, &ASKING_SAGA, 2);
        reach(&mut g, saga, 1);
        for _ in 0..2 {
            let r = g.pending().cloned().expect("a question");
            g.answer(r.id, r.player, Answer::Pass).expect("a legal answer");
            g.run();
        }
        let r = g.pending().cloned().expect("a question");
        assert!(matches!(r.kind, RequestKind::May { .. }), "{:?}", r.kind);
        assert_eq!((sources_on_stack(&g), g.state.triggers.len(), resolutions(&g)), (vec![saga], 0, 0), "still resolving");
        g.answer(r.id, r.player, answer).expect("a legal answer");
        to_priority(&mut g);
        assert_eq!((sources_on_stack(&g), resolutions(&g)), (vec![narci], 1));
        resolve_all(&mut g);
        assert_eq!(life(&g, YOU), total);
    }
}

/// "Exile Tom, then return him to the battlefield."
fn blink_tom(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let tom = g.state().battlefield().iter().copied().find(|&id| g.chars(id).name == TOM.name);
    if let Some(tom) = tom {
        let exiled = g.exile(tom);
        g.put_onto_battlefield(exiled, item.controller, false)?;
    }
    Ok(())
}
static BLINK_TOM: CardDef = CardDef { name: "Resolved Test Blink Tom", spell: spell(&[], blink_tom), ..TRICK };

/// "This ability triggers only once each turn" is of one object (CR 400.7): two Sagas' final chapters in a turn are one Saga for
/// Tom, the first that resolves; a Tom that left and returned between them is another, whose ability has not triggered.
#[test]
fn two_final_chapters_in_a_turn_are_one_trigger_of_one_tom_and_one_each_of_two() {
    for returns in [false, true] {
        let mut g = game();
        let tom = put(&mut g, &TOM);
        let sagas = [saga_at(&mut g, &SAGA, 2), saga_at(&mut g, &SAGA, 2)];
        let blink = put_for(&mut g, &BLINK_TOM, Zone::hand(YOU), YOU);
        let hand = [(); 3].map(|_| put_for(&mut g, &SAGA, Zone::hand(YOU), YOU));
        let entered = |g: &Game| hand.iter().filter(|&&id| g.state.obj(id).became.is_some()).count();
        // Both final chapters are on the stack; the first to resolve triggers Tom, and the Saga he gets has a first chapter.
        reach_then(&mut g, sagas[0], 1, |cx| cantrip_api::Game::add_counters(cx, sagas[1], CounterKind::Lore, 1));
        assert_eq!(g.state.stack.len(), 2);
        resolve_top(&mut g);
        assert_eq!(sources_on_stack(&g)[1..], [tom]);
        while g.state.stack.len() > 1 {
            resolve_top(&mut g);
        }
        assert_eq!(entered(&g), 1);
        if returns {
            cast(&mut g, blink);
            resolve_top(&mut g);
            assert!(g.state.obj(tom).became.is_some());
        }
        resolve_all(&mut g);
        assert_eq!(entered(&g), if returns { 2 } else { 1 });
    }
}

/// CR 400.7, 603.10: a Saga exiled and returned in response is a new object, with a lore counter of its own (CR 715.3a); the
/// ability on the stack is the final one of the Saga that was, and the new one's first chapter is no final one.
#[test]
fn a_saga_that_left_and_returned_is_another_saga() {
    let mut g = game();
    let narci = put(&mut g, &NARCI);
    let saga = saga_at(&mut g, &SAGA, 2);
    reach_then(&mut g, saga, 1, |cx| {
        let exiled = cantrip_api::Game::exile(cx, saga);
        cantrip_api::Game::put_onto_battlefield(cx, exiled, YOU, false).expect("nothing to ask");
    });
    let new = g.state.battlefield().iter().copied().find(|&id| g.name(id) == SAGA.name).expect("returned");
    assert_eq!((sources_on_stack(&g).len(), g.state.obj(new).counters(CounterKind::Lore)), (2, 1));
    while g.state.stack.iter().any(|i| i.object != narci) {
        resolve_top(&mut g);
    }
    assert_eq!(g.state.stack.iter().map(|i| (i.object, i.subject)).collect::<Vec<_>>(), [(narci, Target::Object(saga))]);
    resolve_all(&mut g);
    assert_eq!(life(&g, YOU), 23);
}

/// CR 715.2d-e: a Saga with no chapter ability has no final one, so nothing else that resolves is one: an ability with no chapter
/// symbol, which the Saga was given once it had lost its own, has no chapter number at all, not the 0 of such a Saga's final one.
#[test]
fn an_ability_that_is_no_chapter_is_not_the_final_one_of_a_saga_with_none() {
    let mut g = game();
    put(&mut g, &NARCI);
    let saga = saga_at(&mut g, &SAGA, 0);
    let given = AbilityRef { card: g.cards.id_of(&SPELL_WITNESS), index: 0 };
    let trick = put_for(&mut g, &TRICK, Zone::hand(YOU), YOU);
    cantrip_api::Game::add_effect(&mut cx(&mut g), saga, saga, EffectKind::LoseAllAbilities, Duration::Indefinite);
    cantrip_api::Game::add_effect(&mut cx(&mut g), saga, saga, EffectKind::AddAbility(given), Duration::Indefinite);
    to_priority(&mut g);
    cast(&mut g, trick);
    resolve_top(&mut g);
    assert_eq!((g.chars(saga).ability_count(), sources_on_stack(&g)), (1, vec![saga]));
    resolve_all(&mut g);
    assert_eq!((resolutions(&g), life(&g, YOU)), (2, 21), "the instant and the ability it was given");
}

/// Koh, the Face Stealer "has all activated and triggered abilities of the last chosen card" (CR 613.1f): a static ability whose
/// card lists none of them gives Koh Narci's or Tom's, and nothing else in the game has it. Koh sees the resolution as they would.
#[test]
fn a_listener_lent_by_another_card_in_exile_is_found() {
    for (chosen, stays) in [(&NARCI, true), (&NARCI, false), (&TOM, true)] {
        let mut g = game_with_real_cards();
        let koh = real(&g, "Koh, the Face Stealer");
        let koh = put(&mut g, koh);
        let card = put_for(&mut g, chosen, Zone::hand(YOU), YOU);
        {
            let mut cx = cx(&mut g);
            let by = cx.cards().linked_to(cx.s(), koh);
            let exiled = cantrip_api::Game::exile_with(&mut cx, &[card], by, false);
            if stays {
                cantrip_api::Game::remember_chosen_object(&mut cx, by, exiled[0]);
            }
        }
        assert_eq!(g.chars(koh).abilities().any(|a| a.card == g.cards.id_of(chosen)), stays, "lent");
        let saga = saga_at(&mut g, &SAGA, 2);
        reach(&mut g, saga, 1);
        resolve_top(&mut g);
        assert_eq!(sources_on_stack(&g), if stays { vec![koh] } else { vec![] });
        resolve_all(&mut g);
        assert_eq!(life(&g, YOU), if stays && std::ptr::eq(chosen, &NARCI) { 23 } else { 20 });
    }
}

/// An ability an exception of a copy effect adds (CR 707.9a) is found, though neither the copy nor what it copies prints it.
#[test]
fn a_listener_a_copy_exception_adds_is_found() {
    let mut g = game();
    let bear = put(&mut g, &BEAR);
    let given = AbilityRef { card: g.cards.id_of(&WITNESS), index: 0 };
    let values = Copiable::of(g.cards.id_of(&BEAR)).with_ability(given);
    cantrip_api::Game::become_copy(&mut cx(&mut g), bear, bear, values, Duration::Indefinite);
    let saga = saga_at(&mut g, &SAGA, 0);
    reach(&mut g, saga, 1);
    resolve_all(&mut g);
    assert_eq!(life(&g, YOU), 21);
}

/// A static ability that gives abilities has an event looked at only while it could give one that listens: a card whose
/// characteristics are there to be read prints one. One in a hidden zone, or exiled face down (CR 406.3a), does not count, so
/// what is recorded for a listener alone (`Event::TriggerOnStack`) tells nobody of it.
#[test]
fn a_listener_no_object_could_be_lent_is_not_looked_for() {
    let mut g = game_with_real_cards();
    let cards = g.cards;
    let ascension = real(&g, "Firebender Ascension");
    let koh = real(&g, "Koh, the Face Stealer");
    let listened = |g: &mut Game| crate::settle::listened(&cx(g), &cards.trigger_on_stack);
    put(&mut g, koh);
    assert!(!listened(&mut g), "a static ability that gives abilities, and none to give");
    for zone in [Zone::library(YOU), Zone::hand(YOU), Zone::library(THEM), Zone::hand(THEM)] {
        put_for(&mut g, ascension, zone, zone.player);
        assert!(!listened(&mut g), "{zone:?}");
    }
    let exiled = put_for(&mut g, ascension, Zone::exile(YOU), YOU);
    assert!(listened(&mut g), "in exile");
    g.state.update_obj(exiled, |o| o.face_down = true);
    assert!(!listened(&mut g), "exiled face down");
    let top = g.state.zone(Zone::library(THEM)).iter().copied().find(|&id| g.name(id) == ascension.name);
    assert!(top.is_some());
    g.state.update_player(THEM, |p| p.revealed_library_top = top);
    assert!(listened(&mut g), "on top of a library played revealed");
    g.state.update_player(THEM, |p| p.revealed_library_top = None);
    assert!(!listened(&mut g));
    for zone in [Zone::graveyard(THEM), Zone::STACK] {
        let there = put_for(&mut g, ascension, zone, THEM);
        assert!(listened(&mut g), "{zone:?}");
        g.state.zone_remove(zone, there);
        assert!(!listened(&mut g));
    }
}

/// The static ability of `GIVER`, given or printed: "Bears have 'Whenever a spell or ability resolves, you gain 1 life.'"
fn give_the_listed_listener(view: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    chars.grant_ability_from(AbilityRef::delayed(view.cards().id_of(&GIVER), 0), ObjectId::NONE);
}
fn bears(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, chars: &Chars) -> bool {
    chars.name == BEAR.name
}
static GIVER: CardDef = CardDef {
    name: "Resolved Test Giver",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::Ability, bears, give_the_listed_listener, "Bears have \"Whenever a spell or ability resolves, you gain 1 life.\"")],
    delayed: &[WITNESS.abilities[0], granted_static_ability(Layer::Ability, bears, give_the_listed_listener, "Bears have \"Whenever a spell or ability resolves, you gain 1 life.\"")],
    ..CardDef::BLANK
};

/// A listener a static ability gives from its own card's list (CR 613.1f), the static ability printed on a permanent or given to one
/// by an effect.
#[test]
fn a_listener_a_static_ability_lists_to_give_is_found() {
    for printed in [true, false] {
        let mut g = game();
        let bear = put(&mut g, &BEAR);
        if printed {
            put(&mut g, &GIVER);
        } else {
            let other = put(&mut g, &DOUBLER);
            let given = AbilityRef::delayed(g.cards.id_of(&GIVER), 1);
            cantrip_api::Game::add_effect(&mut cx(&mut g), other, other, EffectKind::AddAbility(given), Duration::Indefinite);
        }
        assert_eq!(g.chars(bear).ability_count(), 1, "printed: {printed}");
        let saga = saga_at(&mut g, &SHORT_SAGA, 0);
        reach(&mut g, saga, 1);
        resolve_all(&mut g);
        assert_eq!(life(&g, YOU), 21, "printed: {printed}");
    }
}

/// The Masamune leaving at once with the creature it equips: the creature had the rule as it died (CR 603.10a), so its dies
/// ability triggers an additional time (CR 603.2d). The table holds no card whose static abilities function in a graveyard, where
/// the Equipment would be found again: it may as well have gone to a library.
#[test]
fn a_given_additional_trigger_counts_as_its_giver_leaves_with_the_creature() {
    for both in [false, true] {
        let named = |name: &str| cantrip_cards::all().into_iter().find(|c| c.name == name).expect("the card");
        let (gnome, masamune) = (named("Market Gnome"), named("The Masamune"));
        let mut g = game_of(Box::leak(Box::new(CardTable::new(CARDS.into_iter().chain([gnome, masamune])))));
        let gnome = put(&mut g, gnome);
        let masamune = put(&mut g, masamune);
        let mut cx = cx(&mut g);
        assert!(cantrip_api::Game::attach(&mut cx, masamune, gnome));
        cantrip_api::Game::destroy_all(&mut cx, &[gnome, masamune][..if both { 2 } else { 1 }]);
        to_priority(&mut g);
        assert_eq!(g.state.obj(masamune).became.is_some(), both);
        assert_eq!(sources_on_stack(&g), [gnome, gnome], "both: {both}");
    }
}

/// The permanents are looked at for a given rule only where one could have been given as the creatures died, whatever the
/// card table holds: with no Equipment that gives one, creatures dying at once with creatures whose dies abilities look back
/// look at none, and The Masamune on the battlefield brings the look back.
#[test]
fn a_look_for_given_rules_is_made_only_where_one_could_have_been_given() {
    let named = |name: &str| cantrip_cards::all().into_iter().find(|c| c.name == name).expect("the card");
    for equipment in [false, true] {
        let mut g = game_of(Box::leak(Box::new(CardTable::new(CARDS.into_iter().chain([named("Market Gnome"), named("The Masamune")])))));
        assert!(g.cards.any_granted_additional_triggers);
        let dying = [named("Market Gnome"), &BEAR, named("Market Gnome"), &BEAR].map(|c| put(&mut g, c));
        if equipment {
            put(&mut g, named("The Masamune"));
        }
        let before = crate::settle::GIVEN_RULE_LOOKS.get();
        cantrip_api::Game::destroy_all(&mut cx(&mut g), &dying);
        to_priority(&mut g);
        assert_eq!(g.state.stack.len(), 2, "each Gnome's own, once");
        assert_eq!(crate::settle::GIVEN_RULE_LOOKS.get() - before > 0, equipment, "equipment: {equipment}");
    }
}
