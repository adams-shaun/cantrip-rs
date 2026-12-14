//! A permanent's own say over which spells and abilities can target it (`TargetingRuleKind::Forbid`), told exactly which
//! spell or ability is targeting (`Asker::targeting`) and naming them from other cards' files (`Targeter`): "This creature
//! can't be the target of spells that can target only Walls or of abilities that can target only Walls" (Wall of Shadows),
//! its list of those spells and abilities written out. Judged as the targets are chosen - a spell cast, an ability activated
//! or triggered - as they are changed or chosen anew for a copy (CR 115.7, 707.10c), and again as the spell or ability
//! resolves (CR 608.2b), its source gone or not (CR 113.7a); an ability is the same ability given to another object (CR
//! 613.1f); and the rule is the permanent's while it has its abilities (CR 613.1f), a copy of it included (CR 707.2).

use crate::actions::stack_item;
use crate::{Cx, Game, Setup, ops};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);

fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

fn creature(q: &dyn Query, _: &Asker, t: Target) -> bool {
    t.object().is_some_and(|id| q.is_on_battlefield(id) && q.chars(id).is(CardType::Creature))
}

fn wall(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature(q, asker, t) && t.object().is_some_and(|id| q.chars(id).subtypes.has(Subtype::Wall))
}

static LAND: CardDef = CardDef { name: "Targeter Land", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

static BEAR: CardDef = CardDef { name: "Targeter Bear", types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2), ..CardDef::BLANK };

static WALL: CardDef = CardDef {
    name: "Targeter Wall",
    types: TypeSet::of(&[CardType::Creature]),
    subtypes: SubtypeSet::of(&[Subtype::Wall]),
    power: Some(0),
    toughness: Some(4),
    ..CardDef::BLANK
};

/// "Destroy target Wall."
static TUNNEL: CardDef = CardDef { name: "Targeter Tunnel", types: TypeSet::of(&[CardType::Instant]), spell: spell(&[target(wall)], nothing), ..CardDef::BLANK };

/// "Deal 1 damage to target creature."
static BOLT: CardDef = CardDef { name: "Targeter Bolt", types: TypeSet::of(&[CardType::Instant]), spell: spell(&[target(creature)], nothing), ..CardDef::BLANK };

/// Two abilities, one of which targets only Walls.
static DEMOLISHER: CardDef = CardDef {
    name: "Targeter Demolisher",
    abilities: &[
        ability(Cost::NONE, nothing, "{0}: Tap target creature.").targets(&[target(creature)]),
        ability(Cost::NONE, nothing, "{0}: Destroy target Wall.").targets(&[target(wall)]),
    ],
    ..BEAR
};

/// An ability whose targets are chosen once it is on the stack, not with the action (several of them).
static SAPPER: CardDef = CardDef {
    name: "Targeter Sapper",
    abilities: &[ability(Cost::NONE, nothing, "{0}: Destroy up to two target Walls.").targets(&[up_to(2, wall)])],
    ..BEAR
};

fn this_enters(_: &dyn Query, asker: &Asker, event: &Event) -> Option<Fired> {
    match event {
        Event::ZoneChange { new, to, .. } if *new == asker.source && to.is(ZoneKind::Battlefield) => Fired::about(Target::Object(*new)),
        _ => None,
    }
}

/// "When this creature enters, destroy target Wall."
static MASON: CardDef = CardDef {
    name: "Targeter Mason",
    abilities: &[triggered(when_asked(EventMask::ZONE_CHANGE, this_enters), nothing, "When this creature enters, destroy target Wall.").targets(&[target(wall)])],
    delayed: &[triggered(when_asked(EventMask::ZONE_CHANGE, this_enters), nothing, "When you do, destroy target Wall.").targets(&[target(wall)])],
    ..BEAR
};

/// Abilities that divide among their targets (CR 601.2d), triggered and activated, whose targets are all Walls.
static PYRE: CardDef = CardDef {
    name: "Targeter Pyre",
    abilities: &[
        triggered(when_asked(EventMask::ZONE_CHANGE, this_enters), nothing, "When this creature enters, it deals 2 damage divided as you choose among one or two target Walls.")
            .targets(&[target(wall).between(1, 2)])
            .divide(Divide { total: 2, reads: None }),
        ability(Cost::NONE, nothing, "{0}: This creature deals 2 damage divided as you choose among one or two target Walls.")
            .targets(&[target(wall).between(1, 2)])
            .divide(Divide { total: 2, reads: None }),
    ],
    ..BEAR
};

static WALL_OR_LIFE: ModalDef = modes(&[mode(nothing, "Destroy target Wall.").targets(&[target(wall)]), mode(nothing, "You gain 1 life.")]);
static WALL_OR_WALL: ModalDef = modes(&[mode(nothing, "Destroy target Wall.").targets(&[target(wall)]), mode(nothing, "Tap target Wall.").targets(&[target(wall)])]);

/// Modal activated abilities (CR 700.2) whose only targets are Walls.
static QUARRY: CardDef = CardDef {
    name: "Targeter Quarry",
    abilities: &[
        modal_ability(Cost::NONE, &WALL_OR_LIFE, "{0}: Choose one — Destroy target Wall; or you gain 1 life."),
        modal_ability(Cost::NONE, &WALL_OR_WALL, "{0}: Choose one — Destroy target Wall; or tap target Wall."),
    ],
    ..BEAR
};

/// What "can target only Walls", written out as Wall of Shadows' file will: the card's spell, and each ability by its text.
static ONLY_WALLS: [Targeter; 9] = [
    Targeter::spell(&TUNNEL),
    Targeter::ability(&DEMOLISHER, "{0}: Destroy target Wall."),
    Targeter::ability(&SAPPER, "{0}: Destroy up to two target Walls."),
    Targeter::ability(&MASON, "When this creature enters, destroy target Wall."),
    Targeter::ability(&MASON, "When you do, destroy target Wall."),
    Targeter::ability(&PYRE, "When this creature enters, it deals 2 damage divided as you choose among one or two target Walls."),
    Targeter::ability(&PYRE, "{0}: This creature deals 2 damage divided as you choose among one or two target Walls."),
    Targeter::ability(&QUARRY, "{0}: Choose one — Destroy target Wall; or you gain 1 life."),
    Targeter::ability(&QUARRY, "{0}: Choose one — Destroy target Wall; or tap target Wall."),
];

fn only_walls(q: &dyn LayerQuery, _: ObjectId, asker: &Asker, _: &Chars) -> bool {
    Targeter::any(&ONLY_WALLS, q, asker)
}

fn itself(_: &dyn LayerQuery, source: ObjectId, subject: ObjectId) -> bool {
    source == subject
}

/// "This creature can't be the target of spells that can target only Walls or of abilities that can target only Walls."
static SHADOWS: CardDef = CardDef {
    name: "Targeter Shadows",
    targeting_rules: &[TargetingRule { kind: TargetingRuleKind::Forbid(only_walls), applies: itself }],
    ..WALL
};

fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&LAND, &BEAR, &WALL, &TUNNEL, &BOLT, &DEMOLISHER, &SAPPER, &MASON, &PYRE, &QUARRY, &SHADOWS])));
    let deck = || vec![table.id_of(&LAND); 20];
    let mut g = Game::new(table, &Setup { decks: vec![deck(), deck()], ..Default::default() });
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.update_turn(|t| {
        t.number = 2;
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    g.state.frame_push(Frame::new(FrameKind::Priority));
    g.state.update_player(YOU, |p| p.turn_began = 1);
    g
}

fn put(g: &mut Game, def: &'static CardDef, zone: Zone) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), YOU, zone));
    let timestamp = g.state.timestamp();
    g.state.update_obj(id, |o| o.timestamp = timestamp);
    g.state.zone_push(zone, id);
    g.state.see_statics();
    id
}

fn cx(g: &mut Game) -> Cx<'_> {
    Cx { g, frame: 0, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

fn effect(g: &mut Game, on: ObjectId, kind: EffectKind) {
    let timestamp = g.state.timestamp();
    g.state.effect_push(ContinuousEffect { source: on, controller: YOU, timestamp, affected: on, kind, duration: Duration::Indefinite, words: Words::NONE });
}

/// The targets the priority menu offers for `source`'s action of `kind` and `index`.
fn offered(g: &mut Game, source: ObjectId, kind: ActionKind, index: u8) -> Vec<Target> {
    g.run();
    let request = g.pending().cloned().expect("priority");
    let RequestKind::Priority { options } = &request.kind else { panic!("priority expected: {:?}", request.kind) };
    options
        .iter()
        .find(|o| o.source == Some(source) && o.kind == kind && o.index == index)
        .unwrap_or_else(|| panic!("the action is offered: {options:?}"))
        .target_candidates
        .clone()
}

/// A spell the rule names can't target the permanent as it is cast (CR 601.2c); another spell can; and a copy of the named
/// spell choosing new targets can't choose it (CR 707.10c), a copy of the other can.
#[test]
fn a_named_spell_cant_target_it_as_it_is_cast_or_copied() {
    let mut g = game();
    let shadows = put(&mut g, &SHADOWS, Zone::BATTLEFIELD);
    let wall = put(&mut g, &WALL, Zone::BATTLEFIELD);
    let tunnel = put(&mut g, &TUNNEL, Zone::hand(YOU));
    let bolt = put(&mut g, &BOLT, Zone::hand(YOU));
    let tunnels = offered(&mut g, tunnel, ActionKind::CastSpell, 0);
    assert!(tunnels.contains(&Target::Object(wall)) && !tunnels.contains(&Target::Object(shadows)), "{tunnels:?}");
    let bolts = offered(&mut g, bolt, ActionKind::CastSpell, 0);
    assert!(bolts.contains(&Target::Object(shadows)), "a spell the rule doesn't name may target it");

    for (def, may) in [(&TUNNEL, false), (&BOLT, true)] {
        let mut g = game();
        let shadows = put(&mut g, &SHADOWS, Zone::BATTLEFIELD);
        let wall = put(&mut g, &WALL, Zone::BATTLEFIELD);
        put(&mut g, &WALL, Zone::BATTLEFIELD);
        let spell = put(&mut g, def, Zone::STACK);
        g.state.stack_push(stack_item(StackKind::Spell, spell, AbilityRef { card: g.cards.id_of(def), index: u8::MAX }, YOU, &[Target::Object(wall)]));
        g.state.frame_push(Frame::new(FrameKind::Resolve { serial: 1 }));
        let at = g.state.agenda.len() - 1;
        let _ = ops::copy_spell(&mut Cx { frame: at, ..cx(&mut g) }, spell, YOU, true);
        let request = g.state.agenda[at].pending.as_ref().expect("the copy's new targets are asked");
        let RequestKind::ChooseTarget { candidates, .. } = &request.kind else { panic!("unexpected prompt {:?}", request.kind) };
        assert_eq!(candidates.contains(&Target::Object(shadows)), may, "{}: {candidates:?}", def.name);
    }
}

/// The spell is the face its card is on the stack as (CR 709.3, 716.3, 712.6): a spell that is the named card by its copiable
/// values is named, whatever card it was printed on; and a spell of the named card cast as another face is not.
#[test]
fn a_spell_is_the_face_it_is_cast_as() {
    let mut g = game();
    let shadows = put(&mut g, &SHADOWS, Zone::BATTLEFIELD);
    let bolt_as_tunnel = put(&mut g, &BOLT, Zone::STACK);
    g.state.update_obj(bolt_as_tunnel, |o| o.copy = Some(Copiable::of(g.cards.id_of(&TUNNEL))));
    let tunnel_as_bolt = put(&mut g, &TUNNEL, Zone::STACK);
    g.state.update_obj(tunnel_as_bolt, |o| o.copy = Some(Copiable::of(g.cards.id_of(&BOLT))));
    let can = |g: &Game, spell| crate::layers::can_target(g.cards, &g.state, &g.log, &Asker::spell(spell, YOU), Target::Object(shadows));
    assert!(!can(&g, bolt_as_tunnel));
    assert!(can(&g, tunnel_as_bolt));
}

/// Of a card's two abilities only the one the rule names can't target it: the activation is offered with the permanent
/// among the other's targets and not among the named one's.
#[test]
fn only_the_named_ability_of_a_card_cant_target_it() {
    let mut g = game();
    let shadows = put(&mut g, &SHADOWS, Zone::BATTLEFIELD);
    let wall = put(&mut g, &WALL, Zone::BATTLEFIELD);
    let demolisher = put(&mut g, &DEMOLISHER, Zone::BATTLEFIELD);
    let taps = offered(&mut g, demolisher, ActionKind::ActivateAbility, 0);
    assert!(taps.contains(&Target::Object(shadows)), "{taps:?}");
    let destroys = offered(&mut g, demolisher, ActionKind::ActivateAbility, 1);
    assert!(destroys.contains(&Target::Object(wall)) && !destroys.contains(&Target::Object(shadows)), "{destroys:?}");
}

/// An activated ability whose targets are chosen once it is on the stack (CR 601.2c by way of 602.2b) is the named ability
/// there too: the permanent is not among the candidates asked.
#[test]
fn a_named_ability_choosing_its_targets_on_the_stack_cant_choose_it() {
    let mut g = game();
    let shadows = put(&mut g, &SHADOWS, Zone::BATTLEFIELD);
    let wall = put(&mut g, &WALL, Zone::BATTLEFIELD);
    let sapper = put(&mut g, &SAPPER, Zone::BATTLEFIELD);
    g.run();
    let request = g.pending().cloned().expect("priority");
    let RequestKind::Priority { options } = &request.kind else { panic!("priority expected: {:?}", request.kind) };
    let option = options.iter().find(|o| o.source == Some(sapper) && o.kind == ActionKind::ActivateAbility).expect("offered").clone();
    g.answer(request.id, request.player, Answer::Act(Action::of(&option))).expect("activated");
    g.run();
    let request = g.pending().cloned().expect("its targets are asked");
    let RequestKind::ChooseTarget { candidates, .. } = &request.kind else { panic!("unexpected prompt {:?}", request.kind) };
    assert!(candidates.contains(&Target::Object(wall)) && !candidates.contains(&Target::Object(shadows)), "{candidates:?}");
}

/// The named ability given to another object is still that ability (CR 613.1f: Koh, the Face Stealer; Necrotic Ooze).
#[test]
fn the_named_ability_given_to_another_object_cant_target_it() {
    let mut g = game();
    let shadows = put(&mut g, &SHADOWS, Zone::BATTLEFIELD);
    let wall = put(&mut g, &WALL, Zone::BATTLEFIELD);
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let destroy = AbilityRef { card: g.cards.id_of(&DEMOLISHER), index: 1 };
    effect(&mut g, bear, EffectKind::AddAbility(destroy));
    let destroys = offered(&mut g, bear, ActionKind::ActivateAbility, 0);
    assert!(destroys.contains(&Target::Object(wall)) && !destroys.contains(&Target::Object(shadows)), "{destroys:?}");
}

/// A triggered ability the rule names can't target it as it is put on the stack (CR 603.3d): with no other Wall it has no
/// legal target and is removed from the stack.
#[test]
fn a_named_triggered_ability_cant_target_it() {
    for other_wall in [true, false] {
        let mut g = game();
        let shadows = put(&mut g, &SHADOWS, Zone::BATTLEFIELD);
        let wall = other_wall.then(|| put(&mut g, &WALL, Zone::BATTLEFIELD));
        let mason = put(&mut g, &MASON, Zone::hand(YOU));
        cantrip_api::Game::put_onto_battlefield(&mut Cx { frame: usize::MAX, ..cx(&mut g) }, mason, YOU, false).expect("nothing is asked");
        g.run();
        match wall {
            Some(wall) => {
                let item = g.state.stack.last().expect("the trigger is on the stack");
                assert_eq!(g.state.targets(item), &[Target::Object(wall)], "its one legal target");
            }
            None => assert!(g.state.stack.is_empty(), "no legal target: removed (CR 603.3d)"),
        }
        assert!(g.state.stack.iter().all(|i| !g.state.targets(i).contains(&Target::Object(shadows))));
    }
}

/// An ability on the stack whose targets are changed or that is copied with new targets (CR 115.7, 707.10c) can't be
/// given the permanent when it is the named ability, and can when it is the other.
#[test]
fn a_named_ability_copied_or_retargeted_cant_choose_it() {
    for (index, may) in [(1, false), (0, true)] {
        for copy in [true, false] {
            let mut g = game();
            let shadows = put(&mut g, &SHADOWS, Zone::BATTLEFIELD);
            let wall = put(&mut g, &WALL, Zone::BATTLEFIELD);
            put(&mut g, &WALL, Zone::BATTLEFIELD);
            let demolisher = put(&mut g, &DEMOLISHER, Zone::BATTLEFIELD);
            g.state.stack_push(stack_item(StackKind::Activated, demolisher, AbilityRef { card: g.cards.id_of(&DEMOLISHER), index }, YOU, &[Target::Object(wall)]));
            let serial = g.state.stack[0].serial;
            g.state.frame_push(Frame::new(FrameKind::Resolve { serial }));
            let at = g.state.agenda.len() - 1;
            let mut cx = Cx { frame: at, ..cx(&mut g) };
            let _ = if copy { ops::copy_ability(&mut cx, Target::Ability(serial), YOU, true).map(|_| ()) } else { ops::choose_new_targets(&mut cx, Target::Ability(serial), YOU) };
            let request = g.state.agenda[at].pending.as_ref().expect("new targets are asked");
            let RequestKind::ChooseTarget { candidates, .. } = &request.kind else { panic!("unexpected prompt {:?}", request.kind) };
            assert_eq!(candidates.contains(&Target::Object(shadows)), may, "ability {index}, copy {copy}: {candidates:?}");
        }
    }
}

/// "Change the target" (CR 115.7a, Misdirection) and "change the target to this" (Spellskite) can't make the permanent a
/// target of the named ability, and can of the other one.
#[test]
fn a_named_abilitys_target_cant_be_changed_to_it() {
    for (index, may) in [(1, false), (0, true)] {
        for to_it in [true, false] {
            let mut g = game();
            let shadows = put(&mut g, &SHADOWS, Zone::BATTLEFIELD);
            let wall = put(&mut g, &WALL, Zone::BATTLEFIELD);
            let demolisher = put(&mut g, &DEMOLISHER, Zone::BATTLEFIELD);
            // Out of the way, so that the permanent is the only other creature "change the target" could choose.
            g.state.update_obj(demolisher, |o| o.copy = Some(Copiable::of(g.cards.id_of(&LAND))));
            g.state.stack_push(stack_item(StackKind::Activated, demolisher, AbilityRef { card: g.cards.id_of(&DEMOLISHER), index }, YOU, &[Target::Object(wall)]));
            let serial = g.state.stack[0].serial;
            let mut cx = cx(&mut g);
            let _ = if to_it { ops::change_a_target_to(&mut cx, Target::Ability(serial), shadows, YOU) } else { ops::change_target(&mut cx, Target::Ability(serial), YOU, None) };
            let now = g.state.targets(&g.state.stack[0]).to_vec();
            assert_eq!(now, [Target::Object(if may { shadows } else { wall })], "ability {index}, to it {to_it}");
        }
    }
}

/// As the spell or ability resolves its target is judged again (CR 608.2b): one chosen while the rule didn't apply - the
/// permanent had lost its abilities - is illegal once it does, for the named spell and ability, the ability's source gone or
/// not (CR 113.7a), and legal for the others.
#[test]
fn the_target_is_judged_again_as_it_resolves_its_source_gone_or_not() {
    let mut g = game();
    let shadows = put(&mut g, &SHADOWS, Zone::BATTLEFIELD);
    let demolisher = put(&mut g, &DEMOLISHER, Zone::BATTLEFIELD);
    let tunnel = put(&mut g, &TUNNEL, Zone::STACK);
    let bolt = put(&mut g, &BOLT, Zone::STACK);
    let demolisher_card = g.cards.id_of(&DEMOLISHER);
    let items = [
        stack_item(StackKind::Spell, tunnel, AbilityRef { card: g.cards.id_of(&TUNNEL), index: u8::MAX }, YOU, &[Target::Object(shadows)]),
        stack_item(StackKind::Spell, bolt, AbilityRef { card: g.cards.id_of(&BOLT), index: u8::MAX }, YOU, &[Target::Object(shadows)]),
        stack_item(StackKind::Activated, demolisher, AbilityRef { card: demolisher_card, index: 1 }, YOU, &[Target::Object(shadows)]),
        stack_item(StackKind::Activated, demolisher, AbilityRef { card: demolisher_card, index: 0 }, YOU, &[Target::Object(shadows)]),
    ];
    let legal = |g: &Game| items.map(|item| crate::resolve::target_legal(g.cards, &g.state, &g.log, &item, 0));
    effect(&mut g, shadows, EffectKind::LoseAllAbilities);
    assert_eq!(legal(&g), [true; 4], "without its abilities nothing forbids them (CR 613.1f)");
    g.state.effects_keep(&[false]);
    assert_eq!(legal(&g), [false, true, false, true]);
    g.state.zone_remove(Zone::BATTLEFIELD, demolisher);
    g.state.update_obj(demolisher, |o| o.zone = Zone::graveyard(YOU));
    g.state.zone_push(Zone::graveyard(YOU), demolisher);
    g.state.see_statics();
    assert_eq!(legal(&g), [false, true, false, true], "the ability is the same with its source gone (CR 113.7a)");
}

/// The rule is the permanent's static ability: a copy of it has it (CR 707.2), and it has none while it has lost all its
/// abilities (CR 613.1f).
#[test]
fn the_rule_follows_the_layers() {
    let mut g = game();
    let shadows = put(&mut g, &SHADOWS, Zone::BATTLEFIELD);
    let copy = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    g.state.update_obj(copy, |o| o.copy = Some(Copiable::of(g.cards.id_of(&SHADOWS))));
    g.state.see_statics();
    let wall = put(&mut g, &WALL, Zone::BATTLEFIELD);
    let demolisher = put(&mut g, &DEMOLISHER, Zone::BATTLEFIELD);
    let destroys = offered(&mut g, demolisher, ActionKind::ActivateAbility, 1);
    assert_eq!(destroys, [Target::Object(wall)], "neither the permanent nor its copy");
    effect(&mut g, shadows, EffectKind::LoseAllAbilities);
    // The menu asked again, of the position as it now is.
    g.state.frame_remove(0);
    g.state.frame_push(Frame::new(FrameKind::Priority));
    let destroys = offered(&mut g, demolisher, ActionKind::ActivateAbility, 1);
    assert!(destroys.contains(&Target::Object(shadows)) && !destroys.contains(&Target::Object(copy)), "{destroys:?}");
}

/// The candidates of the divided-targets question pending now (CR 601.2d).
fn divided_candidates(g: &Game) -> Vec<Target> {
    let request = g.pending().cloned().expect("the divided targets are asked");
    let RequestKind::ChooseDividedTargets { candidates, .. } = &request.kind else { panic!("unexpected prompt {:?}", request.kind) };
    candidates.clone()
}

/// A named ability that divides among its targets (CR 601.2d) can't target it, as a triggered ability is put on the stack
/// (CR 603.3d) and as an activated one is announced (CR 602.2b).
#[test]
fn a_named_divided_ability_cant_target_it() {
    let mut g = game();
    let shadows = put(&mut g, &SHADOWS, Zone::BATTLEFIELD);
    let wall = put(&mut g, &WALL, Zone::BATTLEFIELD);
    let pyre = put(&mut g, &PYRE, Zone::hand(YOU));
    cantrip_api::Game::put_onto_battlefield(&mut Cx { frame: usize::MAX, ..cx(&mut g) }, pyre, YOU, false).expect("nothing is asked");
    g.run();
    let candidates = divided_candidates(&g);
    assert!(candidates.contains(&Target::Object(wall)) && !candidates.contains(&Target::Object(shadows)), "the trigger: {candidates:?}");

    let mut g = game();
    let shadows = put(&mut g, &SHADOWS, Zone::BATTLEFIELD);
    let wall = put(&mut g, &WALL, Zone::BATTLEFIELD);
    let pyre = put(&mut g, &PYRE, Zone::BATTLEFIELD);
    g.run();
    let request = g.pending().cloned().expect("priority");
    let RequestKind::Priority { options } = &request.kind else { panic!("priority expected: {:?}", request.kind) };
    let option = options.iter().find(|o| o.source == Some(pyre) && o.kind == ActionKind::ActivateAbility).expect("offered").clone();
    g.answer(request.id, request.player, Answer::Act(Action::of(&option))).expect("activated");
    g.run();
    let candidates = divided_candidates(&g);
    assert!(candidates.contains(&Target::Object(wall)) && !candidates.contains(&Target::Object(shadows)), "the activation: {candidates:?}");
}

/// A named modal ability (CR 700.2) is judged as itself for its modes and their targets: one whose every mode needs a Wall
/// is not offered with only the permanent to target; one with another mode has only that mode eligible (CR 700.2a, 602.2b);
/// and a mode chosen with other Walls about is not offered the permanent among its targets.
#[test]
fn a_named_modal_ability_cant_target_it() {
    let mut g = game();
    put(&mut g, &SHADOWS, Zone::BATTLEFIELD);
    let quarry = put(&mut g, &QUARRY, Zone::BATTLEFIELD);
    g.run();
    let request = g.pending().cloned().expect("priority");
    let RequestKind::Priority { options } = &request.kind else { panic!("priority expected: {:?}", request.kind) };
    let ours: Vec<u8> = options.iter().filter(|o| o.source == Some(quarry) && o.kind == ActionKind::ActivateAbility).map(|o| o.index).collect();
    assert_eq!(ours, [0], "only the ability with a mode that needs no Wall");
    let option = options.iter().find(|o| o.source == Some(quarry) && o.kind == ActionKind::ActivateAbility && o.index == 0).expect("offered").clone();
    g.answer(request.id, request.player, Answer::Act(Action::of(&option))).expect("activated");
    g.run();
    let request = g.pending().cloned().expect("its modes are asked");
    let RequestKind::ChooseModes { eligible, .. } = &request.kind else { panic!("unexpected prompt {:?}", request.kind) };
    assert_eq!(eligible, &[1], "the Wall mode has no legal target");

    let mut g = game();
    let shadows = put(&mut g, &SHADOWS, Zone::BATTLEFIELD);
    let walls = [put(&mut g, &WALL, Zone::BATTLEFIELD), put(&mut g, &WALL, Zone::BATTLEFIELD)];
    let quarry = put(&mut g, &QUARRY, Zone::BATTLEFIELD);
    g.run();
    let request = g.pending().cloned().expect("priority");
    let RequestKind::Priority { options } = &request.kind else { panic!("priority expected: {:?}", request.kind) };
    let option = options.iter().find(|o| o.source == Some(quarry) && o.kind == ActionKind::ActivateAbility && o.index == 1).expect("offered").clone();
    g.answer(request.id, request.player, Answer::Act(Action::of(&option))).expect("activated");
    g.run();
    let request = g.pending().cloned().expect("its modes are asked");
    g.answer(request.id, request.player, Answer::Modes(vec![0])).expect("a mode");
    g.run();
    let request = g.pending().cloned().expect("its target is asked");
    let RequestKind::ChooseTarget { candidates, .. } = &request.kind else { panic!("unexpected prompt {:?}", request.kind) };
    assert!(walls.iter().all(|&w| candidates.contains(&Target::Object(w))) && !candidates.contains(&Target::Object(shadows)), "{candidates:?}");
}

/// A `Targeter` names the ability by its text wherever it stands in its card's lists: the printed ability, or one its
/// effects create (`CardDef::delayed`).
#[test]
fn a_targeter_finds_the_ability_by_its_text() {
    let mut g = game();
    let shadows = put(&mut g, &SHADOWS, Zone::BATTLEFIELD);
    let mason = put(&mut g, &MASON, Zone::BATTLEFIELD);
    let (card, other) = (g.cards.id_of(&MASON), g.cards.id_of(&DEMOLISHER));
    let asking = |ability| Asker { instance: Some(AbilityInstance::new(ability, Acquired::OWN)), ..Asker::new(mason, YOU) };
    let can = |asker: Asker| crate::layers::can_target(g.cards, &g.state, &g.log, &asker, Target::Object(shadows));
    assert!(!can(asking(AbilityRef { card, index: 0 })), "the printed ability");
    assert!(!can(asking(AbilityRef::delayed(card, 0))), "the reflexive one, in `delayed`");
    assert!(can(asking(AbilityRef { card: other, index: 0 })), "another card's ability at the same place is not named");
    assert!(can(Asker::new(mason, YOU)), "an ability asked without its identity is none of them");
}
