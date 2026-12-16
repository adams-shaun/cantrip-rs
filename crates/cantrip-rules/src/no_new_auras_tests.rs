//! "As long as this creature is untapped, noncreature artifacts you control can't be enchanted ... This effect doesn't
//! remove Auras already attached to those artifacts." (Guardian Beast): `TargetingRuleKind::NoNewAuras` (CR 303.4: "Other
//! effects can limit what a permanent can be enchanted by"; the wording of CR 702.16n). An Aura spell may still target the
//! artifact (CR 303.4a) and, resolving onto it while the rule names it, is put into its owner's graveyard (CR 303.4i); no
//! Aura enters attached to it (CR 303.4f, 303.4i) or moves onto it (CR 303.4j). An Aura already attached stays (CR 303.4c and
//! 704.5m do not apply), whenever it became attached; with the rule's source tapped, Auras attach as ever. Over test cards
//! shaped like Guardian Beast; `no_other_auras_tests` keeps the "can't be enchanted by other Auras" rule's removal.

use crate::{Cx, Game, Setup};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);

static LAND: CardDef = CardDef { name: "Guarded Land", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

static RELIC: CardDef = CardDef { name: "Guarded Relic", types: TypeSet::of(&[CardType::Artifact]), ..CardDef::BLANK };

static AUTOMATON: CardDef = CardDef {
    name: "Guarded Automaton",
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..CardDef::BLANK
};

/// "As long as this creature is untapped, noncreature artifacts you control can't be enchanted. This effect doesn't remove
/// Auras already attached to those artifacts."
fn guarded(q: &dyn LayerQuery, source: ObjectId, host: ObjectId) -> bool {
    let s = q.state();
    let c = q.chars(host);
    !s.obj(source).tapped && c.is(CardType::Artifact) && !c.is(CardType::Creature) && s.obj(host).controller == s.obj(source).controller
}

static GUARDIAN: CardDef = CardDef {
    name: "Guarded Guardian",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(4),
    targeting_rules: &[TargetingRule { kind: TargetingRuleKind::NoNewAuras, applies: guarded }],
    ..CardDef::BLANK
};

fn artifact_on_the_battlefield(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if q.is_on_battlefield(id) && q.chars(id).is(CardType::Artifact))
}

/// "Enchant artifact."
static AURA: CardDef = CardDef {
    name: "Guarded Aura",
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Aura]),
    enchant: Some(target(artifact_on_the_battlefield)),
    ..CardDef::BLANK
};

fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&LAND, &RELIC, &AUTOMATON, &GUARDIAN, &AURA])));
    let deck = || vec![table.id_of(&LAND); 20];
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
    g.state.update_player(YOU, |p| p.turn_began = 1);
    g
}

fn put_for(g: &mut Game, def: &'static CardDef, owner: PlayerId, zone: Zone) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), owner, zone));
    let timestamp = g.state.timestamp();
    g.state.update_obj(id, |o| o.timestamp = timestamp);
    g.state.zone_push(zone, id);
    g.state.see_statics();
    id
}

fn put(g: &mut Game, def: &'static CardDef, zone: Zone) -> ObjectId {
    put_for(g, def, YOU, zone)
}

/// `def` on the battlefield, attached to `host` however it got there.
fn attached(g: &mut Game, def: &'static CardDef, host: ObjectId) -> ObjectId {
    let id = put(g, def, Zone::BATTLEFIELD);
    g.state.update_obj(id, |o| o.attached_to = Some(host));
    id
}

fn tap(g: &mut Game, id: ObjectId, tapped: bool) {
    g.state.update_obj(id, |o| o.tapped = tapped);
}

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

fn state_based_actions(g: &mut Game) {
    g.state.frame_push(Frame::new(FrameKind::Settle));
    let frame = g.state.agenda.len() - 1;
    let mut cx = Cx { g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
    crate::settle::state_based_actions_alone(&mut cx).expect("nothing is asked");
}

fn stays(g: &Game, id: ObjectId, host: ObjectId) -> bool {
    g.state.obj(id).zone.is(ZoneKind::Battlefield) && g.state.obj(id).attached_to == Some(host)
}

fn can_attach(g: &mut Game, aura: ObjectId, host: ObjectId) -> bool {
    cantrip_api::Game::can_attach(&cx(g), aura, host)
}

fn resolve_spell(g: &mut Game, spell: ObjectId, host: ObjectId) {
    let item = crate::actions::stack_item(StackKind::Spell, spell, AbilityRef::spell(g.cards.id_of(&AURA)), YOU, &[Target::Object(host)]);
    g.state.stack_push(item);
    let serial = g.state.stack.last().expect("the spell").serial;
    g.state.frame_push(Frame::new(FrameKind::Resolve { serial }));
    let frame = g.state.agenda.len() - 1;
    let mut cx = Cx { g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
    crate::resolve::resolve(&mut cx).expect("nothing is asked");
}

fn resolved(g: &Game, spell: ObjectId) -> bool {
    g.log.iter().any(|r| matches!(r.event, Event::Resolved { source, .. } if source == spell))
}

/// An Aura spell may target the guarded artifact (CR 303.4a: its targets are its enchant ability's alone). Resolving while
/// the guardian is untapped, its target still legal, it resolves and is put into its owner's graveyard instead of entering
/// (CR 303.4i); resolving once the guardian has become tapped - cast while it was untapped - it enters attached.
#[test]
fn an_aura_spell_targets_the_artifact_and_resolving_is_judged_as_it_would_attach() {
    for tapped_by_then in [false, true] {
        let mut g = game();
        let guardian = put(&mut g, &GUARDIAN, Zone::BATTLEFIELD);
        let relic = put(&mut g, &RELIC, Zone::BATTLEFIELD);
        let spell = put(&mut g, &AURA, Zone::STACK);
        let asker = Asker::spell(spell, YOU);
        assert!(crate::layers::can_target(g.cards, &g.state, &g.log, &asker, Target::Object(relic)), "no targeting restriction (CR 303.4a)");
        tap(&mut g, guardian, tapped_by_then);
        resolve_spell(&mut g, spell, relic);
        assert!(resolved(&g, spell), "its target is legal: it resolves (CR 608.3b)");
        let now = g.state.obj(spell).became.expect("it left the stack");
        if tapped_by_then {
            assert!(stays(&g, now, relic), "nothing forbids it now: it enters attached (CR 608.3c)");
        } else {
            assert!(g.state.obj(now).zone.is(ZoneKind::Graveyard), "it can't enchant the artifact: its owner's graveyard (CR 303.4i)");
        }
    }
}

/// No Aura enters attached to it, named (CR 303.4i: it stays where it is) or chosen (CR 303.4f), and none moves onto it (CR
/// 303.4j); an artifact creature, or an artifact the guardian's controller doesn't control, is not guarded.
#[test]
fn no_aura_enters_attached_to_it_or_moves_onto_it() {
    let mut g = game();
    put(&mut g, &GUARDIAN, Zone::BATTLEFIELD);
    let relic = put(&mut g, &RELIC, Zone::BATTLEFIELD);
    let automaton = put(&mut g, &AUTOMATON, Zone::BATTLEFIELD);
    let theirs = put_for(&mut g, &RELIC, THEM, Zone::BATTLEFIELD);
    let card = put(&mut g, &AURA, Zone::graveyard(YOU));
    assert!(!cantrip_api::Game::could_enter_attached(&mut cx(&mut g), card, YOU, relic));
    assert!(cantrip_api::Game::could_enter_attached(&mut cx(&mut g), card, YOU, automaton), "an artifact creature is not guarded");
    assert!(cantrip_api::Game::could_enter_attached(&mut cx(&mut g), card, YOU, theirs), "nor another player's artifact");
    let entered = cantrip_api::Game::put_onto_battlefield_attached(&mut cx(&mut g), card, YOU, relic).expect("nothing is asked");
    assert_eq!(entered, None, "it can't enter attached (CR 303.4i)");
    assert!(g.state.obj(card).zone.is(ZoneKind::Graveyard), "it stays where it is");
    {
        let cx = cx(&mut g);
        let chars = cx.chars(card);
        let hosts = crate::attach::aura_hosts(&cx, card, &chars, YOU, cx.mana_value(card), &[]);
        assert!(!hosts.contains(&Target::Object(relic)) && hosts.contains(&Target::Object(automaton)), "it can't be chosen (CR 303.4f)");
    }
    let other = attached(&mut g, &AURA, automaton);
    assert!(!can_attach(&mut g, other, relic));
    assert!(!cantrip_api::Game::attach(&mut cx(&mut g), other, relic), "it doesn't move (CR 303.4j)");
    assert!(stays(&g, other, automaton));
}

/// An Aura already attached stays (the card's "doesn't remove Auras already attached"): through the state-based actions
/// (CR 704.5m does not apply), and one attached while the guardian was tapped once it untaps. Re-attaching it where it is
/// does nothing (CR 701.3b). Moved away, it can't come back while the guardian is untapped.
#[test]
fn an_aura_already_attached_stays() {
    let mut g = game();
    let guardian = put(&mut g, &GUARDIAN, Zone::BATTLEFIELD);
    tap(&mut g, guardian, true);
    let relic = put(&mut g, &RELIC, Zone::BATTLEFIELD);
    let elsewhere = put(&mut g, &AUTOMATON, Zone::BATTLEFIELD);
    let loose = put(&mut g, &AURA, Zone::BATTLEFIELD);
    g.state.update_obj(loose, |o| o.attached_to = Some(elsewhere));
    assert!(can_attach(&mut g, loose, relic), "with the guardian tapped it can be attached");
    assert!(cantrip_api::Game::attach(&mut cx(&mut g), loose, relic));
    tap(&mut g, guardian, false);
    let early = attached(&mut g, &AURA, relic);
    state_based_actions(&mut g);
    assert!(stays(&g, loose, relic), "attached while the guardian was tapped, it stays as it untaps");
    assert!(stays(&g, early, relic), "attached however it got there, it stays (CR 704.5m does not apply)");
    assert!(crate::attach::host_allows(&cx(&mut g), early, relic, false), "where it is, it is legal");
    assert!(cantrip_api::Game::attach(&mut cx(&mut g), loose, elsewhere), "it may move off");
    assert!(!cantrip_api::Game::attach(&mut cx(&mut g), loose, relic), "and can't come back while the guardian is untapped");
    assert!(stays(&g, loose, elsewhere));
}

/// A rule of the guardian's static ability (CR 604.1): it ends as the guardian leaves the battlefield or loses all its
/// abilities (CR 613.1f).
#[test]
fn the_rule_ends_with_the_guardian_or_its_abilities() {
    let mut g = game();
    let guardian = put(&mut g, &GUARDIAN, Zone::BATTLEFIELD);
    let relic = put(&mut g, &RELIC, Zone::BATTLEFIELD);
    let loose = put(&mut g, &AURA, Zone::BATTLEFIELD);
    assert!(!can_attach(&mut g, loose, relic));
    let timestamp = g.state.timestamp();
    g.state.effect_push(ContinuousEffect {
        source: guardian,
        controller: YOU,
        timestamp,
        affected: guardian,
        kind: EffectKind::LoseAllAbilities,
        duration: Duration::Indefinite,
        words: Words::NONE,
    });
    assert!(can_attach(&mut g, loose, relic), "the guardian has no static abilities (CR 613.1f)");
    let mut g = game();
    let guardian = put(&mut g, &GUARDIAN, Zone::BATTLEFIELD);
    let relic = put(&mut g, &RELIC, Zone::BATTLEFIELD);
    let loose = put(&mut g, &AURA, Zone::BATTLEFIELD);
    g.state.zone_remove(Zone::BATTLEFIELD, guardian);
    g.state.zone_push(Zone::graveyard(YOU), guardian);
    g.state.update_obj(guardian, |o| o.zone = Zone::graveyard(YOU));
    g.state.see_statics();
    assert!(can_attach(&mut g, loose, relic), "it has left the battlefield");
}
