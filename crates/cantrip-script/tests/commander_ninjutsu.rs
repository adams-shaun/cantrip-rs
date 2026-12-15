//! Commander ninjutsu (CR 702.49d): ninjutsu that also functions while the card is in the command zone. Its card, Yuriko,
//! the Tiger's Shadow, is not in the engine yet, so this is a test-only commander built with the keyword's shared mechanics
//! (`ninjutsu::commander_ninjutsu`), played from the command zone of a Commander game.

use cantrip_engine::*;
use cantrip_mechanics::ninjutsu::commander_ninjutsu;
use cantrip_script::GameScript;

/// "Commander ninjutsu {U}{B}", and nothing else.
static SHADOW: CardDef = CardDef {
    name: "Commander Ninjutsu Shadow",
    oracle: true,
    has_cost: true,
    cost: mana("{1}{U}{B}"),
    supertypes: Supertypes { basic: false, legendary: true, snow: false, world: false },
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(3),
    text: "Commander ninjutsu {U}{B}",
    abilities: &[commander_ninjutsu(mana("{U}{B}"), "Commander ninjutsu {U}{B}")],
    ..CardDef::BLANK
};

fn table() -> &'static CardTable {
    Box::leak(Box::new(CardTable::new(cards().cards.iter().copied().chain([&SHADOW]))))
}

/// A Commander game with the Shadow Bot1's commander: Bot1 has Mox Jet, Mox Sapphire and Ornithopter on the battlefield, and
/// Ornithopter attacks Bot2 alone on turn 3, unblocked; then `lines` are played in the declare blockers step, and `expect`
/// judged in the second main phase. With no unblocked attacker to return, in the first main phase, the ability's cost can't be
/// paid (CR 602.2b, 118.3), with the mana for it there: offered whatever it costs, it looks unpayable for the attacker it lacks
/// (`Cost: short`).
fn play(lines: &str, expect: &str) {
    let script = format!(
        "[Format]
Commander

[Bot1 Commander]
Commander Ninjutsu Shadow

[Bot1 Deck]
Mox Jet
Mox Sapphire
Ornithopter
Island x30

[Bot2 Deck]
Island x35

[Actions]
Bot1.Hand.Mox Jet.Cast
Bot1.Pass
Bot1.Hand.Mox Sapphire.Cast
Bot1.Pass
Bot1.Hand.Ornithopter.Cast
Bot1.Pass
[T3 Bot1.Main1]
! Bot1.Command.Commander Ninjutsu Shadow.Activate(Ability: Commander ninjutsu; Cost: short)
Bot1.Attack(Ornithopter > Bot2)
[T3 Bot1.Blockers]
{lines}
[T3 Bot1.Main2]

[Expect]
Turn = 3
{expect}
"
    );
    let script = GameScript::parse(&script, "commander ninjutsu").expect("parses");
    cantrip_script::run_on(&script, table()).map_err(|f| f.report).expect("plays");
}

/// From the command zone (CR 702.49d): {U}{B} and the unblocked Ornithopter returned to its owner's hand put the commander
/// onto the battlefield tapped and attacking Bot2, whom the Ornithopter attacked (CR 702.49c), and it deals its 1. That is no
/// cast: the commander tax counts no cast (CR 903.8), and the card stays a commander (CR 903.3).
#[test]
fn commander_ninjutsu_puts_the_commander_onto_the_battlefield_from_the_command_zone() {
    play(
        "Bot1.Battlefield.Mox Jet.Activate
Bot1.Battlefield.Mox Sapphire.Activate
Bot1.Command.Commander Ninjutsu Shadow.Activate(Ability: Commander ninjutsu)
Bot1.Choose(Ornithopter)
? Bot1.Command.Count = 1
? Bot1.Battlefield.Ornithopter = (absent)
Bot1.Pass
[T3 Bot1.CombatDamage]
? Bot1.Battlefield.Commander Ninjutsu Shadow.Tapped = true
? Combat.Attackers = Commander Ninjutsu Shadow > Bot2
? Bot1.Command.Count = 0",
        "Bot2.Life = 39
Bot1.Commanders = Commander Ninjutsu Shadow
Bot1.Commander.Commander Ninjutsu Shadow.CastCount = 0
Bot1.Commander.Commander Ninjutsu Shadow.DamageTo.Bot2 = 1
Bot1.Mana = ",
    );
}
