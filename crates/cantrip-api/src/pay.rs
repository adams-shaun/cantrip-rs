//! What a cost is made of beside its mana (docs/engine-design.md, "Payments as parts"): parts, each a rule of plain functions (`PayRule`) with the
//! one number it takes (`PayPart`). The core runs the parts and knows none of them by name. What one takes (`PayRule::takes`)
//! is one function, asked by the offer, by the question, by the check of the answer and by the payment itself, and
//! `PayRule::pay` pays it. A part several cards print is in `cantrip_mechanics`; a card with a payment of its own writes the
//! rule in its file, and gives it as a cost with `part`.
//!
//! The order the parts are paid in, taking a payment back, the receipts and when hidden cards are shown are the core's (CR
//! 601.2h, 734.1; `cantrip_rules`' `pay::executor`), which reads all it has to know from `PayRule::does`.

use crate::select::{Count, Selection};
use crate::{Asker, CostPayment, Event, Game, ObjectFilter, Query, Suspend};
use cantrip_state::{CounterKind, Goal, Linked, ObjectId, PlayerId, Subtype, Zone};

pub mod chosen;
pub mod drawn;
pub mod for_mana;
pub mod given;
pub mod source;

/// What paying a part does to the objects it takes, as far as another part of the payment could tell (CR 601.2h).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Nothing: they are only shown, or chosen.
    Nothing,
    /// Taps them.
    Tap,
    /// Puts counters on them, of the part's kind (`Payment::kind`).
    PutCounters,
    /// Removes counters from them, of the part's kind, or of a kind the payer names where the part has none.
    RemoveCounters,
    /// Exerts them (CR 701.43a): they won't untap during their controller's next untap step.
    Exert,
    /// Takes them from where they are. An object is taken for one part of a payment at most (CR 118.3).
    Remove,
    /// Unattaches them from what they are attached to (CR 701.3d), leaving them where they are.
    Unattach,
}

/// Some zones: those a part chooses from, or puts cards into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zones(pub u8);

impl Zones {
    pub const NONE: Zones = Zones(0);
    pub const HAND: Zones = Zones(1);
    pub const GRAVEYARD: Zones = Zones(2);
    pub const BATTLEFIELD: Zones = Zones(4);
    pub const LIBRARY: Zones = Zones(8);
    pub const EXILE: Zones = Zones(16);

    /// Both.
    pub const fn and(self, other: Zones) -> Zones {
        Zones(self.0 | other.0)
    }

    /// Whether some zone is in both.
    pub const fn meets(self, other: Zones) -> bool {
        self.0 & other.0 != 0
    }
}

/// What a part takes: objects chosen for it; the one it is given, which nothing is asked for (CR 601.2h): the object whose
/// cost it is ("{T}", "Sacrifice this artifact"), or the permanent that gave it the ability ("Sacrifice Deconstruction Hammer",
/// CR 201.5a: `Payment::giver`); every one it may take, with nothing asked ("Discard your hand"); or as many as its number,
/// taken at random by the core with nothing asked ("Discard a card at random", CR 701.9b).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Chosen,
    Source,
    Giver,
    All,
    Random,
}

impl What {
    /// Whether it is the one object a part is given (`Source`, `Giver`), not objects of a zone the part takes from.
    pub const fn given(self) -> bool {
        matches!(self, What::Source | What::Giver)
    }
}

/// What a part draws on that is no object: a player's life (CR 119.4) or their energy (CR 107.14). Several parts of one payment
/// that draw on the same are paid from one total (CR 118.3, 119.4), which the core adds up (`PayParts::drawn`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Draws {
    /// Life paid (CR 119.4): payable only with that much life, 0 always (CR 119.4b), and not while a ban on paying it applies
    /// to what the cost is paid for or the payer can't lose life (CR 119.8), which the core judges (`bans`).
    Life,
    /// Energy counters paid (CR 107.14, 122.1): payable only with that many.
    Energy,
}

impl Draws {
    /// Whether `a` and `b` are the same, as the compiler can ask it.
    const fn same(a: Option<Draws>, b: Option<Draws>) -> bool {
        match (a, b) {
            (Some(a), Some(b)) => a as u8 == b as u8,
            (None, None) => true,
            _ => false,
        }
    }
}

/// What a part does, said once. From it the core works out whether the order of two parts can matter, what waits for the action
/// to be committed because it would show a hidden card, whether a mana ability could bring what the part takes, and what the
/// rules forbid it to take: a permanent taken from the battlefield to a graveyard is sacrificed, a card taken from a hand to a
/// graveyard discarded (CR 701.21a, 701.9a), which a ban may forbid (CR 101.2). One that says too little here is paid wrong.
#[derive(Clone, Copy, Debug)]
pub struct Does {
    pub act: Act,
    /// Where what it takes is chosen from.
    pub from: Zones,
    /// Where it puts it.
    pub to: Zones,
    /// It has a random element, or moves a library's cards to a public zone: paid after every other part (CR 601.2h).
    pub last: bool,
    /// What it takes: chosen, or given. A part given its object takes it with no question, and only that (`Take::given`).
    pub what: What,
    /// It is a loyalty cost (CR 606.4): the ability whose cost it is is a loyalty ability, activated only at sorcery speed and
    /// once each turn (CR 606.3), which the core keeps.
    pub loyalty: bool,
    /// It takes only tapped objects ("return a tapped creature you control", web-slinging, CR 702.188a): one a mana ability
    /// activated before it is paid taps may pay it (CR 601.2g-h), which the core counts where it judges what may be paid.
    pub tapped: bool,
    /// Its number is how many it takes, each alike - objects (`Count::Exactly(n)` of what passes its filter), or counters from
    /// among them (`chosen::REMOVE_COUNTERS_AMONG`) - never a total of something else they add up to: what a search of the mana
    /// abilities and a client's guess count, and what a cost paid over takes that many times (`PayParts::times`).
    pub counts: bool,
    /// Two of it that say nothing of what they take (no filter, rule of the group or object excepted) are one part, their
    /// numbers added (`PayParts::and`): "discard a card" and "discard two cards" of one payment are one choice of three, as
    /// "discard three cards" is.
    pub adds: bool,
    /// What it draws on that is no object (`Draws`): its number is that much life or energy, taken from its payer. A cost paid
    /// over pays it that many times (`PayParts::times`).
    pub draws: Option<Draws>,
}

impl Does {
    pub const NOTHING: Does = Does::new(Act::Nothing, Zones::NONE, Zones::NONE);

    pub const fn new(act: Act, from: Zones, to: Zones) -> Does {
        Does { act, from, to, last: false, what: What::Chosen, loyalty: false, tapped: false, counts: false, adds: false, draws: None }
    }

    /// It draws on `draws` (`Does::draws`), taking no object, and two of it are one part of both numbers (`Does::adds`).
    pub const fn drawing(draws: Draws) -> Does {
        Does { draws: Some(draws), adds: true, ..Does::NOTHING }
    }

    /// Two of it that say nothing of what they take are one part (`Does::adds`).
    pub const fn adding(self) -> Does {
        Does { adds: true, ..self }
    }

    /// It has a random element: paid after every other part (`Does::last`, CR 601.2h).
    pub const fn at_random(self) -> Does {
        Does { last: true, what: What::Random, ..self }
    }

    /// Whether it takes objects of `from` that are not given it and puts them into `to`: "Exile a card from your graveyard" moves
    /// from `GRAVEYARD` to `EXILE`.
    pub const fn moves(&self, from: Zones, to: Zones) -> bool {
        self.act as u8 == Act::Remove as u8 && !self.what.given() && self.from.0 == from.0 && self.to.0 == to.0
    }

    /// Whether it discards what it takes: takes a card from a hand to a graveyard (CR 701.9a).
    pub const fn discards(&self) -> bool {
        self.act as u8 == Act::Remove as u8 && self.from.0 == Zones::HAND.0 && self.to.0 == Zones::GRAVEYARD.0
    }

    /// Its number is how many objects it takes (`Does::counts`).
    pub const fn counting(self) -> Does {
        Does { counts: true, ..self }
    }

    /// It takes only tapped objects (`Does::tapped`).
    pub const fn of_tapped(self) -> Does {
        Does { tapped: true, ..self }
    }

    /// Whether it takes permanents chosen from the battlefield and taps them or takes them away: "Sacrifice a creature", "Tap an
    /// untapped creature you control", "Return a land you control to its owner's hand", "Exile a creature you control".
    pub const fn chooses_permanents(&self) -> bool {
        self.counts
            && self.what as u8 == What::Chosen as u8
            && self.from.0 == Zones::BATTLEFIELD.0
            && matches!(self.act, Act::Tap | Act::Remove)
    }

    /// Whether it only chooses objects of a zone and does nothing to them, showing nothing hidden: "choose a creature you control"
    /// (`chosen::CHOOSE`). Its question is the choice the card words, and the spell or ability keeps what it chose for its effect
    /// to name (`Query::cost_objects`). Not behold's, which shows a hand's cards (CR 701.4a), nor a part that reveals a choice
    /// made in secret, which takes nothing.
    pub const fn chooses_only(&self) -> bool {
        self.act as u8 == Act::Nothing as u8 && self.what as u8 == What::Chosen as u8 && self.from.0 != Zones::NONE.0
            && !self.from.meets(Zones::HAND)
    }

    /// Whether it sacrifices what it takes: takes a permanent from the battlefield to a graveyard (CR 701.21a).
    pub const fn sacrifices(&self) -> bool {
        self.act as u8 == Act::Remove as u8 && self.from.meets(Zones::BATTLEFIELD) && self.to.0 == Zones::GRAVEYARD.0
    }

    /// What a part that takes permanents chosen (`chooses_permanents`) does to them, as a word that names them follows: "Tap",
    /// "Return to hand", "Exile", "Sacrifice".
    pub const fn chosen_verb(&self) -> &'static str {
        match self.act {
            Act::Tap => "Tap",
            Act::Remove if self.to.0 == Zones::HAND.0 => "Return to hand",
            Act::Remove if self.to.0 == Zones::EXILE.0 => "Exile",
            _ => "Sacrifice",
        }
    }

    /// It is a loyalty cost (`Does::loyalty`).
    pub const fn of_loyalty(self) -> Does {
        Does { loyalty: true, ..self }
    }

    /// Whether it taps what it is given as its source: the {T} symbol (CR 107.5), what summoning sickness limits (CR 302.6).
    pub const fn taps_source(&self) -> bool {
        self.what as u8 == What::Source as u8 && self.act as u8 == Act::Tap as u8
    }

    /// It does this to what it is given (`What`), not to objects chosen.
    pub const fn to(self, what: What) -> Does {
        Does { what, ..self }
    }

    /// Whether it does `act` to what it is given as `what`, putting it into `to`.
    pub const fn is(&self, what: What, act: Act, to: Zones) -> bool {
        self.what as u8 == what as u8 && self.act as u8 == act as u8 && self.to.0 == to.0
    }

    /// `is`, taking it from a zone among `from`: "discard this card" is `(What::Source, Act::Remove, HAND, GRAVEYARD)`,
    /// "sacrifice this" `(What::Source, Act::Remove, BATTLEFIELD, GRAVEYARD)`.
    pub const fn is_from(&self, what: What, act: Act, from: Zones, to: Zones) -> bool {
        self.is(what, act, to) && self.from.meets(from)
    }
}

/// One payment of one part, as its functions are asked.
#[derive(Clone, Copy)]
pub struct Payment<'a> {
    /// The spell or ability whose cost it is, as a filter is asked, its controller the player who pays.
    pub asker: Asker,
    /// The ability what `exile` exiles is linked to (CR 607.2a): none for a spell's cost, nor for one paid as a spell or ability
    /// resolves. Private, so that nothing a part is judged by can read what only the payment itself knows.
    linked: Option<Linked>,
    /// The part's number (crew's power), with X put in.
    pub n: u32,
    /// What the other parts of the payment took already (CR 118.3), in order: `permanents` and `graveyard` leave it out.
    taken: &'a [ObjectId],
    /// The permanent that gave the ability whose cost it is, where one did and the activation names it (CR 201.5a,
    /// `ActionOption::granted_by`): what "Sacrifice [the card that gives this ability]" takes.
    giver: Option<ObjectId>,
    /// The other objects its source is, where it is more than one: every object a merged permanent became as it left the
    /// battlefield (CR 731.3c), which a part that takes its source from there takes with it (Lamplight Phoenix's "exile it",
    /// `Game::may_pay_exiling`). None of them pays another part (CR 118.3).
    with: &'a [ObjectId],
    /// The kind of counters the part puts or removes, where it says one (`PayPart::kind`).
    kind: Option<CounterKind>,
    /// What the objects it takes must be, beside what its rule says (`PayPart::filter`): "a creature", "an artifact".
    filter: Option<ObjectFilter>,
    /// A rule of the objects chosen together (`PayPart::together`).
    together: Option<&'static crate::select::Part>,
    /// An object that can't pay it (`PayPart::except`).
    except: Option<ObjectId>,
    /// What the other parts of the payment tap (CR 118.3): the source, where a part taps it ({T}), and what a part that taps
    /// chosen objects took. A part that taps objects takes none of them; one that takes only tapped objects may take them,
    /// tapped as they are before it is paid (CR 601.2h).
    tapping: &'a [ObjectId],
    /// What the objects it takes are called, as its words and its question name them (`PayPart::called`): "Dragon".
    called: &'static str,
    /// What its payer announced for it before it took anything (`PayRule::announces`): the creature type its objects share.
    announced: Option<Subtype>,
}

/// What a part may take, and the rule a choice of it must meet: the same rule a search or a target slot has.
pub struct Take {
    pub from: Vec<ObjectId>,
    pub rule: Selection,
    /// Where it names its objects one by one ("a Dinosaur, a Merfolk, a Pirate, and a Vampire", CR 702.167a): what each may be,
    /// in order, every one a different object of `from` (CR 118.3). The core asks for them one at a time, each among those that
    /// still leave every later one an object of its own. Empty for a part that takes its objects alike.
    pub slots: Vec<Slot>,
}

/// One of the objects a part names one by one (`Take::slots`): those of the part's that may be it, and what the card calls it.
pub struct Slot {
    pub from: Vec<ObjectId>,
    pub called: &'static str,
}

impl Take {
    /// No objects.
    pub const fn nothing() -> Take {
        Take { from: Vec::new(), rule: Selection::new(Count::Exactly(0)), slots: Vec::new() }
    }

    /// The one object a part is given (`What`), where it is there to take: nothing is asked for it, and with none the part
    /// can't be paid.
    pub fn given(object: Option<ObjectId>) -> Take {
        Take { from: object.into_iter().collect(), rule: Selection::new(Count::Exactly(1)), slots: Vec::new() }
    }

    /// "Any number of" them "with total [of] `least` or more": each worth `worth` towards it, one worth less than nothing taking
    /// from it (CR 107.1b).
    pub fn adding_up(from: Vec<ObjectId>, of: &'static str, least: u32, worth: impl FnMut(ObjectId) -> i32) -> Take {
        let worth = from.iter().copied().map(worth).collect();
        Take { from, rule: Selection { goal: Some(Goal { least, of, worth }), ..Selection::new(Count::AnyNumber) }, slots: Vec::new() }
    }
}

/// What a part takes off the total cost (CR 601.2f, 118.7a): emerge's sacrifice (CR 702.119a), harmonize's creature tapped (CR
/// 702.180a), "you may exile any number of white cards from your hand. This spell costs {2} less to cast for each card exiled
/// this way". Such a part is chosen as its payer announces they will pay the cost it is part of (CR 601.2b: 702.119c,
/// 702.180b), before the total is determined, which is then determined knowing it (CR 601.2f); it is paid with the rest (CR
/// 601.2h), what it takes judged again by `takes` then. A spell's cost alone has one.
#[derive(Clone, Copy)]
pub struct Less {
    /// The generic mana the total comes down by where the part takes `chosen`, read as the total is determined (CR 601.2f): never
    /// colored mana (CR 118.7a), and never below nothing.
    pub by: fn(&dyn Query, &Payment, &[ObjectId]) -> u32,
    /// The objects chosen as it is announced are the ones it takes (emerge's permanent, CR 702.119c; harmonize's creature,
    /// 702.180b): one of them gone or changed by the time it is paid leaves the cost unpaid, and the action is taken back (CR
    /// 601.2h, 734.1). Where false, only how many is announced with them, the total coming down by how many alone ("{2} less for
    /// each card exiled this way"): where what it may take has changed by the time it is paid, the payer chooses as many again
    /// from what it may take then.
    pub fixed: bool,
}

/// What a part pays of the total cost's mana, where it is paid with objects instead of mana (CR 601.2h): convoke's creatures (CR
/// 702.51a), improvise's artifacts (CR 702.126a), delve's cards (CR 702.66a), a waterbend cost's artifacts and creatures (CR
/// 701.67b). Each object taken for it stands for one mana symbol of the total, which is locked in by then (CR 601.2f), and is
/// taken once (CR 118.3). These are not mana abilities: the objects are chosen as the mana is paid, beside the mana abilities'
/// window and after it (CR 601.2g-h), one at a time with the mana, so one tapped or sacrificed for mana is no longer there to take.
/// The core asks it of what `takes` gives, taps or moves each as `does` says - tapped as it is chosen and told with the others
/// once the payment is made, moved together then (CR 603.2c) - and records what `reports` says of each as it is taken, for the
/// history (Event::Convoked, CR 702.51c).
#[derive(Clone, Copy)]
pub struct ForMana {
    /// Whether an object with these characteristics may be taken for it: what the advice reads of each permanent it could tap,
    /// and `takes` of each of what it may take.
    pub may_take: fn(&crate::Chars) -> bool,
    /// An object taken pays a symbol of one of its colors, or else {1} (convoke, CR 702.51a): the core matches them to the
    /// symbols together, as many paying a colored one as can. Otherwise each pays {1} of the generic mana, and nothing colored.
    pub colors: bool,
    /// Its number is generic mana of the cost itself, which the total asks besides the cost's mana (`Cost::total_mana`, X put in
    /// where its number is X), and it pays no more than that of the total's generic mana: a waterbend cost's own {N} (CR
    /// 701.67b), never a tax on it. Otherwise it is no mana of the cost, its number 0, and pays as much of what it may pay as
    /// there is.
    pub own: bool,
    /// The `PAY_*` index of the option an object is offered for it by (`ActionKind::TapToPay` for a part that taps,
    /// `ExileToPay` for one that moves), which the host and the bots read.
    pub offered: u8,
}

/// A part's functions. Each reads the game through what it is given and nothing else.
pub struct PayRule {
    pub does: Does,
    /// What may be taken for it now, and which choice of that pays it: from among `Payment::permanents`, `Payment::graveyard` or
    /// `Payment::others` of something else, which leave out what another part took. Of a library nothing is listed: what it takes
    /// from there `pay` finds by its place ("the top two cards").
    pub takes: fn(&dyn Query, &Payment) -> Take,
    /// What else must be so for it to be paid, beside there being enough to take.
    pub able: fn(&dyn Query, &Payment) -> bool,
    /// Pays it with the objects chosen: what they are now, or `None` where not all of it could be done (CR 601.2h), which takes
    /// the action back (CR 734.1).
    pub pay: fn(&mut dyn Game, &Payment, &[ObjectId]) -> Result<Option<Vec<ObjectId>>, Suspend>,
    /// What happened because it was paid, with the objects `pay` answered, beyond the moves and taps themselves.
    pub reports: fn(&Payment, &[ObjectId]) -> Vec<Event>,
    /// What the player does ("Collect evidence 4"): said where the order of the parts is asked, and where its objects are.
    pub words: fn(&dyn Query, &Payment) -> String,
    /// What a ban on costs reads paying it with an object as, beside what it `does` (`CardDef::cost_bans`): a keyword's act
    /// a static ability forbids by name, as Marooned's "can't be beamed up" forbids beam me up's return (CR 101.2) and no
    /// other return to hand.
    pub banned_as: Option<fn(ObjectId) -> CostPayment>,
    /// How the part is told of where what it does (`Does::act`) doesn't say it: the kind of step it is where the order of the
    /// parts is asked, and what its question is for - blight's creature (`Purpose::Blight`, CR 701.68a).
    pub told: Option<(crate::CostPaymentKind, crate::Purpose)>,
    /// What its payer announces for it before it takes anything (CR 601.2b-c: "choose a creature type and behold two creatures
    /// of that type"): the creature types it may be announced with, as the board stands. The core asks which, and `takes` reads
    /// the answer (`Payment::announced`); the spell or ability keeps it (`StackItem::announce_type`).
    pub announces: Option<fn(&dyn Query, &Payment) -> Vec<Subtype>>,
    /// What X counts where it is its number, for the player as X is announced (`RequestKind::PayCosts::governs`): blight X's
    /// "-1/-1 counters". Empty where the announcement says it otherwise (X life, `x_paid_in_life`).
    pub governs: &'static str,
    /// Where X, its number, measures what it takes ("Sacrifice X Squirrels", "Discard a card with mana value X", "Exile one or
    /// more other artifacts you control with total mana value X"; `PayPart::measures_x`): the most X `eligible` could pay - the
    /// objects it may take as X is announced, its `takes` less what the rules forbid it, whatever X is - or `None` where no X
    /// could ("a card with mana value X" with no card). X is announced with the rest of an activation (CR 107.3a, 601.2b by way
    /// of 602.2b), up to that (the core adds what the mana abilities could bring by the time it is paid), and an X that what
    /// is there as it is paid can't pay is taken back (CR 734.1). `None` for a rule whose X is no measure of what it takes:
    /// blight X puts as many counters as X is on the one creature it takes, X life is life.
    pub most: Option<fn(&dyn Query, &Payment, &[ObjectId]) -> Option<u32>>,
    /// Where X measures what it takes (`most`), the least X may be announced as: "Sacrifice one or more artifacts" (Radiant
    /// Lotus), whose number the activation announces as its X, takes 1 at least. 0 for any other.
    pub least: u32,
    /// What it takes off the total cost, where it does (`Less`): chosen before the total is determined (CR 601.2b, 601.2f).
    pub less: Option<Less>,
    /// What it pays of the total cost's mana, where its objects pay for mana (`ForMana`): such a part is paid with the mana, by the
    /// core's mana step, never as a step of its own.
    pub for_mana: Option<ForMana>,
    /// What it reveals of a choice made in secret, where that is what it does ("Reveal the creature type you chose", CR 118.3,
    /// 701.20a): read as it is paid - before a later part, a sacrifice of the permanent that keeps it, takes it away (CR 400.7) -
    /// and told with the ability on the stack, which keeps it for its resolution (`StackItem::announce_type`, CR 608.2h), as the
    /// action is committed: a hidden choice is not shown while the action may still be given up (the owner's ruling of
    /// 2026-11-21). `None` where it can't be paid now. Such a part takes no object and records none; the core pays it before the
    /// other parts where their order can't matter, as it does what is done to the source.
    pub reveals: Option<fn(&dyn Query, &Payment) -> Option<Subtype>>,
}

impl PayRule {
    /// A part that takes nothing and does nothing: what a rule leaves unsaid.
    pub const NOTHING: PayRule = PayRule {
        does: Does::NOTHING,
        takes: |_, _| Take::nothing(),
        able: |_, _| true,
        pay: |_, _, chosen| Ok(Some(chosen.to_vec())),
        reports: |_, _| Vec::new(),
        words: |_, _| String::new(),
        banned_as: None,
        told: None,
        announces: None,
        governs: "",
        most: None,
        least: 0,
        less: None,
        for_mana: None,
        reveals: None,
    };

    /// `most` for a rule that takes as many objects as its number (`Does::counts`): as many as there are to take.
    pub const COUNTS: Option<fn(&dyn Query, &Payment, &[ObjectId]) -> Option<u32>> =
        Some(|_, _, eligible| Some(u32::try_from(eligible.len()).unwrap_or(u32::MAX)));
}

/// A part of a cost: a rule and its number.
#[derive(Clone, Copy)]
pub struct PayPart {
    pub rule: &'static PayRule,
    pub n: u32,
    /// Its number is the X chosen (CR 107.3f).
    pub x: bool,
    /// The kind of counters it puts or removes ("Remove a charge counter from this artifact"), where it says one
    /// (`Payment::kind`).
    pub kind: Option<CounterKind>,
    /// What the objects it takes must be, beside what its rule says: "Sacrifice a creature" is the rule `chosen::SACRIFICE`
    /// with the filter `creature`, asked of each as the spell or ability whose cost it is (`Payment::passes`).
    pub filter: Option<ObjectFilter>,
    /// A rule of the objects chosen together (CR 601.2h, 118.3): "sacrifice three artifact tokens with different names" is
    /// `select::DIFFERENT_NAMES`, the set rule target slots and searches use, which the question carries.
    pub together: Option<&'static crate::select::Part>,
    /// An object that can't pay it, whatever the filter says: Scotty's "Scotty can't be beamed up to cast a spell this way".
    pub except: Option<ObjectId>,
    /// What the objects it takes are called where its words and its question name them as the card does ("behold a Dragon"):
    /// empty where its rule names them itself.
    pub called: &'static str,
    /// "This spell costs {N} less to cast for each permanent sacrificed this way" (Rottenmouth Viper's, CR 601.2f, 118.7a): a
    /// spell's additional cost part with X as its number that measures what it takes (`measures_x`), as many as its caster
    /// announces as the intention to pay it is (CR 601.2b) - its number no X of the spell's (its mana cost has none, CR 107.3) -
    /// the total {N} less for each. 0 for any other part.
    pub less_each: u8,
}

impl PayPart {
    /// `rule` with its number `n`, and nothing else said of it.
    pub const fn new(rule: &'static PayRule, n: u32) -> PayPart {
        PayPart { rule, n, x: false, kind: None, filter: None, together: None, except: None, called: "", less_each: 0 }
    }

    /// Whether it is craft's exile of its source and its materials (CR 702.167a), as its rule tells it (`Purpose::Craft`):
    /// `cantrip_mechanics::craft`'s.
    pub const fn crafts(&self) -> bool {
        matches!(self.rule.told, Some((_, crate::Purpose::Craft)))
    }

    /// Whether it exiles cards of a single graveyard, any player's (`chosen::EXILE_FROM_A_GRAVEYARD`): Night Soil's.
    pub fn from_a_single_graveyard(&self) -> bool {
        std::ptr::eq(self.rule, &chosen::EXILE_FROM_A_GRAVEYARD)
    }

    /// Whether its number is X and X measures what it takes (`PayRule::most`): "Sacrifice X Squirrels", "Sacrifice a creature with
    /// mana value X". An activation announces that X with its cost (CR 107.3a, 601.2b by way of 602.2b), up to what could pay it.
    pub const fn measures_x(&self) -> bool {
        self.x && self.rule.most.is_some()
    }

    /// The kind of counters it removes from its source as many as X, X yet to be announced or chosen: "Remove any number of
    /// storage counters from this land" (`source::REMOVE_X_COUNTERS`). Not a "−X" loyalty cost.
    pub const fn x_counters(&self) -> Option<CounterKind> {
        if self.x && self.rule.does.is(What::Source, Act::RemoveCounters, Zones::NONE) && !self.rule.does.loyalty { self.kind } else { None }
    }

    /// How many objects it takes, where it takes objects chosen, as its cost is written: its number, or one where that number is an
    /// X yet to be announced that measures the one object it takes ("a card with mana value X") rather than counting them.
    fn cards(&self) -> u32 {
        if self.x && !self.rule.does.counts { 1 } else { self.n }
    }

    /// Whether it adds its number to another of its kind (`Does::adds`): it says nothing of what it takes, and its number is no X.
    const fn plain(&self) -> bool {
        self.rule.does.adds && !self.x && self.kind.is_none() && self.filter.is_none() && self.together.is_none() && self.except.is_none()
            && self.called.is_empty() && self.less_each == 0
    }
}

impl PartialEq for PayPart {
    fn eq(&self, other: &PayPart) -> bool {
        std::ptr::eq(self.rule, other.rule)
            && self.n == other.n
            && self.x == other.x
            && self.kind == other.kind
            && match (self.filter, other.filter) {
                (Some(a), Some(b)) => std::ptr::fn_addr_eq(a, b),
                (a, b) => a.is_none() && b.is_none(),
            }
            && match (self.together, other.together) {
                (Some(a), Some(b)) => std::ptr::eq(a, b),
                (a, b) => a.is_none() && b.is_none(),
            }
            && self.except == other.except
            && self.called == other.called
            && self.less_each == other.less_each
    }
}

/// The parts of one cost, in the order printed.
#[derive(Clone, Copy, PartialEq)]
pub struct PayParts {
    parts: [Option<PayPart>; PayParts::MOST],
    /// One of them taps the source ({T}, `Does::taps_source`): kept as the parts are joined, so that what asks it as often as the
    /// mana abilities are looked through (`Cost::taps_self`) reads a bit rather than the parts.
    taps_source: bool,
    /// They were joined with more than `MOST` hold (`PayParts::and`): what they are is not all the cost asks, so the cost can't be
    /// paid (the payment refuses it, `Cost::overflowed`), never paid as less.
    overflowed: bool,
}

impl PayParts {
    /// The most one cost holds. The most an implemented card's printed cost has, counting every piece that isn't mana as the
    /// part it is or will be, is three ({T}, "Pay 1 life", "Sacrifice this land": the fetch lands; Blood tokens' "{T}, Discard
    /// a card, Sacrifice this token"), and a card's test says none has more (`printed_costs_hold_their_parts`). What the core
    /// joins as it plays - a cast's additional costs, a permission's, its kicker's and the like together (`Cost::try_and`) - is
    /// three at most for the cards implemented, every way they can be cast counted (docs/known-issues.md, KI-129). Past four, a
    /// join is no cost that can be paid: `Cost::try_and` says `None`, and `Cost::and` a cost marked `overflowed`, which the
    /// payment refuses. Never a panic, never a cost of less.
    pub const MOST: usize = 4;
    pub const NONE: PayParts = PayParts { parts: [None; PayParts::MOST], taps_source: false, overflowed: false };

    pub const fn one(rule: &'static PayRule, n: u32) -> PayParts {
        PayParts::first(PayPart::new(rule, n))
    }

    /// The part with the X chosen as its number.
    pub const fn one_x(rule: &'static PayRule) -> PayParts {
        PayParts::first(PayPart { x: true, ..PayPart::new(rule, 0) })
    }

    /// The part with its number `n`, of counters of `kind` (`PayPart::kind`).
    pub const fn one_of(rule: &'static PayRule, n: u32, kind: CounterKind) -> PayParts {
        PayParts::first(PayPart { kind: Some(kind), ..PayPart::new(rule, n) })
    }

    /// The part of counters of `kind`, with the X chosen as its number.
    pub const fn one_x_of(rule: &'static PayRule, kind: CounterKind) -> PayParts {
        PayParts::first(PayPart { x: true, kind: Some(kind), ..PayPart::new(rule, 0) })
    }

    /// The part with its number `n`, taking only objects that pass `filter` (`PayPart::filter`).
    pub const fn one_filtered(rule: &'static PayRule, n: u32, filter: ObjectFilter) -> PayParts {
        PayParts::first(PayPart { filter: Some(filter), ..PayPart::new(rule, n) })
    }

    /// The one part `part`.
    pub const fn of(part: PayPart) -> PayParts {
        PayParts::first(part)
    }

    const fn first(part: PayPart) -> PayParts {
        let mut parts = PayParts::NONE;
        parts.taps_source = part.rule.does.taps_source();
        parts.parts[0] = Some(part);
        parts
    }

    pub const fn is_empty(&self) -> bool {
        self.parts[0].is_none() && !self.overflowed
    }

    /// Whether one of them taps the source: the {T} symbol (CR 107.5).
    pub const fn taps_source(&self) -> bool {
        self.taps_source
    }

    /// Whether they are none, or the one that taps the source and no other: what a cost of {T} alone has (`Cost::is_tap_only`).
    /// {T} asks nothing - nothing is chosen for it, it reads no instance of its ability - so what asks whether a cost has parts
    /// that ask leaves it out.
    pub const fn is_at_most_source_tap(&self) -> bool {
        !self.overflowed && self.parts[1].is_none() && (self.parts[0].is_none() || self.taps_source)
    }

    /// Both, in order: `try_and`, or where they come to more than `MOST` parts, those that fit, marked `overflowed`, which
    /// no payment pays. Never a panic.
    pub const fn and(self, other: PayParts) -> PayParts {
        match self.try_and(other) {
            Some(parts) => parts,
            None => self.overflowing(),
        }
    }

    /// Them, marked as more than they hold (`overflowed`): a cost that can't be paid.
    pub const fn overflowing(mut self) -> PayParts {
        self.overflowed = true;
        self
    }

    /// Whether they were joined with more than they hold (`PayParts::overflowed`): the cost can't be paid.
    pub const fn overflowed(&self) -> bool {
        self.overflowed
    }

    /// Both, in order. A part that takes what it is given (`What`) that is among them already is that part once: "{T}" and "{T}"
    /// are one tap, "sacrifice this" twice one sacrifice; not one that puts or removes counters, which are so many more. `None`
    /// where they come to more than `MOST` parts, or either was marked so already (`overflowed`).
    pub const fn try_and(mut self, other: PayParts) -> Option<PayParts> {
        if self.overflowed || other.overflowed {
            return None;
        }
        let mut at = 0;
        while at < PayParts::MOST && self.parts[at].is_some() {
            at += 1;
        }
        let mut i = 0;
        while i < PayParts::MOST {
            let Some(part) = other.parts[i] else { break };
            if let Some(same) = self.adds_to(&part) {
                if let Some(mine) = &mut self.parts[same] {
                    mine.n += part.n;
                }
            } else if !self.has_given(&part) {
                if at == PayParts::MOST {
                    return None;
                }
                self.parts[at] = Some(part);
                at += 1;
            }
            i += 1;
        }
        self.taps_source |= other.taps_source;
        Some(self)
    }

    /// Whether `part` takes what it is given and one of them is that part: it does the same to the same, with the same number.
    /// Counters put or removed are never the same part: two are twice as many.
    const fn has_given(&self, part: &PayPart) -> bool {
        let does = &part.rule.does;
        if !does.what.given() || matches!(does.act, Act::PutCounters | Act::RemoveCounters) {
            return false;
        }
        let mut i = 0;
        while i < PayParts::MOST {
            if let Some(other) = &self.parts[i] {
                let o = &other.rule.does;
                if o.is(does.what, does.act, does.to) && o.from.0 == does.from.0 && o.last == does.last && other.n == part.n {
                    return true;
                }
            }
            i += 1;
        }
        false
    }

    /// Where among them is a part `part` adds its number to (`Does::adds`): one that does the same, and neither says anything of
    /// what it takes.
    const fn adds_to(&self, part: &PayPart) -> Option<usize> {
        if !part.plain() {
            return None;
        }
        let does = &part.rule.does;
        let mut i = 0;
        while i < PayParts::MOST {
            if let Some(other) = &self.parts[i] {
                let o = &other.rule.does;
                if other.plain() && o.what as u8 == does.what as u8 && o.act as u8 == does.act as u8 && o.from.0 == does.from.0
                    && o.to.0 == does.to.0 && o.last == does.last && Draws::same(o.draws, does.draws)
                    && other.rule.for_mana.is_some() == part.rule.for_mana.is_some()
                {
                    return Some(i);
                }
            }
            i += 1;
        }
        None
    }

    pub fn iter(&self) -> impl Iterator<Item = PayPart> + '_ {
        self.parts.iter().map_while(|part| *part)
    }

    /// Those of them `keep` keeps, in order: marked `overflowed` where they are.
    pub fn retain(&self, mut keep: impl FnMut(&PayPart) -> bool) -> PayParts {
        let mut kept = PayParts { overflowed: self.overflowed, ..PayParts::NONE };
        for (at, part) in self.iter().filter(|p| keep(p)).enumerate() {
            kept.taps_source |= part.rule.does.taps_source();
            kept.parts[at] = Some(part);
        }
        kept
    }

    /// The most generic mana each object one of them takes takes off the total (`PayPart::less_each`): 0 where none does.
    pub const fn less_each(&self) -> u8 {
        let mut most = 0;
        let mut i = 0;
        while i < PayParts::MOST {
            if let Some(part) = &self.parts[i] && part.less_each > most {
                most = part.less_each;
            }
            i += 1;
        }
        most
    }

    /// Those whose X measures what they take (`PayPart::measures_x`) each taking {`n`} off the total for each object they take
    /// (`PayPart::less_each`).
    pub const fn less_for_each(mut self, n: u8) -> PayParts {
        let mut i = 0;
        while i < PayParts::MOST {
            if let Some(part) = &mut self.parts[i] && part.measures_x() {
                part.less_each = n;
            }
            i += 1;
        }
        self
    }

    /// Whether one of them has X as its number and X measures what it takes (`PayPart::measures_x`).
    pub const fn measures_x(&self) -> bool {
        let mut i = 0;
        while i < PayParts::MOST {
            if let Some(part) = &self.parts[i] && part.measures_x() {
                return true;
            }
            i += 1;
        }
        false
    }

    /// The parts with X put in.
    pub fn at_x(mut self, x: u32) -> PayParts {
        for part in self.parts.iter_mut().flatten().filter(|p| p.x) {
            (part.n, part.x) = (x, false);
        }
        self
    }

    pub const fn has_x(&self) -> bool {
        let mut i = 0;
        while i < PayParts::MOST {
            if let Some(part) = &self.parts[i] && part.x {
                return true;
            }
            i += 1;
        }
        false
    }

    /// Whether every one of them that has X as its number measuring what it takes removes counters from the source
    /// (`PayPart::x_counters`): the one measured part a mana ability has.
    pub const fn measures_only_counters(&self) -> bool {
        let mut i = 0;
        while i < PayParts::MOST {
            if let Some(part) = &self.parts[i] && part.measures_x() && part.x_counters().is_none() {
                return false;
            }
            i += 1;
        }
        true
    }

    /// Whether one of them does `act` to what it is given as `what`, putting it into `to` (`Does::is`): "Sacrifice
    /// [the card that gives this ability]" is `(What::Giver, Act::Remove, Zones::GRAVEYARD)`.
    pub const fn any(&self, what: What, act: Act, to: Zones) -> bool {
        self.find(what, act, to).is_some()
    }

    /// The first of them that does `act` to what it is given as `what`, putting it into `to` (`Does::is`), but a loyalty cost
    /// (`loyalty`): "Remove a charge counter from this artifact", not "−2".
    /// The counters the first of them that removes a number of counters of a kind from the source removes, that number no X
    /// yet to be announced (`PayPart::x_counters`), and no loyalty cost: `Cost::removes_counters`.
    pub const fn removes_counters(&self) -> Option<(CounterKind, u32)> {
        let mut i = 0;
        while i < PayParts::MOST {
            if let Some(part) = self.parts[i]
                && part.rule.does.is(What::Source, Act::RemoveCounters, Zones::NONE)
                && !part.rule.does.loyalty
                && !part.x
                && let Some(kind) = part.kind
            {
                return Some((kind, part.n));
            }
            i += 1;
        }
        None
    }

    pub const fn find(&self, what: What, act: Act, to: Zones) -> Option<PayPart> {
        let mut i = 0;
        while i < PayParts::MOST {
            if let Some(part) = self.parts[i] && part.rule.does.is(what, act, to) && !part.rule.does.loyalty {
                return Some(part);
            }
            i += 1;
        }
        None
    }

    /// Whether one of them does `act` to what it is given as `what`, taking it from a zone among `from` and putting it into
    /// `to` (`Does::is_from`).
    pub const fn any_from(&self, what: What, act: Act, from: Zones, to: Zones) -> bool {
        let mut i = 0;
        while i < PayParts::MOST {
            if let Some(part) = &self.parts[i] && part.rule.does.is_from(what, act, from, to) {
                return true;
            }
            i += 1;
        }
        false
    }

    /// Whether one of them takes what it is given as `what`.
    pub const fn takes(&self, what: What) -> bool {
        let mut i = 0;
        while i < PayParts::MOST {
            if let Some(part) = &self.parts[i] && part.rule.does.what as u8 == what as u8 {
                return true;
            }
            i += 1;
        }
        false
    }

    /// The loyalty cost among them, where there is one (CR 606.4, `Does::loyalty`).
    pub const fn loyalty(&self) -> Option<PayPart> {
        let mut i = 0;
        while i < PayParts::MOST {
            if let Some(part) = self.parts[i] && part.rule.does.loyalty {
                return Some(part);
            }
            i += 1;
        }
        None
    }

    /// The first of them that takes permanents chosen from the battlefield and taps them or takes them away
    /// (`Does::chooses_permanents`): "Sacrifice a creature", "Tap an untapped creature you control".
    pub const fn chosen_permanents(&self) -> Option<PayPart> {
        let mut i = 0;
        while i < PayParts::MOST {
            if let Some(part) = self.parts[i] && part.rule.does.chooses_permanents() {
                return Some(part);
            }
            i += 1;
        }
        None
    }

    /// Whether every one of them counts the objects it takes (`Does::counts`) or draws a number on life or energy (`Does::draws`),
    /// none of them X: what a cost paid any number of times over holds (`Cost::times`), none of them paid once whatever the number.
    pub const fn all_counting(&self) -> bool {
        let mut i = 0;
        while i < PayParts::MOST {
            if let Some(part) = &self.parts[i] && !(part.rule.does.counts || part.rule.does.draws.is_some() && !part.x) {
                return false;
            }
            i += 1;
        }
        true
    }

    /// Whether one of them takes permanents chosen from the battlefield (`chosen_permanents`).
    pub const fn chooses_permanents(&self) -> bool {
        self.chosen_permanents().is_some()
    }

    /// Whether one of them does `act` to objects chosen from the battlefield: `Act::Tap` for "tap an untapped creature you
    /// control", `Act::Remove` for a sacrifice, a return or an exile of them.
    pub const fn chooses_permanents_to(&self, act: Act) -> bool {
        let mut i = 0;
        while i < PayParts::MOST {
            if let Some(part) = &self.parts[i] && part.rule.does.chooses_permanents() && part.rule.does.act as u8 == act as u8 {
                return true;
            }
            i += 1;
        }
        false
    }

    /// The parts with `change` made to each.
    pub fn map(mut self, mut change: impl FnMut(PayPart) -> PayPart) -> PayParts {
        for part in self.parts.iter_mut().flatten() {
            *part = change(*part);
        }
        self
    }

    /// The parts, each that counts the objects chosen it takes (`Does::counts`: "Sacrifice a creature"), draws on life or energy
    /// (`Does::draws`: "Pay 2 life") or is generic mana of the cost (`ForMana::own`: "waterbend {2}") taking `n` times as many,
    /// none where `n` is 0; the others are paid once (`Cost::times`, which joins again a part whose number is X).
    pub fn times(self, n: u32) -> PayParts {
        let over = |p: &PayPart| p.rule.does.counts || p.rule.does.draws.is_some() || p.rule.for_mana.is_some_and(|f| f.own);
        if n == 0 {
            return self.retain(|p| !over(p));
        }
        self.map(|p| if over(&p) { PayPart { n: p.n * n, ..p } } else { p })
    }

    /// How much they draw on `draws` between them, X apart (`Does::draws`): the life "Pay 2 life" and "Pay 1 life" ask together.
    pub const fn drawn(&self, draws: Draws) -> u32 {
        let mut total = 0;
        let mut i = 0;
        while i < PayParts::MOST {
            let Some(part) = &self.parts[i] else { break };
            if Draws::same(part.rule.does.draws, Some(draws)) && !part.x {
                total += part.n;
            }
            i += 1;
        }
        total
    }

    /// Whether one of them draws X on `draws` (`Does::draws`, `PayPart::x`): "Pay X life".
    pub const fn draws_x(&self, draws: Draws) -> bool {
        let mut i = 0;
        while i < PayParts::MOST {
            let Some(part) = &self.parts[i] else { break };
            if Draws::same(part.rule.does.draws, Some(draws)) && part.x {
                return true;
            }
            i += 1;
        }
        false
    }

    /// Those of them that take objects of a zone among `from`, chosen, all of them or at random, not what they are given: "Discard a
    /// card", "Exile a card from your graveyard".
    pub fn taking_from(&self, from: Zones) -> impl Iterator<Item = PayPart> + '_ {
        self.iter().filter(move |p| !p.rule.does.what.given() && p.rule.does.from.meets(from))
    }

    /// How many cards they discard, chosen or at random: "Discard two cards", "Discard a card at random" (CR 701.9). Not the
    /// whole hand (`discards_hand`), nor the source ("Discard this card"). "Discard a card with mana value X" discards one
    /// (`PayPart::cards`).
    pub fn discards(&self) -> u32 {
        self.iter().filter(|p| p.rule.does.discards() && matches!(p.rule.does.what, What::Chosen | What::Random)).map(|p| p.cards()).sum()
    }

    /// How many objects they take from `from` into `to`, not what they are given (`Does::moves`): the cards exiled from a
    /// graveyard ("Exile three cards from your graveyard", escape's), or from a hand (a pitch spell's).
    pub fn moving(&self, from: Zones, to: Zones) -> u32 {
        self.iter().filter(|p| p.rule.does.moves(from, to)).map(|p| p.n).sum()
    }

    /// How many cards they exile from a graveyard (`moving`): escape's, "Exile three cards from your graveyard".
    pub fn exiled_from_graveyard(&self) -> u32 {
        self.moving(Zones::GRAVEYARD, Zones::EXILE)
    }

    /// How many cards they exile from a hand (`moving`): a pitch spell's, evoke's.
    pub fn exiled_from_hand(&self) -> u32 {
        self.moving(Zones::HAND, Zones::EXILE)
    }

    /// How many cards they discard that their payer chooses: "Discard two cards", not "Discard a card at random".
    pub fn chosen_discards(&self) -> u32 {
        self.iter().filter(|p| p.rule.does.discards() && p.rule.does.what == What::Chosen).map(|p| p.cards()).sum()
    }

    /// Whether one of them discards the hand: "Discard your hand" (CR 701.9).
    pub const fn discards_hand(&self) -> bool {
        let mut i = 0;
        while i < PayParts::MOST {
            if let Some(part) = &self.parts[i] && part.rule.does.discards() && part.rule.does.what as u8 == What::All as u8 {
                return true;
            }
            i += 1;
        }
        false
    }

    /// Whether one of them takes cards of a hand, the source's own card apart: a discard, chosen, at random or of the whole hand, or
    /// an exile from it.
    pub fn takes_from_hand(&self) -> bool {
        self.taking_from(Zones::HAND).next().is_some()
    }

    /// Whether every one of them is {T} (`is_at_most_source_tap`) or draws on life or energy (`Does::draws`): none asks a question,
    /// or reads which instance of its ability it is.
    pub const fn asks_nothing(&self) -> bool {
        if self.overflowed {
            return false;
        }
        let mut i = 0;
        while i < PayParts::MOST {
            let Some(part) = &self.parts[i] else { break };
            if !part.rule.does.taps_source() && part.rule.does.draws.is_none() {
                return false;
            }
            i += 1;
        }
        true
    }

    /// Those of them that take something off the total cost (`PayRule::less`), each with its place among them: chosen before the
    /// total is determined (CR 601.2b, 601.2f).
    pub fn lessening(&self) -> impl Iterator<Item = (usize, PayPart)> + '_ {
        self.iter().enumerate().filter(|(_, p)| p.rule.less.is_some())
    }

    /// Whether one of them takes something off the total cost (`lessening`).
    pub const fn lessens(&self) -> bool {
        let mut i = 0;
        while i < PayParts::MOST {
            if let Some(part) = &self.parts[i] && part.rule.less.is_some() {
                return true;
            }
            i += 1;
        }
        false
    }

    /// The generic mana of those of them whose number is generic mana of the cost (`ForMana::own`: a waterbend cost's), X apart,
    /// and how many of them have X as their number: what the total asks for them besides the cost's mana (`Cost::bends`).
    pub const fn own_mana(&self) -> (u32, u8) {
        let (mut generic, mut x) = (0, 0u8);
        let mut i = 0;
        while i < PayParts::MOST {
            let Some(part) = &self.parts[i] else { break };
            if let Some(f) = part.rule.for_mana && f.own {
                if part.x { x += 1 } else { generic += part.n }
            }
            i += 1;
        }
        (generic, x)
    }

    /// The parts without those paid with the mana (`PayRule::for_mana`): those paid as steps of their own.
    pub fn without_for_mana(&self) -> PayParts {
        self.retain(|p| p.rule.for_mana.is_none())
    }

    /// The parts without those that take permanents chosen from the battlefield (`chosen_permanents`).
    pub fn without_chosen_permanents(&self) -> PayParts {
        self.retain(|p| !p.rule.does.chooses_permanents())
    }
}

impl<'a> Payment<'a> {
    /// The payment of a part with its number `n`, where the others took `taken`, in order.
    pub fn new(asker: Asker, linked: Option<Linked>, n: u32, taken: &'a [ObjectId]) -> Payment<'a> {
        debug_assert!(taken.is_sorted(), "what the other parts took is looked up in order");
        Payment {
            asker, linked, n, taken, giver: None, with: &[], kind: None, filter: None, together: None, except: None, tapping: &[], called: "",
            announced: None,
        }
    }

    /// The payment of `part`, its number, its kind of counters and what it says of the objects it takes, where the others took
    /// `taken`, in order.
    pub fn of(asker: Asker, linked: Option<Linked>, part: &PayPart, taken: &'a [ObjectId]) -> Payment<'a> {
        Payment {
            kind: part.kind, filter: part.filter, together: part.together, except: part.except, called: part.called,
            ..Payment::new(asker, linked, part.n, taken)
        }
    }

    /// The payment, the other parts tapping `tapping` (`Payment::tapping`).
    pub fn tapping(self, tapping: &'a [ObjectId]) -> Payment<'a> {
        Payment { tapping, ..self }
    }

    /// What the other parts of the payment tap (CR 118.3): the source where a part taps it, and what a part that taps chosen
    /// objects took.
    pub fn tapped_by_others(&self) -> &'a [ObjectId] {
        self.tapping
    }

    /// Whether `id` is what the part says the objects it takes must be: its filter (`PayPart::filter`), asked as the spell or
    /// ability whose cost it is, and not the object it says can't pay it (`PayPart::except`).
    pub fn passes(&self, q: &dyn Query, id: ObjectId) -> bool {
        self.except != Some(id) && self.filter.is_none_or(|f| f(q, &self.asker, id))
    }

    /// The rule a choice of `n` of the objects it may take must meet: exactly `n`, together as the part says (`PayPart::together`).
    pub fn exactly(&self, n: u32) -> Selection {
        let rule = Selection::new(Count::Exactly(n));
        match self.together {
            Some(together) => rule.with(*together),
            None => rule,
        }
    }

    /// What permanents a part exiles for the spell or ability whose cost it is are linked to: the object whose ability it is (CR
    /// 607.2a), or, for a permanent spell's cost, the spell, and so the permanent it becomes (CR 607.2q); an instant's or a
    /// sorcery's are linked to nothing, a spell being no ability.
    pub fn exile_link(&self, q: &dyn Query) -> Option<Linked> {
        match self.linked {
            Some(by) => Some(by),
            None if self.asker.is_spell() && {
                let chars = q.chars(self.asker.source);
                !chars.is(crate::CardType::Instant) && !chars.is(crate::CardType::Sorcery)
            } => Some(q.text_linked(self.asker.source)),
            None => None,
        }
    }

    /// The kind of counters the part puts or removes, where it says one: "Remove a charge counter" (`PayPart::kind`).
    pub fn kind(&self) -> Option<CounterKind> {
        self.kind
    }

    /// The payment, the ability whose cost it is given by `giver` (`Payment::giver`).
    pub fn given_by(self, giver: Option<ObjectId>) -> Payment<'a> {
        Payment { giver, ..self }
    }

    /// The payment, its payer having announced `announced` for it (`PayRule::announces`).
    pub fn announcing(self, announced: Option<Subtype>) -> Payment<'a> {
        Payment { announced, ..self }
    }

    /// What its payer announced for it (`PayRule::announces`): the creature type its objects share. `None` until they have, and
    /// for a part that announces nothing: as the offer judges it, any type it may be announced with.
    pub fn announced(&self) -> Option<Subtype> {
        self.announced
    }

    /// What the objects it takes are called, as the card names them (`PayPart::called`): "Dragon".
    pub fn called(&self) -> &'static str {
        self.called
    }

    /// The payment, its source being `with` besides (`Payment::source_with`).
    pub fn with_source(self, with: &'a [ObjectId]) -> Payment<'a> {
        Payment { with, ..self }
    }

    /// The permanent that gave the ability whose cost it is, where one did (CR 201.5a).
    pub fn giver(&self) -> Option<ObjectId> {
        self.giver
    }

    /// The other objects its source is (CR 731.3c), which a part that takes the source takes with it.
    pub fn source_with(&self) -> &'a [ObjectId] {
        self.with
    }

    /// The player who pays.
    pub fn payer(&self) -> PlayerId {
        self.asker.controller
    }

    /// The permanents the payer controls, but those another part took.
    pub fn permanents(&self, q: &dyn Query) -> Vec<ObjectId> {
        self.others(q.permanents_of(self.payer()))
    }

    /// The cards of the payer's hand, but the source, those another part took, and those already on their way with a permanent
    /// whose entering asks for the payment (CR 614.13a: Mox Diamond's land card can't be the one it enters with).
    pub fn hand(&self, q: &dyn Query) -> Vec<ObjectId> {
        let source = self.asker.source;
        let moving = q.state().moving_together.borrow();
        self.others(q.state().zone(Zone::hand(self.payer())).iter().copied().filter(|&c| c != source && !moving.contains(&c)).collect())
    }

    /// Whether the part says what the objects it takes must be (`PayPart::filter`): a discard that names a characteristic of the
    /// cards, which can't be put into a hidden zone unrevealed (CR 701.9c).
    pub fn filtered(&self) -> bool {
        self.filter.is_some()
    }

    /// The cards of the payer's graveyard, but the source and those another part took.
    pub fn graveyard(&self, q: &dyn Query) -> Vec<ObjectId> {
        let source = self.asker.source;
        self.others(q.state().zone(Zone::graveyard(self.payer())).iter().copied().filter(|&c| c != source).collect())
    }

    /// Those of `from` that no other part took (CR 118.3): what a part that takes from elsewhere than `permanents` and `graveyard`
    /// starts from.
    pub fn others(&self, mut from: Vec<ObjectId>) -> Vec<ObjectId> {
        if !self.taken.is_empty() {
            from.retain(|id| self.taken.binary_search(id).is_err());
        }
        from
    }

    /// Taps `objects` together: `None` where one is tapped already, or stays untapped (CR 601.2h, 118.3).
    pub fn tap(&self, g: &mut dyn Game, objects: &[ObjectId]) -> Option<Vec<ObjectId>> {
        if objects.iter().any(|&id| g.obj(id).tapped) {
            return None;
        }
        g.tap_together_by(self.payer(), objects);
        objects.iter().all(|&id| g.obj(id).tapped).then(|| objects.to_vec())
    }

    /// Exiles `objects` together, with the object whose ability's cost it is (CR 607.2a): the cards in exile.
    pub fn exile(&self, g: &mut dyn Game, objects: &[ObjectId]) -> Vec<ObjectId> {
        match self.linked {
            Some(by) => g.exile_with(objects, by, false),
            None => g.exile_all(objects),
        }
    }
}
