//! A player may concede at any time (CR 104.3a), so at any question, whoever is asked it, and the game goes on without them
//! (CR 800.4). A fixed list of three-player scenarios, each played up to its own concession and on from there by the runner's
//! defaults: at every question but a priority with nothing on the stack, each player in turn concedes in a copy of the game,
//! which then plays on for a while, once taking what it may decline and once declining it. Whatever the question, the game
//! goes on or is over, every question has an answer the engine takes, nobody who left is asked anything, and nothing of
//! theirs is left in any zone or on the stack. What the right outcome is, each scenario says of its own concession.

use std::path::Path;

use cantrip_engine::*;
use cantrip_script::parse::{ScriptStep, ScriptVerb};
use cantrip_script::{Advance, GameScript, Intent, Scripted};

/// How many questions the game plays on for after a concession.
const ON: usize = 40;

/// A table that answers for a game it is handed (`Scripted::game`), its script having no lines, so that every answer is the
/// runner's default.
fn bystander(game: Game) -> Scripted {
    let decks = "[Bot1 Deck]\nIsland x20\n\n[Bot2 Deck]\nIsland x20\n\n[Actions]\n";
    let script = GameScript::parse(decks, "bystander").unwrap_or_else(|e| panic!("{e}"));
    let mut table = Scripted::deal(script).unwrap_or_else(|f| panic!("{}", f.report));
    *table.game() = game;
    table
}

/// Nothing of a player who has left the game is in it (CR 800.4a).
fn gone(g: &Game) -> Result<(), String> {
    let s = &g.state;
    let left = |p: PlayerId| s.player(p).lost;
    for zone in &s.zones {
        for &id in zone.iter() {
            let o = s.obj(id);
            let held = [ZoneKind::Battlefield, ZoneKind::PhasedOut, ZoneKind::Stack].iter().any(|&z| o.zone.is(z)) && left(o.controller);
            if left(o.owner) || held {
                return Err(format!("{} is still in {:?}, its owner {:?}, its controller {:?}", g.known_name(id), o.zone, o.owner, o.controller));
            }
        }
    }
    if let Some(item) = s.stack.iter().find(|i| left(i.controller)) {
        return Err(format!("{}'s spell or ability is still on the stack", g.known_name(item.object)));
    }
    Ok(())
}

/// The game from here on without `player`, who concedes at the question waiting.
fn goes_on_without(game: &Game, player: PlayerId, declining: bool) -> Result<(), String> {
    let mut fork = game.fork_for_search();
    fork.concede(player);
    let mut table = bystander(fork);
    for _ in 0..ON {
        if !table.game().state.player(player).lost {
            return Err("they are back in the game".into());
        }
        if table.game().is_over() {
            return Ok(());
        }
        let Some(request) = table.game().pending().cloned() else { return Err("nothing is asked, and the game is not over".into()) };
        let asked = format!("{:?} asked {:?}", request.player, request.kind);
        if table.game().state.player(request.player).lost {
            return Err(format!("{asked}, who has left the game"));
        }
        if matches!(request.kind, RequestKind::Priority { .. }) {
            gone(table.game())?;
        }
        let other = match request.kind {
            _ if declining && request.may_cancel => Some(Answer::Cancel),
            RequestKind::May { .. } if !declining => Some(Answer::Yes),
            RequestKind::Priority { .. } => Some(Answer::Pass),
            _ => None,
        };
        if let Some(answer) = other {
            table.game().answer(request.id, request.player, answer).map_err(|e| format!("{asked}: {e:?}"))?;
            continue;
        }
        let everyone = table.game().state.seats().collect::<Vec<_>>();
        // The runner answers no payment its script has no line for, and may mean an answer the engine doesn't take: no finding
        // where the question may be cancelled.
        let default = match table.advance(&everyone) {
            Ok(Advance::Ask(expected)) => table.answered(expected.intent),
            Ok(_) => return Err(format!("{asked}, and the runner goes no further")),
            Err(failure) => Err(failure),
        };
        if let Err(failure) = default
            && (!request.may_cancel || table.game().answer(request.id, request.player, Answer::Cancel).is_err())
        {
            return Err(format!("{asked}: {}", failure.message));
        }
    }
    Ok(())
}

fn at_every_question(name: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios").join(format!("{name}.cantrip"));
    let mut script = GameScript::load(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
    let concedes = |step: &ScriptStep| matches!(step, ScriptStep::Action(a) if a.verb == ScriptVerb::Concede);
    let own = script.steps.iter().position(concedes).unwrap_or_else(|| panic!("{name}: nobody concedes"));
    script.steps.truncate(own);
    let mut table = Scripted::deal(script).unwrap_or_else(|f| panic!("{}", f.report));
    let everyone: Vec<PlayerId> = table.game().state.seats().collect();
    let mut wrong = Vec::new();
    while let Advance::Ask(expected) = table.advance(&everyone).unwrap_or_else(|f| panic!("{}", f.report)) {
        let kind = &expected.request.kind;
        let quiet = matches!(kind, RequestKind::Priority { .. }) && table.game().state.stack.is_empty();
        for &player in everyone.iter().filter(|_| !quiet) {
            for declining in [false, true] {
                let game: &Game = table.game();
                let went = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| goes_on_without(game, player, declining)));
                let trouble = match went {
                    Ok(Ok(())) => continue,
                    Ok(Err(trouble)) => trouble,
                    Err(_) => "the engine panicked".into(),
                };
                wrong.push(format!("{player:?} concedes as {:?} is asked {kind:?}: {trouble}", expected.request.player));
            }
        }
        if let Intent::Undo = expected.intent { panic!("{name} takes mana back") }
        table.answered(expected.intent).unwrap_or_else(|f| panic!("{}", f.report));
    }
    assert!(wrong.is_empty(), "{name}:\n{}", wrong.join("\n"));
}

macro_rules! scenarios {
    ($($test:ident: $name:literal,)*) => { $(#[test] fn $test() { at_every_question($name); })* };
}

scenarios! {
    a_new_target: "deflecting-swat-turns-the-right-spell-after-one-under-it-leaves-the-stack-with-its-controller",
    one_target_changed: "spellskite-changes-the-right-spells-target-after-one-under-it-leaves-with-its-controller",
    targets_an_opponent_chooses: "preachers-target-is-of-another-opponents-choice-when-the-one-choosing-it-concedes",
    the_only_target_left: "bolt-bend-sends-a-spell-to-the-only-player-left-when-the-other-concedes-as-the-target-is-chosen",
    a_cast_and_its_x: "cruelclaws-heist-the-cast-of-a-card-whose-owner-concedes-as-x-is-announced-is-taken-back",
    a_casts_payment: "a-player-who-concedes-as-a-creature-sacrificed-to-plumb-the-forbidden-is-replaced-has-cast-nothing",
    a_cast_during_a_resolution: "vaan-the-cast-is-taken-back-when-the-cards-owner-concedes-as-the-sacrifice-for-it-is-replaced",
    a_triggered_ability_with_modes: "deceiver-exarchs-modes-are-those-left-with-a-target-when-an-opponent-concedes-as-one-is-chosen",
    damage_divided_as_it_is_cast: "pyrokinesis-divides-nothing-once-the-only-creatures-controller-concedes-as-it-is-divided",
    a_library_looked_at: "jace-the-mind-sculptor-the-next-player-picks-who-decides-for-its-controller-who-concedes",
    cards_arranged: "sleight-of-hand-nobody-arranges-the-cards-of-a-player-who-concedes-as-they-look-at-them",
    a_choice_with_a_rule_of_its_own: "ensign-pavel-chekov-chooses-among-the-cards-of-the-opponents-left-when-one-concedes",
    an_auras_host: "show-and-tell-leaves-an-aura-in-hand-when-all-it-could-enchant-leaves-as-its-host-is-chosen",
    what_two_cards_enter_as: "two-clones-put-in-together-are-chosen-for-again-when-the-creature-one-would-copy-leaves",
    which_of_two_enters_first: "second-sunrise-asks-again-which-of-two-enters-first-when-a-player-concedes-at-the-question",
    what_two_tokens_choose: "two-painters-servant-tokens-enter-untapped-when-authority-of-the-consuls-leaves-between-their-colors",
    attackers: "ursine-monstrosity-need-not-attack-once-the-player-it-had-to-attack-concedes",
    blockers: "a-menacing-attacker-need-not-be-blocked-once-one-of-the-two-blockers-it-takes-leaves-the-game",
    combat_damage: "combat-damage-is-divided-anew-when-the-owner-of-a-blocker-concedes-as-it-is",
    cleanup: "a-hand-is-discarded-to-seven-once-cursed-racks-owner-concedes-as-it-is",
    untapping: "winter-orb-limits-no-untap-once-its-owner-concedes-as-the-land-is-chosen",
    the_legend_rule: "the-legend-rules-check-begins-again-when-a-player-concedes-as-the-legend-is-chosen",
    a_commander: "a-commander-is-still-asked-about-when-a-player-concedes-as-its-owner-is-asked",
    mulligans: "a-player-who-concedes-having-mulliganed-draws-no-new-hand",
}
