//! A play rule an effect gives a permanent (`AbilityDef::PlayRule`, CR 613.1f) has, as a continuous effect, the later of the
//! permanent's timestamp and that of the effect that gave it (CR 613.7a): a given "You have no maximum hand size" (Nerd
//! Rage's kind) is judged against the other maximum-hand-size effects in that order (CR 613.11, 613.7). Over test cards.

use crate::permissions::maximum_hand_size;
use crate::{Cx, Game, Setup};
use cantrip_api::*;

const YOU: PlayerId = PlayerId(0);

/// A creature that lists "You have no maximum hand size" to give itself.
static HOLDER: CardDef = CardDef {
    name: "Given Play Rule Test Holder",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    delayed: &[granted_play_rule(PlayRule::MaximumHandSize(None), "You have no maximum hand size.")],
    ..CardDef::BLANK
};

/// "Other creatures you control have 'You have no maximum hand size'", a static ability that gives its card's listed rule.
fn others_you_control(q: &dyn LayerQuery, source: ObjectId, object: ObjectId, chars: &Chars) -> bool {
    object != source && chars.is(CardType::Creature) && q.state().obj(object).controller == q.state().obj(source).controller
}

fn give_no_maximum(q: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    let given = AbilityRef::delayed(q.state().obj(source).card, 0);
    if let Some(slot) = chars.abilities.iter().position(|a| a.is_none()) {
        chars.abilities[slot] = Some(given);
    }
}

static GIVER: CardDef = CardDef {
    name: "Given Play Rule Test Giver",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::Ability, others_you_control, give_no_maximum, "Other creatures you control have \"You have no maximum hand size.\"")],
    delayed: &[granted_play_rule(PlayRule::MaximumHandSize(None), "You have no maximum hand size.")],
    ..CardDef::BLANK
};

/// A plain creature to be given the rule.
static BEAR: CardDef = CardDef { name: "Given Play Rule Test Bear", types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2), ..CardDef::BLANK };

/// A card `YOU` own and control on the battlefield, entered now.
fn enter(game: &mut Game, def: &'static CardDef) -> ObjectId {
    let id = game.state.push_obj(Obj::new(game.cards.id_of(def), YOU, Zone::BATTLEFIELD));
    let entered = game.state.timestamp();
    game.state.update_obj(id, |o| o.timestamp = entered);
    game.state.zone_push(Zone::BATTLEFIELD, id);
    // A permanent with a static ability entered, as the engine marks it.
    if !def.statics.is_empty() {
        game.state.see_statics();
    }
    id
}

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&HOLDER, &GIVER, &BEAR])));
    Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() })
}

/// An effect of `holder`'s, made now, about `affected`.
fn effect(game: &mut Game, holder: ObjectId, affected: ObjectId, kind: EffectKind) {
    let timestamp = game.state.timestamp();
    game.state.effect_push(ContinuousEffect { source: holder, controller: YOU, timestamp, affected, kind, duration: Duration::Indefinite, words: Words::NONE });
}

/// The holder on the battlefield, entered first; then "your maximum hand size is five" from a resolved spell; then the holder
/// given "You have no maximum hand size". The given rule's timestamp is the grant's, later than the five's, so you have no
/// maximum - read at the holder's own timestamp it would be the oldest, and the five would win. A maximum of four made after
/// the grant is newer still, and wins.
#[test]
fn a_given_maximum_hand_size_has_the_timestamp_of_the_effect_that_gave_it() {
    let mut game = game();
    let table = game.cards;
    let holder = enter(&mut game, &HOLDER);
    assert_eq!(maximum_hand_size(&cx(&mut game), YOU), Some(7), "nothing given yet");

    effect(&mut game, holder, holder, EffectKind::MaximumHandSize(Some(5)));
    assert_eq!(maximum_hand_size(&cx(&mut game), YOU), Some(5));

    effect(&mut game, holder, holder, EffectKind::AddAbility(AbilityRef::delayed(table.id_of(&HOLDER), 0)));
    assert_eq!(maximum_hand_size(&cx(&mut game), YOU), None, "the given rule is as new as its grant, newer than the five (CR 613.7a)");

    effect(&mut game, holder, holder, EffectKind::MaximumHandSize(Some(4)));
    assert_eq!(maximum_hand_size(&cx(&mut game), YOU), Some(4), "a maximum made after the grant is newer");
}

/// The same order with a static ability as the giver: the creature enters, then "your maximum hand size is five", then the
/// permanent whose static ability gives the creature "You have no maximum hand size". The given rule's timestamp is the
/// giver's (CR 613.7a), so you have no maximum. A new one the giver is given (CR 613.7e-g) is the rule's too, though the ability is
/// the one it gave before (`Obj::granting`).
#[test]
fn a_maximum_hand_size_a_static_ability_gives_has_its_givers_timestamp() {
    let mut game = game();
    let bear = enter(&mut game, &BEAR);
    effect(&mut game, bear, bear, EffectKind::MaximumHandSize(Some(5)));
    assert_eq!(maximum_hand_size(&cx(&mut game), YOU), Some(5));
    let giver = enter(&mut game, &GIVER);
    assert_eq!(maximum_hand_size(&cx(&mut game), YOU), None, "the given rule is as new as its giver, newer than the five (CR 613.7a)");
    effect(&mut game, bear, bear, EffectKind::MaximumHandSize(Some(4)));
    assert_eq!(maximum_hand_size(&cx(&mut game), YOU), Some(4), "a maximum made after the giver entered is newer");
    game.state.give_new_timestamp(giver);
    assert_eq!(maximum_hand_size(&cx(&mut game), YOU), None, "the giver's new timestamp is newer still");
}

const THEM: PlayerId = PlayerId(1);
fn opponent(_: &dyn Query, a: &Asker, p: PlayerId) -> bool {
    p != a.controller
}
fn anyone(_: &dyn Query, _: &Asker, _: PlayerId) -> bool {
    true
}
/// Cursed Rack's kind: a rule about the maximum hand size of players other than its controller.
static RACK: CardDef = CardDef {
    name: "Cursed Rack hand-size fixture",
    types: TypeSet::of(&[CardType::Artifact]),
    play_rules: &[PlayRule::MaximumHandSizeOf(opponent, |_, _| Some(4))],
    ..CardDef::BLANK
};
static UNLIMITED: CardDef = CardDef { name: "Hand-size unlimited fixture", play_rules: &[PlayRule::MaximumHandSizeOf(anyone, |_, _| None)], ..RACK };
/// Reliquary Tower's kind: "You have no maximum hand size."
static TOWER: CardDef = CardDef { name: "Hand-size tower fixture", play_rules: &[PlayRule::MaximumHandSize(None)], ..RACK };
fn hand_game() -> Game {
    let cards = Box::leak(Box::new(CardTable::new([&RACK, &UNLIMITED, &TOWER, &BEAR])));
    Game::new(cards, &Setup { decks: vec![vec![]; 3], ..Default::default() })
}
#[test]
fn a_static_hand_size_limit_follows_its_controller_and_stops_with_ability_loss() {
    use cantrip_api::Game as Rules;
    let mut g = hand_game();
    let rack = enter(&mut g, &RACK);
    assert_eq!(maximum_hand_size(&cx(&mut g), YOU), Some(7));
    for player in [THEM, PlayerId(2)] {
        assert_eq!(maximum_hand_size(&cx(&mut g), player), Some(4));
    }
    g.state.update_obj(rack, |o| o.controller = THEM);
    assert_eq!(maximum_hand_size(&cx(&mut g), YOU), Some(4));
    assert_eq!(maximum_hand_size(&cx(&mut g), THEM), Some(7));
    cx(&mut g).add_effect(rack, rack, EffectKind::LoseAllAbilities, Duration::Indefinite);
    assert_eq!(maximum_hand_size(&cx(&mut g), YOU), Some(7));
}
/// The newest of a player's maximum-hand-size effects decides, whoever controls its source and whichever way it reads (CR
/// 613.11, 613.7): an opponent's four, then anyone's none, then a resolved spell's six, then a second four.
#[test]
fn a_named_players_hand_size_takes_its_place_in_timestamp_order() {
    let mut g = hand_game();
    let rack = enter(&mut g, &RACK);
    enter(&mut g, &UNLIMITED);
    assert_eq!(maximum_hand_size(&cx(&mut g), THEM), None);
    let timestamp = g.state.timestamp();
    g.state.effect_push(ContinuousEffect { source: rack, controller: THEM, affected: rack, timestamp, kind: EffectKind::MaximumHandSize(Some(6)), duration: Duration::Indefinite, words: Words::NONE });
    assert_eq!(maximum_hand_size(&cx(&mut g), THEM), Some(6));
    enter(&mut g, &RACK);
    assert_eq!(maximum_hand_size(&cx(&mut g), THEM), Some(4));
    assert_eq!(maximum_hand_size(&cx(&mut g), YOU), None, "the unlimited rule names its controller too");
}
#[test]
fn a_copied_static_hand_size_limit_applies_at_the_sources_timestamp() {
    use cantrip_api::Game as Rules;
    let mut g = hand_game();
    let bear = enter(&mut g, &BEAR);
    let card = g.cards.id_of(&RACK);
    cx(&mut g).set_copy(bear, Copiable::of(card));
    assert_eq!(maximum_hand_size(&cx(&mut g), THEM), Some(4));
}
/// "You have no maximum hand size" is its controller's alone: an opponent's Reliquary Tower leaves your seven, while a rule
/// that names its players (Cursed Rack's kind) is judged for every player whoever controls it.
#[test]
fn your_maximum_hand_size_is_of_its_controller_alone() {
    let mut g = hand_game();
    let tower = enter(&mut g, &TOWER);
    g.state.update_obj(tower, |o| o.controller = THEM);
    assert_eq!(maximum_hand_size(&cx(&mut g), THEM), None);
    assert_eq!(maximum_hand_size(&cx(&mut g), YOU), Some(7), "an opponent's \"you\" is not you");
}
/// Seven minus the permanents the rule's controller controls: a maximum that varies (Winter, Misanthropic Guide's kind).
fn seven_minus_your_permanents(q: &dyn Query, a: &Asker) -> Option<u32> {
    let yours = q.state().battlefield().iter().filter(|&&o| q.state().obj(o).controller == a.controller).count();
    Some(7u32.saturating_sub(yours as u32))
}
static SHRINKING: CardDef = CardDef { name: "Hand-size shrinking fixture", play_rules: &[PlayRule::MaximumHandSizeOf(opponent, seven_minus_your_permanents)], ..RACK };
/// The maximum is asked each time the rule is judged, so it follows the game: one permanent, six; two, five.
#[test]
fn a_named_players_hand_size_may_vary_with_the_game() {
    let cards = Box::leak(Box::new(CardTable::new([&SHRINKING, &BEAR])));
    let mut g = Game::new(cards, &Setup { decks: vec![vec![]; 2], ..Default::default() });
    enter(&mut g, &SHRINKING);
    assert_eq!(maximum_hand_size(&cx(&mut g), THEM), Some(6));
    assert_eq!(maximum_hand_size(&cx(&mut g), YOU), Some(7));
    enter(&mut g, &BEAR);
    assert_eq!(maximum_hand_size(&cx(&mut g), THEM), Some(5));
}
