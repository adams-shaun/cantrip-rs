//! What a question is noted to have read (`cantrip_state::seen`), above the names placed on `Seen`, which have their tests
//! beside them: the characteristics the layers keep, with what each object's read; the check that holds an answer to its note
//! (`noted::hold`); and the source, where whoever answers a question of the position in their own words must note it.

use crate::{Cx, Game, Setup, StateCheck, counters, layers, noted};
use cantrip_api::*;
use cantrip_mechanics::statics::itself;
use cantrip_state::seen::{noting, unnoted};

const YOU: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);

const fn creature(name: &'static str, statics: &'static [StaticDef]) -> CardDef {
    CardDef { name, types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2), statics, ..CardDef::BLANK }
}

static LAND: CardDef = CardDef { name: "Noted Land", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };
static BEAR: CardDef = creature("Noted Bear", &[]);

fn counts_your_graveyard(view: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    let s = view.state();
    chars.power = Some(s.zone(Zone::graveyard(s.obj(source).controller)).len() as i32);
}

/// "This creature's power is equal to the number of cards in your graveyard."
static GOYF: CardDef = creature("Noted Goyf", &[static_ability(Layer::PtDefine, itself, counts_your_graveyard, "")]);

fn creatures(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, c: &Chars) -> bool {
    c.is(CardType::Creature)
}

fn one_more_for_life(view: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    if view.state().player(view.controller(source)).life >= 20 {
        chars.power = chars.power.map(|p| p + 1);
    }
}

/// "As long as you have 20 or more life, creatures get +1/+0."
static LORD: CardDef = creature("Noted Lord", &[static_ability(Layer::PtModify, creatures, one_more_for_life, "")]);

fn an_artifact_too(_: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    chars.types = chars.types.with(CardType::Artifact);
}

fn while_they_have_a_hand(view: &dyn LayerQuery, source: ObjectId, _: ObjectId, c: &Chars) -> bool {
    let s = view.state();
    c.is(CardType::Creature) && s.opponents(s.obj(source).controller).any(|p| !s.zone(Zone::hand(p)).is_empty())
}

/// "As long as an opponent has a card in hand, creatures are artifacts in addition to their other types."
static FOUNDRY: CardDef = creature("Noted Foundry", &[static_ability(Layer::Type, while_they_have_a_hand, an_artifact_too, "")]);

fn while_there_are_objects(view: &dyn LayerQuery, source: ObjectId, affected: ObjectId, _: &Chars) -> bool {
    source == affected && !view.state().objects.is_empty()
}

/// Its condition reads the state by a name nobody placed.
static PRYING: CardDef = creature("Noted Prying Eyes", &[static_ability(Layer::PtModify, while_there_are_objects, one_more_for_life, "")]);

fn another_type(view: &dyn LayerQuery, source: ObjectId, _: ObjectId, c: &Chars) -> bool {
    c.is(CardType::Creature) && view.state().battlefield().iter().any(|&id| id != source && view.chars(id).is(CardType::Artifact))
}

fn an_enchantment_too(_: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    chars.types = chars.types.with(CardType::Enchantment);
}

/// "As long as another permanent is an artifact, creatures are enchantments in addition to their other types": within layer 4 it
/// depends on what the Foundry does there (CR 613.8a).
static SHRINE: CardDef = creature("Noted Shrine", &[static_ability(Layer::Type, another_type, an_enchantment_too, "")]);

fn artifacts(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, c: &Chars) -> bool {
    c.is(CardType::Artifact)
}

/// "Artifacts are enchantments in addition to their other types": it depends on the Foundry too, and looks nowhere itself.
static GUILD: CardDef = creature("Noted Guild", &[static_ability(Layer::Type, artifacts, an_enchantment_too, "")]);

fn beside_a_goyf(view: &dyn LayerQuery, _: ObjectId, _: ObjectId, c: &Chars) -> bool {
    c.is(CardType::Creature) && view.state().battlefield().iter().any(|&id| view.chars(id).name == GOYF.name && view.chars(id).power == Some(0))
}

/// "As long as a Goyf has power 0, creatures get +1/+0 if you have 20 or more life": alone in its layer, so
/// its order is judged by nothing, and what it asks of the Goyf is asked within the layer.
static WATCHER: CardDef = creature("Noted Watcher", &[static_ability(Layer::PtModify, beside_a_goyf, one_more_for_life, "")]);

fn one_more_for_each_they_control(view: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    let you = view.controller(source);
    let theirs = view.state().battlefield().iter().filter(|&&id| view.controller(id) != you).count();
    chars.power = chars.power.map(|p| p + theirs as i32);
}

/// "Creatures get +1/+0 for each permanent your opponents control."
static ENVY: CardDef = creature("Noted Envy", &[static_ability(Layer::PtModify, creatures, one_more_for_each_they_control, "")]);

static BLADE: CardDef =
    CardDef { name: "Noted Blade", types: TypeSet::of(&[CardType::Artifact]), subtypes: SubtypeSet::of(&[Subtype::Equipment]), ..CardDef::BLANK };

fn game() -> Game {
    let cards: &'static CardTable = Box::leak(Box::new(CardTable::new([&LAND, &BEAR, &GOYF, &LORD, &FOUNDRY, &PRYING, &SHRINE, &ENVY, &BLADE, &GUILD, &WATCHER])));
    let mut g = Game::new(cards, &Setup { decks: vec![vec![cards.id_of(&LAND); 20]; 2], ..Default::default() });
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g
}

fn put(g: &mut Game, card: &'static CardDef) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(card), YOU, Zone::BATTLEFIELD));
    let timestamp = g.state.timestamp();
    g.state.update_obj(id, |o| o.timestamp = timestamp);
    g.state.zone_push(Zone::BATTLEFIELD, id);
    g.state.see_statics();
    id
}

/// What is read of every object whose characteristics are worked out.
fn itself_read(id: ObjectId) -> Note {
    let mut note = Note::default();
    note.add(Facets::RULES);
    note.add_object(id, Aspects::VALUES.and(Aspects::COUNTERS));
    note
}

#[test]
fn an_object_nothing_applies_to_is_read_alone() {
    let mut g = game();
    let bear = put(&mut g, &BEAR);
    assert_eq!(noting(|| g.chars(bear).power).1, itself_read(bear));
}

/// What an object's power is worked out from comes with its characteristics, and not with its types, which are settled before.
#[test]
fn a_power_brings_what_it_counts_and_a_type_does_not() {
    let mut g = game();
    let goyf = put(&mut g, &GOYF);
    let mut all = itself_read(goyf);
    all.add(Facets::zone(Zone::graveyard(YOU)));
    assert_eq!(noting(|| g.chars(goyf).power).1, all);
    let (types, note) = noting(|| Query::types(&g, goyf));
    assert!(types.has(CardType::Creature));
    assert_eq!(note, itself_read(goyf));
}

/// Another permanent's static ability is asked about each object, and what it reads is part of what that object is: its
/// source's row and the life total, and in layer 4 the hand its types depend on.
#[test]
fn a_static_ability_elsewhere_brings_what_it_reads() {
    let mut g = game();
    let (bear, lord, foundry) = (put(&mut g, &BEAR), put(&mut g, &LORD), put(&mut g, &FOUNDRY));
    let (chars, note) = noting(|| g.chars(bear));
    assert_eq!((chars.power, chars.is(CardType::Artifact)), (Some(3), true));
    assert!(note.facets().meets(Facets::life(YOU)) && !note.facets().meets(Facets::life(THEM)), "{note:?}");
    assert!(note.facets().meets(Facets::zone(Zone::hand(THEM))), "{note:?}");
    assert!(note.of(lord).meets(Aspects::HELD) && note.of(foundry).meets(Aspects::HELD), "{note:?}");
    let types = noting(|| Query::types(&g, bear)).1;
    assert!(types.facets().meets(Facets::zone(Zone::hand(THEM))) && !types.facets().meets(Facets::life(YOU)), "{types:?}");
}

/// What the layers kept is dropped, as by any write to what they read.
fn forget(g: &mut Game) {
    g.state.chars_epoch += 1;
}

/// The layers' pass is shared by everyone who asks about the position. What it kept while nobody was noting has no note, and is
/// worked out again for one who is; and an object's note is the same whoever asked first, and however often.
fn notes_do_not_depend_on_who_asked_before(cards: [&'static CardDef; 5]) {
    let mut g = game();
    let ids = cards.map(|card| put(&mut g, card));
    let fresh = ids.map(|id| {
        forget(&mut g);
        noting(|| g.chars(id))
    });
    for first in 0..ids.len() {
        for unnoted_before in [false, true] {
            forget(&mut g);
            if unnoted_before {
                ids.iter().for_each(|&id| _ = g.chars(id));
            }
            for at in (first..ids.len()).chain(0..first) {
                for _ in 0..2 {
                    assert_eq!(noting(|| g.chars(ids[at])), fresh[at], "from {first}, {at}, {unnoted_before}");
                }
            }
        }
    }
    let both = noting(|| ids.map(|id| g.chars(id))).1;
    let mut all = Note::default();
    fresh.iter().for_each(|(_, note)| all.add_all(note));
    assert_eq!(both, all);
}

#[test]
fn an_order_the_pass_kept_is_used_only_with_its_note() {
    notes_do_not_depend_on_who_asked_before([&BEAR, &GOYF, &LORD, &FOUNDRY, &SHRINE]);
}

#[test]
fn what_the_pass_kept_within_a_layer_is_used_only_with_its_note() {
    notes_do_not_depend_on_who_asked_before([&BEAR, &GOYF, &WATCHER, &LAND, &BLADE]);
}

/// Whether one static ability depends on another is judged on the objects it could apply to (CR 613.8a), so which those are is
/// part of what the order is.
#[test]
fn an_order_that_was_judged_brings_the_objects_it_was_judged_on() {
    let mut g = game();
    let (bear, land) = (put(&mut g, &BEAR), put(&mut g, &LAND));
    assert!(!noting(|| g.chars(bear)).1.facets().meets(Facets::zone(Zone::BATTLEFIELD)));
    put(&mut g, &FOUNDRY);
    put(&mut g, &GUILD);
    let note = noting(|| g.chars(bear)).1;
    assert!(note.facets().meets(Facets::zone(Zone::BATTLEFIELD)) && note.of(land).holds(Aspects::VALUES), "{note:?}");
}

#[test]
fn a_hone_counter_is_read_where_it_is() {
    let mut g = game();
    let (bear, blade, elsewhere) = (put(&mut g, &BEAR), put(&mut g, &BLADE), put(&mut g, &BLADE));
    g.state.update_obj(blade, |o| o.attached_to = Some(bear));
    g.check = StateCheck { depth: 1, resolving: Some(blade), ..StateCheck::NONE };
    let mut cx = Cx { g: &mut g, frame: 0, cursor: 0, mana_source: None, entering: None, lineage: vec![], damage: None, asked_at: None, doer: None, producing: None, reached: None };
    for equipment in [blade, elsewhere] {
        counters::put(&mut cx, equipment, CounterKind::Hone, 1, YOU, counters::How::Effect);
    }
    let (chars, note) = noting(|| g.chars(bear));
    assert_eq!(chars.power, Some(3));
    assert!(note.of(blade).holds(Aspects::COUNTERS.and(Aspects::REST)), "{note:?}");
    assert!(note.of(elsewhere).holds(Aspects::REST), "where another is attached is asked too: {note:?}");
}

#[test]
fn a_controller_a_static_ability_asks_for_is_read() {
    let mut g = game();
    let (bear, land, _) = (put(&mut g, &BEAR), put(&mut g, &LAND), put(&mut g, &ENVY));
    assert!(noting(|| g.chars(bear)).1.of(land).holds(Aspects::HELD));
}

#[test]
fn a_static_ability_that_reads_what_is_not_placed_reads_everything() {
    let mut g = game();
    let (bear, prying) = (put(&mut g, &BEAR), put(&mut g, &PRYING));
    assert!(noting(|| g.chars(prying)).1.is_everything());
    assert!(!noting(|| g.chars(bear)).1.is_everything(), "asked about the bear it says no before it looks");
    assert!(!noting(|| Query::types(&g, prying)).1.is_everything(), "its types are settled before it applies");
}

fn your_graveyard_is_empty(q: &dyn Query, asker: &Asker) -> bool {
    q.state().zone(Zone::graveyard(asker.controller)).is_empty()
}

/// Holds an answer to a note that has too little, once on the board it was given on and once where what was left out is another.
fn held(note: Note) {
    let mut g = game();
    let bear = put(&mut g, &BEAR);
    let asker = Asker { instance: None, source: bear, controller: YOU, by: None, spell: false };
    let hold = |g: &Game| noted::hold(g.cards, &g.state, bear, &note, your_graveyard_is_empty(g, &asker), || "whether your graveyard is empty".into());
    hold(&g);
    g.state.zone_push(Zone::graveyard(YOU), bear);
    hold(&g);
}

#[test]
#[should_panic(expected = "whether your graveyard is empty")]
fn an_answer_that_changes_while_nothing_it_noted_does_is_found() {
    held(itself_read(ObjectId(0)));
}

#[test]
fn an_answer_that_changes_with_what_it_noted_is_right() {
    let mut note = Note::default();
    note.add(Facets::zone(Zone::graveyard(YOU)));
    held(note);
}

/// The rules of the position are another once an effect begins, a permanent with a static ability enters, or its timestamp
/// changes (`Facets::RULES`).
#[test]
fn the_rules_are_others_once_what_gives_them_is() {
    let mut g = game();
    let bear = put(&mut g, &BEAR);
    let rules = |g: &Game| {
        let mut note = Note::default();
        note.add(Facets::RULES);
        note.print(&g.state, |h| layers::hash_rules(g.cards, &g.state, h)).expect("not everything")
    };
    let bare = rules(&g);
    g.state.update_obj(bear, |o| o.tapped = true);
    assert_eq!(rules(&g), bare);
    let lord = put(&mut g, &LORD);
    let with = rules(&g);
    assert_ne!(with, bare);
    g.state.update_obj(lord, |o| o.timestamp += 10);
    g.state.see_statics();
    assert_ne!(rules(&g), with);
    let before = rules(&g);
    let effect = ContinuousEffect { source: lord, controller: YOU, timestamp: 90, affected: bear, kind: EffectKind::Pump(1, 1), duration: Duration::EndOfTurn, words: Words::NONE };
    g.state.effect_push(effect);
    assert_ne!(rules(&g), before);
}

// --- The source ---------------------------------------------------------------------------------------------------------------

fn source(path: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(path);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}")).replace('\r', "")
}

fn sources(dir: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut dirs = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(dir)];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                found.push((path.to_string_lossy().replace('\\', "/"), std::fs::read_to_string(&path).unwrap().replace('\r', "")));
            }
        }
    }
    assert!(!found.is_empty());
    found
}

/// The functions with a body of the trait or implementation that begins at `text[at..]`, each with that body, comments left out.
fn functions(text: &str, at: usize) -> Vec<(String, String)> {
    let block = &text[at..at + text[at..].find("\n}").expect("an end")];
    let mut found = Vec::new();
    for part in block.split("\n    fn ").skip(1) {
        let name = part.split(['(', '<']).next().unwrap().to_string();
        // Its own lines: up to the first that ends it, at its indentation, or the first line where that is all of it.
        let first = part.lines().next().unwrap();
        let whole = if first.ends_with('}') || first.ends_with(';') { first } else { part.split("\n    }").next().unwrap() };
        let code: String = whole.lines().map(|l| l.split("//").next().unwrap()).collect::<Vec<_>>().join("\n");
        if let Some(body) = code.find('{') {
            found.push((name, code[body + 1..].to_string()));
        }
    }
    found
}

/// What reads the state past `Seen`: a field or the history the implementor holds, or the position as it is. `name` handed on to
/// what it stands before is no read of its own.
fn reads_past_seen(name: &str, body: &str) -> bool {
    let body = &body.replace(&format!("self.q.{name}("), "(");
    body.match_indices("self.").any(|(i, _)| {
        let rest = &body[i + 5..];
        let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        let called = rest[name.len()..].starts_with('(');
        match name.as_str() {
            // What it stands before, asked in turn (`g` and `cx` hold the state too: the names below), and what the watch of the
            // search for an announcement keeps of what it was asked (`payable::Watch`); and which object it answers for.
            "q" | "cx" | "g" | "w" | "spell" => false,
            "position" | "events" => called,
            _ => !called,
        }
    }) || ["g.state", "g.log", ".s()", "g.own_text", "q.position()", "q.events()"].iter().any(|raw| body.contains(raw))
}

/// The methods of `Query` and `LayerQuery` that read the state past `Seen` and say nothing of it themselves, with why that is right. Every other
/// one that does must note it (`seen::`), so a question added to a trait, or answered by a view in its own words, can't be
/// forgotten: it fails here until someone has said what it reads.
const SAID_ELSEWHERE: &[(&[&str], &str)] = &[
    (&["position", "state"], "the way to the state itself: whoever takes `position()` notes what they read"),
    (&["card", "cards", "card_table", "card_id", "linked_card", "names_its_source", "token_chars"], "the card table, which never changes"),
    (&["others_text"], "whose words are being read, which the asker set"),
    (&["words", "words_as_enters", "mana_value", "linked_to", "text_linked"], "noted by the function it calls (`cantrip_api::words`, `mana_value_of`, `CardTable::linked_to`)"),
    (&["chars", "types", "chars_with_defined_pt"], "noted by the layers (`layers::object`)"),
    (&["history"], "noted as it is looked into (`history::note_read`)"),
    (
        &["had_on_leaving", "found_aura_after_enchanted_left", "became_all", "permanents_left", "found_all_after_move"],
        "`events()`, which its implementors note",
    ),
    (&["outside_the_game"], "whether it is a game of Commander, which never changes"),
];

#[test]
fn whoever_answers_a_question_in_their_own_words_notes_what_they_read() {
    let said: Vec<&str> = SAID_ELSEWHERE.iter().flat_map(|(names, _)| names.iter().copied()).collect();
    let mut silent = Vec::new();
    let mut seen = 0;
    let mut texts = vec![("game.rs".to_string(), source("cantrip-api/src/game.rs")), ("card.rs".into(), source("cantrip-api/src/card.rs"))];
    texts.extend(sources("cantrip-rules/src").into_iter().filter(|(path, _)| !path.ends_with("_tests.rs")));
    for (path, text) in &texts {
        for start in ["\npub trait Query", "\npub trait LayerQuery", "\nimpl Query for ", "\nimpl LayerQuery for "] {
            for (at, _) in text.match_indices(start) {
                for (name, body) in functions(text, at) {
                    seen += 1;
                    if reads_past_seen(&name, &body) && !["seen::", "SeenObj::of("].iter().any(|notes| body.contains(notes)) && !said.contains(&name.as_str()) {
                        silent.push(format!("{path}{}: {name}", start.replace('\n', " ")));
                    }
                }
            }
        }
    }
    assert!(seen > 500, "the traits and their implementors were found: {seen} functions");
    assert!(silent.is_empty(), "these read the position and don't say so (cantrip_state::seen): {silent:#?}");
}

/// Card code reads the position through `Seen`. What goes past it is the core's alone, which says what it reads.
#[test]
fn no_card_reads_past_seen() {
    let past = [".position()", "row_for(", "unnoted(", "judged_face_up", "Seen::of("];
    let mut found = Vec::new();
    for dir in ["cantrip-cards/src", "cantrip-mechanics/src"] {
        for (path, text) in sources(dir) {
            found.extend(text.lines().filter(|l| !l.trim_start().starts_with("//")).filter(|l| past.iter().any(|p| l.contains(p))).map(|l| format!("{path}: {}", l.trim())));
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

/// Asking with nobody noting leaves nothing behind for the next who does.
#[test]
fn what_nobody_noted_is_not_left_over() {
    let mut g = game();
    let goyf = put(&mut g, &GOYF);
    unnoted(|| g.chars(goyf));
    assert_eq!(noting(|| ()).1, Note::NOTHING);
}
