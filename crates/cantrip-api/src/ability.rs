//! How a card writes its abilities: the cost on the left, what the ability does on the right, its printed text last.
//!
//! ```ignore
//! mana_ability(TAP, add(Mana::G), "{T}: Add {G}.")
//! ability(cost("{2}{G}"), pump_team, "{2}{G}: Creatures you control get +0/+1 until end of turn.")
//! ability(loyalty(-2), steal, "\u{2212}2: Gain control of target artifact.").targets(&[targets::ARTIFACT])
//! triggered(when(EventMask::ZONE_CHANGE, this_enters), draw_a_card, "When this creature enters, draw a card.")
//! ```
//!
//! What few abilities need (targets, "activate only once each turn", a condition) is a method after the call. The
//! rest of a card is written the same way: `spell(&[targets::ANY], effect)`, `target(filter)`,
//! `static_ability(layer, affects, apply, text)`, `mode(effect, text)`, `replacement(kind, applies, apply, hint)`,
//! `way(cost, from, text)`, `kicker(mana("{2}"))`.

use cantrip_state::*;

use crate::card::*;
use crate::event::EventMask;
use crate::game::{Game, Suspend};
use crate::replace::{GrantedApplies, GrantedApply, GrantedDamage, GrantedReplacementDef, GrantedThen, ReplacementApplies, ReplacementApply, ReplacementDamage, ReplacementDef, ReplacementKind, ReplacementPlus, ReplacementThen};

/// The tap symbol, {T} (CR 107.5): a part of its own (`pay::source::TAP`).
pub const TAP: Cost = part(&crate::pay::source::TAP, 1);

/// "Sacrifice this permanent" (CR 701.21): a part of its own (`pay::source::SACRIFICE`).
pub const SACRIFICE_THIS: Cost = part(&crate::pay::source::SACRIFICE, 1);

/// "Discard this card" (CR 701.9): a part of its own (`pay::source::DISCARD`). Cycling's is its keyword's.
pub const DISCARD_THIS: Cost = part(&crate::pay::source::DISCARD, 1);

/// "Exile this card" or "Exile this permanent", from the zone the ability functions in (`pay::source::EXILE`).
pub const EXILE_THIS: Cost = part(&crate::pay::source::EXILE, 1);

/// "Reveal the creature type you chose" (CR 118.3, 701.20a): a part of its own (`pay::source::REVEAL_SECRET_TYPE`).
pub const REVEAL_SECRET_TYPE: Cost = part(&crate::pay::source::REVEAL_SECRET_TYPE, 1);

/// "Exert this permanent" (CR 701.43a): a part of its own (`pay::source::EXERT`).
pub const EXERT: Cost = part(&crate::pay::source::EXERT, 1);

/// "Unattach this Equipment" (CR 701.3d): a part of its own (`pay::source::UNATTACH`).
pub const UNATTACH_THIS: Cost = part(&crate::pay::source::UNATTACH, 1);

/// "Return this permanent to its owner's hand": a part of its own (`pay::source::RETURN`).
pub const RETURN_THIS: Cost = part(&crate::pay::source::RETURN, 1);

/// Put this card into its owner's library as an activated ability's cost (CR 118.3, 401.4): a part of its own for each
/// place (`pay::source::LIBRARY_TOP` and the rest).
pub const fn put_self_into_library(place: LibraryPlace) -> Cost {
    use crate::pay::source;
    match place {
        LibraryPlace::Top => part(&source::LIBRARY_TOP, 1),
        LibraryPlace::Bottom => part(&source::LIBRARY_BOTTOM, 1),
        LibraryPlace::BottomInRandomOrder => part(&source::LIBRARY_BOTTOM_RANDOM, 1),
        LibraryPlace::ShuffledIn => part(&source::LIBRARY_SHUFFLED, 1),
        LibraryPlace::FromTop(n) => part(&source::LIBRARY_FROM_TOP, n as u32),
    }
}

/// "Sacrifice [the card that gives this ability]" in an ability another permanent gives (CR 201.5a: the name means that object,
/// not any of that name): Deconstruction Hammer's. Paid with the permanent the activation names as what gave the ability
/// (`ActionOption::granted_by`); an ability no permanent gave can't pay it.
pub const SACRIFICE_GIVER: Cost = part(&crate::pay::given::SACRIFICE_GIVER, 1);

/// "Exile [the card that gives this ability]" in an ability another permanent gives (CR 201.5a, 406.2): The Dominion Bracelet's.
pub const EXILE_GIVER: Cost = part(&crate::pay::given::EXILE_GIVER, 1);

/// "Tap [the card that gives this ability]" in an ability another permanent gives (CR 201.5a, 701.26a): Fishing Pole's.
pub const TAP_GIVER: Cost = part(&crate::pay::given::TAP_GIVER, 1);

/// "Discard your hand" (CR 701.9): a part of its own (`pay::chosen::DISCARD_HAND`).
pub const DISCARD_HAND: Cost = part(&crate::pay::chosen::DISCARD_HAND, 1);

/// "Remove a counter from this permanent", of any kind: a part of its own (`pay::source::REMOVE_A_COUNTER`).
pub const REMOVE_A_COUNTER: Cost = part(&crate::pay::source::REMOVE_A_COUNTER, 1);

/// "Sacrifice N [permanents]" that pass the filter (CR 701.21).
pub const fn sacrifice(n: u32, filter: ObjectFilter) -> Cost {
    Cost::sacrifice(n, filter)
}

/// "Sacrifice N [permanents] with different names" and the like (CR 701.21, 601.2h): the group chosen must pass `rule`, a part of a
/// selection (`select::DIFFERENT_NAMES`), as well as each pass the filter.
pub const fn sacrifice_together(n: u32, filter: ObjectFilter, rule: &'static Part) -> Cost {
    Cost::sacrifice_together(n, filter, rule)
}

/// "Sacrifice one or more [permanents]" with nothing announced: as many as the payer chooses as the cost is paid, one at least
/// (`pay::chosen::SACRIFICE_ONE_OR_MORE`: Plumb the Forbidden's additional cost). An activated ability's, whose number is its X,
/// is `measured(&pay::chosen::SACRIFICE_X_ONE_OR_MORE, filter)` (Radiant Lotus).
pub const fn sacrifice_one_or_more(filter: ObjectFilter) -> Cost {
    Cost { parts: crate::pay::PayParts::one_filtered(&crate::pay::chosen::SACRIFICE_ONE_OR_MORE, 1, filter), ..Cost::NONE }
}

/// "Remove any number of [kind] counters from this permanent": as many as X, announced as the ability is activated up to the
/// counters there are, or chosen as a resolving payment is paid (`pay::source::REMOVE_X_COUNTERS`); the ability's X.
pub const fn remove_any_number_of_counters(kind: CounterKind) -> Cost {
    Cost { parts: crate::pay::PayParts::one_x_of(&crate::pay::source::REMOVE_X_COUNTERS, kind), ..Cost::NONE }
}

/// "Discard one or more [kind of] cards" with nothing announced: as many as the payer chooses as the cost is paid, one at least
/// (`pay::chosen::DISCARD_ONE_OR_MORE`: Loamcrafter Faun's).
pub const fn discard_one_or_more(filter: ObjectFilter) -> Cost {
    Cost { parts: crate::pay::PayParts::one_filtered(&crate::pay::chosen::DISCARD_ONE_OR_MORE, 1, filter), ..Cost::NONE }
}

/// "Return N [permanents] you control to their owner's hand".
pub const fn return_to_hand(n: u32, filter: ObjectFilter) -> Cost {
    Cost::return_to_hand(n, filter)
}

/// "Return N tapped [permanents] you control to their owner's hand" (web-slinging, CR 702.188a): chosen once the mana
/// is paid, so one tapped for mana while paying may be returned (`pay::chosen::RETURN_TAPPED`).
pub const fn return_tapped_to_hand(n: u32, filter: ObjectFilter) -> Cost {
    Cost::return_tapped_to_hand(n, filter)
}

/// "Exile N [permanents] you control" (CR 118.3): The Soul Stone's "Exile a creature you control", Food Chain's. Chosen as
/// the cost is chosen (CR 601.2h, 602.2b); the exiled permanents are the ability's `Query::cost_objects` (read as they
/// last were on the battlefield, CR 608.2h: "the exiled creature's mana value"), and are "exiled with" its source (CR
/// 607.2a).
pub const fn exile_permanents(n: u32, filter: ObjectFilter) -> Cost {
    Cost::exile_permanents(n, filter)
}

/// "Tap N untapped [permanents] you control" (CR 118.3): not the {T} symbol.
pub const fn tap_untapped(n: u32, filter: ObjectFilter) -> Cost {
    Cost::tap_untapped(n, filter)
}

/// "Tap X untapped [permanents] you control" (CR 118.3, 107.3a): X announced as the ability is activated, then that many
/// permanents that pass the filter tapped (`pay::chosen::TAP` with X as its number, `measured`). The ability's effect reads X as
/// `StackItem::x`.
pub const fn tap_x_untapped(filter: ObjectFilter) -> Cost {
    measured(&crate::pay::chosen::TAP, filter)
}

/// An activated ability's cost that takes objects passing `filter` whose measure is X, the part `rule` with X as its number
/// (`PayPart::measures_x`): "Sacrifice X Squirrels" is `measured(&pay::chosen::SACRIFICE, squirrel)`, "Exile X artifact cards
/// from your graveyard" `measured(&pay::chosen::EXILE_FROM_GRAVEYARD, artifact)`; a mana value of X or a total of X is one of
/// `cantrip_mechanics::mana_value_x`'s. X is announced as the ability is activated (CR 107.3a, 601.2b by way of 602.2b), up to
/// the most what could pay it measures (`PayRule::most`), and is the ability's X (`StackItem::x`, one value for every X of it,
/// CR 107.3i) for its effect and targets to read; what pays it is chosen as the cost is paid (CR 601.2h), its measure read then.
pub const fn measured(rule: &'static crate::pay::PayRule, filter: ObjectFilter) -> Cost {
    assert!(rule.most.is_some(), "a measured cost's rule says the most its X could be (`PayRule::most`)");
    Cost { parts: crate::pay::PayParts::of(crate::pay::PayPart { x: true, filter: Some(filter), ..crate::pay::PayPart::new(rule, 0) }), ..Cost::NONE }
}

/// "Discard N cards" (CR 701.9): any cards of the hand (`pay::chosen::DISCARD`).
pub const fn discard_cards(n: u32) -> Cost {
    part(&crate::pay::chosen::DISCARD, n)
}

/// "Discard N [kind of] cards" (CR 701.9): only cards that pass the filter, a cost that specifies a characteristic of them
/// (CR 701.9c) - a filter that passes every card would still be read as naming one, so "discard N cards" is `discard_cards`.
pub const fn discard(n: u32, filter: ObjectFilter) -> Cost {
    Cost { parts: crate::pay::PayParts::one_filtered(&crate::pay::chosen::DISCARD, n, filter), ..Cost::NONE }
}

/// "Discard N cards at random" (CR 701.9b): taken at random as the cost is paid, after every other part (CR 601.2h;
/// `pay::chosen::DISCARD_AT_RANDOM`).
pub const fn discard_cards_at_random(n: u32) -> Cost {
    part(&crate::pay::chosen::DISCARD_AT_RANDOM, n)
}

/// "Exile N cards that pass the filter from your hand", other than this one (CR 118.9; `pay::chosen::EXILE_FROM_HAND`).
pub const fn exile_from_hand(n: u32, filter: ObjectFilter) -> Cost {
    Cost { parts: crate::pay::PayParts::one_filtered(&crate::pay::chosen::EXILE_FROM_HAND, n, filter), ..Cost::NONE }
}

/// "Remove N [kind] counters from this permanent": a part of its own (`pay::source::REMOVE_COUNTERS`).
pub const fn remove_counters(kind: CounterKind, n: u8) -> Cost {
    Cost { parts: crate::pay::PayParts::one_of(&crate::pay::source::REMOVE_COUNTERS, n as u32, kind), ..Cost::NONE }
}

/// "Remove N counters from among [permanents you control that pass the filter]", of any kinds (CR 118.3, 122.1;
/// `pay::chosen::REMOVE_COUNTERS_AMONG`).
pub const fn remove_counters_among(n: u32, filter: ObjectFilter) -> Cost {
    Cost { parts: crate::pay::PayParts::one_filtered(&crate::pay::chosen::REMOVE_COUNTERS_AMONG, n, filter), ..Cost::NONE }
}

/// "Remove N [kind] counters from among [permanents you control that pass the filter]": only counters of that kind pay it
/// (CR 118.3, 122.1). "Remove two +1/+1 counters from among creatures you control" (Hopeful Initiate).
pub const fn remove_kind_counters_among(kind: CounterKind, n: u32, filter: ObjectFilter) -> Cost {
    let part = crate::pay::PayPart { kind: Some(kind), filter: Some(filter), ..crate::pay::PayPart::new(&crate::pay::chosen::REMOVE_COUNTERS_AMONG, n) };
    Cost { parts: crate::pay::PayParts::of(part), ..Cost::NONE }
}

/// "Put N [kind] counters on this [permanent]" as a cost (CR 118.3, 602.2b): Mazemind Tome's page counter.
pub const fn put_counters(kind: CounterKind, n: u32) -> Cost {
    Cost { parts: crate::pay::PayParts::one_of(&crate::pay::source::PUT_COUNTERS, n, kind), ..Cost::NONE }
}

/// "Exile N cards from your graveyard" other than this one (`pay::chosen::EXILE_FROM_GRAVEYARD`).
pub const fn exile_from_graveyard(n: u32) -> Cost {
    part(&crate::pay::chosen::EXILE_FROM_GRAVEYARD, n)
}

/// "Exile N [quality] cards from your graveyard" other than this one: "Exile three creature cards from your graveyard".
pub const fn exile_from_graveyard_of(n: u32, filter: ObjectFilter) -> Cost {
    Cost { parts: crate::pay::PayParts::one_filtered(&crate::pay::chosen::EXILE_FROM_GRAVEYARD, n, filter), ..Cost::NONE }
}

/// "Exile N [quality] cards from a single graveyard" (Night Soil) or "Exile a [quality] card from a graveyard" (Thelon of
/// Havenwood): the cards of one graveyard, any player's, chosen as the cost is chosen (CR 601.2h by way of 602.2b), and
/// payable only while one graveyard holds that many of them (CR 118.3).
pub const fn exile_from_a_graveyard_of(n: u32, filter: ObjectFilter) -> Cost {
    Cost { parts: crate::pay::PayParts::one_filtered(&crate::pay::chosen::EXILE_FROM_A_GRAVEYARD, n, filter), ..Cost::NONE }
}

/// The part `rule` with its number `n` as a cost (`cantrip_api::pay`): "Crew 3" is `part(&CREW, 3)`. A payment one card
/// alone prints is a `PayRule` in that card's file.
pub const fn part(rule: &'static crate::pay::PayRule, n: u32) -> Cost {
    Cost { parts: crate::pay::PayParts::one(rule, n), ..Cost::NONE }
}

/// A cost written in mana symbols as printed: `cost("{2}{G}")`, `cost("{X}{R}")`, `cost("{W/U}")`, `cost("{G/P}")`,
/// `cost("{1}, {T}")`. Read as the card is compiled: a symbol it doesn't know fails the build.
pub const fn cost(symbols: &str) -> Cost {
    let (mana, tap) = parse_symbols(symbols);
    Cost { mana, ..if tap { TAP } else { Cost::NONE } }
}

/// A mana cost written in its symbols as printed: `mana("{2}{G}")`, `mana("{X}{R}")`, `mana("{W/U}")`, `mana("{G/P}")`.
/// Read as the card is compiled: a symbol it doesn't know fails the build.
pub const fn mana(symbols: &str) -> ManaCost {
    let (mana, tap) = parse_symbols(symbols);
    assert!(!tap, "the tap symbol is not mana: write it in cost()");
    mana
}

/// N generic mana, N worked out by the card: `generic(price)`.
pub const fn generic(n: u32) -> ManaCost {
    ManaCost { generic: n, ..ManaCost::ZERO }
}

const fn parse_symbols(symbols: &str) -> (ManaCost, bool) {
    let b = symbols.as_bytes();
    let mut c = ManaCost::ZERO;
    let mut tap = false;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'{' => {}
            b'}' | b',' | b' ' => {
                i += 1;
                continue;
            }
            _ => panic!("a mana symbol is written in braces"),
        }
        let mut j = i + 1;
        while j < b.len() && b[j] != b'}' {
            j += 1;
        }
        assert!(j < b.len(), "an unclosed mana symbol");
        let inner = (i + 1, j);
        match inner.1 - inner.0 {
            1 => match b[inner.0] {
                b'T' => tap = true,
                b'X' => c.x += 1,
                b'S' => c.snow += 1,
                b'0'..=b'9' => c.generic += (b[inner.0] - b'0') as u32,
                m => c.symbols[mana_of(m) as usize] += 1,
            },
            2 => {
                assert!(b[inner.0].is_ascii_digit() && b[inner.0 + 1].is_ascii_digit(), "an unknown mana symbol");
                c.generic += ((b[inner.0] - b'0') * 10 + (b[inner.0 + 1] - b'0')) as u32;
            }
            3 => {
                assert!(b[inner.0 + 1] == b'/', "an unknown mana symbol");
                if b[inner.0] == b'2' {
                    // A monocolored hybrid symbol, {2/W} (CR 107.4e).
                    let color = mana_of(b[inner.0 + 2]);
                    assert!(!matches!(color, Mana::C), "a monocolored hybrid symbol has a color");
                    c.twobrid[color as usize] += 1;
                    i = j + 1;
                    continue;
                }
                let first = mana_of(b[inner.0]);
                if b[inner.0 + 2] == b'P' {
                    assert!(!matches!(first, Mana::C), "Phyrexian colorless mana is not a symbol");
                    c.phyrexian[first as usize] += 1;
                } else {
                    assert!(c.hybrid.add((first, mana_of(b[inner.0 + 2])), 1), "a hybrid symbol is two types");
                }
            }
            5 => {
                // A hybrid Phyrexian symbol, {G/U/P} (CR 107.4f).
                assert!(b[inner.0 + 1] == b'/' && b[inner.0 + 3] == b'/' && b[inner.0 + 4] == b'P', "an unknown mana symbol");
                let Some(at) = hybrid_phyrexian_index(color_of(b[inner.0]), color_of(b[inner.0 + 2])) else {
                    panic!("a hybrid Phyrexian symbol is two colors")
                };
                c.hybrid_phyrexian[at] += 1;
            }
            _ => panic!("an unknown mana symbol"),
        }
        i = j + 1;
    }
    (c, tap)
}

const fn mana_of(symbol: u8) -> Mana {
    match symbol {
        b'W' => Mana::W,
        b'U' => Mana::U,
        b'B' => Mana::B,
        b'R' => Mana::R,
        b'G' => Mana::G,
        b'C' => Mana::C,
        _ => panic!("an unknown mana symbol"),
    }
}

const fn color_of(symbol: u8) -> Color {
    match symbol {
        b'W' => Color::White,
        b'U' => Color::Blue,
        b'B' => Color::Black,
        b'R' => Color::Red,
        b'G' => Color::Green,
        _ => panic!("a hybrid Phyrexian symbol is two colors"),
    }
}

/// A loyalty cost (CR 606.4): `loyalty(1)` for +1, `loyalty(-2)` for -2. Its ability is activated at sorcery speed
/// (CR 606.3).
pub const fn loyalty(n: i8) -> Cost {
    use crate::pay::{source, PayParts};
    let parts = if n == LOYALTY_MINUS_X {
        PayParts::one_x_of(&source::LOYALTY_DOWN, CounterKind::Loyalty)
    } else if n < 0 {
        PayParts::one_of(&source::LOYALTY_DOWN, n.unsigned_abs() as u32, CounterKind::Loyalty)
    } else {
        PayParts::one_of(&source::LOYALTY_UP, n as u32, CounterKind::Loyalty)
    };
    Cost { parts, ..Cost::NONE }
}

/// The loyalty cost "−X" (CR 606.4, 107.3): `loyalty_minus_x()`.
pub const LOYALTY_MINUS_X: i8 = i8::MIN;

/// A loyalty cost of "−X" (CR 606.4, 107.3): X is announced as the ability is activated (CR 601.2b by way of 602.2b), up
/// to the loyalty the permanent has, since a cost can't remove counters that aren't there (CR 118.3); that many loyalty
/// counters are removed as the cost is paid, and the ability reads X as `StackItem::x`. Chandra, Chill of Compliance,
/// Ugin, the Spirit Dragon and Tezzeret the Seeker print it.
pub const fn loyalty_minus_x() -> Cost {
    loyalty(LOYALTY_MINUS_X)
}

/// "Pay N life" (CR 119.4): `pay::drawn::LIFE`.
pub const fn life(n: u32) -> Cost {
    Cost::pay_life(n)
}

/// "Pay X life" (CR 119.4, 107.3a): X announced with the spell or ability, its life `pay::drawn::LIFE` (Toxic Deluge, Krumar
/// Initiate).
pub const fn pay_x_life() -> Cost {
    Cost { parts: crate::pay::PayParts::one_x(&crate::pay::drawn::LIFE), ..Cost::NONE }
}

/// "Pay {E}{E}" (CR 107.14): `n` energy counters, `pay::drawn::ENERGY`.
pub const fn energy(n: u32) -> Cost {
    Cost::pay_energy(n)
}

/// A cost of this mana alone, worked out as the effect runs: Override's {1} per artifact, Flash's creature's mana cost
/// less {2} (`Game::may_pay`).
pub const fn of_mana(mana: ManaCost) -> Cost {
    Cost { mana, ..Cost::NONE }
}

/// An activated ability (CR 602) that uses the stack: pay `cost`, then `effect` as it resolves. A loyalty ability is
/// activated at sorcery speed (CR 606.3).
pub const fn ability(cost: Cost, effect: Effect, text: &'static str) -> AbilityDef {
    AbilityDef::Activated(ActivatedDef {
        text,
        cost,
        effect,
        timing: if cost.is_loyalty() { Timing::Sorcery } else { Timing::Instant },
        ..ActivatedDef::BLANK
    })
}

/// A mana ability (CR 605.1a): pay `cost`, and what `adds` says is added at once, never on the stack (CR 605.3).
pub const fn mana_ability(cost: Cost, adds: Adds, text: &'static str) -> AbilityDef {
    // "Remove any number of storage counters" is the one measured part a mana ability has (CR 605.3a: announced as it is
    // activated).
    assert!(cost.parts.measures_only_counters(), "a mana ability's measured cost other than counters removed is not supported yet");
    if matches!(adds.capability, Some(ManaCapability::FiniteBundles(..))) {
        assert!(adds.effect.is_none() && adds.any == 0 && !adds.any_color, "bundle choices cannot combine with a separate mana effect or color choice");
    }
    AbilityDef::Activated(ActivatedDef {
        text,
        cost,
        mana: adds.effect,
        mana_capability: adds.capability,
        adds: adds.pool,
        adds_any: adds.any,
        any_color: adds.any_color,
        colors: adds.colors,
        restricted: adds.restricted,
        mana_rider: adds.rider,
        ..ActivatedDef::BLANK
    })
}

/// A granted special action taken at mana-ability times (CR 116.2c, 117.1d): pay life and add fixed mana at once.
/// Grant it with `SpecialActionTiming::ManaAbility`; its creating spell or ability supplies the mana's source.
pub const fn life_for_mana_action(life_paid: u8, adds: ManaPool, text: &'static str) -> AbilityDef {
    assert!(life_paid > 0, "a repeatable life-for-mana action must cost life");
    AbilityDef::Activated(ActivatedDef { text, cost: life(life_paid as u32), adds, special_action: true, ..ActivatedDef::BLANK })
}

/// When a triggered ability triggers (CR 603.2): the events it listens to, and whether one of them is its trigger event.
#[derive(Clone, Copy)]
pub struct Trigger {
    pub listens: EventMask,
    pub matches: TriggerMatch,
    /// The trigger event asked with the ability's controller, in place of `matches` when set (`when_asked`).
    pub asked: Option<AskedMatch>,
    /// The zones the trigger condition functions in (CR 113.6, 113.6k; `TriggeredDef::functions`): the battlefield, unless
    /// the condition can't trigger from there.
    pub functions: ZoneKinds,
    /// An "is dealt damage" condition, made only by `when_dealt_damage` (`TriggeredDef::dealt`).
    pub dealt: Option<DealtDamageFilter>,
    /// Its trigger event is a single counter (`Trigger::each_counter`, `TriggeredDef::each_counter`).
    pub each_counter: bool,
    /// The events of one time that it matches trigger it once (`TriggeredDef::once_per_batch`), set by its wording:
    /// `Trigger::for_the_first_time`. A "one or more" ability says so on the ability (`AbilityDef::once_per_batch`).
    pub once_per_batch: bool,
}

/// The trigger of a triggered ability: `when(EventMask::ZONE_CHANGE, this_enters)`. It functions on the battlefield (CR 113.6).
/// Never for "is dealt damage", which is `when_dealt_damage`.
pub const fn when(listens: EventMask, matches: TriggerMatch) -> Trigger {
    Trigger { listens, matches, asked: None, functions: ON_THE_BATTLEFIELD, dealt: None, each_counter: false, once_per_batch: false }
}

/// "Whenever [a creature or player] is dealt damage" - "this creature is dealt damage", "you're dealt damage", "enchanted
/// creature is dealt damage", "an opponent is dealt noncombat damage" (CR 120.2, 603.2c): the one way to write a trigger
/// condition whose event is something's being dealt damage rather than a source's dealing it. `filter` says which
/// recipient the text names, and what else it says of the damage (`DealtDamageFilter`); the engine asks it of each damage
/// of more than 0 (CR 120.8), makes the recipient the trigger's subject ("it", "that player") with the amount `data[0]`
/// (`.damage_amount()` for "that much"), and adds up the damage dealt to one recipient at once as one trigger event, however
/// many sources dealt it (the enrage ruling of Ripjaw Raptor: "If multiple sources deal damage to Ripjaw Raptor at once, its
/// ability triggers only once"; CR 510.2), where "whenever a source deals damage to ..." (`when`) is one for each source.
/// The rules decide that from the words, so no card states it; two recipients dealt damage at once are two events.
pub const fn when_dealt_damage(filter: DealtDamageFilter) -> Trigger {
    Trigger { listens: EventMask::DAMAGE, matches: crate::card::no_match, asked: None, functions: ON_THE_BATTLEFIELD, dealt: Some(filter), each_counter: false, once_per_batch: false }
}

/// "When you cast this spell" (CR 601.2i, 603.2): the trigger of the spell's own casting, which `matches` is asked of (the
/// `SpellCast` event whose `spell` is the source, with anything else the condition says). A spell is cast on the stack, so
/// the condition can't trigger from the battlefield and functions from the stack (CR 113.6k): every trigger of this form
/// is made here, so none can be left functioning where its spell never is. Storm, cascade, replicate, ripple and casualty
/// (CR 702.40a, 702.85a, 702.56a, 702.60a, 702.153a) and Emrakul, the Promised End's "When you cast this spell" use it.
pub const fn when_this_spell_is_cast(matches: TriggerMatch) -> Trigger {
    Trigger { listens: EventMask::SPELL_CAST, matches, asked: None, functions: ON_THE_STACK, dealt: None, each_counter: false, once_per_batch: false }
}

/// Where a triggered ability functions unless its trigger condition or its text says otherwise (CR 113.6).
pub const ON_THE_BATTLEFIELD: ZoneKinds = ZoneKinds::of(&[ZoneKind::Battlefield]);
/// Where "when you cast this spell" functions (CR 113.6k, `when_this_spell_is_cast`).
pub const ON_THE_STACK: ZoneKinds = ZoneKinds::of(&[ZoneKind::Stack]);
/// Where an ability that returns "this card from your graveyard" functions (CR 113.6m), and one that triggers on its own
/// card being put into a graveyard (CR 113.6k).
pub const IN_A_GRAVEYARD: ZoneKinds = ZoneKinds::of(&[ZoneKind::Graveyard]);
/// Where a trigger on its own card being discarded functions - "when you discard this card", "when you cycle this card",
/// "when a spell or ability an opponent controls causes you to discard this card": every zone a discarded card can wind up
/// in, a replacement effect's included (CR 113.6k, 702.29c, 614.1) - its graveyard, exile (madness, Leyline of the Void),
/// the battlefield (Obstinate Baloth), its hand, and its library (Library of Leng, Wheel of Sun and Moon). The discard is the
/// event, not a move to a graveyard, so this holds for one whose effect then returns "this card from your graveyard" (Sand
/// Golem, Mangara's Blessing) too. One put into a hidden zone unrevealed triggers on nothing (CR 701.9c,
/// `Event::Discarded::undefined`).
pub const WHERE_A_DISCARD_ENDS: ZoneKinds =
    ZoneKinds::of(&[ZoneKind::Graveyard, ZoneKind::Exile, ZoneKind::Library, ZoneKind::Hand, ZoneKind::Battlefield]);

impl Trigger {
    /// A trigger condition that can't trigger from the battlefield, which functions in the zones it can trigger from (CR
    /// 113.6k): a shared matcher's own, as "when this card is put into a graveyard from anywhere" functions from the
    /// graveyard it was put into (`cantrip_mechanics::triggers::PUT_INTO_A_GRAVEYARD_FROM_ANYWHERE`).
    pub const fn functions_in(self, zones: ZoneKinds) -> Trigger {
        Trigger { functions: zones, ..self }
    }

    /// "Is dealt damage or [another event]" (CR 603.2): an "is dealt damage" condition (`when_dealt_damage`) that also
    /// triggers on the events `listens` names, where `matches` says (Cryoshatter's "becomes tapped or is dealt damage").
    /// `matches` is asked only of those events, never of damage; a triggering on one of them is its own trigger event,
    /// never added to the damage (CR 603.2c).
    pub const fn or_when(self, listens: EventMask, matches: TriggerMatch) -> Trigger {
        assert!(self.dealt.is_some() && listens.0 & EventMask::DAMAGE.0 == 0,"or_when adds events other than damage to an \"is dealt damage\" condition");
        Trigger { listens: EventMask(self.listens.0 | listens.0), matches, ..self }
    }

    /// A trigger event that is one counter's being put on or removed from something, so an event that puts or removes
    /// several at once triggers it once for each (CR 603.2c, 122.6; `TriggeredDef::each_counter`): "whenever a +1/+1 counter
    /// is put on this creature" (Fathom Mage, Bloodcrazed Hoplite), "whenever a time counter is removed from this card while
    /// it's exiled" (Aeon Chronicler). Set on the shared trigger condition that has the wording, beside its "one or more"
    /// sibling, which does not; `listens` must be counters' alone.
    pub const fn each_counter(self) -> Trigger {
        assert!(
            self.dealt.is_none() && !self.once_per_batch && self.listens.0 & !(EventMask::COUNTERS.0 | EventMask::PLAYER_COUNTERS.0) == 0,
            "each_counter is a trigger on counters put or removed alone, never for the first time"
        );
        Trigger { each_counter: true, ..self }
    }

    /// "Whenever [something happens] for the first time each turn" (CR 603.2, 603.2c): nothing happens for the first time twice in
    /// one turn, so the events of one time that are the first trigger it once, however many there are (Vanguard Seraph's and Cat
    /// Collector's rulings: "triggers just once for your first life-gaining event on each turn"). What came before is the matcher's
    /// question, of the event history: no such event this turn. The history it sees ends just before the events of the time being
    /// judged, so each of several at once finds none before it; this makes them the one first time they are. The trigger is
    /// about the first of them in the order they happened. Every "for the first time" trigger condition is made with it
    /// (`cantrip-cards/tests/first_time_matches_text.rs`); it is a trigger condition and no limit on how often the ability triggers, so what
    /// makes it trigger an additional time (CR 603.2d) still does. "If it's the first time [it happened to] that creature" is one
    /// first time for each creature instead, and is no "for the first time".
    pub const fn for_the_first_time(self) -> Trigger {
        assert!(
            self.dealt.is_none() && !self.each_counter,
            "\"for the first time\" is one trigger for the events of one time: never each counter, nor \"is dealt damage\", which adds up by recipient"
        );
        Trigger { once_per_batch: true, ..self }
    }
}

/// The trigger of a triggered ability whose trigger event says "you": `matches` is told the ability's controller
/// (`AskedMatch`), which a delayed triggered ability keeps from the spell or ability that created it (CR 603.7d-e).
pub const fn when_asked(listens: EventMask, matches: AskedMatch) -> Trigger {
    Trigger { listens, matches: crate::card::no_match, asked: Some(matches), functions: ON_THE_BATTLEFIELD, dealt: None, each_counter: false, once_per_batch: false }
}

/// A triggered ability (CR 603): when `trigger` triggers, `effect` as it resolves.
pub const fn triggered(trigger: Trigger, effect: Effect, text: &'static str) -> AbilityDef {
    AbilityDef::Triggered(TriggeredDef {
        text,
        listens: trigger.listens,
        matches: trigger.matches,
        asked: trigger.asked,
        functions: trigger.functions,
        dealt: trigger.dealt,
        each_counter: trigger.each_counter,
        once_per_batch: trigger.once_per_batch,
        effect,
        ..TriggeredDef::BLANK
    })
}

/// A triggered effect whose preparation determines a full-width mana count, followed only by
/// independently choosing each unit's color (CR 106.4, 608.2c-d). This constructs the actual effect
/// and its hypothetical terminal authority together; it does not annotate an opaque effect.
/// The trigger retains ordinary timing and conditions (CR 603.4, 605.1b).
pub const fn triggered_mana_combination(trigger: Trigger,
    prepare: fn(&mut dyn Game, &StackItem) -> Result<u32, Suspend>, colors: ColorSet, text: &'static str) -> AbilityDef {
    assert!(colors.0 > 0 && colors.0 & !0b11111 == 0, "a combination needs at least one color");
    AbilityDef::Triggered(TriggeredDef { text, listens: trigger.listens, matches: trigger.matches,
        asked: trigger.asked, functions: trigger.functions, dealt: trigger.dealt, each_counter: trigger.each_counter,
        once_per_batch: trigger.once_per_batch, produces_mana: true,
        mana_combination: Some(ManaCombinationEffect { prepare, colors }), ..TriggeredDef::BLANK })
}

/// A state-triggered ability (CR 603.8): "when [a game state is true], [effect]". It triggers as soon as `state` holds of
/// its source, and not again until it has left the stack; then, if its source is still there and the state still holds, it
/// triggers again. Mazemind Tome ("when there are four or more page counters on this artifact"), Dandân ("when you control
/// no Islands, sacrifice Dandân") and Lurking Jackals ("when an opponent has 10 or less life, if this is an enchantment, it
/// becomes ...") print one.
pub const fn state_triggered(state: TriggerCondition, effect: Effect, text: &'static str) -> AbilityDef {
    AbilityDef::Triggered(TriggeredDef { text, state: Some(state), effect, ..TriggeredDef::BLANK })
}

/// A modal activated ability (CR 700.2): pay `cost`, choose among `modes` as it is activated (CR 602.2b).
pub const fn modal_ability(cost: Cost, modes: &'static ModalDef, text: &'static str) -> AbilityDef {
    assert!(modes.max != ModalDef::COUNTED, "an activated ability has no count for \"that many\" modes");
    AbilityDef::Activated(ActivatedDef {
        text,
        cost,
        modal: Some(modes),
        timing: if cost.is_loyalty() { Timing::Sorcery } else { Timing::Instant },
        ..ActivatedDef::BLANK
    })
}

/// A modal triggered ability (CR 700.2): when `trigger` triggers, its modes are chosen as it is put on the stack
/// (CR 603.3c).
pub const fn modal_triggered(trigger: Trigger, modes: &'static ModalDef, text: &'static str) -> AbilityDef {
    AbilityDef::Triggered(TriggeredDef {
        text,
        listens: trigger.listens,
        matches: trigger.matches,
        asked: trigger.asked,
        dealt: trigger.dealt,
        each_counter: trigger.each_counter,
        once_per_batch: trigger.once_per_batch,
        modal: Some(modes),
        ..TriggeredDef::BLANK
    })
}

/// An optional cost to attack and the triggered ability linked to it (CR 508.1g, 607.2h): "As this creature attacks, you
/// may [pay `option`]. When you do, [`effect`]." - enlist (CR 702.154a) and "you may exert this creature as it attacks.
/// When you do, ..." (CR 701.43d). The core offers the cost as attackers are declared and owns the trigger
/// (`TriggeredDef::attack_option`); `cantrip_mechanics::enlist` and `cantrip_mechanics::exert` build it for cards.
pub const fn paid_as_it_attacks(option: AttackOption, effect: Effect, text: &'static str) -> AbilityDef {
    AbilityDef::Triggered(TriggeredDef { text, listens: EventMask::PAID_TO_ATTACK, attack_option: Some(option), effect, ..TriggeredDef::BLANK })
}

/// An optional additional cost to cast a spell and the triggered ability linked to it (CR 601.2b, 607.2h): "As an additional
/// cost to cast this spell, you may [pay `option`]. When you cast this spell, if its cost was paid, [`effect`]." - casualty
/// (CR 702.153a) and conspire (CR 702.78a) as a spell has them from another object, beside any printed one. The core offers the
/// cost as the spell is cast, after the printed optional cost, and owns the trigger (`TriggeredDef::cast_option`), which
/// functions on the stack (CR 113.6k); `cantrip_mechanics::conspire` builds it (granted casualty, Silverquill, the Disputant's, would too).
pub const fn paid_as_it_is_cast(option: OptionalCost, effect: Effect, text: &'static str) -> AbilityDef {
    AbilityDef::Triggered(TriggeredDef { text, listens: EventMask::SPELL_CAST, functions: ON_THE_STACK, cast_option: Some(option), effect, ..TriggeredDef::BLANK })
}

/// A delayed triggered ability (CR 603.7), listed in a card's `delayed`: the effect that created it says when it
/// triggers (`Game::delayed_trigger`), and `effect` is what it does then.
pub const fn delayed_trigger(effect: Effect, text: &'static str) -> AbilityDef {
    AbilityDef::Triggered(TriggeredDef { text, effect, ..TriggeredDef::BLANK })
}

/// A modal delayed or reflexive triggered ability (CR 603.7, 603.12, 700.2): "when you do, choose one -" (Caesar, Legion's
/// Emperor; Gorbag of Minas Morgul), "choose up to that many -" (Tranquil Frillback, `ModalDef::up_to_that_many`). Its
/// modes and their targets are chosen as it is put on the stack (CR 603.3c).
pub const fn modal_delayed_trigger(modes: &'static ModalDef, text: &'static str) -> AbilityDef {
    AbilityDef::Triggered(TriggeredDef { text, modal: Some(modes), ..TriggeredDef::BLANK })
}

/// A Saga's chapter ability (CR 715.2): it triggers when lore counters on its Saga reach `n`, and the core owns that
/// trigger.
pub const fn chapter(n: u8, effect: Effect, text: &'static str) -> AbilityDef {
    AbilityDef::Triggered(TriggeredDef { text, chapter: n, effect, ..TriggeredDef::BLANK })
}

/// A Saga's final chapter number (CR 715.2d): the greatest among the chapter abilities in `abilities`, 0 with none.
pub fn final_chapter<'a>(abilities: impl Iterator<Item = &'a AbilityDef>) -> u8 {
    abilities
        .filter_map(|a| match a {
            AbilityDef::Triggered(t) if t.chapter > 0 => Some(t.chapter),
            _ => None,
        })
        .max()
        .unwrap_or(0)
}

/// What a mana ability adds (CR 106.4): mana of kinds it lists, mana of one color chosen as it is activated, or what an
/// effect of the card's own adds.
#[derive(Clone, Copy)]
pub enum ManaCapability {
    /// Exactly X mana, with each unit independently one of these colors, for freely announced X
    /// (CR 106.7, 107.3a). This is a recipe contract, never an estimate from selected X witnesses.
    AnnouncedXCombination(ColorSet),
    /// Exactly the source's current nonnegative power mana, independently in these colors.
    /// Power is read through layers at resolution (Vivi Ornitier, CR 208.2, 608.2h).
    CurrentPowerCombination(ColorSet),
    /// Exactly the source's current nonnegative power mana, all of the one color the activation names (CR 106.5): "Add X
    /// mana of any one color, where X is this creature's power." Power is read through layers as it resolves (CR 208.2).
    CurrentPowerOneColor,
    /// So many mana and as many again as the mana value of the permanent its cost took, all of the one color the activation names:
    /// Food Chain's "Exile a creature you control: Add X mana of any one color, where X is 1 plus the exiled creature's mana value"
    /// (CR 202.3, 608.2h).
    TakenManaValue(u8),
    /// A finite choice of complete mana bundles, chosen during resolution.
    FiniteBundles(&'static [ManaPool], u8),
}

#[derive(Clone, Copy)]
pub struct Adds {
    pub pool: ManaPool,
    /// How many mana of the one color chosen as the ability is activated (CR 106.5).
    pub any: u8,
    /// The activation names a color (CR 106.5).
    pub any_color: bool,
    /// The colors that one may be; none for all five.
    pub colors: ColorSet,
    pub restricted: Option<ManaRestriction>,
    /// The card's own effect, where the ability does more than add the mana listed: the listing is then only what
    /// anyone may know of it before it is activated.
    pub effect: Option<ManaEffect>,
    pub capability: Option<ManaCapability>,
    /// The card's delayed ability (`CardDef::delayed`, by index) its mana carries: "When that mana is spent ..." (`when_spent`).
    pub rider: Option<u8>,
}

impl Adds {
    const NOTHING: Adds = Adds { pool: ManaPool([0; 6]), any: 0, any_color: false, colors: ColorSet::NONE, restricted: None, effect: None, capability: None, rider: None };

    /// "Add [mana]. When that mana is spent [to cast ...], [effect]" (CR 603.7a, 106.3): as the ability resolves it creates
    /// the card's delayed triggered ability `delayed` (`CardDef::delayed[delayed]`), which rides the mana it produces, through
    /// whatever replacement effects change it (`DelayedWhen::ThatMana`). That ability's `listens` is `SPELL_CAST`, and its
    /// `matches` says which spell cast with that mana makes it trigger, once for each mana of it spent. Path of Ancestry,
    /// Pyromancer's Goggles, Primal Wellspring and Second City print it.
    pub const fn when_spent(self, delayed: u8) -> Adds {
        Adds { rider: Some(delayed), ..self }
    }

    /// "Spend this mana only ..." (CR 106.6): the mana goes to the pool apart from unrestricted mana.
    /// A restriction of card types that is not one of `ManaRestriction::NAMED` fails the build.
    pub const fn only_for(self, restriction: ManaRestriction) -> Adds {
        assert!(restriction.is_known(), "a mana restriction the wire has no word for: add it to ManaRestriction::NAMED");
        Adds { restricted: Some(restriction), ..self }
    }

    /// The colors its mana of one chosen color may be (CR 106.5): "Add one mana of any color among ...".
    pub const fn colors(self, colors: ColorSet) -> Adds {
        Adds { colors, ..self }
    }

    /// The activation names a color (CR 106.5) for the card's own effect, which may add it or not: Gemstone Caverns'
    /// "instead add one mana of any color".
    pub const fn choose_color(self) -> Adds {
        Adds { any_color: true, ..self }
    }

    /// For whoever asks before it is activated, it may add `n` mana in any combination of colors, chosen by its own
    /// effect: Orcish Lumberjack's "three mana in any combination of {R} and/or {G}" ({R}{G}{G} as well as {R}{R}{R}).
    /// "N mana of any one color" is `add_any_color`.
    pub const fn yields_any(self, n: u8) -> Adds {
        Adds { any: n, ..self }
    }

    /// What the card's own effect adds, listed as this: "{T}: Add {G} for each creature you control" is
    /// `add(Mana::G).by(green_for_each_creature)`.
    pub const fn by(self, effect: ManaEffect) -> Adds {
        Adds { effect: Some(effect), capability: None, ..self }
    }
}

/// "Add {G}."
pub const fn add(mana: Mana) -> Adds {
    add_n(mana, 1)
}

/// "Add {C}{C}." is `add_n(Mana::C, 2)`.
pub const fn add_n(mana: Mana, n: u8) -> Adds {
    let mut pool = [0u32; 6];
    pool[mana as usize] = n as u32;
    Adds { pool: ManaPool(pool), ..Adds::NOTHING }
}

/// "Add {W}{U}." is `add_each(&[Mana::W, Mana::U])`.
pub const fn add_each(mana: &[Mana]) -> Adds {
    let mut pool = [0u32; 6];
    let mut i = 0;
    while i < mana.len() {
        pool[mana[i] as usize] += 1;
        i += 1;
    }
    Adds { pool: ManaPool(pool), ..Adds::NOTHING }
}

/// "Add N mana of any one color." (CR 106.5)
pub const fn add_any_color(n: u8) -> Adds {
    Adds { any: n, any_color: true, ..Adds::NOTHING }
}

/// "Add {R} or {G}." / "Add {B}, {R}, or {G}.": one mana of a color chosen among these as the ability is activated.
pub const fn add_one_of(colors: &[Color]) -> Adds {
    let mut set = 0u8;
    let mut i = 0;
    while i < colors.len() {
        set |= ColorSet::of(colors[i]).0;
        i += 1;
    }
    Adds { any: 1, any_color: true, colors: ColorSet(set), ..Adds::NOTHING }
}

/// A mana ability's effect that the card writes itself, with nothing listed: Gaea's Cradle adds a number no one knows
/// before it is activated.
pub const fn add_by(effect: ManaEffect) -> Adds {
    Adds { effect: Some(effect), ..Adds::NOTHING }
}

/// Add exactly one of these complete bundles. Label indices on the ability's card name
/// the choices in the same order; the choice happens as the mana ability resolves.
pub const fn add_one_bundle_of(bundles: &'static [ManaPool], first_label: u8) -> Adds {
    assert!(bundles.len() >= 2 && bundles.len() <= u8::MAX as usize, "a bundle choice needs 2..=255 alternatives");
    assert!((first_label as usize) + bundles.len() <= 256, "bundle labels exceed card label indices");
    let mut i = 0;
    let mut produces = false;
    while i < bundles.len() {
        let mut m = 0;
        while m < 6 { produces |= bundles[i].0[m] > 0; m += 1; }
        i += 1;
    }
    assert!(produces, "a mana ability must have a producing choice");
    Adds { pool: bundles[0], capability: Some(ManaCapability::FiniteBundles(bundles, first_label)), ..Adds::NOTHING }
}

/// Adds what a mana ability with no effect of its own lists (CR 106.4): its fixed mana, and its mana of one color as
/// the color `chosen` (colorless where it may name colorless, CR 106.7). Restricted mana goes to the pool apart.
pub fn add_listed(g: &mut dyn Game, controller: PlayerId, def: &ActivatedDef, chosen: Option<Mana>) {
    let mut pool = def.adds;
    if let Some(m) = chosen {
        pool.0[m as usize] += def.adds_any as u32;
    }
    for m in Mana::ALL {
        let n = pool.get(m);
        if n == 0 {
            continue;
        }
        match def.restricted {
            Some(r) => g.add_restricted_mana(controller, m, n, r),
            None => g.add_mana(controller, m, n),
        }
    }
}

const fn activated(a: AbilityDef, method: &str) -> ActivatedDef {
    match a {
        AbilityDef::Activated(d) => d,
        AbilityDef::Triggered(_) | AbilityDef::Static(_) | AbilityDef::PlayRule(_) | AbilityDef::RegenerationBan(_) | AbilityDef::BlockAllowance(_) | AbilityDef::BandsWithOthers(_) | AbilityDef::TriggersAgain(_) | AbilityDef::GrantedWay(_) => panic!("{}", method),
    }
}

impl AbilityDef {
    /// This mana ability reads its own X only as the amount of mana it produces (or the number of its colors chosen).
    /// Positive X never changes its possible mana types. Allows "could produce" to ignore the ability's costs (CR 106.7).
    pub const fn x_is_mana_amount(self) -> AbilityDef {
        let def = activated(self, "only an activated mana ability has a mana amount X");
        assert!(def.is_mana_ability(), "only an activated mana ability has a mana amount X");
        AbilityDef::Activated(ActivatedDef {
            x_is_mana_amount: true,
            ..def
        })
    }
    /// Its targets (CR 115.1), one slot each.
    pub const fn targets(self, targets: &'static [TargetSpec]) -> AbilityDef {
        match self {
            AbilityDef::Activated(d) => AbilityDef::Activated(ActivatedDef { targets, ..d }),
            AbilityDef::Triggered(t) => AbilityDef::Triggered(TriggeredDef { targets, ..t }),
            AbilityDef::Static(_) | AbilityDef::PlayRule(_) | AbilityDef::RegenerationBan(_) | AbilityDef::BlockAllowance(_) | AbilityDef::BandsWithOthers(_) | AbilityDef::TriggersAgain(_) | AbilityDef::GrantedWay(_) => panic!("a static ability has no targets"),
        }
    }

    /// An ability whose effect can add mana (CR 106.7): Deathrite Shaman's targeted land ability,
    /// Chandra, Torch of Defiance's loyalty ability, or Lotus Cobra's Landfall trigger. This metadata
    /// preserves its mana-ability classification and ordinary timing (CR 605.1a-b).
    pub const fn produces_mana(self) -> AbilityDef {
        match self {
            AbilityDef::Activated(d) => AbilityDef::Activated(ActivatedDef { produces_mana: true, ..d }),
            AbilityDef::Triggered(t) => AbilityDef::Triggered(TriggeredDef { produces_mana: true, ..t }),
            AbilityDef::Static(_) | AbilityDef::PlayRule(_) | AbilityDef::RegenerationBan(_) | AbilityDef::BlockAllowance(_) | AbilityDef::BandsWithOthers(_) | AbilityDef::TriggersAgain(_) | AbilityDef::GrantedWay(_) => panic!("only an activated or triggered ability produces mana"),
        }
    }

    /// "Activate only as a sorcery." (CR 602.5d)
    pub const fn sorcery_speed(self) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { timing: Timing::Sorcery, ..activated(self, "only an activated ability has a timing") })
    }

    /// "Activate only as an instant" (CR 304.5, 602.5e): only with priority, including a mana ability.
    pub const fn only_as_an_instant(self) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { priority_only: true, ..activated(self, "only an activated ability requires priority") })
    }

    /// When it may be activated, beyond sorcery speed: `Timing::OwnTurn` and the like.
    pub const fn timing(self, timing: Timing) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { timing, ..activated(self, "only an activated ability has a timing") })
    }

    /// "Activate only once each turn." (CR 602.5b)
    pub const fn once_each_turn(self) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { once_each_turn: true, ..activated(self, "only an activated ability is activated once each turn") })
    }

    /// "Activate no more than `times` times each turn." (CR 602.5b)
    pub const fn times_each_turn(self, times: u8) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { times_each_turn: times, ..activated(self, "only an activated ability is activated a number of times each turn") })
    }

    /// Exhaust (CR 702.177a): activated only once.
    pub const fn exhaust(self) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { exhaust: true, once: true, ..activated(self, "only an activated ability has exhaust") })
    }

    /// Its targets are chosen once X is announced (CR 601.2b-c by way of 602.2b), as a target that depends on X needs:
    /// Likeness Looter's "target creature card in your graveyard with mana value X".
    pub const fn targets_after_x(self) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { late_targets: true, ..activated(self, "only an activated ability is announced") })
    }

    /// "Activate only once." (CR 602.5b)
    pub const fn once(self) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { once: true, ..activated(self, "only an activated ability is activated only once") })
    }

    /// Power-up (CR 702.193a): "activate this ability only once", or more times where an `ActivationAllowance` says so.
    pub const fn power_up(self) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { once: true, power_up: true, ..activated(self, "only an activated ability is a power-up") })
    }

    /// Boast (CR 702.142a): "activate only once each turn", or more times where an `ActivationAllowance` says so. Its
    /// "activate only if this creature attacked this turn" is the boast mechanics' condition (`boast::ability`).
    pub const fn boast(self) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { once_each_turn: true, boast: true, ..activated(self, "only an activated ability is a boast") })
    }

    /// Its own cost change (CR 601.2f, 602.2b): "this ability costs ... less to activate".
    pub const fn cost_change(self, change: AbilityCostChange) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { cost_change: Some(change), ..activated(self, "only an activated ability has a cost") })
    }

    /// The zone it functions from, where not the battlefield (CR 113.6).
    pub const fn from(self, from: ZoneKind) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { from, ..activated(self, "only an activated ability is given a zone this way") })
    }

    /// A second zone it functions from, where its text names two (CR 113.6b): commander ninjutsu's command zone beside the
    /// hand (CR 702.49d). Only a zone the offer looks in for a card's own abilities: a hand, a graveyard, the command zone.
    pub const fn also_from(self, zone: ZoneKind) -> AbilityDef {
        let def = activated(self, "only an activated ability is given a zone this way");
        assert!(
            matches!(zone, ZoneKind::Hand | ZoneKind::Graveyard | ZoneKind::Command) && !matches!((def.from, zone), (ZoneKind::Hand, ZoneKind::Hand) | (ZoneKind::Graveyard, ZoneKind::Graveyard) | (ZoneKind::Command, ZoneKind::Command)),
            "a second zone an activated ability functions from is a hand, a graveyard or the command zone, other than its first"
        );
        AbilityDef::Activated(ActivatedDef { also_from: Some(zone), ..def })
    }

    /// "Only [players] may activate this ability" (CR 602.2). Replaces the default controller/owner permission.
    /// The predicate reads the source's controller through its asker, and the proposed activator as its third argument.
    pub const fn activated_by(self, players: ActivationPlayers) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { activators: Some(players), ..activated(self, "only an activated ability has activators") })
    }

    /// "Any player may activate this ability" (CR 602.2). Its costs, conditions and timing are unchanged.
    pub const fn any_player_may_activate(self) -> AbilityDef {
        self.activated_by(|_, _, _| true)
    }

    /// The triggered keyword's family (CR 702.24), set by its shared implementation for "doesn't have cumulative upkeep"
    /// queries. Display text and the trigger's function pointer are not classifiers.
    pub const fn keyword_family(self, family: KeywordFamily) -> AbilityDef {
        AbilityDef::Triggered(TriggeredDef { keyword_family: Some(family), ..triggered_def(self, "only a triggered keyword has this family") })
    }

    /// "Activate only if ..." (CR 602.5b), or a triggered ability's intervening "if" (CR 603.4).
    pub const fn condition(self, condition: Condition) -> AbilityDef {
        match self {
            AbilityDef::Activated(d) => AbilityDef::Activated(ActivatedDef { condition: Some(condition), ..d }),
            AbilityDef::Triggered(t) => AbilityDef::Triggered(TriggeredDef { condition: Some(condition), ..t }),
            AbilityDef::Static(_) | AbilityDef::PlayRule(_) | AbilityDef::RegenerationBan(_) | AbilityDef::BlockAllowance(_) | AbilityDef::BandsWithOthers(_) | AbilityDef::TriggersAgain(_) | AbilityDef::GrantedWay(_) => panic!("a static ability has no condition"),
        }
    }

    /// A condition on choosing an optional cost to attack (CR 508.1g), rather than on its linked trigger.
    pub const fn attack_condition(self, condition: TriggerCondition) -> AbilityDef {
        match self {
            AbilityDef::Triggered(t) if t.attack_option.is_some() => {
                AbilityDef::Triggered(TriggeredDef { attack_condition: Some(condition), ..t })
            }
            _ => panic!("only an optional cost to attack has an attack condition"),
        }
    }

    /// "This ability triggers only if ..." (CR 702.169c): asked with the trigger event only, never as the ability resolves.
    pub const fn only_if(self, only_if: Condition) -> AbilityDef {
        match self {
            AbilityDef::Triggered(t) => AbilityDef::Triggered(TriggeredDef { only_if: Some(only_if), ..t }),
            AbilityDef::Activated(_) | AbilityDef::Static(_) | AbilityDef::PlayRule(_) | AbilityDef::RegenerationBan(_) | AbilityDef::BlockAllowance(_) | AbilityDef::BandsWithOthers(_) | AbilityDef::TriggersAgain(_) | AbilityDef::GrantedWay(_) => panic!("only a triggered ability triggers only if"),
        }
    }

    /// "{3}, {T}, Sacrifice an artifact or discard a nonland card", "Pay {3} or discard a card" (CR 601.2b, 602.2b): the ways
    /// of paying the part of its cost that names a choice (`ActivatedDef::cost_choice`), beside the `cost` already given. A
    /// way may be mana (`cost("{3}")`).
    pub const fn pay_one_of(self, ways: &'static [ExtraCost]) -> AbilityDef {
        match self {
            AbilityDef::Activated(d) => AbilityDef::Activated(ActivatedDef { cost_choice: ways, ..d }),
            AbilityDef::Triggered(_) | AbilityDef::Static(_) | AbilityDef::PlayRule(_) | AbilityDef::RegenerationBan(_) | AbilityDef::BlockAllowance(_) | AbilityDef::BandsWithOthers(_) | AbilityDef::TriggersAgain(_) | AbilityDef::GrantedWay(_) => panic!("only an activated ability has a cost"),
        }
    }

    /// Its modes (CR 700.2): chosen on activation, or as the triggered ability is put on the stack.
    pub const fn modal(self, modal: &'static ModalDef) -> AbilityDef {
        match self {
            AbilityDef::Activated(_) if modal.max == ModalDef::COUNTED => panic!("an activated ability has no count for \"that many\" modes"),
            AbilityDef::Activated(d) => AbilityDef::Activated(ActivatedDef { modal: Some(modal), ..d }),
            AbilityDef::Triggered(t) => AbilityDef::Triggered(TriggeredDef { modal: Some(modal), ..t }),
            AbilityDef::Static(_) | AbilityDef::PlayRule(_) | AbilityDef::RegenerationBan(_) | AbilityDef::BlockAllowance(_) | AbilityDef::BandsWithOthers(_) | AbilityDef::TriggersAgain(_) | AbilityDef::GrantedWay(_) => panic!("a static ability has no modes"),
        }
    }

    /// The colors its mana of one chosen color may be, worked out when it is offered (CR 607.2a): "any of the exiled
    /// card's colors".
    pub const fn colors_from(self, colors_from: fn(&dyn crate::game::Query, &Asker) -> ColorSet) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { colors_from: Some(colors_from), ..activated(self, "only a mana ability names colors") })
    }

    /// "Add one mana of any type the sacrificed land could produce" (CR 106.7), when the cost has one part that sacrifices (or names it,
    /// `colors_from_sacrifice_part`).
    pub const fn colors_from_sacrifice(self) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { colors_from_sacrifice: true, ..activated(self, "only a mana ability names colors") })
    }

    /// Name the part of the cost, by its place, whose sacrificed permanent supplies the mana types.
    pub const fn colors_from_sacrifice_part(self, place: usize) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { colors_from_sacrifice: true, colors_from_sacrifice_part: Some(place), ..activated(self, "only a mana ability names colors") })
    }

    /// Its mana cost is a waterbend cost (CR 701.67a).
    pub const fn waterbend(self) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { waterbend: true, ..activated(self, "only an activated ability has a mana cost to waterbend") })
    }

    /// What else may pay for its activation cost's mana: `rule`, a rule of the card's own whose objects pay for mana
    /// (`ActivatedDef::paid_for_mana_by`, CR 118.3, 601.2h).
    pub const fn paid_for_mana_by(self, rule: &'static crate::pay::PayRule) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { paid_for_mana_by: Some(rule), ..activated(self, "only an activated ability has an activation cost") })
    }

    /// A special action (CR 116.2), not an activated ability.
    pub const fn special_action(self) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { special_action: true, ..activated(self, "a special action is taken as an activated ability is") })
    }

    /// Plot's special action (CR 702.170a, 116.2k).
    pub const fn plot(self) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { plot: true, special_action: true, ..activated(self, "plotting is taken as an activated ability is") })
    }

    /// An equip ability (CR 702.6a).
    pub const fn equip(self) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { equip: true, ..activated(self, "only an activated ability equips") })
    }

    /// A cycling ability (CR 702.29a, 702.29f): its cost's discard is cycling its card (`ActivatedDef::cycling`). For the
    /// keyword's shared mechanics alone.
    pub const fn cycling(self) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { cycling: true, ..activated(self, "only an activated ability cycles") })
    }

    /// A ninjutsu ability (CR 702.49a, 702.49d): one of the class "ninjutsu abilities" (`ActivatedDef::ninjutsu`). For the
    /// keyword's shared mechanics alone.
    pub const fn ninjutsu(self) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { ninjutsu: true, ..activated(self, "only an activated ability is a ninjutsu ability") })
    }

    /// "X can't be 0" (CR 107.3a, 602.2b): the X of its activation cost is announced as 1 or more.
    pub const fn x_cant_be_zero(self) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { x_cant_be_zero: true, ..activated(self, "only an activated ability announces an X") })
    }

    /// "X is [a value]" (CR 107.3c): the X of its activation cost is defined by its text, not announced, and is read by `x`
    /// as the total cost is determined (`DefinedX`). Not for a mana ability, whose X is always announced (CR 605.3a, 107.3a).
    pub const fn x_is(self, x: DefinedX) -> AbilityDef {
        let def = activated(self, "only an activated ability has an X in its cost");
        assert!(def.cost.mana.x > 0 && !def.is_mana_ability(), "an X the text defines is an {{X}} in a non-mana ability's cost");
        AbilityDef::Activated(ActivatedDef { x_defined: Some(x), ..def })
    }

    /// "Spend only [type] mana on X" (CR 107.3, 601.2h by way of 602.2b): only that mana may pay the X of its activation cost.
    pub const fn x_mana(self, x_mana: XMana) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { x_mana, ..activated(self, "only an activated ability announces an X") })
    }

    /// "This ability can't be copied" (CR 101.2, 707.10): an effect that would copy it while it is on the stack does nothing.
    pub const fn cant_be_copied(self) -> AbilityDef {
        AbilityDef::Activated(ActivatedDef { cant_be_copied: true, ..activated(self, "only an activated ability is marked so here") })
    }

}

const fn triggered_def(a: AbilityDef, method: &str) -> TriggeredDef {
    match a {
        AbilityDef::Triggered(t) => t,
        AbilityDef::Activated(_) | AbilityDef::Static(_) | AbilityDef::PlayRule(_) | AbilityDef::RegenerationBan(_) | AbilityDef::BlockAllowance(_) | AbilityDef::BandsWithOthers(_) | AbilityDef::TriggersAgain(_) | AbilityDef::GrantedWay(_) => panic!("{}", method),
    }
}

/// What only a triggered ability (CR 603) has.
impl AbilityDef {
    /// It functions only in `zones`, as its own text says (CR 113.6b), or as its effect says by moving its card out of a zone
    /// (CR 113.6m): "return this card from your graveyard to the battlefield" functions only in the graveyard. What the
    /// trigger condition decides is the trigger's (`when_this_spell_is_cast`, `Trigger::functions_in`), never the card's.
    /// The words are held to the declaration (`cantrip-cards/tests/functioning_zones_match_text.rs`).
    pub const fn functions_in(self, zones: ZoneKinds) -> AbilityDef {
        AbilityDef::Triggered(TriggeredDef { functions: zones, ..triggered_def(self, "only a triggered ability functions in zones this way") })
    }

    /// A "one or more" ability (CR 603.2c): the events of one batch that it matches trigger it once.
    pub const fn once_per_batch(self) -> AbilityDef {
        let t = triggered_def(self, "only a triggered ability triggers per batch");
        assert!(!t.each_counter, "a trigger on each counter (Trigger::each_counter) is never \"one or more\"");
        AbilityDef::Triggered(TriggeredDef { once_per_batch: true, ..t })
    }

    /// With `once_per_batch`: events whose `data[1]` differ are different batches (CR 603.2c).
    pub const fn batch_by_data(self) -> AbilityDef {
        AbilityDef::Triggered(TriggeredDef { batch_by_data: true, ..triggered_def(self, "only a triggered ability triggers per batch") })
    }

    /// A triggered mana ability (CR 605.1b), with what it adds to the player who activated the mana ability (`TriggeredMana`). Its event
    /// is one a mana ability's activation or resolution causes - a tap, or a sacrifice paying its cost; where the event arises from
    /// anything else it is an ordinary triggered ability.
    pub const fn mana_ability(self, adds: TriggeredMana) -> AbilityDef {
        AbilityDef::Triggered(TriggeredDef {
            mana_ability: true,
            mana_yield: adds,
            ..triggered_def(self, "an activated mana ability is written with mana_ability()")
        })
    }

    /// Events of one batch about the same subject trigger it once, their amounts added up (CR 120.2, 603.2c), where the text
    /// makes them one: "one or more creatures you control deal combat damage to a player" (one for each player), "whenever
    /// this creature deals damage" (all it deals at once). Never for "is dealt damage", which `when_dealt_damage` adds up by
    /// itself: written beside one, the card table does not build.
    pub const fn sums_per_subject(self) -> AbilityDef {
        let t = triggered_def(self, "only a triggered ability sums its events");
        assert!(t.dealt.is_none(), "an \"is dealt damage\" condition (when_dealt_damage) adds up its damage itself");
        assert!(!t.each_counter, "a trigger on each counter (Trigger::each_counter) triggers for each, never once for their sum");
        AbilityDef::Triggered(TriggeredDef { sums_per_subject: true, ..t })
    }


    /// Freeze the exact amount of each matched damage event in
    /// `StackItem::event_amount`, independently of the legacy data slots.
    /// The matcher must return Some only for Event::Damage. Summation uses
    /// exactly its matched subset when `.sums_per_subject()` is also set.
    pub const fn damage_amount(self) -> AbilityDef {
        AbilityDef::Triggered(TriggeredDef { damage_amount: true, ..triggered_def(self, "only a triggered ability captures matched damage") })
    }

    /// "Deals N or more damage" (`sums_per_subject`) or "is dealt N or more damage" (`when_dealt_damage`, which adds up by
    /// itself) (CR 603.2c): triggering only if the amounts added up come to at least `n`.
    pub const fn sums_at_least(self, n: u32) -> AbilityDef {
        let t = triggered_def(self, "only a triggered ability sums its events");
        assert!(!t.each_counter, "a trigger on each counter (Trigger::each_counter) triggers for each, never once for their sum");
        AbilityDef::Triggered(TriggeredDef { sums_per_subject: t.dealt.is_none(), sums_at_least: n, ..t })
    }

    /// "This ability triggers only N times each turn" (no numbered rule; CR 603.2h is "do this only once each turn").
    pub const fn triggers_each_turn(self, n: u8) -> AbilityDef {
        AbilityDef::Triggered(TriggeredDef { triggers_each_turn: n, ..triggered_def(self, "only a triggered ability triggers") })
    }

    /// "This ability triggers only once" (`TriggeredDef::triggers_only_once`): never again for the same source object.
    pub const fn triggers_only_once(self) -> AbilityDef {
        AbilityDef::Triggered(TriggeredDef { triggers_only_once: true, ..triggered_def(self, "only a triggered ability triggers") })
    }

    /// The objects the ability is about, fixed as it triggers from the event's subject and read back as it resolves with
    /// `Query::event_objects` (`TriggeredDef::members_of`).
    pub const fn members_of(self, f: TriggerMembers) -> AbilityDef {
        AbilityDef::Triggered(TriggeredDef { members_of: Some(f), ..triggered_def(self, "only a triggered ability carries members") })
    }

    /// "Up to that many target ..." where that many is the amount of the event that triggered it, as the life gained or the damage
    /// dealt: a `TargetSpec::COUNTED` bound reads it as the ability is put on the stack (CR 603.3d, 601.2c).
    pub const fn counted_by_amount(self) -> AbilityDef {
        AbilityDef::Triggered(TriggeredDef { counted_by_amount: true, ..triggered_def(self, "only a triggered ability is counted by an event's amount") })
    }

    /// "Up to X target ..." where X is read from the game as the ability is put on the stack (CR 603.3d, 601.2c): a
    /// `TargetSpec::COUNTED` bound reads `count`, asked of the ability's source and controller. It is fixed there; the ability's
    /// own text reads the game again as it resolves.
    pub const fn counted_by(self, count: fn(&dyn crate::Query, &Asker) -> u32) -> AbilityDef {
        AbilityDef::Triggered(TriggeredDef { counted_by: Some(count), ..triggered_def(self, "only a triggered ability is counted by the game") })
    }

    /// Its first target slot divides a total among its targets (CR 601.2d).
    pub const fn divide(self, divide: Divide) -> AbilityDef {
        match self {
            AbilityDef::Activated(d) => AbilityDef::Activated(ActivatedDef { divide: Some(divide), ..d }),
            AbilityDef::Triggered(t) => AbilityDef::Triggered(TriggeredDef { divide: Some(divide), ..t }),
            AbilityDef::Static(_) | AbilityDef::PlayRule(_) | AbilityDef::RegenerationBan(_)
            | AbilityDef::BlockAllowance(_) | AbilityDef::BandsWithOthers(_) | AbilityDef::TriggersAgain(_) | AbilityDef::GrantedWay(_) => panic!("a static ability has no targets to divide among"),
        }
    }

    /// "That player chooses target ..." (CR 603.3d).
    pub const fn subject_chooses_targets(self) -> AbilityDef {
        AbilityDef::Triggered(TriggeredDef { subject_chooses_targets: true, ..triggered_def(self, "only a triggered ability's subject chooses") })
    }

    /// A ward ability (CR 702.21a).
    pub const fn ward(self) -> AbilityDef {
        AbilityDef::Triggered(TriggeredDef { ward: true, ..triggered_def(self, "only a triggered ability is a ward ability") })
    }

    /// A flanking ability (CR 702.25a).
    pub const fn flanking(self) -> AbilityDef {
        AbilityDef::Triggered(TriggeredDef { flanking: true, ..triggered_def(self, "only a triggered ability is a flanking ability") })
    }
}

// --- Spells, targets, modes ---------------------------------------------------------------------------------------

/// An instant's or sorcery's own ability (CR 113.3a): its targets, and what it does as it resolves.
pub const fn spell(targets: &'static [TargetSpec], effect: Effect) -> Option<SpellDef> {
    Some(SpellDef { targets, effect })
}

/// One target that passes the filter (CR 115.1).
pub const fn target(filter: TargetFilter) -> TargetSpec {
    TargetSpec { min: 1, max: 1, filter, label: "", if_paid: None, if_promised: None, together: None, opponent_chooses: false }
}

/// "Up to one target" (CR 115.1d).
pub const fn up_to_one(filter: TargetFilter) -> TargetSpec {
    TargetSpec { min: 0, max: 1, filter, label: "", if_paid: None, if_promised: None, together: None, opponent_chooses: false }
}

/// "Up to N targets" (CR 115.1d).
pub const fn up_to(n: u32, filter: TargetFilter) -> TargetSpec {
    TargetSpec { min: 0, max: n, filter, label: "", if_paid: None, if_promised: None, together: None, opponent_chooses: false }
}

impl TargetSpec {
    /// The same slot, which may be left without a target ("up to").
    pub const fn optional(self) -> TargetSpec {
        TargetSpec { min: 0, ..self }
    }

    /// The same slot, with between `min` and `max` targets; either may be `TargetSpec::COUNTED`.
    pub const fn between(self, min: u32, max: u32) -> TargetSpec {
        TargetSpec { min, max, ..self }
    }

    /// "X targets": as many as the X announced (CR 601.2b-c).
    pub const fn counted(self) -> TargetSpec {
        TargetSpec { min: TargetSpec::COUNTED, max: TargetSpec::COUNTED, ..self }
    }

    /// "If this spell was kicked (or bargained), instead choose between `min` and `max` of these targets" (CR 702.33a,
    /// 702.166a, 601.2c): the slot as the spell's optional additional cost, announced before its targets (CR 601.2b), makes
    /// it. The Eagles Are Coming!'s and Divine Resilience's "instead choose any number of target creatures" is
    /// `if_paid(0, n)`; Brave the Wilds's "if this spell was bargained, target land you control" is `between(0, 0).if_paid(1, 1)`.
    pub const fn if_paid(self, min: u32, max: u32) -> TargetSpec {
        TargetSpec { if_paid: Some((min, max)), ..self }
    }

    /// "If the gift was promised, instead choose between `min` and `max` of these targets" (CR 702.174a, 601.2c): Dewdrop
    /// Cure's "up to two target creature cards ... If the gift was promised, instead ... up to three" is
    /// `between(0, 2).if_promised(0, 3)`.
    pub const fn if_promised(self, min: u32, max: u32) -> TargetSpec {
        TargetSpec { if_promised: Some((min, max)), ..self }
    }

    /// The same slot, its targets together judged by the set rule `rule` (`TargetSpec::together`, CR 601.2c, 115.1): "any
    /// number of target creature cards with total mana value X or less" is
    /// `.together(select::total_mana_value_at_most(TargetSpec::COUNTED))`. A quality of each target is the filter's, never
    /// this: a rule that is not a set rule (`select::set_part`) does not compile here.
    pub const fn together(self, rule: Part) -> TargetSpec {
        assert!(rule.is_set_rule(), "a target slot's rule of its targets together is a set rule (select::set_part); a quality of each target is the slot's filter");
        TargetSpec { together: Some(rule), ..self }
    }

    /// "Target [thing] of an opponent's choice" (CR 601.7, 602.3): the same slot, its targets chosen by an opponent
    /// (`TargetSpec::opponent_chooses`). Nova Pentacle's "target creature of an opponent's choice".
    pub const fn of_an_opponents_choice(self) -> TargetSpec {
        TargetSpec { opponent_chooses: true, ..self }
    }
}

/// One mode of a modal spell or ability (CR 700.2).
pub const fn mode(effect: Effect, text: &'static str) -> ModeDef {
    ModeDef { text, targets: &[], effect, cost: ManaCost::ZERO, pawprints: 0 }
}

impl ModeDef {
    /// Its targets (CR 700.2c).
    pub const fn targets(self, targets: &'static [TargetSpec]) -> ModeDef {
        ModeDef { targets, ..self }
    }

    /// What choosing it adds to the total cost: spree (CR 702.172a), tiered (CR 702.183a).
    pub const fn cost(self, cost: ManaCost) -> ModeDef {
        ModeDef { cost, ..self }
    }

    /// Listed with `n` pawprint symbols ({P}) rather than a bullet point (CR 107.18, 700.2i).
    pub const fn pawprints(self, n: u8) -> ModeDef {
        ModeDef { pawprints: n, ..self }
    }
}

/// "Choose one —" (CR 700.2): the modes, in printed order.
pub const fn modes(modes: &'static [ModeDef]) -> ModalDef {
    ModalDef { modes, min: 1, max: 1, escalate: None, repeat: false, allowed: None, when_paid: None, up_to_if: None, shared: None, pawprints: 0 }
}

impl ModalDef {
    /// "Choose one or both", "choose one or more": between `min` and `max` modes.
    pub const fn choose(self, min: u8, max: u8) -> ModalDef {
        ModalDef { min, max, ..self }
    }

    /// "Choose up to that many" (CR 603.12a, 700.2b): a triggered ability's modes, as many as its count at most - the number
    /// of times a cost was paid for a reflexive ability (`Game::may_pay_times`, `Game::reflexive_trigger_counted`). With
    /// none chosen it is removed from the stack (CR 603.3c).
    pub const fn up_to_that_many(self) -> ModalDef {
        ModalDef { min: 0, max: ModalDef::COUNTED, ..self }
    }

    /// When `condition` is true, a modal spell or ability may choose up to `max` modes instead of its usual maximum.
    /// Its minimum is unchanged: "choose one. If you have no cards in hand, choose one or more instead" (Captain James T.
    /// Kirk), "you may choose two instead" (Flame of Anor).
    pub const fn up_to_if(self, condition: crate::card::ModeCondition, max: u8) -> ModalDef {
        ModalDef { up_to_if: Some((condition, max)), ..self }
    }

    /// Escalate (CR 702.120a): each mode beyond the first costs this more.
    pub const fn escalate(self, cost: Cost) -> ModalDef {
        ModalDef { escalate: Some(cost), ..self }
    }

    /// An instruction printed before the bulleted modes that is done to what all the chosen modes name together, once, as the
    /// last of the spell (CR 700.2, 608.2c): "Choose up to two. Return those cards from your graveyard to your hand." Each
    /// mode then only names its targets (`no_effect`), and `effect` reads all of the item's targets, in the printed order of
    /// the chosen modes.
    pub const fn shared(self, effect: Effect) -> ModalDef {
        ModalDef { shared: Some(effect), ..self }
    }

    /// "You may choose the same mode more than once" (CR 700.2d).
    pub const fn repeat(self) -> ModalDef {
        ModalDef { repeat: true, ..self }
    }

    /// "Choose up to `budget` {P} worth of modes. You may choose the same mode more than once." (CR 700.2i, 700.2d): any
    /// number of modes, the same one again too, whose pawprints (`ModeDef::pawprints`) come to `budget` at most. None at
    /// all is a choice (CR 700.2i: "any number of modes"); a mode can't be chosen more often than `budget`.
    pub const fn pawprints(self, budget: u8) -> ModalDef {
        ModalDef { pawprints: budget, min: 0, max: budget, repeat: true, ..self }
    }

    /// Whether a mode may be chosen now, beyond its targets.
    pub const fn allowed(self, allowed: fn(&dyn crate::game::Query, &Asker, u8) -> bool) -> ModalDef {
        ModalDef { allowed: Some(allowed), ..self }
    }

    /// "If this spell's additional cost was paid, choose both instead", "if this spell was kicked, choose any number
    /// instead": between `min` and `max` modes when the spell's optional additional cost is paid or it is kicked
    /// (CR 601.2b, 700.2a). The cost is then announced before the modes.
    pub const fn when_paid(self, min: u8, max: u8) -> ModalDef {
        ModalDef { when_paid: Some((min, max)), ..self }
    }
}

// --- Static abilities and replacement effects -----------------------------------------------------------------------

/// A static ability (CR 604) applying `apply` in `layer` to every object `affects` accepts.
pub const fn static_ability(layer: Layer, affects: StaticAffects, apply: StaticApply, text: &'static str) -> StaticDef {
    StaticDef { text, layer, affects, apply, ..StaticDef::BLANK }
}

/// A static ability (CR 604) whose effect on each object `affects` accepts reads that object (`StaticDef::apply_each`):
/// "each other non-Aura enchantment ... has base power and base toughness each equal to its mana value" (Opalescence;
/// March of the Machines, Titania's Song).
pub const fn static_ability_for_each(layer: Layer, affects: StaticAffects, apply: crate::StaticApplyEach, text: &'static str) -> StaticDef {
    StaticDef { text, layer, affects, apply_each: Some(apply), ..StaticDef::BLANK }
}

/// A static ability by which every object `affects` accepts loses all abilities (CR 613.1f, layer 6): "enchanted
/// creature loses all abilities" (Eaten by Piranhas, Darksteel Mutation, Kenrith's Transformation, Frogify), "all
/// creatures lose all abilities" (Humility). Its effect takes away every ability the object has at its timestamp, its
/// printed ones and those granted before it (CR 613.7), and the object's own static abilities of layer 6 and later no
/// longer apply (CR 613.8a, dependency); those of earlier layers have applied by then (CR 613.6). Cost changes,
/// replacement effects, play rules and the other rules a card prints are gone with them.
pub const fn loses_all_abilities(affects: StaticAffects, text: &'static str) -> StaticDef {
    StaticDef { text, layer: Layer::Ability, affects, apply: lose_all_abilities, loses_all: true, ..StaticDef::BLANK }
}

fn lose_all_abilities(_: &dyn LayerQuery, _: ObjectId, chars: &mut crate::Chars) {
    chars.lose_all_abilities();
}

/// A static ability by which every object `affects` accepts loses all abilities except mana abilities (CR 613.1f, layer
/// 6): "all lands lose all abilities except mana abilities" (Blood Sun). It is `loses_all_abilities` in every other way -
/// the object's static abilities from layer 6 on, its replacement effects ("enters tapped": Blood Sun's ruling), cost
/// changes, play rules and triggered abilities other than mana abilities are gone, what its static abilities did in layers
/// 1 to 5 stays (CR 613.6: Urborg, Tomb of Yawgmoth's, the ruling), and what is granted it later is kept (the ruling) -
/// but it keeps each mana ability it has at its timestamp: an activated ability that adds mana (CR 605.1a, an ability
/// that costs mana is not one, the ruling) or a triggered mana ability (CR 605.1b), the basic land types' among them (CR
/// 305.6).
pub const fn loses_all_abilities_except_mana_abilities(affects: StaticAffects, text: &'static str) -> StaticDef {
    StaticDef { text, layer: Layer::Ability, affects, apply: lose_all_abilities_except_mana_abilities, loses_all: true, ..StaticDef::BLANK }
}

fn lose_all_abilities_except_mana_abilities(view: &dyn LayerQuery, _: ObjectId, chars: &mut crate::Chars) {
    let cards = view.cards();
    let kept = chars.abilities.map(|a| {
        a.filter(|&a| match cards.ability(a) {
            AbilityDef::Activated(d) => d.is_mana_ability(),
            AbilityDef::Triggered(t) => t.mana_ability,
            _ => false,
        })
    });
    chars.lose_all_abilities();
    for (slot, ability) in kept.into_iter().flatten().enumerate() {
        chars.abilities[slot] = Some(ability);
    }
}

/// A static ability that sets the land subtypes of every land `affects` accepts (CR 305.7, layer 4): "nonbasic lands are
/// Mountains" (Blood Moon, Magus of the Moon), "enchanted land is an Island" (Spreading Seas, Convincing Mirage), "this
/// land is the chosen type" (Multiversal Passage). `apply` sets them with `Chars::set_land_subtypes`, which takes away
/// the abilities of the land's rules text. Such a land's own static abilities from layer 4 on no longer apply (CR
/// 613.8a: each depends on this effect, which applies first whatever their timestamps), nor do its replacement effects,
/// cost changes and the other rules a card prints (`Query::lost_all_abilities`); a land entering is judged as it would
/// be on the battlefield (CR 614.12), so its own "enters tapped" and "as this enters" do not apply. This effect itself,
/// a layer-4 one, goes on applying when its source loses its abilities in layer 6 (CR 613.6, Magus of the Moon's ruling).
pub const fn sets_land_subtypes(affects: StaticAffects, apply: StaticApply, text: &'static str) -> StaticDef {
    StaticDef { text, layer: Layer::Type, affects, apply, sets_land_subtypes: true, ..StaticDef::BLANK }
}

/// "You control [what it affects]" (CR 613.1b, layer 2): a static ability by which its source's controller controls every
/// permanent `affects` accepts, judged on what layer 1 made it. Mind Control, Treachery, Control Magic and Persuasion print
/// "You control enchanted creature." It applies at its source's timestamp (CR 613.7; an Aura's is when it became attached,
/// 613.7e), among the resolved control-changing effects, in layer 2's order (CR 613.7, 613.8: a reach that depends on control
/// reads it through `LayerQuery::controller`). Losing its abilities in layer 6 does not stop it, as it has applied by then
/// (CR 613.1, 613.6).
pub const fn control_changing(affects: StaticAffects, text: &'static str) -> StaticDef {
    StaticDef { text, layer: Layer::Control, affects, ..StaticDef::BLANK }
}

/// A static ability an effect gives an object (CR 613.1f), to be granted with `EffectKind::AddAbility` from the card's
/// `delayed` list: the object itself is its source, so "you" and "your" are its controller's (CR 113.6, 109.5), and it
/// applies in `layer` (`Layer::Ability`, ordered with the other layer 6 effects by `appear`, or `Layer::PtDefine` and later; never layers 1-5) at the later of the object's timestamp and the
/// granting effect's (CR 613.7a). It stops when the object loses the ability (CR 613.1f) or the effect ends.
/// Ms. Marvel, Kamala Khan grants herself "base power is equal to the number of cards in your hand"; any card that
/// gives a creature a quoted static ability about its characteristics can.
pub const fn granted_static(layer: Layer, apply: StaticApply, text: &'static str) -> AbilityDef {
    AbilityDef::Static(StaticDef { text, layer, apply, own: true, ..StaticDef::BLANK })
}

/// A play rule an effect or a static ability gives an object (CR 613.1f, layer 6), to be granted with `EffectKind::AddAbility`
/// from the card's `delayed` list (`AbilityDef::PlayRule`): while the object has it on the battlefield, the rule applies to the
/// object's controller as one a card prints in `play_rules` does, named by its `AbilityRef::delayed`. A later "loses all
/// abilities" takes it (CR 613.7), and it ends with the effect that gave it. Nog, Ambitious Cadet gains "You may play lands
/// from your graveyard" and "You may play an additional land on each of your turns"; Glowcap Lantern's "Equipped creature has
/// 'You may look at the top card of your library any time'" and Nerd Rage's "Enchanted creature has 'You have no maximum hand
/// size'" give the same kind of ability by a static ability. One rule, never a `PlayRule::While`.
pub const fn granted_play_rule(rule: PlayRule, text: &'static str) -> AbilityDef {
    AbilityDef::PlayRule(PlayRuleDef { rule, text })
}

/// A rule that makes triggered abilities trigger an additional time (CR 603.2d) as an ability an object is given, to be given by a
/// static ability from the card's `delayed` list (`AbilityDef::TriggersAgain`, `statics::has_delayed_ability`): while the object has it
/// on the battlefield, the rule is asked as a printed `CardDef::additional_triggers` entry is, with the object as the source and
/// its controller as "you". The Masamune's "Equipped creature has 'If a creature dying causes a triggered ability of this creature
/// or an emblem you own to trigger, that ability triggers an additional time'" gives it.
pub const fn granted_additional_trigger(rule: AdditionalTrigger, text: &'static str) -> AbilityDef {
    AbilityDef::TriggersAgain(TriggersAgainDef { rule, text })
}

/// A way of casting cards (CR 601.3, 604.1) as an ability an object is given (CR 613.1f, layer 6), to be given from the card's
/// `delayed` list (`AbilityDef::GrantedWay`) by a static ability (`statics::has_delayed_ability`) or with
/// `EffectKind::AddAbility`: while a permanent has it, the way is given as one a card prints in `granted_ways` is, named by its
/// `AbilityRef::delayed`. A later "loses all abilities" takes it, and one older leaves it (CR 613.7). Exploration Broodship's
/// 8+ striation (CR 722.2b): "Once during each of your turns, you may cast a permanent spell from your graveyard by sacrificing
/// a land in addition to paying its other costs."
pub const fn granted_way(way: GrantedWay) -> AbilityDef {
    AbilityDef::GrantedWay(way)
}

/// A regeneration prohibition granted as a static ability (CR 613.1f,
/// 701.19c), as Bone Shaman grants. The holder is the rule's source; later
/// ability loss removes it, and later grants are independent new abilities.
pub const fn granted_regeneration_ban(rule: RegenerationBan, text: &'static str) -> AbilityDef {
    AbilityDef::RegenerationBan(RegenerationBanDef { rule, text })
}

/// A static ability an effect gives an object (CR 613.1f) that affects the objects `affects` accepts, the object that
/// has it as the source (CR 113.7): The Irencrag's "it gains 'Equipped creature gets +3/+3'". Granted with
/// `EffectKind::AddAbility` from the card's `delayed` list, it applies in `layer` (`Layer::Ability`, ordered with the other layer 6 effects by `appear`, or `Layer::PtDefine` and later;
/// never layers 1-5) at the later of the object's timestamp and the granting effect's (CR 613.7a), while the object is on the
/// battlefield and still has the ability.
pub const fn granted_static_ability(layer: Layer, affects: StaticAffects, apply: StaticApply, text: &'static str) -> AbilityDef {
    AbilityDef::Static(StaticDef { text, layer, affects, apply, ..StaticDef::BLANK })
}

/// A characteristic-defining ability (CR 604.3): it applies to its own object only, in every zone.
pub const fn characteristic_defining(layer: Layer, apply: StaticApply, text: &'static str) -> StaticDef {
    StaticDef { text, layer, apply, own: true, ..StaticDef::BLANK }
}

impl StaticDef {
    /// It can give what it affects the World supertype (CR 205.4f): `StaticDef::makes_world`.
    pub const fn makes_world(self) -> StaticDef {
        StaticDef { makes_world: true, ..self }
    }

    /// It affects objects anywhere, not only permanents (CR 611.3a).
    pub const fn everywhere(self) -> StaticDef {
        StaticDef { everywhere: true, ..self }
    }

    /// It applies to its own object only.
    pub const fn own(self) -> StaticDef {
        StaticDef { own: true, ..self }
    }

    /// What the stars of the power and toughness it defines are worth once it is lost (CR 208.2a, 208.5): `*/1+*` is 0/1.
    pub const fn lost_pt(self, power: i32, toughness: i32) -> StaticDef {
        StaticDef { lost_pt: Some((power, toughness)), ..self }
    }

    /// It is a later part of the effect of the static ability before it in the card's list (CR 613.6,
    /// `StaticDef::continues`): it applies, in its own later layer, to the same objects that part applied to.
    pub const fn continues(self) -> StaticDef {
        StaticDef { continues: true, ..self }
    }

    /// The same dynamic static effect continues until end of turn if its source leaves the battlefield (CR 611.3a).
    /// Mark its first part, a layer-4 one (Titania's Song, the one printed card that says so); later layers of that effect
    /// still use `continues()` (CR 613.6).
    pub const fn lingers_until_end_of_turn(self) -> StaticDef {
        assert!(matches!(self.layer, Layer::Type) && !self.continues, "a lingering effect's first part is a layer-4 one");
        StaticDef { lingers_until_end_of_turn: true, ..self }
    }

    /// The zone its source functions from, where not the battlefield (CR 113.6b).
    pub const fn from(self, from: ZoneKind) -> StaticDef {
        StaticDef { from, ..self }
    }
}

/// A replacement effect of a static ability (CR 614.1): whether it `applies` to an event of `kind`, and how it
/// reshapes it. `hint` is what it does in a few words.
pub const fn replacement(kind: ReplacementKind, applies: ReplacementApplies, apply: ReplacementApply, hint: &'static str) -> ReplacementDef {
    ReplacementDef { hint, kind, applies, apply, ..ReplacementDef::BLANK }
}

/// A replacement effect of a static ability that adds tokens to a token creation it `applies` to and leaves the tokens asked
/// for as they are (CR 614.1a): "those tokens plus a Clue token are created instead" (`ReplacementDef::plus`).
pub const fn plus_tokens(applies: ReplacementApplies, plus: ReplacementPlus, hint: &'static str) -> ReplacementDef {
    ReplacementDef { hint, kind: ReplacementKind::TokenCreation, applies, plus: Some(plus), ..ReplacementDef::BLANK }
}

/// One mana replacement choosing among source-dependent output types while retaining the amount.
/// The callback returns no types if the replacement doesn't apply and cannot inspect the amount, so
/// mana capability analysis can use the same rule without missing an amount-dependent condition.
pub const fn mana_type_replacement(types: fn(&dyn crate::Query, &Asker, ObjectId, PlayerId) -> Vec<Mana>, hint: &'static str) -> ReplacementDef {
    ReplacementDef { hint, kind: ReplacementKind::ManaProduction, mana_types: Some(types), ..ReplacementDef::BLANK }
}

/// A printed total-quantity condition and fixed replacement output, shared by Damping
/// Sphere and Contamination. Both play and capability evaluation execute this contract.
pub const fn fixed_mana_replacement(minimum: u32, source: crate::ManaReplacementSource, mana: Mana, amount: u32, hint: &'static str) -> ReplacementDef {
    ReplacementDef { hint, kind: ReplacementKind::ManaProduction,
        fixed_mana: Some(crate::FixedManaReplacement { minimum, source, mana, amount }),
        ..ReplacementDef::BLANK }
}

impl ReplacementDef {
    /// "If this card would be put into a graveyard from anywhere" (CR 113.6b): it functions in every zone, on its own card.
    pub const fn own_everywhere(self) -> ReplacementDef {
        ReplacementDef { own_everywhere: true, ..self }
    }

    /// What the effect does to the game besides reshaping the event: "instead exile that card and create a Zombie", "draw that
    /// many cards instead" (`ReplacementDef::then`). The engine does it when the rules have it happen ([`ReplacementThen`]).
    pub const fn then(self, then: ReplacementThen) -> ReplacementDef {
        assert!(self.kind.more_done().is_some(), "no effect on this kind of event does more than reshape it yet: have the verb that makes the event carry it out in `replace::event`, then say in `ReplacementKind::more_done` when a `then` is done");
        ReplacementDef { then: Some(then), ..self }
    }

    /// "... draw `count` cards instead" (CR 121.6, 614.1a): the effect's controller draws them in place of the draw it
    /// replaces (`ReplacementDef::draws`).
    pub const fn draws(self, count: u32) -> ReplacementDef {
        assert!(matches!(self.kind, ReplacementKind::Draw), "only a draw replacement draws cards instead");
        ReplacementDef { draws: count, ..self }
    }

    /// "... proliferate `times` times instead" (CR 701.34a, 614.1a): the effect's controller proliferates that many times in
    /// place of the proliferate it replaces (`ReplacementDef::proliferates`).
    pub const fn proliferates(self, times: u32) -> ReplacementDef {
        assert!(matches!(self.kind, ReplacementKind::Proliferate), "only a proliferate replacement proliferates instead");
        ReplacementDef { proliferates: times, ..self }
    }

    /// "... you win the game instead" (CR 104.2b, 614.1a): the effect's controller wins the game in place of the event it
    /// replaces, if they can (`ReplacementDef::wins`).
    pub const fn wins(self) -> ReplacementDef {
        assert!(matches!(self.kind, ReplacementKind::Draw), "only a draw replacement wins the game instead");
        ReplacementDef { wins: true, ..self }
    }

    /// Adds damage components to this same damage event (CR 120.4b-d, 614.6).
    pub const fn with_damage(self, damage: ReplacementDamage) -> ReplacementDef {
        assert!(matches!(self.kind, ReplacementKind::Damage), "only a damage replacement adds damage components");
        ReplacementDef { damage: Some(damage), ..self }
    }

    /// "You may ... instead" (CR 614.1a): the effect's "you", its source's controller (CR 109.5), is asked `question` as the effect would apply.
    pub const fn optional(self, question: &'static Question) -> ReplacementDef {
        ReplacementDef { optional: Some(question), ..self }
    }

    /// It functions only while its card is in a graveyard, on its owner's draws (CR 702.52a: dredge).
    pub const fn in_graveyard(self) -> ReplacementDef {
        assert!(matches!(self.kind, ReplacementKind::Draw), "an ability of a card in a graveyard replaces only draws");
        ReplacementDef { in_graveyard: true, ..self }
    }

    /// Its hint is in a keyword's own words, never changed by a text-changing effect on its card (`ReplacementDef::by_rule`):
    /// as `Question::by_rule` and `Selection::by_rule` are for a keyword's question and caption.
    pub const fn by_rule(self) -> ReplacementDef {
        ReplacementDef { by_rule: true, ..self }
    }
}

/// A replacement effect a resolving spell or ability makes for a while (CR 611.2), about the object it was made for.
pub const fn granted_replacement(kind: ReplacementKind, applies: GrantedApplies, apply: GrantedApply, hint: &'static str) -> GrantedReplacementDef {
    GrantedReplacementDef { hint, show_captured_value: false, kind, applies, apply, then: None, turns_face_up: false, damage: None, optional: None, once: false, becomes: false, text: "" }
}

impl GrantedReplacementDef {
    /// Shows the number each of its effects fixed as it was made (`EffectKind::Replacement`'s `value`) beside its hint when a
    /// player orders several (CR 616.1), so two effects of one source are told apart. Only for a number every player knows.
    pub const fn show_captured_value(self) -> GrantedReplacementDef {
        GrantedReplacementDef { show_captured_value: true, ..self }
    }

    /// The effect controller chooses whether to apply it (CR 614.1a).
    pub const fn optional(self, question: &'static Question) -> GrantedReplacementDef {
        GrantedReplacementDef { optional: Some(question), ..self }
    }

    /// What the effect does to the game besides reshaping the event (`GrantedReplacementDef::then`), when the rules have it
    /// happen ([`ReplacementThen`]).
    pub const fn then(self, then: GrantedThen) -> GrantedReplacementDef {
        assert!(self.kind.more_done().is_some(), "no effect on this kind of event does more than reshape it yet: have the verb that makes the event carry it out in `replace::event`, then say in `ReplacementKind::more_done` when a `then` is done");
        GrantedReplacementDef { then: Some(then), ..self }
    }

    /// "Instead it's turned face up and ...": what the effect is about is turned face up as it applies, and the event happens
    /// to it so (`GrantedReplacementDef::turns_face_up`).
    pub const fn turns_face_up(self) -> GrantedReplacementDef {
        GrantedReplacementDef { turns_face_up: true, ..self }
    }

    /// Adds damage components to this same damage event (CR 120.4b-d, 614.6).
    pub const fn with_damage(self, damage: GrantedDamage) -> GrantedReplacementDef {
        assert!(matches!(self.kind, ReplacementKind::Damage), "only a damage replacement adds damage components");
        GrantedReplacementDef { damage: Some(damage), ..self }
    }

    /// "The next time ... would ...": the effect ends as it applies, used up (CR 614.1a).
    pub const fn once(self) -> GrantedReplacementDef {
        GrantedReplacementDef { once: true, ..self }
    }

    /// "The creature that spell becomes as it resolves" (CR 608.3, 400.7): an effect made about a permanent spell goes on
    /// applying to the permanent it becomes (`GrantedReplacementDef::becomes`).
    pub const fn of_the_permanent_it_becomes(self) -> GrantedReplacementDef {
        GrantedReplacementDef { becomes: true, ..self }
    }

    /// The effect's words as its card's Oracle text prints them (`GrantedReplacementDef::text`): "If a creature dealt damage
    /// this way would die this turn, exile it instead."
    pub const fn text(self, text: &'static str) -> GrantedReplacementDef {
        GrantedReplacementDef { text, ..self }
    }
}

impl crate::GrantedPreventionDef {
    /// The effect's words as its card's Oracle text prints them (`GrantedPreventionDef::text`): "Prevent all combat damage that
    /// would be dealt this turn."
    pub const fn text(self, text: &'static str) -> crate::GrantedPreventionDef {
        crate::GrantedPreventionDef { text, ..self }
    }
}

// --- Other ways to cast, kickers -------------------------------------------------------------------------------------

/// An alternative way to cast the card (CR 118.9): for `cost`, from the zone `from`.
pub const fn way(cost: Cost, from: ZoneKind, text: &'static str) -> WayDef {
    WayDef { text, cost, from, only_from: false, exile_after: false, condition: None, instant_speed: false, enters_attacking: false, kind: WayKind::Other, turn_up: Cost::NONE, turn_up_change: None }
}

/// What casting a card face down costs by morph, megamorph or disguise: {3} rather than its mana cost (CR 702.37a, 702.168a).
pub const FACE_DOWN_CAST_COST: ManaCost = generic(3);

/// A way that casts the card face down (CR 702.37c, 702.168b, 708.4): `kind` is morph, megamorph or disguise, cast for {3}
/// rather than its mana cost (CR 118.9) from any zone it could be cast from (CR 702.37c, 702.168b: the way names no zone), and
/// turned face up for `turn_up` (CR 702.37e, 702.168d). Made by the keyword's module (`cantrip_mechanics::morph`,
/// `megamorph`, `disguise`).
pub const fn face_down_way(kind: WayKind, turn_up: Cost, text: &'static str) -> WayDef {
    WayDef { kind, turn_up, ..way(Cost::mana(FACE_DOWN_CAST_COST), ZoneKind::Hand, text) }
}

impl WayDef {
    /// This way is `kind`'s keyword.
    pub const fn kind(self, kind: WayKind) -> WayDef {
        WayDef { kind, ..self }
    }

    /// Its text names the zone it is cast from ("cast this card from your hand", CR 702.185a): no permission to cast the
    /// card from another zone opens it.
    pub const fn only_from(self) -> WayDef {
        WayDef { only_from: true, ..self }
    }

    /// It is exiled instead of going anywhere else as it leaves the stack (flashback, CR 702.34a).
    pub const fn exile_after(self) -> WayDef {
        WayDef { exile_after: true, ..self }
    }

    /// It may be cast this way only when the condition holds.
    pub const fn condition(self, condition: Condition) -> WayDef {
        WayDef { condition: Some(condition), ..self }
    }

    /// It may be cast this way whenever an instant could be (sneak, CR 702.190a).
    pub const fn instant_speed(self) -> WayDef {
        WayDef { instant_speed: true, ..self }
    }

    /// Its turn-up cost (`turn_up`) is changed by the card's own text, as "This cost is reduced by {1} for each instant and
    /// sorcery card in your graveyard" (Fugitive Codebreaker's disguise, CR 702.168a, 118.7): `change` is asked as the
    /// permanent is turned face up, and of nothing else.
    pub const fn turn_up_change(self, change: CostChange) -> WayDef {
        WayDef { turn_up_change: Some(change), ..self }
    }

    /// A permanent spell cast this way enters tapped and attacking what the creature its cost returned to its owner's hand
    /// was attacking (sneak, CR 702.190b).
    pub const fn enters_attacking(self) -> WayDef {
        WayDef { enters_attacking: true, ..self }
    }
}

/// Kicker (CR 702.33a): an optional additional cost, paid once.
pub const fn kicker(cost: ManaCost) -> Option<Kicker> {
    Some(Kicker { cost, extra: None, multi: false, waterbend: false })
}

/// Multikicker (CR 702.33c): paid any number of times.
pub const fn multikicker(cost: ManaCost) -> Option<Kicker> {
    Some(Kicker { cost, extra: None, multi: true, waterbend: false })
}

/// A multikicker whose cost is more than mana (Squad--Exile four cards from your graveyard, CR 702.157a): paid any number of
/// times, its mana and the rest once for each. The rest must be what `Cost::times` pays that many times over faithfully -
/// exiled cards, life, energy, counters, permanents - so a cost made of a once-only part (a tap, a sacrifice or discard of this
/// object, a variable amount) is refused where the card is built.
pub const fn multikicker_cost(cost: Cost) -> Option<Kicker> {
    assert!(
        cost.parts.all_counting()
            && !cost.parts.has_x()
            && cost.mana.x == 0
    );
    Some(Kicker { cost: cost.mana, extra: Some(Cost { mana: ManaCost::ZERO, ..cost }), multi: true, waterbend: false })
}

/// "As an additional cost to cast this spell, you may waterbend {N}" (CR 701.67a-b).
pub const fn waterbend_kicker(cost: ManaCost) -> Option<Kicker> {
    Some(Kicker { cost, extra: None, multi: false, waterbend: true })
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cost_reads_printed_symbols() {
        assert_eq!(cost("{2}{G}").mana, ManaCost { generic: 2, symbols: [0, 0, 0, 0, 1, 0], ..ManaCost::ZERO });
        assert_eq!(cost("{0}").mana, ManaCost::ZERO);
        assert_eq!(cost("{12}").mana.generic, 12);
        assert_eq!(cost("{X}{R}").mana, ManaCost { x: 1, symbols: [0, 0, 0, 1, 0, 0], ..ManaCost::ZERO });
        assert_eq!(cost("{1}{G/W}{G/W}").mana, ManaCost { hybrid: Hybrids::of(&[(Mana::G, Mana::W), (Mana::G, Mana::W)]), generic: 1, ..ManaCost::ZERO });
        assert_eq!(cost("{9}{G/P}").mana, ManaCost { generic: 9, phyrexian: [0, 0, 0, 0, 1], ..ManaCost::ZERO });
        assert_eq!(cost("{2/W}{C/U}").mana, ManaCost { twobrid: [1, 0, 0, 0, 0], hybrid: Hybrids::of(&[(Mana::C, Mana::U)]), ..ManaCost::ZERO });
        // Seven hybrid symbols, past the six a cost once held (a kicker's paid over is any number, CR 702.33c).
        assert_eq!(cost("{W/U}{W/U}{W/U}{W/U}{W/U}{W/U}{W/U}").mana.hybrid.count((Mana::W, Mana::U)), 7);
        assert_eq!(cost("{C}").mana.symbols, [0, 0, 0, 0, 0, 1]);
        assert_eq!(mana("{2}{G}"), cost("{2}{G}").mana);
        let c = cost("{1}, {T}");
        assert!(c.taps() && c.mana == generic(1));
    }

    /// Devotion's measure (CR 700.5): each symbol that is one of the colors once - hybrid of two of them, Phyrexian and {2/C}
    /// included - numeric, colorless and other colors' symbols not.
    #[test]
    fn symbols_among_colors_count_each_symbol_once() {
        let c = mana("{3}{W/B}{W}{B}{2/B}{B/P}{R/G}{C/W}{C}");
        let white_and_black = ColorSet::of(Color::White).with(Color::Black);
        assert_eq!(c.symbols_among(white_and_black), 6);
        assert_eq!(c.symbols_of(Color::White), 3);
        assert_eq!(c.symbols_of(Color::Black), 4);
        assert_eq!(c.symbols_among(ColorSet::of(Color::Red).with(Color::Green)), 1);
        assert_eq!(c.symbols_of(Color::Blue), 0);
    }

    #[test]
    fn costs_join() {
        let c = TAP.and(life(1)).and(SACRIFICE_THIS);
        assert!(c.taps() && c.sacrifices_self() && c.life() == 1);
        assert_eq!(cost("{1}").and(cost("{U}")).mana, ManaCost { generic: 1, symbols: [0, 1, 0, 0, 0, 0], ..ManaCost::ZERO });
    }

    /// CR 601.2f: two costs paid together add every kind of mana symbol - hybrid, monocolored hybrid, Phyrexian and hybrid
    /// Phyrexian ones too, and any number of hybrid symbols - and a waterbend cost's mana with the other's.
    #[test]
    fn costs_join_every_kind_of_mana_symbol() {
        let both = cost("{W/U}{2/G}{B/P}{G/U/P}{X}").and(cost("{W/U}{C/R}{2/G}{B/P}{G/U/P}{S}"));
        assert_eq!(both.mana, mana("{X}{W/U}{W/U}{C/R}{2/G}{2/G}{B/P}{B/P}{G/U/P}{G/U/P}{S}"));
        assert_eq!(both.mana.mana_value(), 12);
        let seven = (0..6).fold(cost("{W/U}"), |c, _| c.and(cost("{W/U}")));
        assert_eq!(seven.mana.hybrid.count((Mana::W, Mana::U)), 7, "past the six a cost once held");
        let bent = Cost::waterbend(2, 1).and(Cost::waterbend(3, 0));
        assert_eq!((bent.bends().generic, bent.bends().x), (5, 1));
        assert_eq!(bent.parts.iter().count(), 2, "the generic mana of two waterbend costs is one part, an {{X}} one of its own");
        assert_eq!(cost("{W/U}").and(Cost::waterbend(2, 1)).total_mana(), mana("{X}{2}{W/U}"));
        assert!(Cost::waterbend(2, 1).without_bends().parts.is_empty(), "a waterbend cost is paid with the mana, no step of its own");
        // Paid over (escalate, squad): each symbol that many times.
        assert_eq!(cost("{W/U}{B/P}{2/G}").times(3).map(|c| c.mana), Some(mana("{W/U}{W/U}{W/U}{B/P}{B/P}{B/P}{2/G}{2/G}{2/G}")));
        assert_eq!(Cost::waterbend(2, 1).times(2).map(|c| (c.bends().generic, c.bends().x)), Some((4, 2)));
        assert_eq!(Cost::waterbend(2, 1).times(0).map(|c| c.bends()), Some(ManaCost::ZERO));
    }

    #[test]
    fn energy_is_paid_in_additional_and_repeated_costs() {
        let energy = Cost::pay_energy(1);
        let total = TAP.and(energy).and(energy.times(3).expect("fits"));
        assert_eq!(total.energy(), 4);
        assert!(total.taps());
        assert!(!total.is_tap_only(), "a mana ability with an energy cost is not a plain land tap");
        assert_eq!(energy.times(0).expect("fits").energy(), 0);
        assert!(TAP.and(energy.times(0).expect("fits")).is_tap_only());
    }

    fn any_card(_: &dyn crate::Query, _: &Asker, _: ObjectId) -> bool {
        true
    }

    /// A cost paid any number of times (a multikicker beyond mana, squad: CR 702.33c, 702.157a) counts every part of it in
    /// 32 bits, as many times as it is paid: Ruthless Radrat's "exile four cards from your graveyard" kicked 300 times is
    /// 1,200 cards, not a count stopped at a byte.
    #[test]
    fn a_cost_paid_over_counts_every_part_past_a_byte() {
        let squad = exile_from_graveyard(4).and(Cost::pay_energy(2)).and(discard_cards_at_random(1));
        let squad = squad.and(discard_cards(1));
        let paid = squad.times(300).expect("no mana to pass a byte");
        assert_eq!((paid.parts.exiled_from_graveyard(), paid.energy()), (1200, 600));
        assert_eq!(paid.parts.discards(), 600, "300 at random and 300 chosen");
        // Life is a part as energy is (`Does::draws`): paid over, it is paid as many times.
        let other = exile_from_hand(1, any_card).and(life(2)).times(300).expect("no mana to pass a byte");
        assert_eq!((other.parts.exiled_from_hand(), other.life()), (300, 600));
        assert!(life(2).times(0).is_some_and(|none| none.life() == 0 && none.parts.is_empty()));
        // Counters from among permanents and blight's are counted as the objects are (`Does::counts`): three a kick, 900 for 300.
        let blight = Cost { parts: crate::pay::PayParts::one_of(&crate::pay::chosen::BLIGHT, 1, CounterKind::MinusOne), ..Cost::NONE };
        let counters = remove_counters_among(3, any_card).and(blight).and(TAP).times(300).expect("no mana to pass a byte");
        assert_eq!((counters.removes_counters_among(), counters.blights(), counters.taps()), (900, 300, true), "the counters paid over, the tap once");
        assert!(remove_counters_among(3, any_card).times(0).is_some_and(|none| none.removes_counters_among() == 0 && none.parts.is_empty()));
        // Joined, the parts that say only how many add up; the filtered exile from the hand would be a part of its own.
        let both = paid.and(paid);
        assert_eq!((both.parts.exiled_from_graveyard(), both.energy(), both.parts.discards()), (2400, 1200, 1200), "two such costs add in full");
    }

    /// Costs joined past what a cost holds (`PayParts::MOST`) as a game is played: `try_and` says they can't be one cost, and
    /// `and` marks the cost as one no payment pays (`Cost::overflowed`) - never a panic, never a cost of less. So do two that no
    /// one field can stand for.
    #[test]
    fn costs_joined_past_what_a_cost_holds_are_refused_without_a_panic() {
        fn bear(q: &dyn crate::Query, _: &Asker, id: ObjectId) -> bool { q.chars(id).is(CardType::Creature) }
        fn land(q: &dyn crate::Query, _: &Asker, id: ObjectId) -> bool { q.chars(id).is(CardType::Land) }
        let four = std::hint::black_box(discard_cards(1).and(discard(1, land)).and(exile_from_hand(1, bear)).and(TAP));
        assert!(!four.overflowed() && four.parts.iter().count() == 4);
        let fifth = std::hint::black_box(exile_from_graveyard_of(1, land));
        assert!(four.try_and(fifth).is_none(), "five parts are more than a cost holds");
        let joined = four.and(fifth);
        assert!(joined.overflowed() && !joined.is_mana_only() && !joined.parts.is_empty());
        // What is made of it stays marked: the part of it kept, paid over, joined again.
        assert!(joined.parts.retain(|p| p.rule.does.taps_source()).overflowed());
        assert!(joined.times(2).is_some_and(|c| c.overflowed()));
        assert!(joined.try_and(Cost::NONE).is_none() && TAP.and(joined).overflowed());
        // A part that adds to one already there takes no room: "discard a card" joined to four parts with one is still four.
        let more = four.and(discard_cards(1)).and(discard_cards(1));
        assert!(!more.overflowed() && more.parts.discards() == 4);
        // Two removals of counters from among permanents, of different kinds, are two parts, each paid as it says.
        let charge = remove_kind_counters_among(CounterKind::Charge, 1, bear);
        let both = charge.and(remove_kind_counters_among(CounterKind::Oil, 1, bear));
        assert!(!both.overflowed() && both.parts.iter().count() == 2 && both.removes_counters_among() == 2);
        // Two beholds are two parts, each choosing its own (CR 701.4a): one filter can't stand for two.
        let behold = |called| Cost { parts: crate::pay::PayParts::of(crate::pay::PayPart { filter: Some(bear), called, ..crate::pay::PayPart::new(&crate::pay::chosen::BEHOLD, 1) }), ..Cost::NONE };
        let both = behold("Dragon").and(behold("Elf"));
        assert!(!both.overflowed() && both.parts.iter().count() == 2 && both.beholds().is_some_and(|p| p.called == "Dragon"));
        // Two choices of an object are two parts, each choosing its own: Arcane splicing onto a spell with one adds another.
        let both = Cost::choose(bear, "Bear").and(Cost::choose(bear, "creature"));
        assert!(!both.overflowed() && both.parts.iter().count() == 2);
    }

    #[test]
    fn mana_abilities_list_what_they_add() {
        let AbilityDef::Activated(d) = mana_ability(TAP, add(Mana::G), "{T}: Add {G}.") else { panic!() };
        assert!(d.is_mana_ability() && d.mana.is_none() && d.adds.get(Mana::G) == 1 && d.cost.taps());
        let AbilityDef::Activated(d) = mana_ability(TAP, add_one_of(&[Color::Red, Color::White]), "{T}: Add {R} or {W}.") else { panic!() };
        assert!(d.any_color && d.adds_any == 1 && d.colors.has(Color::Red) && d.colors.has(Color::White) && !d.colors.has(Color::Blue));
        let AbilityDef::Activated(d) = ability(loyalty(-2), |_, _| Ok(()), "-2: Nothing.") else { panic!() };
        assert!(d.timing == Timing::Sorcery && !d.is_mana_ability());
    }

    #[test]
    fn finite_bundle_labels_can_end_at_index_255() {
        static TWO: [ManaPool; 2] = [ManaPool([0, 1, 0, 0, 0, 0]), ManaPool([0, 0, 1, 0, 0, 0])];
        let AbilityDef::Activated(def) = mana_ability(TAP, add_one_bundle_of(&TWO, 254), "choice") else { panic!() };
        assert!(matches!(def.mana_capability, Some(ManaCapability::FiniteBundles(_, 254))));
        assert!(std::panic::catch_unwind(|| add_one_bundle_of(&TWO, 255)).is_err());
    }

    #[test]
    fn requiring_priority_does_not_turn_a_mana_ability_into_a_stack_ability() {
        let AbilityDef::Activated(d) = mana_ability(TAP, add(Mana::G), "{T}: Add {G}. Activate only as an instant.").only_as_an_instant() else { panic!() };
        assert!(d.priority_only && d.is_mana_ability() && d.timing == Timing::Instant);
        let AbilityDef::Activated(d) = ability(TAP, |_, _| Ok(()), "{T}: Nothing. Activate only as an instant.").only_as_an_instant() else { panic!() };
        assert!(d.priority_only && !d.is_mana_ability());
    }
}
