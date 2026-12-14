//! A triggered ability whose trigger condition says "for the first time" ("whenever you gain life for the first time each turn",
//! "whenever this creature attacks for the first time each turn") triggers once for the events of one time that are the first
//! (CR 603.2, 603.2c; Vanguard Seraph's and Cat Collector's rulings): its trigger condition is made with
//! `Trigger::for_the_first_time`. Held here to the words, so a matcher that only asks the history whether anything came before,
//! which several events at one time each answer alike, fails here rather than triggering once for each of them.

use cantrip_api::*;

/// Whether the trigger condition of a triggered ability's text - its words before the first comma, after an ability word's
/// dash - says "for the first time". "If it's the first time" is an intervening "if" (CR 603.4) and is not one.
fn says_for_the_first_time(text: &str) -> bool {
    let text = text.to_ascii_lowercase().replace('\u{2014}', "-");
    let condition = text.split(", ").find(|clause| clause.contains("when")).unwrap_or_default();
    condition.contains("for the first time")
}

#[test]
fn the_reader_reads_the_printed_forms() {
    for (text, says) in [
        ("Whenever you gain life for the first time each turn, surveil 1.", true),
        ("Valiant \u{2014} Whenever this creature becomes the target of a spell or ability you control for the first time each turn, scry 1.", true),
        ("When you cast a spell with the chosen name for the first time this turn, draw two cards.", true),
        ("Whenever one or more counters are put on a creature you control, if it's the first time counters have been put on that creature this turn, put a +1/+1 counter on that creature.", false),
        ("Whenever you gain life, put a +1/+1 counter on this creature.", false),
    ] {
        assert_eq!(says_for_the_first_time(text), says, "{text}");
    }
}

#[test]
fn for_the_first_time_is_one_trigger_for_the_events_of_one_time() {
    let table = CardTable::new(cantrip_cards::all());
    let mut wrong = Vec::new();
    let mut found = 0;
    for card in &table.cards {
        for a in card.abilities.iter().chain(card.delayed) {
            let AbilityDef::Triggered(t) = a else { continue };
            // A chapter ability's text may quote the delayed one it creates, which is listed on its own.
            if t.chapter == 0 && says_for_the_first_time(t.text) {
                found += 1;
                if !t.once_per_batch {
                    wrong.push(format!("{}: \"{}\"", card.name, t.text));
                }
            }
        }
    }
    assert!(found > 0, "no trigger condition read as \"for the first time\"");
    assert!(wrong.is_empty(), "\"for the first time\" triggers made without Trigger::for_the_first_time:\n{}", wrong.join("\n"));
}
