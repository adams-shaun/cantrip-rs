//! A `Spend:` unit no question takes - the pool pays the cost one way only, so the engine asks nothing (CR 601.2h) - must
//! agree with the mana the payment spent, as the history records it (`Event::ManaSpent`): its type, and the source it
//! names. The units are matched as a whole, in any order; one that disagrees fails its line once the cast is over, saying what
//! was spent in the words a unit is named by, what its source was as it made the mana among them (`SourceKind`, CR 106.3).

use cantrip_script::{GameScript, ScriptFailure, run};

/// Mox Emerald, Mox Jet and Mox Ruby cast (lines 12 to 14), the Moxen `tapped` names activated (lines 15 on), then Grizzly
/// Bears ({1}{G}) cast with `spend` - line 17 after two Moxen, 18 after three.
fn bears(tapped: &[&str], spend: &str) -> Result<(), ScriptFailure> {
    let taps: String = tapped.iter().map(|m| format!("Bot1.Battlefield.{m}.Activate\n")).collect();
    let text = format!(
        "[Bot1 Deck]\nMox Emerald\nMox Jet\nMox Ruby\nGrizzly Bears\nIsland x16\n\n[Bot2 Deck]\nIsland x20\n\n[Actions]\nBot1.Hand.Mox Emerald.Cast\nBot1.Hand.Mox Jet.Cast\nBot1.Hand.Mox Ruby.Cast\n{taps}Bot1.Hand.Grizzly Bears.Cast(Spend: {spend})\nBot1.Pass\nBot2.Pass\n\n[Expect]\nBot1.Battlefield.Grizzly Bears.Power = 2\n"
    );
    run(&GameScript::parse(&text, "unread-spend").unwrap()).map(|_| ())
}

const GREEN_AND_BLACK: [&str; 2] = ["Mox Emerald", "Mox Jet"];

#[test]
fn units_that_agree_with_a_payment_made_one_way_pass_in_any_order() {
    // {G}{B} pays {1}{G} one way only: nothing is asked.
    bears(&GREEN_AND_BLACK, "G, B").unwrap();
    bears(&GREEN_AND_BLACK, "B, G").unwrap();
    bears(&GREEN_AND_BLACK, "G from Mox Emerald, B from Mox Jet").unwrap();
}

#[test]
fn a_unit_that_disagrees_with_a_payment_made_one_way_fails_its_line() {
    let f = bears(&GREEN_AND_BLACK, "G, G").expect_err("one {G} was spent, and a {B}");
    assert!(
        f.message.contains("line 17: Bot1.Hand.Grizzly Bears.Cast(Spend: G, G) names Spend: G, G, which no question took")
            && f.message.contains("{G} ArtifactSource Artifact from Mox Emerald")
            && f.message.contains("{B} ArtifactSource Artifact from Mox Jet"),
        "{}",
        f.report
    );
}

#[test]
fn a_unit_naming_another_source_than_the_one_spent_fails_its_line() {
    let f = bears(&GREEN_AND_BLACK, "G from Mox Jet, B").expect_err("the {G} came from Mox Emerald");
    assert!(f.message.contains("line 17: ") && f.message.contains("names Spend: G from Mox Jet, B, which no question took"), "{}", f.report);
}

/// On turn 3 an Island's {U} floating (line 14), Lightning Bolt cast with `bolt` (line 15), and while it is paid Cascade
/// Bluffs' "{U/R}, {T}: Add {R}{R}" activated with `bluffs` (line 16): the Bluffs' cost takes the {U}, the Bolt an {R}.
fn bolt_with_bluffs(bolt: &str, bluffs: &str) -> Result<(), ScriptFailure> {
    let text = format!(
        "[Bot1 Deck]\nIsland\nCascade Bluffs\nLightning Bolt\nIsland x17\n\n[Bot2 Deck]\nIsland x20\n\n[Actions]\nBot1.Hand.Island.Play\n[T3 Bot1.Main1]\nBot1.Hand.Cascade Bluffs.Play\nBot1.Battlefield.Island.Activate\nBot1.Hand.Lightning Bolt.Cast(Bot2; Spend: {bolt})\nBot1.Battlefield.Cascade Bluffs.Activate(Ability: {{U/R}}, {{T}}; Colors: Red, Red; Spend: {bluffs})\nBot1.Pass\nBot2.Pass\n\n[Expect]\nBot2.Life = 17\n"
    );
    run(&GameScript::parse(&text, "unread-spend").unwrap()).map(|_| ())
}

#[test]
fn each_line_s_units_are_matched_with_what_its_own_payment_spent() {
    bolt_with_bluffs("R", "U").unwrap();
    // The {U} and the {R} were both spent in the cast, but not on what these lines name them for.
    let f = bolt_with_bluffs("U", "R").expect_err("the Bolt was paid with {R}, the Bluffs' cost with {U}");
    assert!(
        f.message.contains("line 15: Bot1.Hand.Lightning Bolt.Cast(Bot2; Spend: U) names Spend: U, which no question took")
            && f.message.contains("the mana the payment spent")
            && f.message.contains("it spent {R}"),
        "{}",
        f.report
    );
    let f = bolt_with_bluffs("R", "R").expect_err("the Bluffs' cost was paid with {U}");
    assert!(
        f.message.contains("line 16: ") && f.message.contains("the mana the mana cost of Cascade Bluffs's mana ability spent") && f.message.contains("it spent {U} BasicLand from Island"),
        "{}",
        f.report
    );
}

#[test]
fn a_unit_left_over_once_the_payment_asked_for_what_it_needs_fails_its_line() {
    // {G}{B}{R} pays {1}{G} more than one way: the {G} and the {B} are asked for, the {R} never is, nor spent.
    bears(&["Mox Emerald", "Mox Jet", "Mox Ruby"], "G, B").unwrap();
    let f = bears(&["Mox Emerald", "Mox Jet", "Mox Ruby"], "G, B, R").expect_err("the {R} is left in the pool");
    assert!(f.message.contains("line 18: ") && f.message.contains("names Spend: R, which no question took"), "{}", f.report);
}
