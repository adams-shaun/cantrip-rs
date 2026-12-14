//! A way of casting cards a permanent is given (`AbilityDef::GrantedWay`, CR 613.1f) is one of its abilities from layer 6
//! on: a "loses all abilities" effect older than the grant leaves it and one newer takes it (CR 613.7), as for any ability -
//! where a way the card prints (`CardDef::granted_ways`) is taken by any such effect. Over test cards.

use crate::permissions::has_granted_way;
use crate::{Cx, Game, Setup};
use cantrip_api::*;

const YOU: PlayerId = PlayerId(0);

/// "Cards in your graveyard have flashback {0}": a way that is no permission, so `Query::has_granted_way` reads it.
fn for_nothing(q: &dyn Query, asker: &Asker, card: ObjectId, _: PlayerId) -> Option<Cost> {
    (q.state().obj(card).owner == asker.controller).then_some(Cost::NONE)
}

const WAY: GrantedWay = GrantedWay { text: "Given way test", cost: for_nothing, ..GrantedWay::CAST };

/// A creature that lists the way to give itself.
static HOLDER: CardDef = CardDef {
    name: "Given Way Test Holder",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    delayed: &[granted_way(WAY)],
    ..CardDef::BLANK
};

/// A creature that prints the same way.
static PRINTER: CardDef = CardDef { name: "Given Way Test Printer", delayed: &[], granted_ways: &[WAY], ..HOLDER };

/// "Other creatures you control have [the way]", a static ability that gives its card's listed way.
fn others_you_control(q: &dyn LayerQuery, source: ObjectId, object: ObjectId, chars: &Chars) -> bool {
    object != source && chars.is(CardType::Creature) && q.state().obj(object).controller == q.state().obj(source).controller
}

fn give_the_way(q: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    chars.grant_ability_from(AbilityRef::delayed(q.state().obj(source).card, 0), source);
}

static GIVER: CardDef = CardDef {
    name: "Given Way Test Giver",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::Ability, others_you_control, give_the_way, "Other creatures you control have \"Given way test\".")],
    delayed: &[granted_way(WAY)],
    ..CardDef::BLANK
};

/// A plain creature, to be given the way and to be the card in the graveyard.
static BEAR: CardDef = CardDef { name: "Given Way Test Bear", types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2), ..CardDef::BLANK };

fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&HOLDER, &PRINTER, &GIVER, &BEAR])));
    Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() })
}

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// A card `YOU` own and control on the battlefield, entered now.
fn enter(game: &mut Game, def: &'static CardDef) -> ObjectId {
    let id = game.state.push_obj(Obj::new(game.cards.id_of(def), YOU, Zone::BATTLEFIELD));
    let entered = game.state.timestamp();
    game.state.update_obj(id, |o| o.timestamp = entered);
    game.state.zone_push(Zone::BATTLEFIELD, id);
    if !def.statics.is_empty() {
        game.state.see_statics();
    }
    id
}

/// A bear card in `YOU`'s graveyard.
fn in_graveyard(game: &mut Game) -> ObjectId {
    let id = game.state.push_obj(Obj::new(game.cards.id_of(&BEAR), YOU, Zone::graveyard(YOU)));
    game.state.zone_push(Zone::graveyard(YOU), id);
    id
}

/// An effect of `holder`'s, made now, about `affected`.
fn effect(game: &mut Game, holder: ObjectId, affected: ObjectId, kind: EffectKind) {
    let timestamp = game.state.timestamp();
    game.state.effect_push(ContinuousEffect { source: holder, controller: YOU, timestamp, affected, kind, duration: Duration::Indefinite, words: Words::NONE });
}

fn card_has_the_way(game: &mut Game, card: ObjectId) -> bool {
    let table = game.cards;
    has_granted_way(&cx(game), table, card)
}

/// The holder given the way by a resolved effect has it; a "loses all abilities" made after takes it (CR 613.7).
#[test]
fn a_way_given_before_a_loss_of_all_abilities_is_lost() {
    let mut game = game();
    let table = game.cards;
    let holder = enter(&mut game, &HOLDER);
    let card = in_graveyard(&mut game);
    assert!(!card_has_the_way(&mut game, card), "nothing given yet");
    effect(&mut game, holder, holder, EffectKind::AddAbility(AbilityRef::delayed(table.id_of(&HOLDER), 0)));
    assert!(card_has_the_way(&mut game, card), "the given way is the holder's");
    effect(&mut game, holder, holder, EffectKind::LoseAllAbilities);
    assert!(!card_has_the_way(&mut game, card), "a newer loss of all abilities takes it (CR 613.7)");
}

/// "Loses all abilities" first, then the way given: the holder has it (CR 613.7), where the same way printed is gone to the
/// same older loss (CR 613.1f).
#[test]
fn a_way_given_after_a_loss_of_all_abilities_stays_and_a_printed_one_does_not() {
    let mut game = game();
    let table = game.cards;
    let printer = enter(&mut game, &PRINTER);
    let card = in_graveyard(&mut game);
    assert!(card_has_the_way(&mut game, card), "the printed way");
    effect(&mut game, printer, printer, EffectKind::LoseAllAbilities);
    assert!(!card_has_the_way(&mut game, card), "the printed way is taken by the loss");
    let holder = enter(&mut game, &HOLDER);
    effect(&mut game, holder, holder, EffectKind::LoseAllAbilities);
    effect(&mut game, holder, holder, EffectKind::AddAbility(AbilityRef::delayed(table.id_of(&HOLDER), 0)));
    assert!(card_has_the_way(&mut game, card), "given after the loss, the holder has it (CR 613.7)");
}

/// The way given by a static ability has its giver's timestamp (CR 613.7a): given to a bear that lost all its abilities before
/// the giver entered, the bear has it; a loss made after the giver entered takes it.
#[test]
fn a_way_a_static_ability_gives_has_its_givers_timestamp() {
    let mut game = game();
    let bear = enter(&mut game, &BEAR);
    let card = in_graveyard(&mut game);
    effect(&mut game, bear, bear, EffectKind::LoseAllAbilities);
    enter(&mut game, &GIVER);
    assert!(card_has_the_way(&mut game, card), "given by a newer static ability (CR 613.7a)");
    effect(&mut game, bear, bear, EffectKind::LoseAllAbilities);
    assert!(!card_has_the_way(&mut game, card), "a loss newer than the giver takes it");
}

/// A `Grant` naming the given way names the way the card lists, as one naming a printed way does.
#[test]
fn a_grant_names_a_given_way_as_a_printed_one() {
    let game = game();
    let table = game.cards;
    let given = table.way_of(AbilityRef::delayed(table.id_of(&HOLDER), 0)).map(|w| w.text);
    let printed = table.way_of(AbilityRef::granted_way(table.id_of(&PRINTER), 0)).map(|w| w.text);
    assert_eq!(given, Some("Given way test"));
    assert_eq!(printed, given);
    assert!(table.way_of(AbilityRef::delayed(table.id_of(&PRINTER), 0)).is_none(), "the printer lists nothing to give");
}
