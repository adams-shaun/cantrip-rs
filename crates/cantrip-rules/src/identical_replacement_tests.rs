//! Identical replacement effects are stacked without asking (RX-12, the owner's ruling of 2026-11-29, #3448): of several
//! applicable effects the affected player chooses one at a time (CR 616.1, 616.1f), and a set of effects that are the same
//! effect, told apart by nothing they read, is one choice. The player still chooses among distinct effects, every time the
//! rules ask, and that choice still decides the result.
use crate::{Game, Setup};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);
const PLUS1: CounterKind = CounterKind::PlusOne;

fn put_counter(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.add_counters(item.object, PLUS1, 1);
    Ok(())
}
fn copy_self(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.create_token_copies(item.object, item.controller, 1)?;
    Ok(())
}
fn two_kinds(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let (a, b) = (g.card_id(&KIND_A), g.card_id(&KIND_B));
    g.create_tokens_together(&[(a, item.controller), (b, item.controller)])?;
    Ok(())
}
static BEAR: CardDef = CardDef { name: "Identical Test Bear", types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2),
    abilities: &[
        ability(cost("{0}"), put_counter, "Put a +1/+1 counter on this creature."),
        ability(cost("{0}"), copy_self, "Create a token that's a copy of this creature."),
        ability(cost("{0}"), two_kinds, "Create an A token and a B token."),
    ], ..CardDef::BLANK };
static KIND_A: CardDef = CardDef { name: "Identical Test A", types: TypeSet::of(&[CardType::Creature]), power: Some(1), toughness: Some(1), ..CardDef::BLANK };
static KIND_B: CardDef = CardDef { name: "Identical Test B", types: TypeSet::of(&[CardType::Creature]), power: Some(1), toughness: Some(1), ..CardDef::BLANK };

/// "If you would create one or more A tokens while this is a token, or B tokens while it is not, create that many plus one":
/// which of the event's parts it applies to reads whether its own source is a token, which `same_effect` does not compare.
fn your_kind_by_own_tokenness(q: &dyn Query, asker: &Asker, p: &Proposal) -> bool {
    let kind = if q.obj(asker.source).token { &KIND_A } else { &KIND_B };
    matches!(p, Proposal::TokenCreation(t) if t.controller == asker.controller && t.token == q.card_id(kind))
}
fn one_more_token(_: &dyn Query, _: &Asker, p: &mut Proposal) {
    if let Proposal::TokenCreation(t) = p { t.count += 1; }
}
static SPLIT: CardDef = CardDef { name: "Identical Test Splitter", types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::TokenCreation, your_kind_by_own_tokenness, one_more_token, "that many plus one, by its own kind")],
    ..CardDef::BLANK };

fn yours(_: &dyn Query, asker: &Asker, p: &Proposal) -> bool {
    matches!(p, Proposal::Counters(c) if c.effect && c.controller == asker.controller && c.counts[PLUS1 as usize] > 0)
}
fn anyones(_: &dyn Query, _: &Asker, p: &Proposal) -> bool {
    matches!(p, Proposal::Counters(c) if c.effect && c.counts[PLUS1 as usize] > 0)
}
fn plus_one(_: &dyn Query, _: &Asker, p: &mut Proposal) {
    if let Proposal::Counters(c) = p { c.counts[PLUS1 as usize] += 1; }
}
fn twice(_: &dyn Query, _: &Asker, p: &mut Proposal) {
    if let Proposal::Counters(c) = p { c.counts[PLUS1 as usize] *= 2; }
}
/// "... twice that many instead if this permanent's X is 2 or more, or that many plus one if it is less": what it does reads
/// a value stored on its own source, and on one counter both ways give two.
fn by_own_x(q: &dyn Query, asker: &Asker, p: &mut Proposal) {
    if q.obj(asker.source).x >= 2 { twice(q, asker, p) } else { plus_one(q, asker, p) }
}
/// "... twice that many instead if this creature's power is 2 or more, or that many plus one if it is less": what it does
/// reads a characteristic of its own source (CR 613), and on one counter both ways give two.
fn by_own_power(q: &dyn Query, asker: &Asker, p: &mut Proposal) {
    if q.chars(asker.source).power.unwrap_or(0) >= 2 { twice(q, asker, p) } else { plus_one(q, asker, p) }
}
static MAYBE: Question = Question::new("Plus one", "put that many plus one instead?", "", "Yes", "No");

static SCALES: CardDef = CardDef { name: "Identical Test Scales", types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::Counters, yours, plus_one, "that many plus one")], ..CardDef::BLANK };
static SEASON: CardDef = CardDef { name: "Identical Test Season", types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::Counters, yours, twice, "twice that many")], ..CardDef::BLANK };
static ANYONES: CardDef = CardDef { name: "Identical Test Anyone's Scales", types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::Counters, anyones, plus_one, "that many plus one, on any permanent")], ..CardDef::BLANK };
static BY_X: CardDef = CardDef { name: "Identical Test X Engine", types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::Counters, yours, by_own_x, "twice, or plus one, by its X")], ..CardDef::BLANK };
static BY_POWER: CardDef = CardDef { name: "Identical Test Power Engine", types: TypeSet::of(&[CardType::Creature]), power: Some(1), toughness: Some(1),
    replacements: &[replacement(ReplacementKind::Counters, yours, by_own_power, "twice, or plus one, by its power")], ..CardDef::BLANK };
static MAY: CardDef =CardDef { name: "Identical Test Optional Scales", types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[ReplacementDef { optional: Some(&MAYBE), ..replacement(ReplacementKind::Counters, yours, plus_one, "that many plus one, if you like") }],
    ..CardDef::BLANK };

fn put(g: &mut Game, def: &'static CardDef, player: PlayerId) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), player, Zone::BATTLEFIELD));
    let timestamp = g.state.timestamp();
    g.state.update_obj(id, |o| o.timestamp = timestamp);
    g.state.zone_push(Zone::BATTLEFIELD, id);
    g.state.see_statics();
    id
}

fn table() -> &'static CardTable {
    let season = cantrip_cards::all().into_iter().find(|c| c.name == "Doubling Season").expect("Doubling Season");
    Box::leak(Box::new(CardTable::new([&BEAR, &KIND_A, &KIND_B, &SPLIT, &SCALES, &SEASON, &ANYONES, &BY_X, &BY_POWER, &MAY, season])))
}

fn game(cards: &'static CardTable) -> Game {
    let mut g = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
    while !g.state.agenda.is_empty() { g.state.frame_remove(0); }
    g.state.update_turn(|t| { t.active = YOU; t.priority = YOU; t.set_step(Step::PrecombatMain); });
    g
}

/// Resolves the bear's ability `index`, answering each question of which effect applies first with `pick` (given the
/// sources and hints offered) and each "you may" with yes. The questions of which effect applies first: how many options
/// each offered.
fn resolve(g: &mut Game, bear: ObjectId, index: u8, mut pick: impl FnMut(&Game, &[ObjectId], &[std::borrow::Cow<'static, str>]) -> usize) -> Vec<usize> {
    let card = g.state.obj(bear).card;
    let item = crate::actions::stack_item(StackKind::Activated, bear, AbilityRef { card, index }, YOU, &[]);
    g.state.stack_push(item);
    let serial = g.state.stack.last().unwrap().serial;
    g.state.frame_push(Frame::new(FrameKind::Resolve { serial }));
    g.run();
    let mut asked = Vec::new();
    while let Some(r) = g.pending().cloned() {
        let answer = match &r.kind {
            RequestKind::ChooseReplacement { sources, hints, .. } => {
                asked.push(sources.len());
                Answer::Index(pick(g, sources, hints) as u8)
            }
            RequestKind::May { .. } => Answer::Yes,
            _ => break,
        };
        g.answer(r.id, r.player, answer).expect("an offered answer");
    }
    asked
}

fn named(g: &Game, sources: &[ObjectId], def: &CardDef) -> Option<usize> {
    sources.iter().position(|&s| g.cards.get(g.state.obj(s).card).name == def.name)
}

#[test]
fn identical_effects_stack_without_a_question_and_each_applies_once() {
    for n in [64usize, 512] {
        let mut g = game(table());
        let bear = put(&mut g, &BEAR, YOU);
        for _ in 0..n { put(&mut g, &SCALES, YOU); }
        let asked = resolve(&mut g, bear, 0, |_, _, _| 0);
        assert_eq!(asked, Vec::<usize>::new(), "{n} identical effects ask nothing");
        // Each effect applied once (CR 614.5): one counter, and one more for each of them.
        assert_eq!(g.state.obj(bear).counters(PLUS1), 1 + n as i32);
    }
}

/// A new timestamp one of them was given (it became attached, or turned over and back, CR 613.7e-g) tells it from the others no more
/// than its first did: since when it gives what it gives (`Obj::granting`) is nothing the effect reads.
#[test]
fn identical_effects_stack_unasked_though_one_was_given_a_new_timestamp() {
    let mut g = game(table());
    let bear = put(&mut g, &BEAR, YOU);
    put(&mut g, &SCALES, YOU);
    let renewed = put(&mut g, &SCALES, YOU);
    g.state.give_new_timestamp(renewed);
    assert_eq!(resolve(&mut g, bear, 0, |_, _, _| 0), Vec::<usize>::new());
    assert_eq!(g.state.obj(bear).counters(PLUS1), 3);
}

#[test]
fn doubling_season_and_its_token_copies_are_one_effect() {
    let cards = table();
    let season = cantrip_cards::all().into_iter().find(|c| c.name == "Doubling Season").unwrap();
    let mut g = game(cards);
    let bear = put(&mut g, &BEAR, YOU);
    let original = put(&mut g, season, YOU);
    // A copy of it, made while it is the only one: doubled, two token copies.
    let made = {
        let mut cx = crate::Cx { g: &mut g, frame: 0, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        cantrip_api::Game::create_token_copies(&mut cx, original, YOU, 1).expect("the copies")
    };
    assert_eq!(made.len(), 2);
    assert!(made.iter().all(|&id| g.state.obj(id).token));
    // Three Doubling Seasons, a card and two tokens: the bear's copy is made eight times, and nobody is asked.
    let asked = resolve(&mut g, bear, 1, |_, _, _| 0);
    assert_eq!(asked, Vec::<usize>::new());
    let bears = g.state.battlefield().iter().filter(|&&id| g.cards.get(g.chars(id).card).name == BEAR.name).count();
    assert_eq!(bears, 1 + 8);
}

#[test]
fn a_distinct_effect_is_still_the_players_choice_each_time_the_rules_ask() {
    // Three of one ("that many plus one") and one other ("twice that many"): the three are one option, shown so, and the
    // player chooses between the two kinds as often as both are left (CR 616.1f), the order deciding the result.
    let cases: [(&[&CardDef], i32, Vec<usize>); 3] = [
        // Twice first: 1 -> 2, then the three: 5. Asked once; then only identical effects are left.
        (&[&SEASON], 5, vec![2]),
        // The plus ones first, every time: 2, 3, 4, then twice: 8. Asked three times.
        (&[&SCALES, &SCALES, &SCALES], 8, vec![2, 2, 2]),
        // One plus one, then twice, then the other two: 2, 4, 5, 6.
        (&[&SCALES, &SEASON], 6, vec![2, 2]),
    ];
    for (plan, expected, questions) in cases {
        let mut g = game(table());
        let bear = put(&mut g, &BEAR, YOU);
        for _ in 0..3 { put(&mut g, &SCALES, YOU); }
        put(&mut g, &SEASON, YOU);
        let mut plan = plan.iter();
        let mut left = 3;
        let asked = resolve(&mut g, bear, 0, |g, sources, hints| {
            assert_eq!(sources.len(), 2, "one option for the identical effects, one for the other");
            let scales = named(g, sources, &SCALES).expect("the plus ones are offered");
            // Shown once, with how many there are.
            assert_eq!(hints[scales].contains(&format!("({left} identical effects)")), left > 1, "{}", hints[scales]);
            let wanted = plan.next().expect("a planned answer");
            if std::ptr::eq(*wanted, &SCALES) { left -= 1; }
            named(g, sources, wanted).expect("the planned effect is offered")
        });
        assert_eq!(asked, questions);
        assert_eq!(g.state.obj(bear).counters(PLUS1), expected);
    }
}

#[test]
fn the_same_effect_under_different_controllers_is_asked() {
    // Each "that many plus one" applies to any permanent's counters; one is yours, one your opponent's: who controls an
    // effect is its "you" (CR 109.5), so they are not one effect though they do the same here.
    let mut g = game(table());
    let bear = put(&mut g, &BEAR, YOU);
    put(&mut g, &ANYONES, YOU);
    put(&mut g, &ANYONES, THEM);
    let asked = resolve(&mut g, bear, 0, |_, _, _| 0);
    assert_eq!(asked, vec![2]);
    assert_eq!(g.state.obj(bear).counters(PLUS1), 3);
    // Both yours: one effect, nothing asked.
    let mut g = game(table());
    let bear = put(&mut g, &BEAR, YOU);
    put(&mut g, &ANYONES, YOU);
    put(&mut g, &ANYONES, YOU);
    assert_eq!(resolve(&mut g, bear, 0, |_, _, _| 0), Vec::<usize>::new());
    assert_eq!(g.state.obj(bear).counters(PLUS1), 3);
}

#[test]
fn the_same_card_with_a_different_stored_value_is_asked_and_the_order_decides() {
    // Two of one card, one with X 2 (twice that many) and one with X 1 (that many plus one): on one counter both make two,
    // but the order still decides - twice first: 2, 3; plus one first: 2, 4.
    for (first_x2, expected) in [(true, 3), (false, 4)] {
        let mut g = game(table());
        let bear = put(&mut g, &BEAR, YOU);
        let x2 = put(&mut g, &BY_X, YOU);
        g.state.update_obj(x2, |o| o.x = 2);
        let x1 = put(&mut g, &BY_X, YOU);
        g.state.update_obj(x1, |o| o.x = 1);
        let asked = resolve(&mut g, bear, 0, |_, sources, _| sources.iter().position(|&s| s == if first_x2 { x2 } else { x1 }).unwrap());
        assert_eq!(asked, vec![2]);
        assert_eq!(g.state.obj(bear).counters(PLUS1), expected);
    }
    // The same X: one effect.
    let mut g = game(table());
    let bear = put(&mut g, &BEAR, YOU);
    for _ in 0..2 {
        let id = put(&mut g, &BY_X, YOU);
        g.state.update_obj(id, |o| o.x = 2);
    }
    assert_eq!(resolve(&mut g, bear, 0, |_, _, _| 0), Vec::<usize>::new());
    assert_eq!(g.state.obj(bear).counters(PLUS1), 4);
}

#[test]
fn the_same_card_with_different_characteristics_is_asked_and_the_order_decides() {
    // Two of one creature, alike in everything their rows hold; one gets +1/+0 from a continuous effect (layer 7c), so it
    // doubles where the other adds one. On one counter both make two, but the order still decides - twice first: 2, 3; plus
    // one first: 2, 4.
    fn pumped(g: &mut Game, on: ObjectId) {
        let timestamp = g.state.timestamp();
        g.state.effect_push(cantrip_state::ContinuousEffect { source: on, controller: YOU, timestamp, affected: on, kind: EffectKind::Pump(1, 0), duration: Duration::EndOfTurn, words: Words::NONE });
    }
    for (strong_first, expected) in [(true, 3), (false, 4)] {
        let mut g = game(table());
        let bear = put(&mut g, &BEAR, YOU);
        let strong = put(&mut g, &BY_POWER, YOU);
        pumped(&mut g, strong);
        let weak = put(&mut g, &BY_POWER, YOU);
        let asked = resolve(&mut g, bear, 0, |_, sources, _| sources.iter().position(|&s| s == if strong_first { strong } else { weak }).unwrap());
        assert_eq!(asked, vec![2]);
        assert_eq!(g.state.obj(bear).counters(PLUS1), expected);
    }
    // Both pumped: one effect, nothing asked.
    let mut g = game(table());
    let bear = put(&mut g, &BEAR, YOU);
    for _ in 0..2 {
        let id = put(&mut g, &BY_POWER, YOU);
        pumped(&mut g, id);
    }
    assert_eq!(resolve(&mut g, bear, 0, |_, _, _| 0), Vec::<usize>::new());
    assert_eq!(g.state.obj(bear).counters(PLUS1), 4);
}

#[test]
fn effects_on_different_parts_of_a_token_creation_are_asked() {
    // A card and a token copy of it, alike in everything `same_effect` compares and making the same of every part, apply to
    // different groups of one creation (the card to the B tokens, its copy to the A tokens): not one effect, so the player
    // orders them (CR 616.1); each makes its own group one more.
    let mut g = game(table());
    let bear = put(&mut g, &BEAR, YOU);
    let card = put(&mut g, &SPLIT, YOU);
    let copy = {
        let mut cx = crate::Cx { g: &mut g, frame: 0, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        cantrip_api::Game::create_token_copies(&mut cx, card, YOU, 1).expect("the copy")
    };
    assert_eq!(copy.len(), 1);
    let asked = resolve(&mut g, bear, 2, |_, _, _| 0);
    assert_eq!(asked, vec![2]);
    let count = |def: &CardDef| g.state.battlefield().iter().filter(|&&id| g.cards.get(g.chars(id).card).name == def.name).count();
    assert_eq!((count(&KIND_A), count(&KIND_B)), (2, 2));
}

#[test]
fn an_optional_effect_twice_is_asked() {
    // "You may" is a choice in the effect (CR 614.1a): two of it are still ordered by the player, and each asked.
    let mut g = game(table());
    let bear = put(&mut g, &BEAR, YOU);
    put(&mut g, &MAY, YOU);
    put(&mut g, &MAY, YOU);
    let asked = resolve(&mut g, bear, 0, |_, _, _| 0);
    assert_eq!(asked, vec![2]);
    assert_eq!(g.state.obj(bear).counters(PLUS1), 3);
}
