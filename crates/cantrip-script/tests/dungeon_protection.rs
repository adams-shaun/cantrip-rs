//! The Undercity is a dungeon (CR 309.1), the source of its room abilities (CR 309.4c): protection from dungeons keeps Trap!
//! from a player and Forge and Arena from their creatures (CR 702.16b), and protection from any other card type doesn't. No card
//! the engine has gives protection from a card type chosen among all of them, so a test card worded as Serra's Emissary is
//! ("You and creatures you control have protection from the chosen card type") is played against the real dungeon.
use std::sync::OnceLock;

use cantrip_engine::*;
use cantrip_mechanics::{choose, protection};
use cantrip_script::{GameScript, run_on};

fn choose_a_card_type(g: &mut dyn cantrip_api::Game, entering: &mut Entering) -> Result<(), Suspend> {
    choose::option_as_enters(g, entering, &WARDEN, 0..CardType::WORDS.len() as u8)
}
fn creatures_you_control(q: &dyn LayerQuery, source: ObjectId, object: ObjectId, so_far: &Chars) -> bool {
    so_far.is(CardType::Creature) && q.state().obj(object).controller == q.state().obj(source).controller
}
static WARDEN: CardDef = CardDef {
    name: "Probe Type Warden",
    oracle: true,
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    enters: Some(choose_a_card_type),
    labels: CardType::WORDS,
    player_protection: &[protection::YOU_HAVE_PROTECTION_FROM_THE_CHOSEN_CARD_TYPE],
    statics: &[static_ability(
        Layer::Ability,
        creatures_you_control,
        protection::from_chosen_card_type_apply,
        "Creatures you control have protection from the chosen card type.",
    )],
    ..CardDef::BLANK
};

/// Bot1, with two creatures, takes the initiative on turn 1 and walks the Undercity, a room each of its upkeeps, against a Bot2
/// whose Warden chose `word` and a Bot3 with nothing: `rooms` is what is asked of it from its upkeep of turn 4 on. Two creatures
/// and two unprotected players, as a room with one legal target takes it without a question.
fn walk(word: &str, rooms: &str) {
    static TABLE: OnceLock<CardTable> = OnceLock::new();
    let table = TABLE.get_or_init(|| CardTable::new(cantrip_cards::all().into_iter().chain([&WARDEN])));
    let text = format!(
        "[Bot1 Deck]
Mountain
Mox Ruby
Mox Pearl
Mox Sapphire
Caves of Chaos Adventurer
Memnite
Island x4
Forest
Mountain x12

[Bot2 Deck]
Probe Type Warden
Forest x22

[Bot3 Deck]
Forest x23

[Actions]
Bot1.Hand.Mountain.Play
Bot1.Hand.Memnite.Cast
Bot1.Hand.Mox Ruby.Cast
Bot1.Hand.Mox Pearl.Cast
Bot1.Hand.Mox Sapphire.Cast
Bot1.Battlefield.Mountain.Activate
Bot1.Battlefield.Mox Ruby.Activate
Bot1.Battlefield.Mox Pearl.Activate
Bot1.Battlefield.Mox Sapphire.Activate
Bot1.Hand.Caves of Chaos Adventurer.Cast
Bot1.Search(Forest)
[T2 Bot2.Main1]
Bot2.Hand.Probe Type Warden.Cast
Bot2.Modes({word})
[T4 Bot1.Upkeep]
Bot1.Modes(Forge)
{rooms}
"
    );
    let script = GameScript::parse(&text, "dungeon-protection").expect("parses");
    if let Err(failure) = run_on(&script, table) {
        panic!("{word}: {}", failure.report);
    }
}

#[test]
fn forge_cant_target_a_creature_with_protection_from_dungeons() {
    walk(
        "Dungeon",
        "! Bot1.Target(Bot2.Battlefield.Probe Type Warden)
Bot1.Target(Bot1.Battlefield.Memnite)
[T4 Bot1.Main1]
? Bot1.Battlefield.Memnite.Counters.PlusOnePlusOne = 2",
    );
}

#[test]
fn trap_cant_target_a_player_with_protection_from_dungeons() {
    walk(
        "Dungeon",
        "Bot1.Target(Bot1.Battlefield.Memnite)
[T7 Bot1.Upkeep]
Bot1.Modes(Trap)
! Bot1.Target(Bot2)
Bot1.Target(Bot3)
[T7 Bot1.Main1]
? Bot3.Life = 15
[Expect]
Bot2.Life = 20
Bot2.Battlefield.Probe Type Warden.ChosenOption = Dungeon
Bot1.Battlefield.Memnite.Counters.PlusOnePlusOne = 2",
    );
}

#[test]
fn arena_cant_target_a_creature_with_protection_from_dungeons() {
    walk(
        "Dungeon",
        "Bot1.Target(Bot1.Battlefield.Memnite)
[T7 Bot1.Upkeep]
Bot1.Modes(Arena)
! Bot1.Target(Bot2.Battlefield.Probe Type Warden)
Bot1.Target(Bot1.Battlefield.Memnite)
[T7 Bot1.Main1]
? Bot1.Battlefield.Memnite.GoadedBy = Bot1",
    );
}

#[test]
fn the_same_rooms_target_what_has_protection_from_another_type() {
    for word in ["Creature", "Plane"] {
        walk(
            word,
            "Bot1.Target(Bot2.Battlefield.Probe Type Warden)
[T7 Bot1.Upkeep]
Bot1.Modes(Trap)
Bot1.Target(Bot2)
[T7 Bot1.Main1]
? Bot2.Life = 15
[Expect]
Bot2.Battlefield.Probe Type Warden.Counters.PlusOnePlusOne = 2",
        );
        walk(
            word,
            "Bot1.Target(Bot1.Battlefield.Memnite)
[T7 Bot1.Upkeep]
Bot1.Modes(Arena)
Bot1.Target(Bot2.Battlefield.Probe Type Warden)
[T7 Bot1.Main1]
? Bot2.Battlefield.Probe Type Warden.GoadedBy = Bot1",
        );
    }
}
