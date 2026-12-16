//! The engine for its users (the scenario runner, the benchmarks, later the host and the Python bindings): the rules,
//! and the card table every card crate contributes to, built once per process and never copied.

use std::{borrow::Cow, sync::OnceLock};

pub mod pay;
pub mod undo;
pub mod visibility;
pub mod text;

pub use cantrip_api::*;
pub use cantrip_rules::{mana_special_action, own_special_actions, own_special_action_cost, OwnSpecialAction, Game, Rejected, Setup, SeatVariant, activation_alternative, activation_costs, counted_mulligans, eligible_companions, revealed_companion, ApplyContract, apply_contract_check, cast_face_of, cast_total, exile_cast_texts, granted_cast_cost, life_for_cast, option_costs, OptionCosts, Advice, looks_payable, looks_payable_with_mana_to_spare, advice_copies, chars, as_asked, check_answer, attack_targets, describe, distribution_problem, first_choices, selection_verdict, live, name_problem, nameable, default_name, summoning_sick, special_action_costs, sacrifices_for_reduction, most_affordable_x, replaced_mana_yields, worked_out_mana_yields, options_with_mana_to_spare, payment_mana_options_with_mana_to_spare, spend_as_though_now};
pub use cantrip_rules::tree;

/// The simplest legal distribution of looked-at cards (the C# `CardDistribution.Greedy`): each destination's
/// minimum first, in order, then each takes what it accepts up to its maximum, cards in the order looked at.
pub fn greedy_distribution(cards: &[ObjectId], destinations: &[Destination]) -> Vec<Vec<ObjectId>> {
    let mut left: Vec<ObjectId> = cards.to_vec();
    let mut placements: Vec<Vec<ObjectId>> = vec![Vec::new(); destinations.len()];
    for pass in 0..2 {
        for (i, d) in destinations.iter().enumerate() {
            let up_to = if pass == 0 { d.min as usize } else if d.max == u32::MAX { usize::MAX } else { d.max as usize };
            let mut j = 0;
            while j < left.len() && placements[i].len() < up_to {
                if d.eligible.contains(&left[j]) {
                    placements[i].push(left.remove(j));
                } else {
                    j += 1;
                }
            }
        }
    }
    placements
}
pub use cantrip_state::{FixedShuffle, Frame, FrameKind, Mark, Rng};

/// Every card, sorted by name.
pub fn cards() -> &'static CardTable {
    static TABLE: OnceLock<CardTable> = OnceLock::new();
    TABLE.get_or_init(|| CardTable::new(cantrip_cards::all()))
}

/// The card a name names, ignoring case.
pub fn card(name: &str) -> Option<CardId> {
    cards().find(name)
}

/// Whether definition `i` of `table` is a card a deck may hold (CR 100.2a): a card's own definition, or a double-faced card's
/// back face (the card, front face up: `fronts`). Never a token's or an emblem's (CR 201.4, 111.4), a dungeon (CR 309.2), a
/// prototyped or a mutating face, each its card's own name after it (CR 719.3b, 702.140a), or a part printed on another
/// card that is no card by itself (`CardTable::part_of`). The one reading of it: `decklist_card`'s, and what an AI world
/// deals an unseen card as.
pub fn deck_card(table: &CardTable, i: usize) -> bool {
    let def = table.cards[i];
    table.card_named[i] && def.oracle && def.dungeon.is_empty() && !def.prototyped && !def.mutating && table.part_of[i].is_none()
}

/// The card a line of a decklist (a deck, a sideboard, a companion, a commander, the basic lands outside) deals, by the
/// name it gives - the one reading of a deck's names: the deal's, the engine host's and the scenario runner's
/// (`cantrip_script::select`). A deck holds cards (CR 100.2a), so a name deals the card that has it:
/// - a card's name, ignoring case;
/// - either face's name for a double-faced card (CR 711.1), which deals the card, front face up;
/// - either half's name for a split card, which has both names (CR 709.4a): the card, as its whole name does.
///
/// Refused, with what it is and what to list instead: a name only a token or an emblem has (CR 201.4, 111.4); a dungeon
/// card, which is no part of a deck or a sideboard (CR 309.2); and a part printed on a card that is no card by itself - an
/// Adventure (CR 716.2c, 716.4), an Omen (CR 721.2c, 721.4), a prepare spell (CR 723.2c, 723.4), or the combined back face
/// a meld pair makes, which exists only as the melded permanent (CR 713.1b, 713.5c).
pub fn decklist_card(table: &CardTable, name: &str) -> Result<CardId, String> {
    let id = table.find(name).ok_or_else(|| format!("no card is named \"{name}\""))?;
    let found = table.get(id).name;
    // Every definition of the name the line found: a card's comes before a part or a token that shares it.
    let first = table.cards.partition_point(|c| c.name < found);
    let same = first..first + table.cards[first..].iter().take_while(|c| c.name == found).count();
    if let Some(i) = same.clone().find(|&i| deck_card(table, i)) {
        return Ok(table.fronts[i].unwrap_or(CardId(i as u16)));
    }
    if same.clone().any(|i| !table.cards[i].dungeon.is_empty()) {
        return Err(format!("\"{found}\" is a dungeon card, which is no part of a deck or a sideboard (CR 309.2): the game brings it in as a player ventures"));
    }
    let Some(whole) = same.clone().find_map(|i| table.part_of[i]) else {
        // A name a token or an emblem has, and no card (CR 201.4, 111.4: "Spirit Token").
        return Err(format!("no card is named \"{name}\" (a token's or an emblem's name is no card's)"));
    };
    let card = table.get(whole);
    // Either half of a split card names it (CR 709.4a).
    if card.split.is_some_and(|(left, right)| left.name == found || right.name == found) {
        return Ok(whole);
    }
    // Which part it is, from the first card that prints it, and every card that prints it so (several cards print one prepare
    // spell: Seed Suture is Blossom-Blessed Angel's and Emergency Phytomedic's). Read only for a refused line.
    type Part = fn(&CardDef) -> Option<&'static CardDef>;
    let kinds: [(Part, &str, &str); 5] = [
        (|c| c.meld.map(|m| m.into), "", ""),
        (|c| c.adventure, "Adventure", "CR 716.2c"),
        (|c| c.omen, "Omen", "CR 721.2c"),
        (|c| c.prepare, "prepare spell", "CR 723.2c"),
        (|c| c.bestow, "bestowed face", "CR 702.103"),
    ];
    let Some(&(part, what, rule)) = kinds.iter().find(|(part, ..)| part(card).is_some_and(|p| p.name == found)) else {
        return Err(format!("\"{found}\" is no card: it is part of {}; list that card", card.name));
    };
    let mut printers: Vec<&str> = (0..table.cards.len())
        .filter(|&i| table.part_of[i].is_none() && table.cards[i].oracle && part(table.cards[i]).is_some_and(|p| p.name == found))
        .map(|i| table.cards[i].name)
        .collect();
    printers.sort_unstable();
    printers.dedup();
    // Card names hold commas ("Fang, Fearless l'Cie"), so three or more are kept apart by semicolons.
    let of = match printers.as_slice() {
        [] => card.name.to_string(),
        [one] => one.to_string(),
        [first, second] => format!("{first} and {second}"),
        [rest @ .., last] => format!("{} and {last}", rest.join("; ")),
    };
    Err(match (what, printers.len()) {
        ("", _) => format!(
            "\"{found}\" is no card: it is the combined back face {of} meld into, which exists only as the melded permanent (CR 713.1b, 713.5c); list {of}"
        ),
        (_, 0 | 1) => format!("\"{found}\" is no card: it is the {what} of {of}, which is one card ({rule}); list {of}"),
        _ => format!("\"{found}\" is no card: it is the {what} of {of}, each one card ({rule}); list the one meant"),
    })
}

/// A game from decklists of names, top of the library first.
pub fn deal(decks: &[Vec<String>], seed: u64, shuffle: bool, opening_chooser: Option<PlayerId>) -> Result<Game, String> {
    deal_with(decks, &Outside::default(), seed, shuffle, opening_chooser)
}

/// What a deal has beyond its decks, by card name (`Setup`): each seat's sideboard - the cards it owns outside the game (CR
/// 100.4, 400.11a) - and companion chosen at deck building (CR 702.139a), the basic lands a Limited sideboard holds any number
/// of, and the format's minimum deck size (CR 100.2a-b).
#[derive(Clone, Copy, Debug)]
pub struct Outside<'a> {
    pub sideboards: &'a [Vec<String>],
    pub companions: &'a [Option<String>],
    pub basic_lands_outside: &'a [String],
    pub minimum_deck_size: u32,
    pub commander: bool,
    pub commanders: &'a [Vec<String>],
    /// What a variant sets of each seat's start (`Setup::variant`), by seat.
    pub variant: &'a [SeatVariantNames],
    /// The seats that start without auto-mana (`Setup::manual_mana`).
    pub manual_mana: &'a [PlayerId],
}

/// Nothing outside the game, in a Freeform game: no minimum deck size, as no format names one.
impl Default for Outside<'_> {
    fn default() -> Self {
        Outside { sideboards: &[], companions: &[], basic_lands_outside: &[], minimum_deck_size: 0, commander: false, commanders: &[], variant: &[], manual_mana: &[] }
    }
}

/// What a variant sets of one seat's start, its emblems by name (`SeatVariant`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeatVariantNames {
    pub starting_life: Option<i32>,
    pub starting_hand_size: Option<u8>,
    pub maximum_hand_size: Option<u32>,
    pub emblems: Vec<String>,
}

/// The emblem a name names in `table`, for a seat to begin the game with (`SeatVariant::emblems`): a definition with no card
/// type, as an emblem's is (CR 114.5).
pub fn emblem_named(table: &CardTable, name: &str) -> Result<CardId, String> {
    let id = table.find(name).ok_or_else(|| format!("no emblem is named \"{name}\""))?;
    if table.get(id).types != TypeSet::NONE {
        return Err(format!("\"{name}\" is a card, not an emblem"));
    }
    Ok(id)
}

/// A game from decklists of names, top of the library first, and what each seat has outside the game (`Outside`).
pub fn deal_with(decks: &[Vec<String>], outside: &Outside, seed: u64, shuffle: bool, opening_chooser: Option<PlayerId>) -> Result<Game, String> {
    deal_on(cards(), decks, outside, seed, shuffle, opening_chooser)
}

/// `deal_with` on a card table of the caller's: every card and some test-only ones, for a Rust test that plays a scenario
/// with a card no printed card is (`cantrip_script::run_on`).
pub fn deal_on(
    table: &'static CardTable,
    decks: &[Vec<String>],
    outside: &Outside,
    seed: u64,
    shuffle: bool,
    opening_chooser: Option<PlayerId>,
) -> Result<Game, String> {
    let id = |name: &String| decklist_card(table, name);
    let ids = |names: &[String]| -> Result<Vec<CardId>, String> { names.iter().map(id).collect() };
    let setup = Setup {
        decks: decks.iter().map(|d| ids(d)).collect::<Result<_, _>>()?,
        sideboards: outside.sideboards.iter().map(|d| ids(d)).collect::<Result<_, _>>()?,
        basic_lands_outside: ids(outside.basic_lands_outside)?,
        companions: outside.companions.iter().map(|c| c.as_ref().map(id).transpose()).collect::<Result<_, _>>()?,
        minimum_deck_size: outside.minimum_deck_size,
        commander: outside.commander,
        commanders: outside.commanders.iter().map(|d| ids(d)).collect::<Result<_, _>>()?,
        seed,
        shuffle,
        opening_chooser,
        variant: outside
            .variant
            .iter()
            .map(|v| -> Result<SeatVariant, String> {
                if v.starting_hand_size.is_some_and(|n| n > SeatVariant::MOST_STARTING_HAND_SIZE) {
                    return Err(format!("a starting hand size above {} is not one a game can start with", SeatVariant::MOST_STARTING_HAND_SIZE));
                }
                Ok(SeatVariant {
                    starting_life: v.starting_life,
                    starting_hand_size: v.starting_hand_size,
                    maximum_hand_size: v.maximum_hand_size,
                    emblems: v.emblems.iter().map(|name| emblem_named(table, name)).collect::<Result<_, _>>()?,
                })
            })
            .collect::<Result<_, _>>()?,
        manual_mana: outside.manual_mana.to_vec(),
    };
    let mut game = Game::new(table, &setup);
    game.run();
    Ok(game)
}

/// A label's text, as a client shows it and a scenario names it.
pub fn label_text(label: &Label) -> Cow<'static, str> {
    label_text_in(cards(), label)
}

/// `label_text` read from `table`: a game dealt on a table of its own (`run_on`, test-only cards among it) names its cards'
/// labels by that table's ids.
pub fn label_text_in(table: &'static CardTable, label: &Label) -> Cow<'static, str> {
    match *label {
        Label::WordedCard(card, _, words) | Label::WordedOption(card, _, words) => {
            Cow::Owned(text::changed_text(printed_label_text_in(table, label), table.get(card), table, words))
        }
        // A slot's text, in the words of the spell or ability whose target it is (CR 612.1, 113.7a).
        Label::TargetSlot(text, _, card, words) if !words.is_printed() => Cow::Owned(text::changed_text(text, table.get(card), table, words)),
        // An order of the cost reductions, by what it leaves to pay (CR 601.2f).
        Label::ReductionOrder(total, _) => Cow::Owned(format!("Apply the cost reductions so {total} is left to pay")),
        // A symbol paid with life rather than its mana, as a static ability lets its payer (CR 601.2h: K'rrik's).
        Label::PayLifeFor(a, b, life) if a == b => Cow::Owned(format!("Pay {life} life for {{{}}}", a.symbol())),
        Label::PayLifeFor(a, b, life) => Cow::Owned(format!("Pay {life} life for {{{}/{}}}", a.symbol(), b.symbol())),
        Label::GivenWay(_, cost) => Cow::Owned(format!("{} {cost}", printed_label_text_in(table, label))),
        Label::Overload(card) => Cow::Owned(table.get(card).overload.map_or_else(String::new, |cost| format!("Overload {cost}"))),
        Label::Bestow(card) => Cow::Owned(format!("Bestow {}", table.get(card).bestow_cost)),
        _ =>Cow::Borrowed(printed_label_text_in(table, label)),
    }
}

fn printed_label_text_in(table: &'static CardTable, label: &Label) -> &'static str {
    let cards = || table;
    match *label {
        Label::Card(card, i) | Label::Option(card, i) | Label::WordedCard(card, i, _) | Label::WordedOption(card, i, _) => cards().get(card).labels.get(i as usize).copied().unwrap_or(""),
        // A prototyped face shares its card's name (CR 719.5), so it is named as its cast is: by its prototype line.
        Label::Face(card) if cards().get(card).prototyped => cards().get(card).prototype.map_or(cards().get(card).name, |p| p.text),
        Label::Name(card) | Label::Face(card) => cards().get(card).name,
        Label::Fused(_) => "Fuse: both halves",
        Label::Mutate { on_top: true } => "Put it on top",
        Label::Mutate { on_top: false } => "Put it under",
        Label::TargetSlot(text, ..) => text,
        Label::Pile { first: true, ref cards } if cards.is_empty() => "First pile: nothing",
        Label::Pile { first: true, .. } => "First pile",
        Label::Pile { first: false, ref cards } if cards.is_empty() => "Second pile: nothing",
        Label::Pile { first: false, .. } => "Second pile",
        Label::FaceUpPile { ref cards } if cards.is_empty() => "Face-up pile: nothing",
        Label::FaceUpPile { .. } => "Face-up pile",
        Label::FaceDownPile { count: 0 } => "Face-down pile: nothing",
        Label::FaceDownPile { .. } => "Face-down pile",
        // A modal spell's or ability's mode, from the card's own definition (its spell's, or the modal ability's, a reflexive
        // one among them).
        Label::Mode(ability, i) => cards().modal_of(ability).and_then(|m| m.modes.get(i as usize)).map_or("", |m| m.text),
        Label::Extra(card, i) => cards().get(card).additional_choice.get(i as usize).map_or("", |c| c.text),
        Label::AbilityExtra(ability, i) => cards().cost_choice_of(ability).get(i as usize).map_or("", |c| c.text),
        Label::WayExtra(way, i) => cards().way_of(way).and_then(|w| w.additional_choice.get(i as usize)).map_or("", |c| c.text),
        Label::PayLife(Color::White) => "Pay 2 life for {W/P}",
        Label::PayLife(Color::Blue) => "Pay 2 life for {U/P}",
        Label::PayLife(Color::Black) => "Pay 2 life for {B/P}",
        Label::PayLife(Color::Red) => "Pay 2 life for {R/P}",
        Label::PayLife(Color::Green) => "Pay 2 life for {G/P}",
        // The hybrid Phyrexian symbols, their colors as the rules list them (`HYBRID_PHYREXIAN`, CR 107.4).
        Label::PayLifeHybrid(Color::White, Color::Blue) => "Pay 2 life for {W/U/P}",
        Label::PayLifeHybrid(Color::White, Color::Black) => "Pay 2 life for {W/B/P}",
        Label::PayLifeHybrid(Color::Blue, Color::Black) => "Pay 2 life for {U/B/P}",
        Label::PayLifeHybrid(Color::Blue, Color::Red) => "Pay 2 life for {U/R/P}",
        Label::PayLifeHybrid(Color::Black, Color::Red) => "Pay 2 life for {B/R/P}",
        Label::PayLifeHybrid(Color::Black, Color::Green) => "Pay 2 life for {B/G/P}",
        Label::PayLifeHybrid(Color::Red, Color::Green) => "Pay 2 life for {R/G/P}",
        Label::PayLifeHybrid(Color::Red, Color::White) => "Pay 2 life for {R/W/P}",
        Label::PayLifeHybrid(Color::Green, Color::White) => "Pay 2 life for {G/W/P}",
        Label::PayLifeHybrid(Color::Green, Color::Blue) => "Pay 2 life for {G/U/P}",
        Label::PayLifeHybrid(..) => "Pay 2 life for the hybrid Phyrexian symbol",
        // Worded with its symbol and its life (`label_text_in`).
        Label::PayLifeFor(..) => "Pay life for the symbol",
        Label::PayGeneric(Color::White) => "Pay {2} for {2/W}",
        Label::PayGeneric(Color::Blue) => "Pay {2} for {2/U}",
        Label::PayGeneric(Color::Black) => "Pay {2} for {2/B}",
        Label::PayGeneric(Color::Red) => "Pay {2} for {2/R}",
        Label::PayGeneric(Color::Green) => "Pay {2} for {2/G}",
        Label::PayHybridAs(Mana::W, Mana::U, Mana::W) => "Pay {W/U} with {W}",
        Label::PayHybridAs(Mana::W, Mana::U, Mana::U) => "Pay {W/U} with {U}",
        Label::PayHybridAs(Mana::W, Mana::B, Mana::W) => "Pay {W/B} with {W}",
        Label::PayHybridAs(Mana::W, Mana::B, Mana::B) => "Pay {W/B} with {B}",
        Label::PayHybridAs(Mana::W, Mana::R, Mana::W) => "Pay {W/R} with {W}",
        Label::PayHybridAs(Mana::W, Mana::R, Mana::R) => "Pay {W/R} with {R}",
        Label::PayHybridAs(Mana::W, Mana::G, Mana::W) => "Pay {W/G} with {W}",
        Label::PayHybridAs(Mana::W, Mana::G, Mana::G) => "Pay {W/G} with {G}",
        Label::PayHybridAs(Mana::W, Mana::C, Mana::W) => "Pay {W/C} with {W}",
        Label::PayHybridAs(Mana::W, Mana::C, Mana::C) => "Pay {W/C} with {C}",
        Label::PayHybridAs(Mana::U, Mana::W, Mana::U) => "Pay {U/W} with {U}",
        Label::PayHybridAs(Mana::U, Mana::W, Mana::W) => "Pay {U/W} with {W}",
        Label::PayHybridAs(Mana::U, Mana::B, Mana::U) => "Pay {U/B} with {U}",
        Label::PayHybridAs(Mana::U, Mana::B, Mana::B) => "Pay {U/B} with {B}",
        Label::PayHybridAs(Mana::U, Mana::R, Mana::U) => "Pay {U/R} with {U}",
        Label::PayHybridAs(Mana::U, Mana::R, Mana::R) => "Pay {U/R} with {R}",
        Label::PayHybridAs(Mana::U, Mana::G, Mana::U) => "Pay {U/G} with {U}",
        Label::PayHybridAs(Mana::U, Mana::G, Mana::G) => "Pay {U/G} with {G}",
        Label::PayHybridAs(Mana::U, Mana::C, Mana::U) => "Pay {U/C} with {U}",
        Label::PayHybridAs(Mana::U, Mana::C, Mana::C) => "Pay {U/C} with {C}",
        Label::PayHybridAs(Mana::B, Mana::W, Mana::B) => "Pay {B/W} with {B}",
        Label::PayHybridAs(Mana::B, Mana::W, Mana::W) => "Pay {B/W} with {W}",
        Label::PayHybridAs(Mana::B, Mana::U, Mana::B) => "Pay {B/U} with {B}",
        Label::PayHybridAs(Mana::B, Mana::U, Mana::U) => "Pay {B/U} with {U}",
        Label::PayHybridAs(Mana::B, Mana::R, Mana::B) => "Pay {B/R} with {B}",
        Label::PayHybridAs(Mana::B, Mana::R, Mana::R) => "Pay {B/R} with {R}",
        Label::PayHybridAs(Mana::B, Mana::G, Mana::B) => "Pay {B/G} with {B}",
        Label::PayHybridAs(Mana::B, Mana::G, Mana::G) => "Pay {B/G} with {G}",
        Label::PayHybridAs(Mana::B, Mana::C, Mana::B) => "Pay {B/C} with {B}",
        Label::PayHybridAs(Mana::B, Mana::C, Mana::C) => "Pay {B/C} with {C}",
        Label::PayHybridAs(Mana::R, Mana::W, Mana::R) => "Pay {R/W} with {R}",
        Label::PayHybridAs(Mana::R, Mana::W, Mana::W) => "Pay {R/W} with {W}",
        Label::PayHybridAs(Mana::R, Mana::U, Mana::R) => "Pay {R/U} with {R}",
        Label::PayHybridAs(Mana::R, Mana::U, Mana::U) => "Pay {R/U} with {U}",
        Label::PayHybridAs(Mana::R, Mana::B, Mana::R) => "Pay {R/B} with {R}",
        Label::PayHybridAs(Mana::R, Mana::B, Mana::B) => "Pay {R/B} with {B}",
        Label::PayHybridAs(Mana::R, Mana::G, Mana::R) => "Pay {R/G} with {R}",
        Label::PayHybridAs(Mana::R, Mana::G, Mana::G) => "Pay {R/G} with {G}",
        Label::PayHybridAs(Mana::R, Mana::C, Mana::R) => "Pay {R/C} with {R}",
        Label::PayHybridAs(Mana::R, Mana::C, Mana::C) => "Pay {R/C} with {C}",
        Label::PayHybridAs(Mana::G, Mana::W, Mana::G) => "Pay {G/W} with {G}",
        Label::PayHybridAs(Mana::G, Mana::W, Mana::W) => "Pay {G/W} with {W}",
        Label::PayHybridAs(Mana::G, Mana::U, Mana::G) => "Pay {G/U} with {G}",
        Label::PayHybridAs(Mana::G, Mana::U, Mana::U) => "Pay {G/U} with {U}",
        Label::PayHybridAs(Mana::G, Mana::B, Mana::G) => "Pay {G/B} with {G}",
        Label::PayHybridAs(Mana::G, Mana::B, Mana::B) => "Pay {G/B} with {B}",
        Label::PayHybridAs(Mana::G, Mana::R, Mana::G) => "Pay {G/R} with {G}",
        Label::PayHybridAs(Mana::G, Mana::R, Mana::R) => "Pay {G/R} with {R}",
        Label::PayHybridAs(Mana::G, Mana::C, Mana::G) => "Pay {G/C} with {G}",
        Label::PayHybridAs(Mana::G, Mana::C, Mana::C) => "Pay {G/C} with {C}",
        Label::PayHybridAs(Mana::C, Mana::W, Mana::C) => "Pay {C/W} with {C}",
        Label::PayHybridAs(Mana::C, Mana::W, Mana::W) => "Pay {C/W} with {W}",
        Label::PayHybridAs(Mana::C, Mana::U, Mana::C) => "Pay {C/U} with {C}",
        Label::PayHybridAs(Mana::C, Mana::U, Mana::U) => "Pay {C/U} with {U}",
        Label::PayHybridAs(Mana::C, Mana::B, Mana::C) => "Pay {C/B} with {C}",
        Label::PayHybridAs(Mana::C, Mana::B, Mana::B) => "Pay {C/B} with {B}",
        Label::PayHybridAs(Mana::C, Mana::R, Mana::C) => "Pay {C/R} with {C}",
        Label::PayHybridAs(Mana::C, Mana::R, Mana::R) => "Pay {C/R} with {R}",
        Label::PayHybridAs(Mana::C, Mana::G, Mana::C) => "Pay {C/G} with {C}",
        Label::PayHybridAs(Mana::C, Mana::G, Mana::G) => "Pay {C/G} with {G}",
        Label::PayHybridAs(..) => "Pay the hybrid symbol with its other half",
        Label::ReduceAs(Mana::W, Mana::U, Mana::W) => "Reduce by {W} for {W/U}",
        Label::ReduceAs(Mana::W, Mana::U, Mana::U) => "Reduce by {U} for {W/U}",
        Label::ReduceAs(Mana::W, Mana::B, Mana::W) => "Reduce by {W} for {W/B}",
        Label::ReduceAs(Mana::W, Mana::B, Mana::B) => "Reduce by {B} for {W/B}",
        Label::ReduceAs(Mana::W, Mana::R, Mana::W) => "Reduce by {W} for {W/R}",
        Label::ReduceAs(Mana::W, Mana::R, Mana::R) => "Reduce by {R} for {W/R}",
        Label::ReduceAs(Mana::W, Mana::G, Mana::W) => "Reduce by {W} for {W/G}",
        Label::ReduceAs(Mana::W, Mana::G, Mana::G) => "Reduce by {G} for {W/G}",
        Label::ReduceAs(Mana::W, Mana::C, Mana::W) => "Reduce by {W} for {W/C}",
        Label::ReduceAs(Mana::W, Mana::C, Mana::C) => "Reduce by {C} for {W/C}",
        Label::ReduceAs(Mana::U, Mana::W, Mana::U) => "Reduce by {U} for {U/W}",
        Label::ReduceAs(Mana::U, Mana::W, Mana::W) => "Reduce by {W} for {U/W}",
        Label::ReduceAs(Mana::U, Mana::B, Mana::U) => "Reduce by {U} for {U/B}",
        Label::ReduceAs(Mana::U, Mana::B, Mana::B) => "Reduce by {B} for {U/B}",
        Label::ReduceAs(Mana::U, Mana::R, Mana::U) => "Reduce by {U} for {U/R}",
        Label::ReduceAs(Mana::U, Mana::R, Mana::R) => "Reduce by {R} for {U/R}",
        Label::ReduceAs(Mana::U, Mana::G, Mana::U) => "Reduce by {U} for {U/G}",
        Label::ReduceAs(Mana::U, Mana::G, Mana::G) => "Reduce by {G} for {U/G}",
        Label::ReduceAs(Mana::U, Mana::C, Mana::U) => "Reduce by {U} for {U/C}",
        Label::ReduceAs(Mana::U, Mana::C, Mana::C) => "Reduce by {C} for {U/C}",
        Label::ReduceAs(Mana::B, Mana::W, Mana::B) => "Reduce by {B} for {B/W}",
        Label::ReduceAs(Mana::B, Mana::W, Mana::W) => "Reduce by {W} for {B/W}",
        Label::ReduceAs(Mana::B, Mana::U, Mana::B) => "Reduce by {B} for {B/U}",
        Label::ReduceAs(Mana::B, Mana::U, Mana::U) => "Reduce by {U} for {B/U}",
        Label::ReduceAs(Mana::B, Mana::R, Mana::B) => "Reduce by {B} for {B/R}",
        Label::ReduceAs(Mana::B, Mana::R, Mana::R) => "Reduce by {R} for {B/R}",
        Label::ReduceAs(Mana::B, Mana::G, Mana::B) => "Reduce by {B} for {B/G}",
        Label::ReduceAs(Mana::B, Mana::G, Mana::G) => "Reduce by {G} for {B/G}",
        Label::ReduceAs(Mana::B, Mana::C, Mana::B) => "Reduce by {B} for {B/C}",
        Label::ReduceAs(Mana::B, Mana::C, Mana::C) => "Reduce by {C} for {B/C}",
        Label::ReduceAs(Mana::R, Mana::W, Mana::R) => "Reduce by {R} for {R/W}",
        Label::ReduceAs(Mana::R, Mana::W, Mana::W) => "Reduce by {W} for {R/W}",
        Label::ReduceAs(Mana::R, Mana::U, Mana::R) => "Reduce by {R} for {R/U}",
        Label::ReduceAs(Mana::R, Mana::U, Mana::U) => "Reduce by {U} for {R/U}",
        Label::ReduceAs(Mana::R, Mana::B, Mana::R) => "Reduce by {R} for {R/B}",
        Label::ReduceAs(Mana::R, Mana::B, Mana::B) => "Reduce by {B} for {R/B}",
        Label::ReduceAs(Mana::R, Mana::G, Mana::R) => "Reduce by {R} for {R/G}",
        Label::ReduceAs(Mana::R, Mana::G, Mana::G) => "Reduce by {G} for {R/G}",
        Label::ReduceAs(Mana::R, Mana::C, Mana::R) => "Reduce by {R} for {R/C}",
        Label::ReduceAs(Mana::R, Mana::C, Mana::C) => "Reduce by {C} for {R/C}",
        Label::ReduceAs(Mana::G, Mana::W, Mana::G) => "Reduce by {G} for {G/W}",
        Label::ReduceAs(Mana::G, Mana::W, Mana::W) => "Reduce by {W} for {G/W}",
        Label::ReduceAs(Mana::G, Mana::U, Mana::G) => "Reduce by {G} for {G/U}",
        Label::ReduceAs(Mana::G, Mana::U, Mana::U) => "Reduce by {U} for {G/U}",
        Label::ReduceAs(Mana::G, Mana::B, Mana::G) => "Reduce by {G} for {G/B}",
        Label::ReduceAs(Mana::G, Mana::B, Mana::B) => "Reduce by {B} for {G/B}",
        Label::ReduceAs(Mana::G, Mana::R, Mana::G) => "Reduce by {G} for {G/R}",
        Label::ReduceAs(Mana::G, Mana::R, Mana::R) => "Reduce by {R} for {G/R}",
        Label::ReduceAs(Mana::G, Mana::C, Mana::G) => "Reduce by {G} for {G/C}",
        Label::ReduceAs(Mana::G, Mana::C, Mana::C) => "Reduce by {C} for {G/C}",
        Label::ReduceAs(Mana::C, Mana::W, Mana::C) => "Reduce by {C} for {C/W}",
        Label::ReduceAs(Mana::C, Mana::W, Mana::W) => "Reduce by {W} for {C/W}",
        Label::ReduceAs(Mana::C, Mana::U, Mana::C) => "Reduce by {C} for {C/U}",
        Label::ReduceAs(Mana::C, Mana::U, Mana::U) => "Reduce by {U} for {C/U}",
        Label::ReduceAs(Mana::C, Mana::B, Mana::C) => "Reduce by {C} for {C/B}",
        Label::ReduceAs(Mana::C, Mana::B, Mana::B) => "Reduce by {B} for {C/B}",
        Label::ReduceAs(Mana::C, Mana::R, Mana::C) => "Reduce by {C} for {C/R}",
        Label::ReduceAs(Mana::C, Mana::R, Mana::R) => "Reduce by {R} for {C/R}",
        Label::ReduceAs(Mana::C, Mana::G, Mana::C) => "Reduce by {C} for {C/G}",
        Label::ReduceAs(Mana::C, Mana::G, Mana::G) => "Reduce by {G} for {C/G}",
        Label::ReduceAs(..) => "Reduce by the hybrid symbol's other half",
        Label::ReduceGeneric(Color::White) => "Reduce by {2} for {2/W}",
        Label::ReduceGeneric(Color::Blue) => "Reduce by {2} for {2/U}",
        Label::ReduceGeneric(Color::Black) => "Reduce by {2} for {2/B}",
        Label::ReduceGeneric(Color::Red) => "Reduce by {2} for {2/R}",
        Label::ReduceGeneric(Color::Green) => "Reduce by {2} for {2/G}",
        Label::Counter(kind) => kind.name(),
        // Worded with its total by `label_text_in`.
        Label::ReductionOrder(..) => "Apply the cost reductions in this order",
        Label::ManaType(mana) => match mana {
            Mana::W => "{W}",
            Mana::U => "{U}",
            Mana::B => "{B}",
            Mana::R => "{R}",
            Mana::G => "{G}",
            Mana::C => "{C}",
        },
        Label::Miracle(m) if m.is_own() => "Its own miracle",
        Label::Miracle(m) => cards().get(m.granter).granted_miracles.get(m.index as usize).map_or("", |g| g.text),
        Label::ManaCost => "Pay its mana cost",
        Label::AlternativeCost(card, i) => cards().get(card).spell_alternatives.get(i as usize).map_or("", |a| a.text),
        Label::LastingAlternativeCost(card, i) => cards().get(card).lasting_spell_alternatives.get(i as usize).map_or("", |a| a.text),
        Label::Way(card, i) => cards().get(card).ways.get(i as usize).map_or("", |w| w.text),
        // Worded with their costs by `label_text_in`.
        Label::GivenWay(way, _) => cards().way_of(way).map_or("", |w| w.text),
        Label::Overload(_) => "Overload",
        Label::Bestow(_) => "Bestow",
        Label::CastPermission { own: true, .. } => "Its own permission",
        Label::CastPermission { by: Some(card), .. } => cards().get(card).name,
        Label::CastPermission { by: None, .. } => "Its own speed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a decklist's name deals (`decklist_card`): a card, by its name or either face's or half's, and never a part of
    /// one that is no card by itself, a dungeon, or a token.
    #[test]
    fn a_decklist_name_deals_a_card_and_never_a_part_of_one() {
        let table = cards();
        let name = |id: CardId| table.get(id).name;
        let deals = |line: &str| decklist_card(table, line).map(name);
        // A card, ignoring case; a double-faced card by either face, dealt front up (CR 711.1).
        assert_eq!(deals("Bonecrusher Giant"), Ok("Bonecrusher Giant"));
        assert_eq!(deals("bonecrusher giant"), Ok("Bonecrusher Giant"));
        assert_eq!(deals("Revealing Eye"), Ok("Concealing Curtains"));
        // A printed card is one though another card's prepare spell has its characteristics (Emeritus of Conflict's,
        // Emeritus of Abundance's).
        for line in ["Lightning Bolt", "Regrowth"] {
            let id = decklist_card(table, line).expect(line);
            assert!(name(id) == line && table.part_of[id.0 as usize].is_none() && table.get(id).oracle, "{line}");
        }
        // A split card by its whole name or either half's, each one of its names (CR 709.4a).
        for line in ["Bedeck // Bedazzle", "Bedeck", "Bedazzle", "bedazzle"] {
            assert_eq!(deals(line), Ok("Bedeck // Bedazzle"), "{line}");
        }
        // Each card of a meld pair is a card; the back face they meld into is not (CR 713.1b, 713.5c).
        assert_eq!(deals("Fang, Fearless l'Cie"), Ok("Fang, Fearless l'Cie"));
        assert_eq!(deals("Vanille, Cheerful l'Cie"), Ok("Vanille, Cheerful l'Cie"));
        let refused = |line: &str, says: &[&str]| {
            let why = decklist_card(table, line).expect_err(line);
            assert!(says.iter().all(|s| why.contains(s)), "{line}: {why}");
        };
        refused("Ragnarok, Divine Deliverance", &["combined back face", "Fang, Fearless l'Cie", "Vanille, Cheerful l'Cie", "CR 713.1b"]);
        refused("ragnarok, divine deliverance", &["combined back face"]);
        // An Adventure, an Omen and a prepare spell are their cards' alternative characteristics, never cards (CR 716.2c,
        // 721.2c, 723.2c).
        refused("Stomp", &["Adventure of Bonecrusher Giant", "list Bonecrusher Giant"]);
        refused("Claim Territory", &["Omen of Bloomvine Regent", "list Bloomvine Regent"]);
        refused("Heroic Stanza", &["prepare spell of Abigale, Poet Laureate", "list Abigale, Poet Laureate"]);
        // A part several cards print names each of them: a deck meant one.
        refused("Seed Suture", &["prepare spell of Blossom-Blessed Angel; Emergency Phytomedic and Vigorbloom Vanguard", "each one card", "list the one meant"]);
        // A dungeon begins outside the game, no part of a deck (CR 309.2); a name no card has is none.
        refused("Undercity", &["dungeon card", "CR 309.2"]);
        refused("No Such Card Anywhere", &["no card is named"]);
    }

    /// The deal reads its decks, sideboards and companions so (`decklist_card`): a deck listing a meld pair's back face
    /// is refused, never dealt a library card that is the melded face alone (CR 713.1b).
    #[test]
    fn a_deal_refuses_a_deck_listing_a_meld_result() {
        let named = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let why = deal(&[named(&["Ragnarok, Divine Deliverance", "Forest"]), named(&["Island"])], 1, false, None).err().expect("refused");
        assert!(why.contains("combined back face"), "{why}");
        let sideboards = [named(&["Stomp"]), Vec::new()];
        let outside = Outside { sideboards: &sideboards, ..Outside::default() };
        let why = deal_with(&[named(&["Forest"]), named(&["Island"])], &outside, 1, false, None).err().expect("refused");
        assert!(why.contains("Adventure of Bonecrusher Giant"), "{why}");
        assert!(deal(&[named(&["Fang, Fearless l'Cie", "Vanille, Cheerful l'Cie", "Bedazzle"]), named(&["Island"])], 1, false, None).is_ok());
    }

    /// Every name content/ prints, read as a decklist line (`decklist_card`), against the content files themselves: each
    /// card the engine has is dealt by its own name, in any case, as the definition that is the card (its Adventure, Omen,
    /// prepare spell, back face, halves and meld pair hang on it); its back face's name and either half's deal it too
    /// (CR 711.1, 709.4a); an Adventure's, an Omen's, a prepare spell's and a meld pair's back face's name deal nothing
    /// (CR 716.2c, 721.2c, 723.2c, 713.1b) - unless a card has that name (the 13 prepare spells that are printed cards).
    #[test]
    fn every_content_name_deals_its_card_and_no_part_is_dealt() {
        let table = cards();
        let content = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let mut files: Vec<serde_json::Value> = Vec::new();
        for dataset in std::fs::read_dir(&content).expect("content/").flatten() {
            let Ok(dir) = std::fs::read_dir(dataset.path().join("cards")) else { continue };
            for file in dir.flatten() {
                let text = std::fs::read_to_string(file.path()).expect("a content file");
                files.push(serde_json::from_str(text.strip_prefix('\u{feff}').unwrap_or(&text)).expect("content JSON"));
            }
        }
        let name_of = |v: &serde_json::Value| v.get("name").and_then(|n| n.as_str()).map(str::to_string);
        let fronts: std::collections::HashSet<String> = files.iter().filter_map(name_of).map(|n| n.to_lowercase()).collect();
        // The cards that print each part, by its name: several cards may print one prepare spell (Seed Suture).
        let mut printed_on: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
        for card in &files {
            let inset = ["adventure", "omen", "prepare"].into_iter().filter_map(|k| card.get(k).and_then(name_of));
            for part in inset.chain(card.get("meld").and_then(|m| m.get("into")).and_then(name_of)) {
                printed_on.entry(part).or_default().push(name_of(card).expect("a card's name"));
            }
        }
        let (mut dealt, mut parts) = (0, 0);
        for card in &files {
            let front = name_of(card).expect("a card's name");
            let Ok(id) = decklist_card(table, &front) else {
                // A card the engine does not have yet: nothing of it is in the table but what another card shares.
                assert!(table.find(&front).is_none_or(|id| !table.get(id).oracle || table.get(id).name != front), "{front} is in the table and refused");
                continue;
            };
            dealt += 1;
            let def = table.get(id);
            assert_eq!(def.name, front);
            assert_eq!(decklist_card(table, &front.to_ascii_uppercase()), Ok(id), "{front}, upper case");
            assert!(table.fronts[id.0 as usize].is_none() && table.part_of[id.0 as usize].is_none() && !def.prototyped && !def.mutating, "{front}");
            let has = |key: &str| card.get(key).is_some();
            assert_eq!(def.adventure.is_some(), has("adventure"), "{front}: the Adventure hangs on the dealt definition");
            assert_eq!(def.omen.is_some(), has("omen"), "{front}: the Omen");
            assert_eq!(def.prepare.is_some(), has("prepare"), "{front}: the prepare spell");
            assert_eq!(def.split.is_some(), has("halves"), "{front}: the halves");
            assert_eq!(def.meld.is_some(), has("meld"), "{front}: the meld pair");
            assert_eq!(table.backs[id.0 as usize].is_some(), has("backFace"), "{front}: the back face");
            // Every other name it prints: a back face or a half deals it; a part that no card is named deals nothing.
            let half_names = card.get("halves").and_then(|h| h.as_array()).into_iter().flatten().filter_map(name_of);
            for name in card.get("backFace").and_then(name_of).into_iter().chain(half_names) {
                assert_eq!(decklist_card(table, &name), Ok(id), "{name} names {front}");
            }
            let inset = ["adventure", "omen", "prepare"].into_iter().filter_map(|k| card.get(k).and_then(name_of));
            let melded = card.get("meld").and_then(|m| m.get("into")).and_then(name_of);
            for name in inset.chain(melded) {
                parts += 1;
                match decklist_card(table, &name) {
                    Ok(other) if fronts.contains(&name.to_lowercase()) => assert_eq!(table.get(other).name, name, "{name} is a card"),
                    Ok(other) => panic!("{name}, a part of {front}, deals {}", table.get(other).name),
                    Err(why) => {
                        assert!(!fronts.contains(&name.to_lowercase()), "{name} is a card and is refused: {why}");
                        // Every card the engine has that prints it is named, so a deck that meant any of them is told.
                        let named = printed_on[&name].iter().filter(|card| decklist_card(table, card).is_ok()).all(|card| why.contains(card.as_str()));
                        assert!(named && why.contains("is no card") && why.contains("; list "), "{name}: {why}");
                    }
                }
            }
        }
        assert!(dealt > 1000 && parts > 50, "dealt {dealt} cards and read {parts} parts: is content/ where the test looks?");
    }

    /// "If you cast it any time a sorcery couldn't have been cast, ..." (`CardDef::untimely_cleanup_rider`) is about a cast by
    /// the card's own "you may cast this spell as though it had flash", which every card that prints it prints first
    /// (Weatherlight's cycle): a card with the rider and not the permission would never be cast by its own. And a card has
    /// the rider exactly when its text has the sentence, so none can forget it or carry it unprinted.
    #[test]
    fn a_cleanup_rider_comes_with_its_own_flash_permission() {
        const RIDER: &str = "If you cast it any time a sorcery couldn't have been cast, the controller of the permanent it becomes sacrifices it at the beginning of the next cleanup step.";
        for def in &cards().cards {
            assert!(!def.untimely_cleanup_rider || def.cast_as_though_flash, "{}: a cleanup rider without its own flash permission", def.name);
            assert_eq!(def.untimely_cleanup_rider, def.text.contains(RIDER), "{}: the cleanup rider and its text disagree", def.name);
        }
    }

    /// Craft's materials (CR 702.167a) are exiled by activating an ability, which exiles its source with them: no way of
    /// casting a spell pays them, so a card whose spell costs carry them, or whose craft ability does not exile itself, is
    /// refused here.
    #[test]
    fn only_an_activated_ability_that_exiles_its_source_exiles_materials() {
        for def in &cards().cards {
            for ability in def.abilities.iter().chain(def.delayed.iter()) {
                if let AbilityDef::Activated(a) = ability {
                    assert!(a.cost.crafts().is_none() || a.cost.exiles_self(), "{}: craft exiles its source with its materials", def.name);
                }
            }
            let spell_costs = def.ways.iter().map(|w| w.cost).chain(def.additional_cost).chain(def.optional_cost.map(|o| o.cost));
            for cost in spell_costs.chain(def.additional_choice.iter().map(|c| c.cost)) {
                assert!(cost.crafts().is_none(), "{}: a spell's cost can't exile craft materials", def.name);
            }
        }
    }

    /// A waterbend cost (CR 701.67a-b, `Cost::waterbend`) is paid by a spell's required additional cost and by a cost paid as a
    /// spell or ability resolves (`Game::may_pay`): the one place a cost's waterbend part is set apart to be paid with the mana
    /// when a spell is cast (`Cost::bends`) is `additional_cost`, so one anywhere else - an alternative cost, an optional or a
    /// chosen additional cost, an activated ability's - would not be paid as one. An activated ability's waterbend is its own
    /// (`ActivatedDef::waterbend`), a kicker's `Kicker::waterbend`.
    #[test]
    fn a_waterbend_cost_is_only_a_required_additional_cost() {
        let bends_nothing = |cost: &Cost| cost.parts.iter().all(|p| p.rule.for_mana.is_none());
        for def in &cards().cards {
            for way in def.ways {
                assert!(bends_nothing(&way.cost), "{}: an alternative cost's waterbend would not be paid as one", def.name);
            }
            for cost in def.optional_cost.map(|o| o.cost).into_iter().chain(def.additional_choice.iter().map(|c| c.cost)) {
                assert!(bends_nothing(&cost), "{}: an optional or chosen cost's waterbend would not be paid as one", def.name);
            }
            for ability in def.abilities.iter().chain(def.delayed.iter()) {
                if let AbilityDef::Activated(a) = ability {
                    assert!(bends_nothing(&a.cost), "{}: an activated ability's waterbend is `ActivatedDef::waterbend`", def.name);
                }
            }
        }
    }

    /// The ways of an activated ability's cost that names a choice (`ActivatedDef::cost_choice`) are chosen as it is
    /// announced (CR 601.2b by way of 602.2b), and a way's mana joins the total then (CR 601.2f) - but no way announces an X:
    /// whether the activation could be paid is judged with X at its least for the ability's own {X} only, and a way's
    /// X life or measured X is not asked for. None carries an {X} or a part of X ("pay X life", a measured cost) until a printed
    /// card needs one and the core judges it.
    #[test]
    fn a_way_of_paying_an_ability_cost_announces_no_x() {
        for def in &cards().cards {
            for ability in def.abilities.iter().chain(def.delayed.iter()) {
                if let AbilityDef::Activated(a) = ability {
                    for way in a.cost_choice {
                        assert!(way.cost.mana.x == 0 && !way.cost.parts.has_x(), "{}: a way of paying an ability's cost carries an X", def.name);
                    }
                }
            }
        }
    }

    /// A measured cost (`measured`, a part whose X measures what it takes, `PayPart::measures_x`: "Exile X creature cards from
    /// your graveyard", "Sacrifice a creature with mana value X") is announced with an activated ability's own cost (CR 107.3a,
    /// 601.2b by way of 602.2b), or a spell's additional or optional cost ("Sacrifice X creatures", Immoral Bargain; casualty X)
    /// with the spell's X (`cast`), up to what could pay it (`PayRule::most`), and "collect evidence X", as any other part with X
    /// as its number (`PayParts::one_x`), is chosen only as a resolving payment is paid (CR 107.3f).
    ///
    /// A measured cost is one part of X an activated ability's cost has. Another is a "−X" loyalty cost (`pay::source::LOYALTY_DOWN` with X as its
    /// number, `loyalty_minus_x`): its X is in the activation cost, so it is announced as the ability is activated, before
    /// the targets that are chosen after it, up to the loyalty counters there are (CR 107.3a, 601.2b-c by way of 602.2b, 606.4,
    /// 606.6, 118.3) - `activate.rs` announces it where the cost's `loyalty()` is `LOYALTY_MINUS_X` - and the part is paid
    /// at the X announced (`PayParts::at_x` with the ability's X), which its effect reads on resolution. Never late.
    ///
    /// "Pay X life" (`pay_x_life`, `pay::drawn::LIFE` with X as its number) is another: a spell's additional cost (Toxic
    /// Deluge) or an ability's (Krumar Initiate), whose X is announced with the spell's or the ability's, up to the life there
    /// is (CR 107.3a, 119.4, 601.2b), and paid at it. "Blight X" (`blight::cost_x`, `pay::chosen::BLIGHT` with X as its number)
    /// is a spell's additional cost (Soul Immolation), its X announced with the spell's (CR 601.2b) and paid at it. "Waterbend
    /// {X}" (`Cost::waterbend`, `pay::for_mana::WATERBEND` with X as its number) is one too (Crashing Wave): its {X} is mana of
    /// the cost itself (`ForMana::own`), the spell's X, announced with it and paid with the mana (CR 701.67a-b).
    #[test]
    fn a_part_of_x_is_announced_or_only_a_resolution_payment() {
        let x_life = |p: cantrip_api::pay::PayPart| p.rule.does.draws == Some(cantrip_api::pay::Draws::Life);
        let x_blight = |p: cantrip_api::pay::PayPart| std::ptr::eq(p.rule, &cantrip_api::pay::chosen::BLIGHT);
        let x_bent = |p: cantrip_api::pay::PayPart| p.rule.for_mana.is_some_and(|f| f.own);
        for def in &cards().cards {
            for cost in def.additional_cost.iter().chain(def.optional_cost.iter().map(|o| &o.cost)) {
                assert!(cost.parts.iter().all(|p| !p.x || p.measures_x() || x_life(p) || x_blight(p) || x_bent(p)), "{}: a spell's cost has a part of X that is no measured cost, X life, blight X or waterbend X", def.name);
            }
            for ability in def.abilities.iter().chain(def.delayed.iter()) {
                if let AbilityDef::Activated(a) = ability {
                    // A measured cost, a "−X" loyalty cost, the ones the activation announces X for, and "Pay X life".
                    let announced = a.cost.loyalty() == Some(LOYALTY_MINUS_X);
                    assert!(a.cost.parts.iter().all(|p| !p.x || p.measures_x() || p.rule.does.loyalty && announced || x_life(p)), "{}: an activated ability's cost has a part of X that is no measured cost, loyalty cost or X life", def.name);
                }
            }
        }
    }

    /// A creature whose power or toughness is printed as a star has it from a characteristic-defining ability (CR 208.2a), and
    /// once that is lost (CR 604.3, 613.1f) the star is worth 0 (CR 208.5): `StaticDef::lost_pt` says what it leaves, so the next
    /// card with a star cannot forget it.
    #[test]
    fn every_star_creature_says_what_its_power_and_toughness_are_once_the_ability_is_lost() {
        for def in &cards().cards {
            if !def.is(CardType::Creature) || (def.power.is_some() && def.toughness.is_some()) {
                continue;
            }
            for st in def.statics.iter().filter(|s| s.own && s.layer == Layer::PtDefine) {
                assert!(st.lost_pt.is_some(), "{}: its power and toughness are defined by an ability, and `.lost_pt(power, toughness)` is missing", def.name);
            }
        }
    }
}
