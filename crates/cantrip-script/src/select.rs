//! Which scenarios use a card: what `corpus --card "Name"` runs and counts (scenarios/README.md, "One card's scenarios").
//!
//! A scenario uses a card when a section that gives a player cards - a `[BotN Deck]`, `[BotN Sideboard]`,
//! `[BotN Companion]`, `[BotN Commander]` or `[Basic Lands Outside]` - has a line that deals it: its whole name, or
//! either face's name for a double-faced card or either half's for a split card, as the deal reads a decklist
//! (`cantrip_engine::decklist_card`; an Adventure's, an Omen's or a meld pair's back face's name deals nothing). Every
//! card a game holds comes from those sections, so every line that plays the card is about one of them. A comment, an
//! expectation, a line about another card, or another card's name that holds this one's ("Grapeshot Catapult" for
//! Grapeshot) is no use of it.
//!
//! A card no line deals - one that only ever comes of other cards - is used by a scenario that deals every card it is
//! made of (`made_of`). In the content that is a meld card's combined back face (CR 713.1): Ragnarok, Divine
//! Deliverance exists only as Vanille, Cheerful l'Cie and Fang, Fearless l'Cie melded (CR 701.42a, 713.1b-c), so the
//! scenarios that deal both are its. A token is no card (CR 111.1), and a dungeon (CR 309) is written in code, not the
//! content, and brought into the game by venturing, which many cards do.

use std::path::{Path, PathBuf};

use crate::GameScript;

/// Every name a decklist may give the card by: its own and, for a double-faced card, each face's, for a split card each
/// half's. A name that deals no card is only itself.
pub fn names_reaching(card: &str) -> Vec<String> {
    let table = cantrip_engine::cards();
    let Ok(dealt) = cantrip_engine::decklist_card(table, card) else {
        return vec![card.to_string()];
    };
    let mut names: Vec<String> = table
        .cards
        .iter()
        .map(|def| def.name)
        .filter(|name| cantrip_engine::decklist_card(table, name) == Ok(dealt))
        .map(str::to_string)
        .collect();
    names.dedup();
    names
}

/// The cards a card only ever comes of, by name, sorted: for a meld card's combined back face, the two cards of its pair
/// (CR 713.1a: each names it as the card it melds into). None for any other card, which a line deals by its own name.
pub fn made_of(card: &str) -> Vec<String> {
    let table = cantrip_engine::cards();
    let Some(id) = table.find(card) else { return Vec::new() };
    let made = table.get(id).name;
    let mut parts: Vec<String> = table
        .cards
        .iter()
        .filter(|def| def.meld.is_some_and(|m| m.into.name == made))
        .map(|def| def.name.to_string())
        .collect();
    parts.sort();
    parts.dedup();
    parts
}

/// Whether a scenario uses the card: a line of a section that gives a player cards deals it, or deals every card it is
/// made of (the module's rule).
pub fn uses(script: &GameScript, card: &str) -> bool {
    let parts = made_of(card);
    deals(script, card) || (!parts.is_empty() && parts.iter().all(|part| deals(script, part)))
}

/// Whether a line of a section that gives a player cards deals the card, by any name a decklist may give it.
fn deals(script: &GameScript, card: &str) -> bool {
    let table = cantrip_engine::cards();
    let dealt = cantrip_engine::decklist_card(table, card).ok();
    script.cards().iter().any(|entry| {
        entry.eq_ignore_ascii_case(card) || dealt.is_some_and(|dealt| cantrip_engine::decklist_card(table, entry) == Ok(dealt))
    })
}

/// Why no scenario uses the card, in one line, and the status a `--card` run that found none exits with: 2 for a name
/// no card of the engine has (a misspelling, or a card not implemented yet - nothing can be run for it as named), 1 for a
/// card no scenario uses yet. Either is a run with no passing scenario, which is a failure to everything that reads one
/// (`card-land.py`'s gate, `card-check.py`'s scenarios check); `card-mutate.py` reads the `0 pass, 0 fail` before the
/// status, as "no scenarios".
pub fn why_none(card: &str) -> (String, i32) {
    let table = cantrip_engine::cards();
    // A meld card's combined back face is dealt by no line (`decklist_card` refuses it), and is made of its pair.
    if let Err(why) = cantrip_engine::decklist_card(table, card)
        && made_of(card).is_empty()
    {
        // A part of a card (an Adventure, an Omen) is named as what it is; a name no card has may be misspelt.
        let hint = if why.starts_with("no card is named") {
            ": a misspelling, or a card the engine does not have yet - `--card` takes a card's name, or either face's for a \
             double-faced card, or either half's for a split card"
        } else {
            ""
        };
        return (format!("{why}{hint}"), 2);
    }
    let name = table.find(card).map_or(card, |id| table.get(id).name);
    match made_of(card).as_slice() {
        [] => (format!("no scenario deals {name} yet: a card's scenarios are those whose decks deal it (scenarios/README.md, \
                        \"One card's scenarios\")"), 1),
        parts => (format!("no scenario deals all of {}, which {name} is made of: it is never dealt itself, and its scenarios \
                           are those that deal every one of them (scenarios/README.md, \"One card's scenarios\")",
                          parts.join(" and ")), 1),
    }
}

/// The scenarios of `dir` that use the card, sorted; with a file that does not parse among them when its text names the
/// card (whether it uses it cannot be told, and a run reports it as failing, so a broken scenario is seen). This is the
/// one way `tools/maintenance/card_scenarios.py` differs: with no parser to call a file broken, it reads the file's
/// sections as they stand and names it only if one deals the card - the corpus run its tools stand on still fails.
///
/// The files are first narrowed to those whose text holds one of the card's names, or of the cards it is made of, asked
/// of git (`git grep`, untracked files included): a fifth of a second where opening all 30,000 files took a minute or
/// two of every focused run. With no git to ask, every file is read for the names. Only those few are parsed.
pub fn scenarios_using(dir: &Path, card: &str) -> Vec<PathBuf> {
    let mut names = names_reaching(card);
    names.extend(made_of(card).iter().flat_map(|part| names_reaching(part)));
    let candidates = files_naming(dir, &names).unwrap_or_else(|| files_holding(dir, &names));
    let mut using: Vec<PathBuf> = candidates
        .into_iter()
        .filter(|path| match GameScript::load(path) {
            Ok(script) => uses(&script, card),
            Err(_) => true,
        })
        .collect();
    using.sort();
    using
}

/// The `.cantrip` files of `dir` whose text holds one of `names`, ignoring case, asked of git; `None` when git cannot
/// say (no git, not a repository). The names come back NUL-separated (`-z`), so a file name that is not ASCII comes back
/// as it is, never quoted and escaped as `core.quotepath` writes it on a line.
pub fn files_naming(dir: &Path, names: &[String]) -> Option<Vec<PathBuf>> {
    let mut grep = std::process::Command::new("git");
    grep.current_dir(dir).args(["grep", "-l", "-z", "-i", "-F", "--untracked"]);
    for name in names {
        grep.args(["-e", name]);
    }
    let out = grep.args(["--", "*.cantrip"]).output().ok()?;
    // git grep exits 1 when nothing matches, with nothing on stderr; anything else on failure is no answer.
    if !(out.status.success() || (out.status.code() == Some(1) && out.stderr.is_empty())) {
        return None;
    }
    Some(nul_separated(&out.stdout).into_iter().map(|file| dir.join(file)).collect())
}

/// The file names of `git grep -l -z`'s output.
fn nul_separated(out: &[u8]) -> Vec<String> {
    out.split(|&b| b == 0).filter(|name| !name.is_empty()).map(|name| String::from_utf8_lossy(name).into_owned()).collect()
}

/// `files_naming` without git: every `.cantrip` file of `dir` read for the names.
fn files_holding(dir: &Path, names: &[String]) -> Vec<PathBuf> {
    let names: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "cantrip"))
        .filter(|p| std::fs::read_to_string(p).is_ok_and(|text| {
            let text = text.to_lowercase();
            names.iter().any(|n| text.contains(n.as_str()))
        }))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(text: &str) -> GameScript {
        GameScript::parse(text, "test.cantrip").expect("parses")
    }

    const DECKS: &str = "[Bot1 Deck]\nMountain\n\n[Bot2 Deck]\nIsland\n\n[Actions]\n\n[Expect]\nBot1.Life = 20\n";

    #[test]
    fn a_card_named_only_in_a_comment_is_not_used() {
        let text = format!("# Grapeshot would copy itself here; it is no Grapeshot scenario.\n{DECKS}");
        assert!(!uses(&script(&text), "Grapeshot"));
    }

    #[test]
    fn a_card_whose_name_holds_the_card_s_is_another_card() {
        let text = "[Bot1 Deck]\nGrapeshot Catapult\n\n[Bot2 Deck]\nIsland\n";
        assert!(!uses(&script(text), "Grapeshot"));
        assert!(uses(&script(text), "Grapeshot Catapult"));
        let text = "[Bot1 Deck]\nAltar of the Wretched\n\n[Bot2 Deck]\nIsland\n";
        assert!(!uses(&script(text), "The Wretched"));
    }

    #[test]
    fn a_card_a_section_deals_is_used_by_any_count_and_case() {
        for deck in ["Grapeshot", "4 Grapeshot", "Grapeshot x2", "grapeshot"] {
            let text = format!("[Bot1 Deck]\nMountain\n{deck}\n\n[Bot2 Deck]\nIsland\n");
            assert!(uses(&script(&text), "Grapeshot"), "{deck}");
        }
        let text = "[Bot1 Deck]\nMountain\n\n[Bot2 Deck]\nIsland\n\n[Bot2 Sideboard]\nGrapeshot\n";
        assert!(uses(&script(text), "Grapeshot"));
    }

    #[test]
    fn either_face_of_a_double_faced_card_names_it() {
        let names = names_reaching("Concealing Curtains");
        assert!(names.iter().any(|n| n == "Concealing Curtains") && names.iter().any(|n| n == "Revealing Eye"), "{names:?}");
        let text = "[Bot1 Deck]\nRevealing Eye\n\n[Bot2 Deck]\nIsland\n";
        assert!(uses(&script(text), "Concealing Curtains"));
        assert_eq!(names_reaching("Grapeshot"), vec!["Grapeshot".to_string()]);
    }

    /// A split card has both halves' names (CR 709.4a), so a line naming either deals it; a meld pair's back face is no card
    /// (CR 713.1b), so a line naming it deals neither card of the pair.
    #[test]
    fn either_half_of_a_split_card_names_it_and_a_meld_result_names_no_card() {
        let names = names_reaching("Bedeck // Bedazzle");
        assert!(["Bedeck // Bedazzle", "Bedeck", "Bedazzle"].iter().all(|n| names.iter().any(|m| m == n)), "{names:?}");
        assert!(uses(&script("[Bot1 Deck]\nBedazzle\n\n[Bot2 Deck]\nIsland\n"), "Bedeck // Bedazzle"));
        assert_eq!(names_reaching("Fang, Fearless l'Cie"), vec!["Fang, Fearless l'Cie".to_string()]);
        assert!(!uses(&script("[Bot1 Deck]\nRagnarok, Divine Deliverance\n\n[Bot2 Deck]\nIsland\n"), "Fang, Fearless l'Cie"));
    }

    #[test]
    fn a_card_the_engine_does_not_know_is_its_name_alone() {
        let text = "[Bot1 Deck]\nNo Such Card Anywhere\n\n[Bot2 Deck]\nIsland\n";
        assert!(uses(&script(text), "no such card anywhere"));
        assert!(!uses(&script(text), "No Such Card"));
    }

    const RAGNAROK: &str = "Ragnarok, Divine Deliverance";

    #[test]
    fn a_meld_card_is_used_where_both_cards_of_its_pair_are_dealt() {
        assert_eq!(made_of(RAGNAROK), vec!["Fang, Fearless l'Cie".to_string(), "Vanille, Cheerful l'Cie".to_string()]);
        assert_eq!(made_of("ragnarok, divine deliverance"), made_of(RAGNAROK));
        assert!(made_of("Vanille, Cheerful l'Cie").is_empty() && made_of("Grapeshot").is_empty());
        let both = "[Bot1 Deck]\nVanille, Cheerful l'Cie\n\n[Bot2 Deck]\nIsland\n\n[Bot2 Sideboard]\n2 Fang, Fearless l'Cie\n";
        assert!(uses(&script(both), RAGNAROK));
        let one = "# Fang, Fearless l'Cie is not dealt.\n[Bot1 Deck]\nVanille, Cheerful l'Cie\n\n[Bot2 Deck]\nIsland\n";
        assert!(!uses(&script(one), RAGNAROK));
        assert!(uses(&script(one), "Vanille, Cheerful l'Cie"));
    }

    #[test]
    fn a_run_that_finds_nothing_says_why() {
        let (why, status) = why_none("No Such Card Anywhere");
        assert_eq!(status, 2);
        assert!(why.starts_with("no card is named \"No Such Card Anywhere\""), "{why}");
        let (why, status) = why_none("grapeshot");
        assert_eq!(status, 1);
        assert!(why.starts_with("no scenario deals Grapeshot yet"), "{why}");
        let (why, status) = why_none(RAGNAROK);
        assert_eq!(status, 1);
        assert!(why.starts_with("no scenario deals all of Fang, Fearless l'Cie and Vanille, Cheerful l'Cie, which Ragnarok"), "{why}");
        // An Adventure is no card a scenario's deck can deal: the run says whose it is.
        let (why, status) = why_none("Stomp");
        assert_eq!(status, 2);
        assert!(why.contains("Adventure of Bonecrusher Giant") && !why.contains("misspelling"), "{why}");
    }

    #[test]
    fn git_s_nul_separated_names_are_read_as_they_are() {
        let out = "troll-of-khazad-d\u{fb}m-swampcycles.cantrip\0grapeshot.cantrip\0".as_bytes();
        assert_eq!(nul_separated(out), vec!["troll-of-khazad-d\u{fb}m-swampcycles.cantrip", "grapeshot.cantrip"]);
    }

    /// A folder of scenarios in a repository of its own, the files untracked as a new scenario is.
    fn folder(files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cantrip-select-{}-{}", std::process::id(), files.len()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (name, text) in files {
            std::fs::write(dir.join(name), text).unwrap();
        }
        dir
    }

    #[test]
    fn a_scenario_whose_file_name_is_not_ascii_is_found_and_opened() {
        let troll = "[Bot1 Deck]\nTroll of Khazad-d\u{fb}m\n\n[Bot2 Deck]\nOrnithopter\n";
        let dir = folder(&[
            ("troll-of-khazad-d\u{fb}m-swampcycles.cantrip", troll),
            ("grapeshot.cantrip", "[Bot1 Deck]\nGrapeshot\n\n[Bot2 Deck]\nIsland\n"),
            ("grapeshot-catapult.cantrip", "# not Grapeshot\n[Bot1 Deck]\nGrapeshot Catapult\n\n[Bot2 Deck]\nIsland\n"),
            ("melded.cantrip", "[Bot1 Deck]\nVanille, Cheerful l'Cie\nFang, Fearless l'Cie\n\n[Bot2 Deck]\nIsland\n"),
            ("vanille.cantrip", "[Bot1 Deck]\nVanille, Cheerful l'Cie\n\n[Bot2 Deck]\nIsland\n"),
        ]);
        let init = std::process::Command::new("git").current_dir(&dir).args(["init", "-q"]).status();
        assert!(init.is_ok_and(|s| s.success()), "git init");
        let named = |files: Vec<PathBuf>| -> Vec<String> {
            files.iter().map(|p| { assert!(p.exists(), "{}", p.display()); p.file_name().unwrap().to_string_lossy().into_owned() }).collect()
        };
        assert_eq!(named(scenarios_using(&dir, "Ornithopter")), vec!["troll-of-khazad-d\u{fb}m-swampcycles.cantrip"]);
        assert_eq!(named(scenarios_using(&dir, "Grapeshot")), vec!["grapeshot.cantrip"]);
        assert_eq!(named(scenarios_using(&dir, RAGNAROK)), vec!["melded.cantrip"]);
        assert_eq!(named(scenarios_using(&dir, "Vanille, Cheerful l'Cie")), vec!["melded.cantrip", "vanille.cantrip"]);
        // What git found, its candidates, and what a folder read without git finds are the same files.
        let names = names_reaching("Grapeshot");
        let mut by_git = named(files_naming(&dir, &names).expect("git answers"));
        let mut by_reading = named(files_holding(&dir, &names));
        by_git.sort();
        by_reading.sort();
        assert_eq!(by_git, vec!["grapeshot-catapult.cantrip", "grapeshot.cantrip"]);
        assert_eq!(by_git, by_reading);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
