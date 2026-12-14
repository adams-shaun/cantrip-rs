//! A permanent about to enter is judged as it would exist on the battlefield (CR 614.12), over test cards: with what leaves
//! the battlefield in the same move gone (CR 101.4), its own static abilities among those that could take its abilities,
//! entering tapped as it will, again after a replacement changes how it enters, and with the replacements of its own read
//! off what it enters as.

use crate::ops::{self, Moving};
use crate::{Cx, Game, Setup};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

fn creature(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, c: &Chars) -> bool {
    c.is(CardType::Creature)
}

fn noncreature_artifact(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, c: &Chars) -> bool {
    c.is(CardType::Artifact) && !c.is(CardType::Creature)
}

fn tapped_artifact(q: &dyn LayerQuery, _: ObjectId, id: ObjectId, c: &Chars) -> bool {
    c.is(CardType::Artifact) && q.state().obj(id).tapped
}

fn your_artifact(q: &dyn LayerQuery, source: ObjectId, id: ObjectId, c: &Chars) -> bool {
    c.is(CardType::Artifact) && q.state().obj(id).controller == q.state().obj(source).controller
}

fn add_creature(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
    c.types = c.types.with(CardType::Creature);
}

fn two_counters(_: &mut dyn cantrip_api::Game, entering: &mut Entering) -> Result<(), Suspend> {
    entering.counters[CounterKind::PlusOne as usize] += 2;
    Ok(())
}

/// "Creatures you control can't have -1/-1 counters put on them."
fn no_minus_counters(q: &dyn Query, asker: &Asker, object: ObjectId, controller: PlayerId, kind: CounterKind) -> bool {
    kind == CounterKind::MinusOne && controller == asker.controller && q.chars(object).is(CardType::Creature)
}

static BAN: CardDef =
    CardDef { name: "Judged Ban", types: TypeSet::of(&[CardType::Enchantment]), counter_bans: &[no_minus_counters], ..CardDef::BLANK };
/// "Each noncreature artifact is an artifact creature."
static ANIMATOR: CardDef = CardDef {
    name: "Judged Animator",
    types: TypeSet::of(&[CardType::Artifact]),
    statics: &[static_ability(Layer::Type, noncreature_artifact, add_creature, "")],
    ..CardDef::BLANK
};
/// "Tapped artifacts are creatures."
static TAPPED_ANIMATOR: CardDef = CardDef {
    name: "Judged Tapped Animator",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::Type, tapped_artifact, add_creature, "")],
    ..CardDef::BLANK
};
/// "Artifacts you control are creatures."
static YOUR_ANIMATOR: CardDef = CardDef {
    name: "Judged Your Animator",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::Type, your_artifact, add_creature, "")],
    ..CardDef::BLANK
};
static RELIC: CardDef = CardDef { name: "Judged Relic", types: TypeSet::of(&[CardType::Artifact]), ..CardDef::BLANK };
/// A creature that enters with two +1/+1 counters, and whose own "creatures lose all abilities" takes that from it.
static HUMBLE: CardDef = CardDef {
    name: "Judged Humble",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(0),
    toughness: Some(0),
    enters: Some(two_counters),
    statics: &[loses_all_abilities(creature, "")],
    ..CardDef::BLANK
};
static GROWN: CardDef = CardDef { name: "Judged Grown", statics: &[], ..HUMBLE };
/// The Aura face of a creature with bestow, which has its "enters with two +1/+1 counters" as well (CR 702.103b).
static BESTOWED: CardDef = CardDef {
    name: "Judged Bestowed",
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Aura]),
    power: None,
    toughness: None,
    ..GROWN
};
static BESTOWER: CardDef = CardDef { name: "Judged Bestower", bestow: Some(&BESTOWED), ..GROWN };

/// "This creature enters tapped", a replacement of its own that functions from every zone (CR 113.6b, 614.1d).
fn this_enters(_: &dyn Query, asker: &Asker, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::ZoneChange(z) if z.object == asker.source && z.to.is(ZoneKind::Battlefield))
}

fn enters_tapped(_: &dyn Query, _: &Asker, proposal: &mut Proposal) {
    if let Proposal::ZoneChange(z) = proposal {
        z.tapped = true;
    }
}

static SLEEPER: CardDef = CardDef {
    name: "Judged Sleeper",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    replacements: &[replacement(ReplacementKind::ZoneChange, this_enters, enters_tapped, "").own_everywhere()],
    ..CardDef::BLANK
};
static PLAIN: CardDef = CardDef { name: "Judged Plain", replacements: &[], ..SLEEPER };

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn game() -> (Game, &'static CardTable) {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([
        &BAN,
        &ANIMATOR,
        &TAPPED_ANIMATOR,
        &YOUR_ANIMATOR,
        &RELIC,
        &HUMBLE,
        &GROWN,
        &SLEEPER,
        &PLAIN,
        &BESTOWED,
        &BESTOWER,
    ])));
    (Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() }), table)
}

fn put(game: &mut Game, table: &CardTable, def: &'static CardDef, zone: Zone, controller: PlayerId) -> ObjectId {
    let id = game.state.push_obj(Obj::new(table.id_of(def), controller, zone));
    let timestamp = game.state.timestamp();
    game.state.update_obj(id, |o| o.timestamp = timestamp);
    game.state.zone_push(zone, id);
    game.state.see_statics();
    id
}

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

pub(crate) fn entering(id: ObjectId, controller: PlayerId, tapped: bool) -> Entering {
    Entering { tapped, ..Entering::new(id, controller) }
}

/// Goblin Welder's move (CR 101.4): the Animator is sacrificed as the Relic returns "with a -1/-1 counter", so the Relic is
/// judged with the Animator gone - no creature, which the Ban does not reach - and gets its counter. With the Animator
/// staying, it would be a creature there and gets none.
#[test]
fn a_permanent_leaving_in_the_same_move_is_gone_as_the_entering_one_is_judged() {
    for leaves in [true, false] {
        let (mut game, table) = game();
        put(&mut game, table, &BAN, Zone::BATTLEFIELD, P0);
        let animator = put(&mut game, table, &ANIMATOR, Zone::BATTLEFIELD, P0);
        let relic = put(&mut game, table, &RELIC, Zone::graveyard(P0), P0);
        let mut cx = cx(&mut game);
        let moves = if leaves { vec![Moving::to(animator, Zone::graveyard(P0))] } else { Vec::new() };
        let new = ops::put_onto_battlefield_along(&mut cx, moves, &[(relic, P0, false)], ZoneReason::Other, &[(CounterKind::MinusOne, 1)], None)
            .expect("nothing is asked");
        let new = *new.last().expect("the Relic entered");
        assert_eq!(cx.s().obj(new).counters(CounterKind::MinusOne), if leaves { 1 } else { 0 });
        assert!(cx.s().moving_together.borrow().is_empty());
    }
}

/// "If you would discard this card, put it onto the battlefield with a -1/-1 counter on it instead."
fn its_discard(_: &dyn Query, asker: &Asker, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::ZoneChange(z) if z.object == asker.source && z.reason == ZoneReason::Discard && z.to.is(ZoneKind::Graveyard))
}

fn onto_the_battlefield(_: &dyn Query, _: &Asker, proposal: &mut Proposal) {
    if let Proposal::ZoneChange(z) = proposal {
        z.to = Zone::BATTLEFIELD;
        z.counters[CounterKind::MinusOne as usize] += 1;
    }
}

static STUBBORN: CardDef = CardDef {
    name: "Judged Stubborn Relic",
    replacements: &[replacement(ReplacementKind::ZoneChange, its_discard, onto_the_battlefield, "").own_everywhere()],
    ..RELIC
};

/// A discarded card put onto the battlefield instead had no entry until a replacement gave it one, and the counter it enters with
/// is judged on the permanent it would be all the same (CR 614.12, 122.6): an artifact in the hand, a creature there under the
/// Animator, which the Ban keeps the counter off.
#[test]
fn a_card_put_there_in_place_of_its_discard_has_its_counters_judged_there() {
    for animated in [true, false] {
        let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&BAN, &ANIMATOR, &STUBBORN])));
        let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
        put(&mut game, table, &BAN, Zone::BATTLEFIELD, P0);
        if animated {
            put(&mut game, table, &ANIMATOR, Zone::BATTLEFIELD, P0);
        }
        let relic = put(&mut game, table, &STUBBORN, Zone::hand(P0), P0);
        let mut cx = cx(&mut game);
        let new = ops::move_together(&mut cx, &[Moving::to(relic, Zone::graveyard(P0))], ZoneReason::Discard)[0];
        assert!(cx.s().obj(new).zone.is(ZoneKind::Battlefield));
        assert_eq!(cx.chars(new).is(CardType::Creature), animated);
        assert_eq!(cx.s().obj(new).counters(CounterKind::MinusOne), i32::from(!animated));
    }
}

/// Its own "creatures lose all abilities" would take its "enters with two +1/+1 counters" there (CR 614.12), with nothing
/// else on the battlefield to say any ability could be lost.
#[test]
fn its_own_static_ability_can_take_its_enters_with_abilities() {
    let (mut game, table) = game();
    let humble = put(&mut game, table, &HUMBLE, Zone::hand(P0), P0);
    let grown = put(&mut game, table, &GROWN, Zone::hand(P0), P0);
    let mut cx = cx(&mut game);
    // Whether its own "enters with" is left to apply as it enters (`Entering::own`).
    let mut judged = |id| {
        let mut e = entering(id, P0, false);
        ops::prepare_entry(&mut cx, &mut e).expect("nothing is asked");
        e.own.is_some()
    };
    assert!(judged(grown));
    assert!(!judged(humble));
}

/// It is judged tapped if it enters tapped: "tapped artifacts are creatures" makes it a creature there.
#[test]
fn it_is_judged_tapped_as_it_enters_tapped() {
    let (mut game, table) = game();
    put(&mut game, table, &TAPPED_ANIMATOR, Zone::BATTLEFIELD, P0);
    let relic = put(&mut game, table, &RELIC, Zone::hand(P0), P0);
    let mut cx = cx(&mut game);
    assert!(ops::as_it_would_exist(&mut cx, &entering(relic, P0, true)).chars.is(CardType::Creature));
    assert!(!ops::as_it_would_exist(&mut cx, &entering(relic, P0, false)).chars.is(CardType::Creature));
}

/// A replacement that has it enter under another player's control has the rest judge it under that player: P1's "artifacts
/// you control are creatures" makes it a creature only then. One that sends it elsewhere leaves no permanent to judge.
#[test]
fn it_is_judged_again_after_a_replacement_changes_how_it_enters() {
    let (mut game, table) = game();
    put(&mut game, table, &YOUR_ANIMATOR, Zone::BATTLEFIELD, P1);
    let relic = put(&mut game, table, &RELIC, Zone::hand(P0), P0);
    let mut cx = cx(&mut game);
    let would = ops::as_it_would_exist(&mut cx, &entering(relic, P0, false));
    assert!(!would.chars.is(CardType::Creature));
    cx.entering = Some(would);
    let change = |controller, to| ZoneChange {
        put_by: None,
        object: relic,
        from: Zone::hand(P0),
        to,
        reason: ZoneReason::Other,
        controller,
        tapped: false,
        attacking: false,
        counters: [0; CounterKind::COUNT],
        counters_by: controller,
        reveal: false,
        shuffle: false,
        is_card: true,
        madness: false,
        pays_characteristic: false,
        exiled_with: None,
        sent_by: ObjectId::NONE,
        flashback: false,
        exile_instead: ExileInsteads::NONE,
        bottom: false,
        countered_to: None,
        adventure: false,
        commander_components: [ObjectId::NONE; 8],
        omen: false,
        rebound: false,
        on_adventure: false,
        rebounding: false,
        plotted: false,
        destroy: false,
        regenerated: false,
            regeneration_shield: false,
        shielded: false,
        replaced: false,
    };
    ops::rejudge_entering(&mut cx, &change(P1, Zone::BATTLEFIELD));
    assert!(cx.entering.is_some_and(|w| w.chars.is(CardType::Creature) && w.entering.controller == P1));
    assert!(cx.chars(relic).is(CardType::Creature));
    ops::rejudge_entering(&mut cx, &change(P1, Zone::exile(P0)));
    assert!(cx.entering.is_none());
    assert!(!cx.chars(relic).is(CardType::Creature));
}

/// A card entering as a copy of the Sleeper has the Sleeper's "this enters tapped", read off what it enters as (CR 614.12,
/// 707.9a), not off the card it is where it is.
#[test]
fn its_own_replacements_are_read_off_what_it_enters_as() {
    let (mut game, table) = game();
    let plain = put(&mut game, table, &PLAIN, Zone::hand(P0), P0);
    let mut cx = cx(&mut game);
    let mut e = entering(plain, P0, false);
    e.copy = Some(Copiable::of(table.id_of(&SLEEPER)));
    let moves = [Moving { entering: Some(e), ..Moving::to(plain, Zone::BATTLEFIELD) }];
    let new = ops::move_together(&mut cx, &moves, ZoneReason::Other)[0];
    assert_eq!(cx.chars(new).name, "Judged Sleeper");
    assert!(cx.s().obj(new).tapped);
}

/// "If a permanent would enter the battlefield under an opponent's control, it enters under your control instead."
fn under_an_opponent(_: &dyn Query, asker: &Asker, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::ZoneChange(z) if z.to.is(ZoneKind::Battlefield) && z.controller != asker.controller)
}

fn under_you(_: &dyn Query, asker: &Asker, proposal: &mut Proposal) {
    if let Proposal::ZoneChange(z) = proposal {
        z.controller = asker.controller;
    }
}

static USURPER: CardDef = CardDef {
    name: "Judged Usurper",
    types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::ZoneChange, under_an_opponent, under_you, "")],
    ..CardDef::BLANK
};

/// "Permanents enter tapped."
fn entering_permanent(_: &dyn Query, _: &Asker, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::ZoneChange(z) if z.to.is(ZoneKind::Battlefield))
}

static FROST: CardDef = CardDef {
    name: "Judged Frost",
    types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::ZoneChange, entering_permanent, enters_tapped, "")],
    ..CardDef::BLANK
};

fn game_with_more() -> (Game, &'static CardTable) {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([
        &BAN,
        &YOUR_ANIMATOR,
        &TAPPED_ANIMATOR,
        &RELIC,
        &USURPER,
        &FROST,
    ])));
    (Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() }), table)
}

/// P1's Usurper has P0's Relic enter under P1's control (CR 614.1c), and it does: the counters it enters with are then
/// judged under P1 (CR 614.12, 122.6), where P1's "artifacts you control are creatures" makes it a creature that P1's Ban
/// keeps the -1/-1 counter off.
#[test]
fn a_replacement_that_changes_who_it_enters_under_is_applied_and_judged() {
    let (mut game, table) = game_with_more();
    put(&mut game, table, &USURPER, Zone::BATTLEFIELD, P1);
    put(&mut game, table, &YOUR_ANIMATOR, Zone::BATTLEFIELD, P1);
    put(&mut game, table, &BAN, Zone::BATTLEFIELD, P1);
    let relic = put(&mut game, table, &RELIC, Zone::hand(P0), P0);
    let mut cx = cx(&mut game);
    let new = ops::put_onto_battlefield_with(&mut cx, &[(relic, P0, false)], ZoneReason::Other, &[(CounterKind::MinusOne, 1)])
        .expect("nothing is asked")[0];
    assert_eq!(cx.s().obj(new).controller, P1);
    assert!(cx.chars(new).is(CardType::Creature));
    assert_eq!(cx.s().obj(new).counters(CounterKind::MinusOne), 0);
}

/// The Frost has the Relic enter tapped; its counters are judged on it tapped, a creature under "tapped artifacts are
/// creatures", which the Ban keeps the -1/-1 counter off.
#[test]
fn its_counters_are_judged_as_the_replacements_left_it_entering() {
    let (mut game, table) = game_with_more();
    put(&mut game, table, &FROST, Zone::BATTLEFIELD, P0);
    put(&mut game, table, &TAPPED_ANIMATOR, Zone::BATTLEFIELD, P0);
    put(&mut game, table, &BAN, Zone::BATTLEFIELD, P0);
    let relic = put(&mut game, table, &RELIC, Zone::hand(P0), P0);
    let mut cx = cx(&mut game);
    let new = ops::put_onto_battlefield_with(&mut cx, &[(relic, P0, false)], ZoneReason::Other, &[(CounterKind::MinusOne, 1)])
        .expect("nothing is asked")[0];
    assert!(cx.s().obj(new).tapped);
    assert_eq!(cx.s().obj(new).counters(CounterKind::MinusOne), 0);
}

static LEFT_DOOR: CardDef = CardDef {
    name: "Judged Left Door",
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Room]),
    ..CardDef::BLANK
};
static RIGHT_DOOR: CardDef = CardDef { name: "Judged Right Door", ..LEFT_DOOR };
static ROOM: CardDef = CardDef { name: "Judged Left Door // Judged Right Door", split: Some((&LEFT_DOOR, &RIGHT_DOOR)), ..LEFT_DOOR };

fn protected_by_its_owner(q: &dyn LayerQuery, _: ObjectId, id: ObjectId, c: &Chars) -> bool {
    let o = q.state().obj(id);
    c.is(CardType::Artifact) && o.marks.protector == Some(o.owner)
}

/// "Artifacts their owners protect are creatures": what reads a battle's protector, here on an artifact.
static GUARD: CardDef = CardDef {
    name: "Judged Guard",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::Type, protected_by_its_owner, add_creature, "")],
    ..CardDef::BLANK
};

/// The trial object is a Room spell cast for its left door and resolving, entering with that door unlocked (CR 709.5d), so it has that
/// door's name alone; and one entering with a protector has it (CR 310.9a).
#[test]
fn it_is_judged_with_its_cast_door_and_its_protector() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&LEFT_DOOR, &RIGHT_DOOR, &ROOM, &GUARD, &RELIC])));
    let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
    let room = put(&mut game, table, &ROOM, Zone::STACK, P0);
    game.state.update_obj(room, |o| o.cast_way = WAY_SPLIT_LEFT);
    game.state.stack_push(crate::actions::stack_item(StackKind::Spell, room, AbilityRef::spell(table.id_of(&ROOM)), P0, &[]));
    let serial = game.state.stack.last().expect("the Room spell").serial;
    game.state.frame_push(cantrip_state::Frame::new(cantrip_state::FrameKind::Resolve { serial }));
    put(&mut game, table, &GUARD, Zone::BATTLEFIELD, P0);
    let relic = put(&mut game, table, &RELIC, Zone::hand(P0), P0);
    let mut cx = cx(&mut game);
    assert_eq!(ops::as_it_would_exist(&mut cx, &entering(room, P0, false)).chars.name, "Judged Left Door");
    let mut protected = entering(relic, P0, false);
    protected.protector = Some(P0);
    assert!(ops::as_it_would_exist(&mut cx, &protected).chars.is(CardType::Creature));
    assert!(!ops::as_it_would_exist(&mut cx, &entering(relic, P0, false)).chars.is(CardType::Creature));
}

/// A bestowed Aura enters as its card's Aura face (CR 702.103b): its "enters with two +1/+1 counters" is the Aura face's, applied
/// once - never its creature face's as well. One an effect puts onto the battlefield is a new object, and its creature face (CR
/// 400.7).
#[test]
fn a_bestowed_aura_applies_its_enters_with_once() {
    let (mut game, table) = game();
    let bestower = put(&mut game, table, &BESTOWER, Zone::STACK, P0);
    game.state.update_obj(bestower, |o| o.bestowed = true);
    let aura = table.id_of(&BESTOWED);
    game.state.stack_push(crate::actions::stack_item(StackKind::Spell, bestower, AbilityRef::spell(aura), P0, &[]));
    let mut e = entering(bestower, P0, false);
    ops::prepare_entry(&mut cx(&mut game), &mut e).expect("nothing is asked");
    assert_eq!(e.own, Some(table.id_of(&BESTOWER)), "no resolution of its own puts it there: the creature face's alone");
    assert!(ops::may_differ_there(&cx(&mut game), &e), "it is no Aura there, as it is on the stack");
    assert!(ops::as_it_would_exist(&mut cx(&mut game), &e).chars.is(CardType::Creature));

    let serial = game.state.stack.last().expect("the spell").serial;
    game.state.frame_push(Frame::new(FrameKind::Resolve { serial }));
    let mut cx = cx(&mut game);
    let mut e = entering(bestower, P0, false);
    ops::prepare_entry(&mut cx, &mut e).expect("nothing is asked");
    assert_eq!(e.own, Some(aura), "the Aura face's alone");
    assert!(ops::as_it_would_exist(&mut cx, &e).chars.has_subtype(Subtype::Aura));
    ops::apply_own_entering(&mut cx, &mut e, P0, false);
    assert_eq!(e.counters[CounterKind::PlusOne as usize], 2);
}

/// "Each creature you control enters with an additional +1/+1 counter on it for each 1 of its mana value" - a test stand-in
/// for what Thunderous Velocipede reads.
fn your_creature_enters(q: &dyn Query, asker: &Asker, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::ZoneChange(z)
        if z.to.is(ZoneKind::Battlefield) && z.object != asker.source && z.controller == asker.controller && q.chars(z.object).is(CardType::Creature))
}

fn counters_for_its_mana_value(q: &dyn Query, _: &Asker, proposal: &mut Proposal) {
    if let Proposal::ZoneChange(z) = proposal {
        z.counters[CounterKind::PlusOne as usize] += q.mana_value(z.object) as i32;
    }
}

static GROWER: CardDef = CardDef {
    name: "Judged Grower",
    types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::ZoneChange, your_creature_enters, counters_for_its_mana_value, "")],
    ..CardDef::BLANK
};
/// {X}{1}: mana value 1 + X on the stack, 1 on the battlefield.
static X_CREATURE: CardDef = CardDef {
    name: "Judged X Creature",
    types: TypeSet::of(&[CardType::Creature]),
    cost: ManaCost { generic: 1, x: 1, ..ManaCost::ZERO },
    power: Some(0),
    toughness: Some(0),
    ..CardDef::BLANK
};

/// "Creatures enter tapped."
fn a_creature_enters(q: &dyn Query, _: &Asker, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::ZoneChange(z) if z.to.is(ZoneKind::Battlefield) && q.chars(z.object).is(CardType::Creature))
}

static CHILL: CardDef = CardDef {
    name: "Judged Chill",
    types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::ZoneChange, a_creature_enters, enters_tapped, "")],
    ..CardDef::BLANK
};

/// A permanent spell put onto the battlefield as it resolves, with `effect` on it from a resolved spell or ability, while
/// it is on the stack (or, with `from` elsewhere, a card with the effect on it there): the permanent it became.
fn enter_changed(table: &'static CardTable, others: &[&'static CardDef], def: &'static CardDef, from: Zone, effect: EffectKind) -> (Game, ObjectId) {
    enter_changed_as(table, others, def, from, effect, from == Zone::STACK)
}

/// `enter_changed`, the spell on the stack put onto the battlefield as it resolves (`resolving`: its own resolution under
/// way, CR 608.3) or by another effect, as Desertion's "if that spell is an artifact or creature spell, put it onto the
/// battlefield under your control instead of into its owner's graveyard" does (CR 400.7).
fn enter_changed_as(table: &'static CardTable, others: &[&'static CardDef], def: &'static CardDef, from: Zone, effect: EffectKind, resolving: bool) -> (Game, ObjectId) {
    let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
    for &other in others {
        put(&mut game, table, other, Zone::BATTLEFIELD, P0);
    }
    let spell = put(&mut game, table, def, from, P0);
    if from == Zone::STACK {
        game.state.stack_push(crate::actions::stack_item(StackKind::Spell, spell, AbilityRef::spell(table.id_of(def)), P0, &[]));
        if resolving {
            let serial = game.state.stack.last().expect("the spell").serial;
            game.state.frame_push(cantrip_state::Frame::new(cantrip_state::FrameKind::Resolve { serial }));
        }
    }
    let mut cx = cx(&mut game);
    cantrip_api::Game::add_effect(&mut cx, spell, spell, effect, Duration::EndOfTurn);
    let reason = if resolving { ZoneReason::Resolve } else { ZoneReason::Other };
    // Its own entering replacements noted, as a resolving spell's are (`resolve`).
    let mut e = entering(spell, P0, false);
    ops::prepare_entry(&mut cx, &mut e).expect("nothing is asked");
    let moves = [Moving { entering: Some(e), ..Moving::to(spell, Zone::BATTLEFIELD) }];
    let new = ops::move_together(&mut cx, &moves, reason)[0];
    assert!(game.state.obj(new).zone.is(ZoneKind::Battlefield));
    (game, new)
}

/// What a resolved spell or ability did to a permanent spell goes on applying to the permanent it becomes (CR 400.7a), and
/// is among the "continuous effects that already exist and would apply to the permanent" it is judged with as it enters
/// (CR 614.12). A creature spell that lost all its abilities on the stack has none of its own "enters with two +1/+1
/// counters" (CR 613.1f). An artifact spell that became a creature on the stack is a creature to "creatures enter tapped";
/// the same effect on a card in a hand, which it does not carry from there (CR 400.7), makes nothing of the artifact. (Riot
/// a creature spell gained, which asks its question as it enters: `entry_order_tests`.)
#[test]
fn a_permanent_spell_is_judged_as_it_enters_with_what_resolved_effects_made_of_it_on_the_stack() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&CHILL, &RELIC, &GROWN])));
    let (game, new) = enter_changed(table, &[], &GROWN, Zone::STACK, EffectKind::LoseAllAbilities);
    assert_eq!(game.state.obj(new).counters(CounterKind::PlusOne), 0, "it lost its \"enters with\" as a spell");
    let (game, new) = enter_changed(table, &[], &GROWN, Zone::STACK, EffectKind::Pump(0, 0));
    assert_eq!(game.state.obj(new).counters(CounterKind::PlusOne), 2, "an effect that takes nothing leaves it its own");

    let creature = EffectKind::AddTypes(TypeSet::of(&[CardType::Creature]));
    let (game, new) = enter_changed(table, &[&CHILL], &RELIC, Zone::STACK, creature);
    assert!(game.state.obj(new).tapped, "it became a creature as a spell, and enters as one");
    let (game, new) = enter_changed(table, &[&CHILL], &RELIC, Zone::hand(P0), creature);
    assert!(!game.state.obj(new).tapped, "an effect on a card in a hand is not carried");
}

/// A copy of a `def` spell on the stack, with `effect` on the copy from a resolved spell or ability (none with `None`),
/// resolved as the token it becomes (CR 608.3f, 707.10f): the token, and whether that effect is on it, once.
fn copy_enters_changed(table: &'static CardTable, others: &[&'static CardDef], def: &'static CardDef, effect: Option<EffectKind>) -> (Game, ObjectId) {
    let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
    for &other in others {
        put(&mut game, table, other, Zone::BATTLEFIELD, P0);
    }
    let spell = put(&mut game, table, def, Zone::STACK, P0);
    game.state.stack_push(crate::actions::stack_item(StackKind::Spell, spell, AbilityRef { card: table.id_of(def), index: 0 }, P0, &[]));
    game.state.update_turn(|t| {
        t.active = P0;
        t.priority = P0;
        t.set_step(Step::PrecombatMain);
    });
    let mut cx = cx(&mut game);
    let copy = ops::copy_spell(&mut cx, spell, P0, false).ok().flatten().expect("the spell is copied");
    if let Some(effect) = effect {
        cantrip_api::Game::add_effect(&mut cx, copy, copy, effect, Duration::EndOfTurn);
    }
    let at = cx.s().stack.iter().position(|i| i.object == copy).expect("the copy is on the stack");
    let item = cx.s().stack[at];
    ops::resolve_copy_as_token(&mut cx, &item, at).expect("nothing is asked");
    let token = cx.s().obj(copy).became.expect("the copy became a token");
    assert!(game.state.obj(token).token && game.state.obj(token).zone.is(ZoneKind::Battlefield));
    if let Some(effect) = effect {
        assert_eq!(game.state.effects.iter().filter(|e| e.affected == token && e.kind == effect).count(), 1, "carried once");
        assert!(!game.state.effects.iter().any(|e| e.affected == copy && e.kind == effect), "and no longer the copy's");
    }
    (game, token)
}

/// The token a copy of a permanent spell becomes is "the permanent that spell becomes" (CR 608.3f, 400.7a): it is judged as it
/// enters with what resolved effects made of the copy on the stack (CR 614.12), as a card's spell is. A copy that lost all
/// its abilities on the stack has none of its own "enters with two +1/+1 counters"; a copy of an artifact spell that became a
/// creature on the stack is a creature to "creatures enter tapped". A copy nothing changed is what its spell is.
#[test]
fn the_token_a_copy_of_a_permanent_spell_becomes_is_judged_with_what_resolved_effects_made_of_the_copy() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&CHILL, &RELIC, &GROWN])));
    let (game, token) = copy_enters_changed(table, &[], &GROWN, Some(EffectKind::LoseAllAbilities));
    assert_eq!(game.state.obj(token).counters(CounterKind::PlusOne), 0, "the copy lost its \"enters with\" as a spell");
    let (game, token) = copy_enters_changed(table, &[], &GROWN, None);
    assert_eq!(game.state.obj(token).counters(CounterKind::PlusOne), 2, "a copy nothing changed has its own");

    let creature = EffectKind::AddTypes(TypeSet::of(&[CardType::Creature]));
    let (game, token) = copy_enters_changed(table, &[&CHILL], &RELIC, Some(creature));
    assert!(game.state.obj(token).tapped, "the copy became a creature as a spell, and its token enters as one");
    let (game, token) = copy_enters_changed(table, &[&CHILL], &RELIC, None);
    assert!(!game.state.obj(token).tapped, "an artifact copy is no creature");
}

thread_local! {
    /// The words the Word Reader read of itself as it entered (`Query::words_as_enters`).
    static READ_WORDS: std::cell::Cell<Option<Words>> = const { std::cell::Cell::new(None) };
}

/// "As this creature enters, ..." reading its own text as it would enter (CR 614.12, 612): what an entry caption reads
/// (`choose::option_as_enters`).
fn read_words(g: &mut dyn cantrip_api::Game, entering: &mut Entering) -> Result<(), Suspend> {
    let words = g.words_as_enters(entering);
    READ_WORDS.with(|w| w.set(Some(words)));
    Ok(())
}

static WORD_READER: CardDef = CardDef {
    name: "Judged Word Reader",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    text: "As this creature enters, it reads its words.",
    enters: Some(read_words),
    ..CardDef::BLANK
};

/// The words a permanent reads of itself as it enters are those it would have there (CR 614.12): a text change made to it as
/// a permanent spell carries to the permanent it becomes (CR 400.7a) - a card's spell's, and the copy's whose token it is
/// (CR 608.3f) - and one made to a card in a hand does not (CR 400.7).
#[test]
fn the_words_an_entering_permanent_reads_are_those_its_spell_carries() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&WORD_READER])));
    let change = EffectKind::ChangeText { from: Word::Subtype(Subtype::Forest), to: Word::Subtype(Subtype::Island) };
    let changed = Words::NONE.changed(Word::Subtype(Subtype::Forest), Word::Subtype(Subtype::Island));
    let read = || READ_WORDS.with(|w| w.take()).expect("it read its words as it entered");
    copy_enters_changed(table, &[], &WORD_READER, Some(change));
    assert!(read() == changed, "the copy's text change, as its token enters");
    copy_enters_changed(table, &[], &WORD_READER, None);
    assert!(read() == Words::NONE, "a copy nothing changed");
    enter_changed(table, &[], &WORD_READER, Zone::STACK, change);
    assert!(read() == changed, "the card's spell's text change");
    enter_changed(table, &[], &WORD_READER, Zone::hand(P0), change);
    assert!(read() == Words::NONE, "not a change made to a card in a hand");
}

/// A spell another effect puts onto the battlefield from the stack (Desertion's) is a new object (CR 400.7), not the permanent
/// it becomes as it resolves (CR 400.7a, 608.3): judged and arriving with none of what resolved effects did to it on the
/// stack. One that lost all its abilities there keeps its own "enters with two +1/+1 counters"; one made a creature is no
/// creature to "creatures enter tapped"; one whose text was changed reads its printed words. Each as it resolving is not.
#[test]
fn a_spell_an_effect_puts_onto_the_battlefield_is_judged_and_arrives_as_its_card() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&CHILL, &RELIC, &GROWN, &WORD_READER])));
    for resolving in [false, true] {
        let (game, new) = enter_changed_as(table, &[], &GROWN, Zone::STACK, EffectKind::LoseAllAbilities, resolving);
        assert_eq!(game.state.obj(new).counters(CounterKind::PlusOne), if resolving { 0 } else { 2 }, "resolving: {resolving}");
        let creature = EffectKind::AddTypes(TypeSet::of(&[CardType::Creature]));
        let (mut game, new) = enter_changed_as(table, &[&CHILL], &RELIC, Zone::STACK, creature, resolving);
        assert_eq!(game.state.obj(new).tapped, resolving, "resolving: {resolving}");
        assert_eq!(cx(&mut game).chars(new).is(CardType::Creature), resolving, "carried only as it resolves: {resolving}");
        let change = EffectKind::ChangeText { from: Word::Subtype(Subtype::Forest), to: Word::Subtype(Subtype::Island) };
        enter_changed_as(table, &[], &WORD_READER, Zone::STACK, change, resolving);
        let read = READ_WORDS.with(|w| w.take()).expect("it read its words as it entered");
        assert!(read == if resolving { Words::NONE.changed(Word::Subtype(Subtype::Forest), Word::Subtype(Subtype::Island)) } else { Words::NONE }, "resolving: {resolving}");
    }
}

/// A permanent spell cast with X = 3 is judged as it enters with the mana value it would have on the battlefield, where X is
/// 0 (CR 614.12, 202.3e): 1, not the 4 it has on the stack - with nothing else about it that would differ there, and with a
/// static ability on the battlefield that has it worked out as it would exist.
#[test]
fn an_x_spell_entering_has_the_mana_value_it_would_have_on_the_battlefield() {
    for with_static in [false, true] {
        let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&GROWER, &X_CREATURE, &ANIMATOR])));
        let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
        put(&mut game, table, &GROWER, Zone::BATTLEFIELD, P0);
        if with_static {
            put(&mut game, table, &ANIMATOR, Zone::BATTLEFIELD, P0);
        }
        let spell = put(&mut game, table, &X_CREATURE, Zone::STACK, P0);
        game.state.update_obj(spell, |o| o.x = 3);
        let mut cx = cx(&mut game);
        assert_eq!(cx.mana_value(spell), 4, "on the stack");
        let moves = [Moving { entering: Some(entering(spell, P0, false)), ..Moving::to(spell, Zone::BATTLEFIELD) }];
        let new = ops::move_together(&mut cx, &moves, ZoneReason::Resolve)[0];
        assert_eq!(cx.s().obj(new).counters(CounterKind::PlusOne), 1, "with a static ability there: {with_static}");
    }
}

/// Red mana symbols among the mana costs of the permanents `player` controls (CR 700.5), as devotion counts them: not the
/// mana cost of a permanent being judged as it would exist on the battlefield as it enters (`GameState::judged_entering`).
fn red_devotion(q: &dyn LayerQuery, player: PlayerId) -> u32 {
    let s = q.state();
    s.battlefield()
        .iter()
        .filter(|&&id| q.controller(id) == player && s.judged_entering.get() != Some(id))
        .map(|&id| mana_cost_of(&|c| q.cards().get(c), s.obj(id), &q.chars(id)).symbols_of(Color::Red))
        .sum()
}

fn below_two_red(q: &dyn LayerQuery, source: ObjectId, affected: ObjectId, _: &Chars) -> bool {
    source == affected && red_devotion(q, q.controller(source)) < 2
}

fn not_a_creature(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
    c.types = TypeSet(c.types.0 & !(1 << CardType::Creature as u8));
    c.power = None;
    c.toughness = None;
}

/// "As long as your devotion to red is less than two, this isn't a creature."
static GOD: CardDef = CardDef {
    name: "Judged God",
    cost: mana("{R}"),
    types: TypeSet::of(&[CardType::Enchantment, CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    statics: &[static_ability(Layer::Type, below_two_red, not_a_creature, "")],
    ..CardDef::BLANK
};
static RED: CardDef = CardDef { name: "Judged Red", cost: mana("{R}"), types: TypeSet::of(&[CardType::Enchantment]), ..CardDef::BLANK };

/// "Creatures your opponents control enter tapped."
fn opponents_creature(q: &dyn Query, asker: &Asker, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::ZoneChange(z) if z.to.is(ZoneKind::Battlefield) && z.controller != asker.controller && q.chars(z.object).is(CardType::Creature))
}

static CONSULS: CardDef = CardDef {
    name: "Judged Consuls",
    types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::ZoneChange, opponents_creature, enters_tapped, "")],
    ..CardDef::BLANK
};

/// A God entering is judged as it would exist on the battlefield (CR 614.12) with its controller's devotion counted from
/// the permanents already there: its own mana symbols are not (CR 700.5; the Theros Gods' ruling of 2020-01-24, "Because
/// replacement effects are considered before the God is on the battlefield, the mana symbols in its mana cost won't be
/// counted"). With one red symbol beside it, it is no creature as it enters - the opponent's "creatures enter tapped" does
/// not tap it - and a creature once there, where its own symbol counts. With two beside it, it is a creature as it enters
/// and enters tapped. The judgment names it only while it lasts.
#[test]
fn a_permanent_judged_as_it_enters_does_not_count_its_own_mana_symbols_toward_devotion() {
    for others in [1, 2] {
        let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&GOD, &RED, &CONSULS])));
        let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
        put(&mut game, table, &CONSULS, Zone::BATTLEFIELD, P1);
        for _ in 0..others {
            put(&mut game, table, &RED, Zone::BATTLEFIELD, P0);
        }
        let god = put(&mut game, table, &GOD, Zone::hand(P0), P0);
        let mut cx = cx(&mut game);
        assert_eq!(ops::as_it_would_exist(&mut cx, &entering(god, P0, false)).chars.is(CardType::Creature), others == 2, "{others} beside it");
        assert_eq!(cx.s().judged_entering.get(), None, "only while it is judged");
        let moves = [Moving { entering: Some(entering(god, P0, false)), ..Moving::to(god, Zone::BATTLEFIELD) }];
        let new = ops::move_together(&mut cx, &moves, ZoneReason::Other)[0];
        assert_eq!(cx.s().obj(new).tapped, others == 2, "{others} beside it");
        assert!(cx.chars(new).is(CardType::Creature), "its own symbol counts once it is there");
        assert_eq!(cx.s().judged_entering.get(), None);
    }
}
