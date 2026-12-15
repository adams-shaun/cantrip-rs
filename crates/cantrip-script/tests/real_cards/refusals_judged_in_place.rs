//! A refusal holds only where what it names could have been offered or asked (#3818). A refused play, cast or activation
//! of a card in a zone fails as proving nothing when no object of that name is there - the permanent still on the stack, the
//! card never there - and a bare `! Bot1.Choose` judged at its player's priority fails as proving nothing when the spell or
//! ability its window put on the stack is still waiting there and nothing before it could have asked a choice of cards.

use cantrip_script::{GameScript, ScriptFailure, run};

/// Bot1 holds a Mountain, a Mox Ruby, Zuran Orb, two Lightning Bolts and two Plains; `actions` from line 16; Bot2 at `life`
/// at the end, starting at `start`.
fn play(actions: &str, start: i32, life: i32) -> Result<(), ScriptFailure> {
    let text = format!(
        "[Bot1 Deck]\nMountain\nMox Ruby\nZuran Orb\nLightning Bolt x2\nPlains x2\nIsland x15\n\n[Bot2 Deck]\nIsland x20\n\n[Life]\nBot2: {start}\n\n[Actions]\n{actions}\n\n[Expect]\nBot2.Life = {life}\n"
    );
    run(&GameScript::parse(&text, "refusals-judged-in-place").unwrap()).map(|_| ())
}

fn failure(actions: &str, life: i32) -> ScriptFailure {
    play(actions, 20, life).expect_err("a refusal that proves nothing")
}

#[test]
fn a_refused_activation_of_a_permanent_still_on_the_stack_proves_nothing() {
    let f = failure("Bot1.Hand.Zuran Orb.Cast\n! Bot1.Battlefield.Zuran Orb.Activate", 20);
    assert!(
        f.message.contains("line 17: ! Bot1.Battlefield.Zuran Orb.Activate proves nothing: no Zuran Orb is on the battlefield: one is on the stack"),
        "{}",
        f.report
    );
}

#[test]
fn the_same_refusal_judged_once_the_permanent_has_resolved_holds() {
    // No land to sacrifice: the Orb's ability is refused for its cost, with the Orb on the battlefield - offered whatever it
    // costs, it looks unpayable (`Cost: short`).
    play("Bot1.Hand.Zuran Orb.Cast\nBot1.Pass\n! Bot1.Battlefield.Zuran Orb.Activate(Cost: short)", 20, 20).unwrap();
}

#[test]
fn a_refused_cast_from_a_zone_the_card_is_not_in_proves_nothing() {
    let f = failure("! Bot1.Graveyard.Lightning Bolt.Cast(Bot2)", 20);
    assert!(
        f.message.contains("line 16: ! Bot1.Graveyard.Lightning Bolt.Cast(Bot2) proves nothing: no Lightning Bolt is in a graveyard: they are in Bot1's hand (2)"),
        "{}",
        f.report
    );
}

#[test]
fn a_bare_choose_judged_with_the_spell_it_means_still_on_the_stack_proves_nothing() {
    let f = failure("Bot1.Hand.Mountain.Play\nBot1.Battlefield.Mountain.Activate\nBot1.Hand.Lightning Bolt.Cast(Bot2)\n! Bot1.Choose", 17);
    assert!(f.message.contains("line 19: ! Bot1.Choose proves nothing: Lightning Bolt is still on the stack"), "{}", f.report);
}

#[test]
fn a_bare_choose_judged_after_the_spell_resolves_holds() {
    play("Bot1.Hand.Mountain.Play\nBot1.Battlefield.Mountain.Activate\nBot1.Hand.Lightning Bolt.Cast(Bot2)\nBot1.Pass\n! Bot1.Choose", 20, 17).unwrap();
}

#[test]
fn a_bare_choose_after_an_activation_whose_cost_chooses_still_judges_that_cost() {
    // Zuran Orb's "Sacrifice a land" is a cost that chooses (CR 602.2b): the refusal written right after the activation is
    // about that cost, judged as it is paid, though the ability will still be on the stack at the next priority.
    let f = play(
        "Bot1.Hand.Plains.Play\nBot1.Hand.Zuran Orb.Cast\nBot1.Pass\nBot1.Battlefield.Zuran Orb.Activate(Sacrifice: Plains)\n! Bot1.Choose\nBot1.Pass",
        20,
        20,
    )
    .expect_err("the sacrifice is a choice of cards");
    assert!(f.message.contains("line 20 says ! Bot1.Choose, but the player was asked that question"), "{}", f.report);
}

#[test]
fn a_bare_choose_straight_after_a_land_play_whose_trigger_waits_proves_nothing() {
    let text = "[Bot1 Deck]\nBoros Garrison\nPlains x14\n\n[Bot2 Deck]\nIsland x20\n\n[Actions]\nBot1.Hand.Boros Garrison.Play\n! Bot1.Choose\n\n[Expect]\nBot2.Life = 20\n";
    let f = run(&GameScript::parse(text, "refusals-judged-in-place").unwrap()).map(|_| ()).expect_err("the trigger asks as it resolves");
    assert!(f.message.contains("line 10: ! Bot1.Choose proves nothing: Boros Garrison is still on the stack"), "{}", f.report);
}

/// Grizzly Bears enchanted with Curiosity ("whenever enchanted creature deals damage to an opponent, you may draw a card")
/// attack Bot2 at `life` on turn 3; the script ends with `tail`: passes, then `! Bot1.Accept` (line 30 after one pass).
fn curiosity(life: i32, tail: &str) -> ScriptFailure {
    let text = format!(
        "[Bot1 Deck]\nMox Emerald\nMox Jet\nMox Sapphire\nGrizzly Bears\nCuriosity\nIsland x15\n\n[Bot2 Deck]\nIsland x20\n\n[Life]\nBot2: {life}\n\n[Actions]\nBot1.Hand.Mox Emerald.Cast\nBot1.Hand.Mox Jet.Cast\nBot1.Hand.Mox Sapphire.Cast\nBot1.Battlefield.Mox Emerald.Activate\nBot1.Battlefield.Mox Jet.Activate\nBot1.Hand.Grizzly Bears.Cast\nBot1.Pass\nBot1.Battlefield.Mox Sapphire.Activate\nBot1.Hand.Curiosity.Cast(Grizzly Bears)\nBot1.Pass\n[T3 Bot1.DeclareAttackers]\nBot1.Attack(Grizzly Bears > Bot2)\n[T3 Bot1.DeclareBlockers]\n{tail}\n! Bot1.Accept\n\n[Expect]\nBot2.Life = {}\n",
        (life - 2).max(0)
    );
    run(&GameScript::parse(&text, "refusals-judged-in-place").unwrap()).map(|_| ()).expect_err("Curiosity triggers on the damage")
}

#[test]
fn a_bare_refusal_of_a_trigger_the_game_s_end_cut_off_proves_nothing() {
    // The game ends as state-based actions are checked (CR 704.3, 104.4), before Curiosity's trigger is put on the stack: the
    // "may" it would ask was never reached, so the refusal holds for nothing.
    let f = curiosity(2, "Bot1.Pass");
    assert!(f.message.contains("line 30: ! Bot1.Accept proves nothing: the game ended with a triggered ability still to come"), "{}", f.report);
    // The control: with Bot2 alive the trigger goes on the stack, and once it resolves its "may" is asked.
    let f = curiosity(20, "Bot1.Pass\nBot1.Pass\nBot2.Pass");
    assert!(f.message.contains("line 32 says ! Bot1.Accept, but the player was asked that question"), "{}", f.report);
}

#[test]
fn a_bare_refusal_still_waiting_as_the_game_ends_holds() {
    play("Bot1.Hand.Mountain.Play\nBot1.Battlefield.Mountain.Activate\nBot1.Hand.Lightning Bolt.Cast(Bot2)\nBot1.Pass\nBot2.Pass\n! Bot2.Choose", 3, 0).unwrap();
}

/// Three players: Bot1 attacks Bot2 with one Memnite and Bot3 with the other; Bot2 and Bot3 each have an Ornithopter. Bot2's
/// question offers only the Memnite attacking Bot2 (CR 802.4a); `refusal` (line 23) is judged there, then Bot2 blocks it.
fn two_defenders(refusal: &str) -> Result<(), ScriptFailure> {
    let text = format!(
        "[Bot1 Deck]\nMemnite\nMemnite\nPlains x20\n\n[Bot2 Deck]\nOrnithopter\nPlains x20\n\n[Bot3 Deck]\nOrnithopter\nPlains x20\n\n[Actions]\nBot1.Hand.Memnite.Cast\nBot1.Hand.Memnite.Cast\n[T2 Bot2.Main1]\nBot2.Hand.Ornithopter.Cast\n[T3 Bot3.Main1]\nBot3.Hand.Ornithopter.Cast\n[T4 Bot1.DeclareAttackers]\nBot1.Attack(Memnite#1 > Bot2; Memnite#2 > Bot3)\n{refusal}\nBot2.Block(Ornithopter > Bot1.Battlefield.Memnite#1)\n[T4 Bot1.Main2]\n\n[Expect]\nBot2.Life = 20\nBot3.Life = 19\n"
    );
    run(&GameScript::parse(&text, "refusals-judged-in-place").unwrap()).map(|_| ())
}

#[test]
fn a_refused_block_of_a_creature_attacking_another_defending_player_holds_only_for_a_real_pair() {
    // The Memnite attacking Bot3 is in Bot3's question, never Bot2's: refusing it to Bot2's Ornithopter holds.
    two_defenders("! Bot2.Block(Ornithopter > Bot1.Battlefield.Memnite#2)").unwrap();
    // An attacker named that no one is attacking with proves nothing.
    let f = two_defenders("! Bot2.Block(Ornithopter > Bot1.Battlefield.Ornithopter)").expect_err("no such attacker");
    assert!(f.message.contains("line 23: ! Bot2.Block(Ornithopter > Bot1.Battlefield.Ornithopter) proves nothing: the attacker must be in the question, or attacking another player"), "{}", f.report);
    // Nor does a blocker that is not the player's: Bot3's Ornithopter is no creature of Bot2's.
    let f = two_defenders("! Bot2.Block(Bot3.Battlefield.Ornithopter > Bot1.Battlefield.Memnite#2)").expect_err("not Bot2's creature");
    assert!(f.message.contains("proves nothing: the blocker must be an untapped creature of the defender"), "{}", f.report);
}

#[test]
fn a_refused_block_never_asked_judges_an_attacker_attacking_the_players_planeswalker() {
    // Bot1's Ornithopter (flying) attacks Bot2's Liliana of the Veil; Bot2's Memnite can't block it, so no question comes.
    // Bot2 is its defending player (CR 508.5): the refusal holds, judged at priority in the declare blockers step.
    let text = "[Bot1 Deck]\nOrnithopter\nIsland x20\n\n[Bot2 Deck]\nSwamp\nMox Jet\nMox Ruby\nLiliana of the Veil\nMemnite\nSwamp x16\n\n[Actions]\nBot1.Hand.Ornithopter.Cast\n[T2 Bot2.Main1]\nBot2.Hand.Swamp.Play\nBot2.Hand.Mox Jet.Cast\nBot2.Hand.Mox Ruby.Cast\nBot2.Hand.Memnite.Cast\nBot2.Battlefield.Swamp.Activate\nBot2.Battlefield.Mox Jet.Activate\nBot2.Battlefield.Mox Ruby.Activate\nBot2.Hand.Liliana of the Veil.Cast\n[T3 Bot1.DeclareAttackers]\nBot1.Attack(Ornithopter > Liliana of the Veil)\n! Bot2.Block(Memnite > Ornithopter)\n[T3 Bot1.Main2]\n\n[Expect]\nBot2.Battlefield.Liliana of the Veil.Counters.Loyalty = 3\n";
    run(&GameScript::parse(text, "refusals-judged-in-place").unwrap()).map(|_| ()).unwrap();
}
