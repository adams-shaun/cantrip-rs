//! CR 602.5b-c, 702.142a-b, 702.193a: an `ActivationAllowance` lets a class of activated abilities be activated more times
//! than its keyword's limit. Birgi, God of Storytelling's "Creatures you control can boast twice during each of your turns
//! rather than once" and Wonder Man, Hollywood Hero's "Each power-up ability of permanents you control can be activated an
//! additional time", on test-only cards.
use super::*;
use crate::actions::priority_options;
use crate::Game as RulesGame;
use cantrip_state::{Frame, FrameKind};
use std::sync::OnceLock;
const YOU: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);
fn nothing(_: &mut dyn Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}
/// "Creatures you control ... during each of your turns": as Birgi's card would write it.
fn your_creatures_on_your_turn(q: &dyn Query, asker: &Asker, creature: ObjectId) -> bool {
    q.state().turn.active == asker.controller && q.controller(creature) == asker.controller && q.chars(creature).is(CardType::Creature)
}
fn yours(q: &dyn Query, asker: &Asker, permanent: ObjectId) -> bool {
    q.controller(permanent) == asker.controller
}
static BIRGI: CardDef = CardDef {
    name: "Boast allowance probe",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(3),
    toughness: Some(3),
    activation_allowances: &[ActivationAllowance { abilities: LimitedAbilities::Boast, times: ActivationTimes::RatherThanOnce(2), applies: your_creatures_on_your_turn }],
    ..CardDef::BLANK
};
static BOASTER: CardDef = CardDef {
    name: "Boast probe",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    abilities: &[cantrip_mechanics::boast::ability("Boast \u{2014} {0}: Nothing.", Cost::NONE, &[], nothing)],
    ..CardDef::BLANK
};
static TWO_BOASTS: CardDef = CardDef {
    name: "Two boasts probe",
    abilities: &[
        cantrip_mechanics::boast::ability("Boast \u{2014} {0}: Nothing.", Cost::NONE, &[], nothing),
        cantrip_mechanics::boast::ability("Boast \u{2014} {0}: Nothing again.", Cost::NONE, &[], nothing),
    ],
    ..BOASTER
};
/// An ordinary "activate only once each turn": no boast, so no allowance for boasting reaches it.
static ONCE_EACH_TURN: CardDef = CardDef {
    name: "Once each turn probe",
    abilities: &[ability(Cost::NONE, nothing, "{0}: Nothing. Activate only once each turn.").once_each_turn()],
    ..BOASTER
};
static POWER_UP: CardDef = CardDef {
    name: "Power-up probe",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(Cost::NONE, nothing, "Power-up \u{2014} {0}: Nothing.").power_up()],
    ..CardDef::BLANK
};
static POWER_UP_CREATURE: CardDef = CardDef {
    name: "Power-up creature probe",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..POWER_UP
};
static WONDER: CardDef = CardDef {
    name: "Power-up allowance probe",
    types: TypeSet::of(&[CardType::Artifact]),
    activation_allowances: &[ActivationAllowance { abilities: LimitedAbilities::PowerUp, times: ActivationTimes::Additional(1), applies: yours }],
    ..CardDef::BLANK
};
fn board(active: PlayerId) -> RulesGame {
    static TABLE: OnceLock<CardTable> = OnceLock::new();
    let cards = TABLE.get_or_init(|| CardTable::new([&BIRGI, &BOASTER, &TWO_BOASTS, &ONCE_EACH_TURN, &POWER_UP, &POWER_UP_CREATURE, &WONDER]));
    let deck = vec![cards.id_of(&POWER_UP); 20];
    let mut g = RulesGame::new(cards, &crate::Setup { decks: vec![deck; 2], ..Default::default() });
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.frame_push(Frame::new(FrameKind::Priority));
    g.state.update_turn(|t| {
        t.active = active;
        t.priority = active;
        t.number = 1;
        t.set_step(Step::PostcombatMain);
    });
    g.state.update_player(YOU, |p| p.turn_began = 1);
    g.state.update_player(THEM, |p| p.turn_began = 1);
    g
}
fn put(g: &mut RulesGame, def: &'static CardDef, controller: PlayerId) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), controller, Zone::BATTLEFIELD));
    g.state.zone_push(Zone::BATTLEFIELD, id);
    g.state.see_statics();
    id
}
fn cx(g: &mut RulesGame) -> Cx<'_> {
    Cx { g, frame: 0, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}
/// `creature` was declared as an attacker this turn (CR 508.1), as boast's condition asks.
fn attacked(g: &mut RulesGame, creature: ObjectId) {
    let defending = if g.state.obj(creature).controller == YOU { THEM } else { YOU };
    let chars = g.chars(creature);
    let row = ops::last_known_from(&mut cx(g), creature, &chars);
    let known = g.state.last_known_push(row);
    cx(g).record(Event::Attacks { attacker: creature, defender: Target::Player(defending), known, defending });
}
fn offered(g: &mut RulesGame, player: PlayerId, source: ObjectId, index: u8) -> bool {
    priority_options(&mut cx(g), player).into_iter().any(|o| o.source == Some(source) && o.index == index)
}
/// Activates the `index`th ability of `source` as `player` if it is offered to them: whether it was.
fn activate_nth(g: &mut RulesGame, player: PlayerId, source: ObjectId, index: u8) -> bool {
    if !offered(g, player, source, index) {
        return false;
    }
    let ability = g.chars(source).abilities().nth(index as usize).expect("the ability");
    activate(&mut cx(g), player, source, ability, index, &[], None, None, None).expect("an offered ability is activated");
    true
}
fn boasts(g: &mut RulesGame, player: PlayerId, source: ObjectId) -> usize {
    (0..4).take_while(|_| activate_nth(g, player, source, 0)).count()
}
fn lose_abilities(g: &mut RulesGame, permanent: ObjectId) {
    cx(g).add_effect(permanent, permanent, EffectKind::LoseAllAbilities, Duration::EndOfTurn);
}

#[test]
fn a_creature_boasts_once_each_turn_without_the_allowance_and_only_if_it_attacked() {
    let mut g = board(YOU);
    let boaster = put(&mut g, &BOASTER, YOU);
    assert!(!activate_nth(&mut g, YOU, boaster, 0), "it has not attacked this turn (CR 702.142a)");
    attacked(&mut g, boaster);
    assert_eq!(boasts(&mut g, YOU, boaster), 1);
}

#[test]
fn the_allowance_lets_your_creatures_boast_twice_on_your_turn_and_refuses_the_third() {
    let mut g = board(YOU);
    put(&mut g, &BIRGI, YOU);
    let boaster = put(&mut g, &BOASTER, YOU);
    attacked(&mut g, boaster);
    assert_eq!(boasts(&mut g, YOU, boaster), 2);
}

#[test]
fn two_allowances_saying_twice_rather_than_once_allow_twice_not_three_times() {
    let mut g = board(YOU);
    put(&mut g, &BIRGI, YOU);
    put(&mut g, &BIRGI, YOU);
    let boaster = put(&mut g, &BOASTER, YOU);
    attacked(&mut g, boaster);
    assert_eq!(boasts(&mut g, YOU, boaster), 2);
}

#[test]
fn on_an_opponents_turn_your_creature_boasts_once() {
    let mut g = board(THEM);
    put(&mut g, &BIRGI, YOU);
    let boaster = put(&mut g, &BOASTER, YOU);
    attacked(&mut g, boaster);
    g.state.update_turn(|t| t.priority = YOU);
    assert_eq!(boasts(&mut g, YOU, boaster), 1, "\"during each of your turns\"");
}

#[test]
fn an_opponents_creature_boasts_once_on_either_turn() {
    for active in [YOU, THEM] {
        let mut g = board(active);
        put(&mut g, &BIRGI, YOU);
        let theirs = put(&mut g, &BOASTER, THEM);
        attacked(&mut g, theirs);
        g.state.update_turn(|t| t.priority = THEM);
        assert_eq!(boasts(&mut g, THEM, theirs), 1, "\"creatures you control\", the turn of {active:?}");
    }
}

#[test]
fn an_ordinary_once_each_turn_ability_is_not_a_boast() {
    let mut g = board(YOU);
    put(&mut g, &BIRGI, YOU);
    let once = put(&mut g, &ONCE_EACH_TURN, YOU);
    assert_eq!(boasts(&mut g, YOU, once), 1);
}

#[test]
fn losing_the_allowance_after_one_boast_refuses_the_second_and_regaining_it_allows_it() {
    let mut g = board(YOU);
    let birgi = put(&mut g, &BIRGI, YOU);
    let boaster = put(&mut g, &BOASTER, YOU);
    attacked(&mut g, boaster);
    assert!(activate_nth(&mut g, YOU, boaster, 0));
    lose_abilities(&mut g, birgi);
    assert!(!activate_nth(&mut g, YOU, boaster, 0), "a permanent that lost its abilities allows nothing (CR 613.1f)");
    g.state.effects_retain(|_| false);
    assert!(activate_nth(&mut g, YOU, boaster, 0), "the second boast, once the allowance is back");
    assert!(!activate_nth(&mut g, YOU, boaster, 0));
}

#[test]
fn losing_the_allowance_after_two_boasts_refuses_a_third() {
    let mut g = board(YOU);
    let birgi = put(&mut g, &BIRGI, YOU);
    let boaster = put(&mut g, &BOASTER, YOU);
    attacked(&mut g, boaster);
    assert_eq!(boasts(&mut g, YOU, boaster), 2);
    lose_abilities(&mut g, birgi);
    assert!(!activate_nth(&mut g, YOU, boaster, 0));
}

#[test]
fn each_boast_ability_of_a_creature_boasts_twice_on_its_own() {
    let mut g = board(YOU);
    put(&mut g, &BIRGI, YOU);
    let boaster = put(&mut g, &TWO_BOASTS, YOU);
    attacked(&mut g, boaster);
    for index in [0, 1, 0, 1] {
        assert!(activate_nth(&mut g, YOU, boaster, index), "ability {index} (CR 602.5c)");
    }
    assert!(!activate_nth(&mut g, YOU, boaster, 0));
    assert!(!activate_nth(&mut g, YOU, boaster, 1));
}

#[test]
fn the_count_follows_the_creature_across_a_change_of_control() {
    let mut g = board(YOU);
    put(&mut g, &BIRGI, YOU);
    let boaster = put(&mut g, &BOASTER, YOU);
    attacked(&mut g, boaster);
    assert!(activate_nth(&mut g, YOU, boaster, 0));
    cx(&mut g).add_effect(boaster, boaster, EffectKind::Control(THEM), Duration::EndOfTurn);
    ops::settle_lasting_and_control(&mut cx(&mut g));
    g.state.update_turn(|t| t.priority = THEM);
    assert!(!activate_nth(&mut g, THEM, boaster, 0), "its boast was used this turn (CR 602.5b), and no allowance is THEM's");
    g.state.effects_retain(|_| false);
    ops::settle_lasting_and_control(&mut cx(&mut g));
    g.state.update_turn(|t| t.priority = YOU);
    assert_eq!(boasts(&mut g, YOU, boaster), 1, "one boast is left of the two (CR 602.5b)");
}

#[test]
fn a_copy_of_a_creature_that_boasted_has_its_own_boasts() {
    let mut g = board(YOU);
    put(&mut g, &BIRGI, YOU);
    let boaster = put(&mut g, &BOASTER, YOU);
    let copy = put(&mut g, &ONCE_EACH_TURN, YOU);
    attacked(&mut g, boaster);
    attacked(&mut g, copy);
    assert_eq!(boasts(&mut g, YOU, boaster), 2);
    let original = g.cards.id_of(&BOASTER);
    cx(&mut g).set_copy(copy, Copiable::of(original));
    assert_eq!(boasts(&mut g, YOU, copy), 2);
}

#[test]
fn power_up_allowances_add_up_and_apply_only_to_their_controllers_permanents() {
    let mut g = board(YOU);
    let mine = put(&mut g, &POWER_UP, YOU);
    assert_eq!(boasts(&mut g, YOU, mine), 1);
    let mut g = board(YOU);
    put(&mut g, &WONDER, YOU);
    put(&mut g, &WONDER, YOU);
    put(&mut g, &WONDER, THEM);
    let mine = put(&mut g, &POWER_UP, YOU);
    assert_eq!(boasts(&mut g, YOU, mine), 3, "once and an additional time for each of YOU's two");
}

#[test]
fn an_allowance_reaches_only_its_own_class() {
    let mut g = board(YOU);
    put(&mut g, &WONDER, YOU);
    let boaster = put(&mut g, &BOASTER, YOU);
    attacked(&mut g, boaster);
    assert_eq!(boasts(&mut g, YOU, boaster), 1, "a power-up allowance is not one for boasting (CR 702.142b)");
    let mut g = board(YOU);
    put(&mut g, &BIRGI, YOU);
    let powered = put(&mut g, &POWER_UP_CREATURE, YOU);
    assert_eq!(boasts(&mut g, YOU, powered), 1, "a boast allowance is not one for power-up (CR 702.193a)");
}
