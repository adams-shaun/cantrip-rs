//! The request in an observation (`cantrip_obs::Ask`): every constraint an answer must meet, in canonical terms. A
//! list the engine orders is sorted canonically, and where an answer names an entry by its place in such a list (an
//! option, a trigger, a replacement effect) the permutation back to the engine's is kept beside the ask (`Perms`),
//! never in it.

use std::collections::HashMap;

use cantrip_engine::*;
use cantrip_obs::*;

use crate::observe::target_ref;

/// The engine's index of each canonical entry: `options[i]` is the engine option the ask's `i`th option is; `order[i]`
/// the engine's trigger or replacement effect the ask's `i`th is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Perms {
    pub options: Vec<usize>,
    pub order: Vec<usize>,
}

/// A cost as the observation has it. A hybrid Phyrexian symbol (CR 107.4f), which only a cost not yet announced has (an
/// "unless pays" of a spell's mana cost), has no field of its own - the observation's shape is unchanged - and is listed
/// after the two-color hybrid symbols as the hybrid symbol of its colors: one mana of either pays it, its life the
/// announcement's other answer, as a Phyrexian symbol is listed by its color. Each hybrid symbol is listed once, in the
/// cost's order, however many there are (a multikicker paid over): six or fewer as they always were.
pub(crate) fn cost_obs(c: &ManaCost) -> CostObs {
    CostObs {
        generic: c.generic,
        snow: c.snow,
        symbols: c.symbols,
        hybrid: c
            .hybrid
            .iter()
            .map(|(a, b)| (a as u8, b as u8))
            .chain(
                HYBRID_PHYREXIAN
                    .iter()
                    .zip(c.hybrid_phyrexian)
                    .flat_map(|(&(a, b), n)| std::iter::repeat_n((a.mana() as u8, b.mana() as u8), n as usize)),
            )
            .collect(),
        phyrexian: c.phyrexian,
        x: c.x,
    }
}

pub(crate) fn option_obs(o: &ActionOption, refs: &HashMap<ObjectId, u32>) -> OptionObs {
    let mut target_candidates: Vec<Ref> = o
        .target_candidates
        .iter()
        .map(|&t| target_ref(t, refs))
        .collect();
    target_candidates.sort();
    OptionObs {
        kind: o.kind as u8,
        source: o
            .source
            .map_or(Ref::None, |s| target_ref(Target::Object(s), refs)),
        index: o.index,
        targets_required: o.targets_required,
        targets_optional: o.targets_optional,
        target_candidates,
        color_choices: o.color_choices.0,
        names_nothing: o.names_nothing,
        mana: o.mana.map(|m| m as u8),
        restriction: o.restriction.map(|r| format!("{r:?}")),
        snow: o.snow,
        pay_snow: o.pay_snow,
        pays_nothing: o.pays_nothing,
        granted_by: o.granted_by.map(|g| (target_ref(Target::Object(g.object), refs), g.ability.index)),
        paid_by: o.paid_by.map(|g| (target_ref(Target::Object(g.object), refs), g.ability.index)),
    }
}

/// Options sorted canonically, and the engine index of each.
fn options(
    os: &[ActionOption],
    refs: &HashMap<ObjectId, u32>,
    perms: &mut Perms,
    tried: Option<&dyn Fn(&ActionOption) -> bool>,
) -> Vec<OptionObs> {
    // With priority, only what looks payable is tried (`tried`, the naive guess `looks_payable`): the engine offers every play
    // the rules let be begun whatever it costs, and one that can't be paid would only be cancelled.
    let mut all: Vec<(OptionObs, usize)> = os
        .iter()
        .enumerate()
        .filter(|(_, o)| tried.is_none_or(|looks| looks(o)))
        .map(|(i, o)| (option_obs(o, refs), i))
        .collect();
    all.sort();
    perms.options = all.iter().map(|a| a.1).collect();
    all.into_iter().map(|a| a.0).collect()
}

/// A `Purpose` by name: its variant, and for a question its verb.
/// How many of `offered` materials a craft takes (CR 702.167a), fewest and most: its exact number, or its number or more
/// ("one or more"), as many as are offered at most.
pub(crate) fn craft_bounds(rule: &Selection, offered: usize) -> (u32, u32) {
    match (&rule.goal, rule.count) {
        (Some(goal), _) => (goal.least, u32::try_from(offered).unwrap_or(u32::MAX)),
        (None, cantrip_engine::Count::Exactly(n)) => (n, n),
        (None, count) => (0, count.most().unwrap_or_else(|| u32::try_from(offered).unwrap_or(u32::MAX))),
    }
}

pub(crate) fn purpose_name(p: &Purpose) -> String {
    // A worded question is the same question whatever damage it is about.
    if let Purpose::Ask(q) | Purpose::AskDamage(q, _) | Purpose::AskMove(q, _) = p {
        return format!("Ask:{}", q.verb);
    }
    let debug = format!("{p:?}");
    let end = debug.find(['{', '(', ' ']).unwrap_or(debug.len());
    debug[..end].to_string()
}

fn label_name(game: &Game, l: &Label) -> String {
    let name = |c: CardId| game.cards.get(c).name;
    match *l {
        Label::Card(c, n) => format!("Card:{}:{n}", name(c)),
        Label::WordedCard(c, n, words) => format!("WordedCard:{}:{n}:{words:?}", name(c)),
        Label::WordedOption(c, n, words) => format!("WordedOption:{}:{n}:{words:?}", name(c)),
        Label::Name(c) => format!("Name:{}", name(c)),
        Label::Mode(a, n) => format!("Mode:{}:{}:{n}", name(a.card), a.index),
        Label::Extra(c, n) => format!("Extra:{}:{n}", name(c)),
        Label::AbilityExtra(a, n) => format!("AbilityExtra:{}:{}:{n}", name(a.card), a.index),
        Label::WayExtra(a, n) => format!("WayExtra:{}:{}:{n}", name(a.card), a.index),
        Label::GivenWay(a, cost) => format!("GivenWay:{}:{}:{cost:?}", name(a.card), a.index),
        Label::Face(c) => format!("Face:{}", name(c)),
        Label::Miracle(m) => format!("Miracle:{}:{}:{}", name(m.card), name(m.granter), m.index),
        Label::TargetSlot(text, held, c, words) => format!("TargetSlot:{text}:{held:?}:{}:{words:?}", name(c)),
        ref other => format!("{other:?}"),
    }
}

#[cfg(test)]
mod worded_label_tests {
    use super::*;

    #[test]
    fn replacement_occurrences_preserve_information_and_full_width_answers() {
        static DEF: CardDef = CardDef { name: "Occurrence observation", ..CardDef::BLANK };
        let cards = Box::leak(Box::new(CardTable::new([&DEF])));
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        while !game.state.agenda.is_empty() { game.state.frame_remove(0); }
        let object = game.state.push_obj(Obj::new(cards.id_of(&DEF), PlayerId(0), Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, object);
        let mut occurrences = vec![ReplacementOccurrence::Life { player: PlayerId(1), amount: -2, occurrence: 0 }; 300];
        occurrences[299] = ReplacementOccurrence::Object { object, reason: ZoneReason::Destroy, component: true, occurrence: 299 };
        let request = Request { id: 1, player: PlayerId(0), may_cancel: false, words: None, kind: RequestKind::OrderReplacementOccurrences { occurrences } };
        let knowledge = crate::knowledge::Knowledge::of(&game, request.player);
        let (observation, index) = crate::observe::observe_indexed(&game, &knowledge, request.player, InfoMode::Full).unwrap();
        let answering = crate::answer::Answering::new(&game, &request, &observation, &index);
        let AskKind::ChooseCostPayment { choices } = &answering.ask.kind else { panic!("occurrence observation") };
        assert_eq!(choices[0].label, "Event 1: life change -2");
        assert_eq!(choices[299].label, "Event 300: Destroy (component)");
        assert_ne!(choices[299].objects[0], Ref::None);
        let native = Answer::CostPayment(299);
        let factored = answering.factored(&request, &native, None).unwrap();
        let mut machine = factor::Machine::new(&answering.ask, &[]);
        for token in factor::decompose(&answering.ask, &[], &factored).unwrap() { assert!(machine.choose_token(token)); }
        assert_eq!(answering.engine(&game, &request, machine.answer().unwrap()).unwrap(), native);
        assert!(answering.factored(&request, &Answer::CostPayment(300), None).is_none());
    }

    #[test]
    fn cost_payment_observation_and_answers_keep_large_operation_keys() {
        static DEF: CardDef = CardDef { name: "Cost payment observation", ..CardDef::BLANK };
        let cards = Box::leak(Box::new(CardTable::new([&DEF])));
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        while !game.state.agenda.is_empty() { game.state.frame_remove(0); }
        let source = game.state.push_obj(Obj::new(cards.id_of(&DEF), PlayerId(0), Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, source);
        let choice = CostPaymentChoice { label: "Pay 3 life".into(), objects: vec![source], kind: CostPaymentKind::Life };
        let request = Request { id: 1, player: PlayerId(0), may_cancel: false, words: None,
            kind: RequestKind::ChooseCostPayment { source, choices: vec![choice; 65_538] } };
        let knowledge = crate::knowledge::Knowledge::of(&game, request.player);
        let (observation, index) = crate::observe::observe_indexed(&game, &knowledge, request.player, InfoMode::Full).unwrap();
        let answering = crate::answer::Answering::new(&game, &request, &observation, &index);
        let AskKind::ChooseCostPayment { choices } = &answering.ask.kind else { panic!("cost payment observation") };
        assert_eq!(choices[65_536].kind, CostPaymentKindObs::Life);
        assert_eq!(choices[65_536].label, "Pay 3 life");
        assert_ne!(choices[65_536].objects[0], Ref::None);
        for value in [255, 256, 65_535, 65_536, 65_537] {
            let native = Answer::CostPayment(value);
            let factored = answering.factored(&request, &native, None).unwrap();
            assert_eq!(factored, factor::FactoredAnswer::CostPayment(value));
            let tokens = factor::decompose(&answering.ask, &[], &factored).unwrap();
            let mut machine = factor::Machine::new(&answering.ask, &[]);
            for token in tokens { assert!(machine.choose_token(token)); }
            assert_eq!(answering.engine(&game, &request, machine.answer().unwrap()).unwrap(), native);
        }
    }

    #[test]
    fn wide_number_observation_keeps_a_bounded_representation_of_every_value() {
        static DEF: CardDef = CardDef { name: "Wide numeric observation", ..CardDef::BLANK };
        let cards = Box::leak(Box::new(CardTable::new([&DEF])));
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let source = game.state.push_obj(Obj::new(cards.id_of(&DEF), PlayerId(0), Zone::BATTLEFIELD));
        let request = Request { id: 1, player: PlayerId(0), may_cancel: false, words: None,
            kind: RequestKind::ChooseNumber { source, least: 0, most: u32::MAX, heading: "Put counters" } };
        let (ask, _) = ask_of(&game, &request, &HashMap::from([(source, 0)]));
        assert!(serde_json::to_string(&ask).unwrap().len() < 512);
    }

    #[test]
    fn wide_number_recorded_answers_keep_their_exact_native_value() {
        static DEF: CardDef = CardDef { name: "Wide number recording", ..CardDef::BLANK };
        let cards = Box::leak(Box::new(CardTable::new([&DEF])));
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        while !game.state.agenda.is_empty() { game.state.frame_remove(0); }
        let source = game.state.push_obj(Obj::new(cards.id_of(&DEF), PlayerId(0), Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, source);
        let request = Request { id: 1, player: PlayerId(0), may_cancel: false, words: None,
            kind: RequestKind::ChooseNumber { source, least: 7, most: u32::MAX, heading: "Put counters" } };
        let knowledge = crate::knowledge::Knowledge::of(&game, request.player);
        let (observation, index) = crate::observe::observe_indexed(&game, &knowledge, request.player, InfoMode::Full).unwrap();
        let answering = crate::answer::Answering::new(&game, &request, &observation, &index);
        for value in [7, 300, 65535, 0xdeadbeef, u32::MAX] {
            let native = Answer::Announce(value);
            let factored = answering.factored(&request, &native, None).unwrap();
            assert_eq!(factored, factor::FactoredAnswer::Number(value));
            let tokens = factor::decompose(&answering.ask, &[], &factored).unwrap();
            let mut machine = factor::Machine::new(&answering.ask, &[]);
            for token in tokens { assert!(machine.choose_token(token)); }
            assert_eq!(answering.engine(&game, &request, machine.answer().unwrap()).unwrap(), native);
        }
    }

    #[test]
    fn wide_number_small_ranges_across_signed_and_unsigned_endpoints_remain_exact_and_finite() {
        static DEF: CardDef = CardDef { name: "High small number", ..CardDef::BLANK };
        let cards = Box::leak(Box::new(CardTable::new([&DEF])));
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        while !game.state.agenda.is_empty() { game.state.frame_remove(0); }
        let source = game.state.push_obj(Obj::new(cards.id_of(&DEF), PlayerId(0), Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, source);
        let knowledge = crate::knowledge::Knowledge::of(&game, PlayerId(0));
        let (mut observation, index) = crate::observe::observe_indexed(&game, &knowledge, PlayerId(0), InfoMode::Full).unwrap();
        for (least, most) in [(u32::MAX - 1, u32::MAX), (i32::MAX as u32 - 1, i32::MAX as u32 + 1)] {
            let request = Request { id: 1, player: PlayerId(0), may_cancel: false, words: None,
                kind: RequestKind::ChooseNumber { source, least, most, heading: "Put counters" } };
            let answering = crate::answer::Answering::new(&game, &request, &observation, &index);
            assert_eq!(answering.ask.kind, AskKind::ChooseNumber { least, most });
            observation.request = Some(RequestObs { player: 0, kind: "ChooseNumber".into(), candidates: vec![], ask: Some(answering.ask.clone()) });
            for value in least..=most {
                let native = Answer::Announce(value);
                let factored = answering.factored(&request, &native, None).unwrap();
                assert_eq!(factored, factor::FactoredAnswer::Number(value));
                let mut machine = factor::Machine::new(&answering.ask, &[]);
                let encoded = encode::encode_machine(&observation, &machine, &|_: &str| 0);
                assert!(!encoded.cap_hit); assert!(encoded.nums.iter().all(|n| n.is_finite()));
                let compact = encode::from_compact(&encode::to_compact(&encoded)).unwrap();
                assert!(compact.nums.iter().all(|n| n.is_finite()));
                let slots = [encode::game::ASK, encode::game::ASK+1, encode::game::ASK+2, encode::game::ASK+3,
                    encode::game::ASK+4, encode::game::ASK+5, encode::game::X, encode::game::X_MOST];
                let bytes = least.to_be_bytes().into_iter().chain(most.to_be_bytes());
                for (slot, byte) in slots.into_iter().zip(bytes) {
                    assert_eq!(compact.nums_of(0)[slot] * 8.0, f32::from(byte), "high bounds remain exact features");
                }
                for token in factor::decompose(&answering.ask, &[], &factored).unwrap() { assert!(machine.choose_token(token)); }
                assert_eq!(answering.engine(&game, &request, machine.answer().unwrap()).unwrap(), native);
            }
        }
    }

    #[test]
    fn observation_preserves_printed_indices_and_distinguishes_captured_words() {
        static DEF: CardDef = CardDef { name: "Observation Choices", labels: &["Wall", "swampwalk"], ..CardDef::BLANK };
        let table = Box::leak(Box::new(CardTable::new([&DEF])));
        let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
        let card = table.id_of(&DEF);
        let source = game.state.push_obj(Obj::new(card, PlayerId(0), Zone::BATTLEFIELD));
        let words = Words::NONE.changed(Word::Subtype(Subtype::Wall), Word::Subtype(Subtype::Elf));
        let changed = words.changed(Word::Subtype(Subtype::Elf), Word::Subtype(Subtype::Shapeshifter));
        let labels = vec![Label::Card(card, 1), Label::Option(card, 0), Label::Option(card, 0).with_words(words), Label::Option(card, 0).with_words(changed)];
        let request = Request { id: 1, player: PlayerId(0), may_cancel: false, words: None,
            kind: RequestKind::ChooseModes { source, modes: labels, eligible: vec![0, 2, 3], count: 1,
                at_most: 0, affordable: vec![3, 0], additional_cost: false, repeat: false, pawprints: Vec::new() } };
        let (ask, _) = ask_of(&game, &request, &HashMap::from([(source, 0)]));
        let AskKind::ChooseModes { labels, eligible, affordable, count, .. } = ask.kind else { panic!("modes") };
        assert_eq!(labels[0], "Card:Observation Choices:1");
        assert_eq!(labels[1], format!("Option({card:?}, 0)"));
        assert!(labels[2].starts_with("WordedOption:Observation Choices:0:"));
        assert_ne!(labels[2], labels[3]);
        assert_eq!((eligible, affordable, count), (vec![0, 2, 3], vec![3, 0], 1));
    }
}

/// Refs sorted, and a list carried with them index for index.
fn sorted_with<T: Clone>(refs: Vec<Ref>, with: &[T]) -> (Vec<Ref>, Vec<T>) {
    let mut both: Vec<(Ref, usize)> = refs.into_iter().enumerate().map(|(i, r)| (r, i)).collect();
    both.sort();
    let with = both.iter().map(|&(_, i)| with[i].clone()).collect();
    (both.into_iter().map(|b| b.0).collect(), with)
}

/// The most mana `player` could have as far as they can tell: their pool and, for each untapped permanent of theirs with
/// a mana ability, the most one of its mana abilities adds (one where it lists none). An estimate, for the X buckets a
/// policy may choose among: cost reductions and mana from elsewhere are not counted.
fn mana_available(game: &Game, player: PlayerId) -> u32 {
    let s = &game.state;
    // Restricted mana counts too (CR 106.6): the estimate may be over what can be spent on this cost.
    let pool: u32 = s
        .player(player)
        .pool
        .0
        .iter()
        .chain(
            s.restricted_mana
                .iter()
                .filter(|r| r.player == player)
                .flat_map(|r| r.pool.0.iter()),
        )
        .map(|&n| u32::from(n))
        .sum();
    let sources: u32 = s
        .zone(Zone::BATTLEFIELD)
        .iter()
        .filter(|&&id| s.obj(id).controller == player && !s.obj(id).tapped)
        .map(|&id| {
            game.chars(id)
                .abilities()
                .filter_map(|a| match game.cards.ability(a) {
                    AbilityDef::Activated(d) if d.is_mana_ability() => Some(
                        (d.adds.0.iter().map(|&n| u32::from(n)).sum::<u32>()
                            + u32::from(d.adds_any))
                        .max(1),
                    ),
                    _ => None,
                })
                .max()
                .unwrap_or(0)
        })
        .sum();
    pool + sources
}

/// The most of a running total of mana value a rule part keeps (`Tally::ManaValueAtMost`), if it keeps one.
fn tallied(part: &select::Part) -> Option<u32> {
    (part.tally == select::Tally::ManaValueAtMost).then_some(part.n)
}

/// A selection rule (`Selection`) in the ask's terms: the cards that may be chosen first (`first_choices`), the most that
/// may be chosen (every one of those for any number), whether fewer may be (stopping at none as the rule allows: a search
/// that fails to find, CR 701.19b), and the most of a running total of mana value where a part keeps one. The rest of the
/// rule - what a card already chosen rules out, "as many as can" - is the validator's: an answer it refuses is one the
/// caller backtracks from (`Rejection::global`).
fn selection(game: &Game, request: &Request, rule: &Selection) -> (Vec<Target>, u32, bool, Option<u32>) {
    let eligible: Vec<Target> = first_choices(game, request).into_iter().map(Target::Object).collect();
    let none_complete = selection_verdict(game, request, &[]).is_some_and(|(_, v)| v.complete);
    let (count, up_to) = match rule.count {
        cantrip_engine::Count::Exactly(n) => (n, none_complete),
        cantrip_engine::Count::UpTo(n) | cantrip_engine::Count::AsManyAsCan(n) => (n, true),
        cantrip_engine::Count::AnyNumber => (count_u32(eligible.len()), true),
    };
    let most = rule.parts().find_map(tallied);
    (eligible, count, up_to, most)
}

/// What a name must be (`NameKind`) as the ask's number: 0 any, 1 nonland, 2 land, 3 any other kind.
fn name_kind(kind: NameKind) -> u8 {
    match kind {
        NameKind::ANY => 0,
        NameKind::NONLAND => 1,
        NameKind::LAND => 2,
        _ => 3,
    }
}

/// The ask of `request`, for its player, and the permutations back to the engine's lists.
pub(crate) fn ask_of(
    game: &Game,
    request: &Request,
    refs: &HashMap<ObjectId, u32>,
) -> (Ask, Perms) {
    let r = |id: ObjectId| target_ref(Target::Object(id), refs);
    let t = |x: Target| target_ref(x, refs);
    let rs = |ids: &[ObjectId]| -> Vec<Ref> {
        let mut v: Vec<Ref> = ids.iter().map(|&id| r(id)).collect();
        v.sort();
        v
    };
    // The restrictions on how many creatures a whole declaration has (CR 506.5, 508.1c, 509.1b), as the validator holds them.
    let groups_obs = |groups: &[CombatGroup]| -> Vec<CombatGroupObs> {
        let mut v: Vec<CombatGroupObs> = groups
            .iter()
            .map(|g| CombatGroupObs {
                subjects: rs(&g.subjects),
                members: rs(&g.members),
                at_least: g.at_least,
                at_most: g.at_most,
            })
            .collect();
        v.sort();
        v
    };
    // A rule that keeps a running total of mana value (CR 202.3; `Tally::ManaValueAtMost`): its most, and each eligible
    // card's mana value, index for index, read where it is (as the host's prompt reads it).
    let total_obs = |eligible: &[Target], most: Option<u32>| -> (Vec<Ref>, Option<TotalObs>) {
        let refs: Vec<Ref> = eligible.iter().map(|&e| t(e)).collect();
        match most {
            Some(most) => {
                let values: Vec<u32> = eligible
                    .iter()
                    .map(|e| match *e {
                        Target::Object(id) => game.mana_value(id),
                        _ => 0,
                    })
                    .collect();
                let (eligible, values) = sorted_with(refs, &values);
                (
                    eligible,
                    Some(TotalObs {
                        values,
                        most,
                    }),
                )
            }
            None => {
                let mut e = refs;
                e.sort();
                (e, None)
            }
        }
    };
    let mut perms = Perms::default();
    let mut source = Ref::None;
    let kind = match &request.kind {
        RequestKind::OrderReplacementOccurrences { occurrences } => {
            AskKind::ChooseCostPayment { choices: occurrences.iter().map(|occurrence| match *occurrence {
                ReplacementOccurrence::Life { player, amount, occurrence } => CostPaymentObs {
                    label: format!("Event {}: life change {amount}", occurrence + 1),
                    objects: vec![t(Target::Player(player))], kind: CostPaymentKindObs::Choose,
                },
                ReplacementOccurrence::Object { object, reason, component, occurrence } => CostPaymentObs {
                    label: format!("Event {}: {reason:?}{}", occurrence + 1, if component { " (component)" } else { "" }),
                    objects: vec![r(object)], kind: CostPaymentKindObs::Choose,
                },
            }).collect() }
        }
        RequestKind::ChooseCostPayment { source: s, choices } => {
            source = r(*s);
            AskKind::ChooseCostPayment { choices: choices.iter().map(|choice| CostPaymentObs {
                label: choice.label.clone(), objects: choice.objects.iter().map(|&id| r(id)).collect(),
                kind: match choice.kind {
                    CostPaymentKind::Life => CostPaymentKindObs::Life,
                    CostPaymentKind::Tap => CostPaymentKindObs::Tap,
                    CostPaymentKind::Sacrifice => CostPaymentKindObs::Sacrifice,
                    CostPaymentKind::Return => CostPaymentKindObs::Return,
                    CostPaymentKind::Exile => CostPaymentKindObs::Exile,
                    CostPaymentKind::Mana => CostPaymentKindObs::Mana,
                    CostPaymentKind::Energy => CostPaymentKindObs::Energy,
                    CostPaymentKind::Counters => CostPaymentKindObs::Counters,
                    CostPaymentKind::Discard => CostPaymentKindObs::Discard,
                    CostPaymentKind::Behold => CostPaymentKindObs::Behold,
                    CostPaymentKind::Exert => CostPaymentKindObs::Exert,
                    CostPaymentKind::Unattach => CostPaymentKindObs::Unattach,
                    CostPaymentKind::Library => CostPaymentKindObs::Library,
                    CostPaymentKind::CommitHelpers => CostPaymentKindObs::CommitHelpers,
                    CostPaymentKind::Choose => CostPaymentKindObs::Choose,
                    // The model's input has a place for each kind of the observation: a reveal is read as the choice it makes of a
                    // type, not given a place of its own, which would change what every trained model reads.
                    CostPaymentKind::Reveal => CostPaymentKindObs::Choose,
                },
            }).collect() }
        }
        RequestKind::Priority { options: os } => {
            let advice = Advice::new(game);
            let looks = |o: &ActionOption| looks_payable(&advice, request.player, o);
            AskKind::Priority { options: options(os, refs, &mut perms, Some(&looks)) }
        }
        // A mana ability a resolving effect has the player activate (CR 117.2e, Drain Power) is a choice among activations,
        // as a priority's is: observed as one, so that what every trained model reads is unchanged.
        RequestKind::ActivateManaAbility { options: os, .. } => AskKind::Priority {
            options: options(os, refs, &mut perms, None),
        },
        RequestKind::PayCosts {
            source: s,
            total,
            remaining,
            options: os,
            mana_abilities,
            announcing,
            x,
            most,
            loyalty,
            attackers,
            life,
            ..
        } => {
            source = r(*s);
            // The engine knows the largest X that may be announced (`most`), from the mana, loyalty or life the
            // cost allows; while paying it is zero and unused.
            let x_most = *most;
            AskKind::PayCosts {
                total: cost_obs(total),
                remaining: cost_obs(remaining),
                options: options(os, refs, &mut perms, None),
                mana_abilities: *mana_abilities,
                announcing: *announcing,
                x: *x,
                x_most,
                loyalty: *loyalty,
                attackers: rs(attackers),
                life: *life,
            }
        }
        RequestKind::UnlessPays {
            source: s,
            subject,
            total,
            remaining,
            life,
            life_payable,
            question,
            options: os,
            x,
            x_most: bound,
            ..
        } => {
            source = r(*s);
            let x_most = match x {
                // `total` is the cost at the X so far, its {X} as generic mana: what is left over pays more X - and no
                // more than the card's text lets X be ("X can't be greater than ...").
                Some(n) => (mana_available(game, request.player).saturating_sub(total.mana_value()) + *n).min(bound.unwrap_or(u32::MAX)),
                None => 0,
            };
            AskKind::UnlessPays {
                subject: r(*subject),
                total: cost_obs(total),
                remaining: cost_obs(remaining),
                life: *life,
                life_payable: *life_payable,
                verb: question.verb.to_string(),
                options: options(os, refs, &mut perms, None),
                x: *x,
                x_most,
            }
        }
        // Craft's materials (CR 702.167a), as the observation has had them: so many, or so many or more of what is offered.
        RequestKind::ChooseCards {
            source: s,
            purpose: Purpose::Craft,
            cards,
            rule,
        } => {
            source = r(*s);
            let (minimum, maximum) = craft_bounds(rule, cards.len());
            AskKind::Craft {
                cards: rs(cards),
                minimum,
                maximum,
            }
        }
        // What a part of a cost takes, with a total to come to: the two kinds the observation has had for it, power tapped and
        // anything else counted.
        RequestKind::ChooseCards {
            source: s,
            purpose,
            cards,
            rule,
        } if let Some(goal) = &rule.goal => {
            source = r(*s);
            let cards = cards.iter().map(|&id| r(id)).collect();
            if *purpose == Purpose::TapToPay {
                let (cards, powers) = sorted_with(cards, &goal.worth);
                AskKind::TapForPower {
                    purpose: purpose_name(purpose),
                    cards,
                    powers,
                    minimum: goal.least as u8,
                }
            } else {
                let values: Vec<u32> = goal.worth.iter().map(|&w| w.max(0) as u32).collect();
                let (cards, values) = sorted_with(cards, &values);
                AskKind::CollectEvidence {
                    cards,
                    values,
                    minimum: goal.least,
                }
            }
        }
        RequestKind::ChooseCards {
            source: s,
            purpose,
            cards,
            rule,
        } => {
            source = r(*s);
            let (eligible, count, up_to, most) = selection(game, request, rule);
            let (eligible, total) = total_obs(&eligible, most);
            AskKind::ChooseCards {
                purpose: purpose_name(purpose),
                cards: rs(cards),
                eligible,
                count,
                up_to,
                total,
            }
        }
        RequestKind::ChooseTarget {
            source: s,
            purpose,
            candidates,
            optional,
            least,
            count,
            any_number,
            slot_player,
            together,
            ..
        } => {
            source = r(*s);
            // The rest of a rule of the targets together is the validator's: a refusal the caller backtracks from.
            let (candidates, total) = total_obs(candidates, together.and_then(|p| tallied(&p)));
            AskKind::ChooseTarget {
                purpose: purpose_name(purpose),
                candidates,
                optional: *optional,
                least: *least,
                count: *count,
                any_number: *any_number,
                slot_player: slot_player.map(|p| p.0),
                total,
            }
        }
        RequestKind::ChooseModes {
            source: s,
            modes,
            eligible,
            count,
            at_most,
            affordable,
            additional_cost,
            repeat,
            pawprints,
        } => {
            source = r(*s);
            AskKind::ChooseModes {
                labels: modes.iter().map(|l| label_name(game, l)).collect(),
                eligible: eligible.clone(),
                count: *count,
                at_most: *at_most,
                affordable: affordable.clone(),
                additional_cost: *additional_cost,
                repeat: *repeat,
                pawprints: pawprints.clone(),
            }
        }
        RequestKind::ChooseColors {
            source: s,
            choices,
            count,
            purpose,
        } => {
            source = r(*s);
            AskKind::ChooseColors {
                choices: choices.0,
                count: *count,
                purpose: *purpose as u8,
            }
        }
        RequestKind::ChooseName {
            source: s,
            looked_at,
            suggestion,
            kind,
        } => {
            source = r(*s);
            AskKind::ChooseName {
                looked_at: rs(looked_at),
                suggestion: suggestion.map(|c| game.cards.get(c).name.to_string()),
                kind: name_kind(*kind),
            }
        }
        RequestKind::ChooseSubtype {
            source: s,
            choices,
            purpose,
        } => {
            source = r(*s);
            let mut choices: Vec<u16> = choices.iter().map(|&c| c as u16).collect();
            choices.sort_unstable();
            AskKind::ChooseSubtype {
                choices,
                purpose: *purpose as u8,
            }
        }
        RequestKind::ChooseNumber { source: s, least, most, .. } => {
            source = r(*s);
            // Keep old representable small choices unchanged; high bounds also need exact numeric features.
            if most - least > 255 || *most > i32::MAX as u32 {
                AskKind::ChooseNumber { least: *least, most: *most }
            } else {
                let max_index = (most - least) as u8;
                AskKind::ChooseModes {
                    labels: (*least..=*most).map(|n| n.to_string()).collect(),
                    eligible: (0..=max_index).collect(),
                    count: 1,
                    at_most: 1,
                    affordable: Vec::new(),
                    additional_cost: false,
                    repeat: false,
                    pawprints: Vec::new(),
                }
            }
        }
        RequestKind::May { source: s, purpose } => {
            source = r(*s);
            let verb = match purpose {
                Purpose::Ask(q) | Purpose::AskDamage(q, _) | Purpose::AskMove(q, _) => q.verb.to_string(),
                _ => String::new(),
            };
            AskKind::May {
                purpose: purpose_name(purpose),
                verb,
            }
        }
        RequestKind::ChoosePlayer {
            source: s,
            candidates,
            verb,
            amount,
            ..
        } => {
            source = r(*s);
            let mut candidates: Vec<u8> = candidates.iter().map(|p| p.0).collect();
            candidates.sort_unstable();
            AskKind::ChoosePlayer {
                candidates,
                verb: verb.to_string(),
                amount: *amount,
            }
        }
        RequestKind::TapToReduce {
            source: s, cards, powers, ..
        } => {
            source = r(*s);
            let (cards, powers) = sorted_with(cards.iter().map(|&id| r(id)).collect(), powers);
            AskKind::TapForPower {
                purpose: purpose_name(&Purpose::TapToReduce),
                cards,
                powers,
                minimum: 0,
            }
        }
        RequestKind::RemoveCounters {
            source: s,
            pools,
            total,
            up_to,
            onto: _,
        } => {
            source = r(*s);
            let mut pools: Vec<CounterPoolObs> = pools
                .iter()
                .map(|p| CounterPoolObs {
                    object: r(p.object),
                    kind: p.kind as u16,
                    count: p.count,
                })
                .collect();
            pools.sort_by_key(|p| (p.object, p.kind, p.count));
            AskKind::RemoveCounters {
                pools,
                total: *total,
                up_to: *up_to,
            }
        }
        RequestKind::ChooseDividedTargets {
            source: s,
            candidates,
            total,
            max_targets,
            optional,
            ..
        } => {
            source = r(*s);
            let mut candidates: Vec<Ref> = candidates.iter().map(|&c| t(c)).collect();
            candidates.sort();
            AskKind::ChooseDividedTargets {
                candidates,
                total: *total,
                max_targets: *max_targets,
                optional: *optional,
            }
        }
        RequestKind::DeclareAttackers {
            eligible,
            players,
            planeswalkers,
            battles,
            requirements,
            costs,
            can_pay,
            ..
        } => {
            // The most creatures that may attack each defender (CR 508.1c), as `AttackRules::limits` has them: u32::MAX where
            // nothing caps it.
            let cap = |at: Target| requirements.limits.iter().find(|l| l.0 == at).map_or(u32::MAX, |l| l.1);
            let mut capped: Vec<(Ref, u32)> = players
                .iter()
                .map(|&p| (Ref::Player(p.0), cap(Target::Player(p))))
                .chain(planeswalkers.iter().chain(battles).map(|&id| (r(id), cap(Target::Object(id)))))
                .collect();
            capped.sort();
            let defenders: Vec<Ref> = capped.iter().map(|d| d.0).collect();
            let max_attackers: Vec<u32> = capped.iter().map(|d| d.1).collect();
            // What each attack obeys of the requirements (CR 508.1d), by the engine's own count.
            let targets: Vec<Target> = players
                .iter()
                .map(|&p| Target::Player(p))
                .chain(planeswalkers.iter().chain(battles).map(|&id| Target::Object(id)))
                .collect();
            let mut obeyed: Vec<(Ref, Ref, u32)> = eligible
                .iter()
                .flat_map(|&a| targets.iter().map(move |&d| (a, d)))
                .filter_map(|(a, d)| {
                    let n = requirements.obeyed(&[(a, d)]);
                    (n > 0).then(|| (r(a), t(d), n))
                })
                .collect();
            obeyed.sort();
            let mut costs: Vec<(Ref, Ref, u32)> = costs
                .iter()
                .map(|c| {
                    (
                        r(c.attacker),
                        t(c.target),
                        c.cost.mana_value(),
                    )
                })
                .collect();
            costs.sort();
            // CR 508.1c: the attacks a restriction forbids.
            let mut barred: Vec<(Ref, Ref)> = requirements.barred.iter().map(|&(a, d)| (r(a), t(d))).collect();
            barred.sort();
            // CR 508.1h-j, 118.3: the permanents attacks cost, which a declaration must be able to pay.
            let mut sacrifices: Vec<AttackSacrificeObs> = requirements
                .sacrifices
                .iter()
                .map(|s| AttackSacrificeObs {
                    attacker: r(s.attacker),
                    defender: t(s.target),
                    count: s.count,
                    candidates: rs(&s.candidates),
                })
                .collect();
            sacrifices.sort();
            AskKind::DeclareAttackers {
                eligible: rs(eligible),
                defenders,
                requirements: obeyed,
                most: requirements.most,
                costs,
                can_pay: *can_pay,
                max_attackers,
                barred,
                sacrifices,
                groups: groups_obs(&requirements.groups),
            }
        }
        RequestKind::AssignCombatDamage { divisions } => {
            let mut divisions: Vec<DivisionObs> = divisions
                .iter()
                .map(|d| {
                    let (creatures, lethal) =
                        sorted_with(d.creatures.iter().map(|&id| r(id)).collect(), &d.lethal);
                    DivisionObs {
                        source: r(d.source),
                        banding: d.banding,
                        damage: d.damage,
                        creatures,
                        lethal,
                        may_assign_to_defender: d.may_assign_to_defender,
                        defender: t(d.defender),
                    }
                })
                .collect();
            divisions.sort_by_key(|d| d.source);
            AskKind::AssignCombatDamage { divisions }
        }
        RequestKind::DeclareBlockers {
            eligible,
            attackers,
            allowed,
            requirements,
        } => {
            // The fewest and most creatures that may block each attacker (CR 702.111b, 509.1b), as the host's prompt reads them.
            let mut limits: Vec<(Ref, u32, u32)> = attackers
                .iter()
                .map(|&a| {
                    let (least, most) = requirements.limits_of(a);
                    (r(a), least, most)
                })
                .collect();
            limits.sort();
            let attackers: Vec<Ref> = limits.iter().map(|l| l.0).collect();
            let min_blockers = limits.iter().map(|l| l.1).collect();
            let max_blockers = limits.iter().map(|l| l.2).collect();
            let pairs = |ps: &[(ObjectId, ObjectId)]| -> Vec<(Ref, Ref)> {
                let mut v: Vec<(Ref, Ref)> = ps.iter().map(|&(b, a)| (r(b), r(a))).collect();
                v.sort();
                v.dedup();
                v
            };
            // Each requirement as the allowed blocks that obey it (CR 509.1c): "blocks if able" is any attacker it may block,
            // "must be blocked if able" any creature that may block it.
            let required: Vec<(ObjectId, ObjectId)> = requirements
                .required
                .iter()
                .flat_map(|q| allowed.iter().copied().filter(move |&(b, a)| q.blocker.is_none_or(|x| x == b) && q.attacker.is_none_or(|x| x == a)))
                .collect();
            // The creatures that can block more than one attacker (CR 509.1a).
            let mut capacities: Vec<(Ref, u32)> = requirements.capacities.iter().map(|&(b, n)| (r(b), n)).collect();
            capacities.sort();
            AskKind::DeclareBlockers {
                eligible: rs(eligible),
                attackers,
                allowed: pairs(allowed),
                required: pairs(&required),
                most: requirements.most,
                min_blockers,
                max_blockers,
                capacities,
                groups: groups_obs(&requirements.groups),
            }
        }
        RequestKind::DiscardToHandSize { count, hand } => AskKind::DiscardToHandSize {
            count: *count,
            hand: rs(hand),
        },
        RequestKind::Mulligan { mulligans } => AskKind::Mulligan {
            mulligans: *mulligans,
        },
        RequestKind::ChooseStartingPlayer { candidates } => {
            let mut candidates: Vec<u8> = candidates.iter().map(|p| p.0).collect();
            candidates.sort_unstable();
            AskKind::ChooseStartingPlayer { candidates }
        }
        RequestKind::OrderTriggers { sources, abilities } => {
            let mut all: Vec<((Ref, String, u8), usize)> = sources
                .iter()
                .zip(abilities)
                .enumerate()
                .map(|(i, (&s, a))| ((r(s), game.cards.get(a.card).name.to_string(), a.index), i))
                .collect();
            all.sort();
            perms.order = all.iter().map(|a| a.1).collect();
            AskKind::OrderTriggers {
                sources: all.iter().map(|a| a.0.0).collect(),
                abilities: all.iter().map(|a| a.0.2).collect(),
            }
        }
        RequestKind::DistributeCards {
            source: s,
            cards,
            destinations,
            may_shuffle,
        } => {
            source = r(*s);
            AskKind::DistributeCards {
                cards: cards.iter().map(|&id| r(id)).collect(),
                destinations: destinations
                    .iter()
                    .map(|d| DestinationObs {
                        kind: d.kind as u8,
                        min: d.min,
                        max: d.max,
                        eligible: cards.iter().map(|c| d.eligible.contains(c)).collect(),
                    })
                    .collect(),
                may_shuffle: *may_shuffle,
            }
        }
        RequestKind::SearchLibrary {
            source: s,
            library,
            rule,
            destination,
            ..
        } => {
            source = r(*s);
            let (eligible, count, optional, _) = selection(game, request, rule);
            let mut eligible: Vec<Ref> = eligible.into_iter().map(t).collect();
            eligible.sort();
            AskKind::SearchLibrary {
                library: rs(library),
                eligible,
                count,
                optional,
                destination: *destination as u8,
            }
        }
        RequestKind::ChooseReplacement {
            subject,
            life,
            sources,
            hints,
            hint_words: _,
            damage,
            turn,
            counters,
            draw,
            mana: _,
        } => {
            let mut all: Vec<((Ref, String), usize)> = sources
                .iter()
                .enumerate()
                .map(|(i, &s)| {
                    (
                        (
                            r(s),
                            hints.get(i).map_or_else(String::new, |h| h.to_string()),
                        ),
                        i,
                    )
                })
                .collect();
            all.sort();
            perms.order = all.iter().map(|a| a.1).collect();
            AskKind::ChooseReplacement {
                subject: subject.map_or(Ref::None, r),
                life: *life,
                sources: all.iter().map(|a| a.0.0).collect(),
                hints: all.iter().map(|a| a.0.1.clone()).collect(),
                damage: damage.map(|d| (r(d.source), t(d.to), d.amount)),
                turn: *turn,
                counters: counters.iter().map(|&(k, n)| (k as u16, n)).collect(),
                draw: *draw,
            }
        }
    };
    (
        Ask {
            may_cancel: request.may_cancel,
            source,
            kind,
        },
        perms,
    )
}
