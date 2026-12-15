//! What a cost is made of beside its mana (docs/payment-design.md): parts, each a rule of plain functions (`PayRule`) with the
//! one number it takes (`PayPart`). The core runs the parts and knows none of them by name. What one takes (`PayRule::takes`)
//! is one function, asked by the offer, by the question, by the check of the answer and by the payment itself, and
//! `PayRule::pay` pays it. A part several cards print is in `cantrip_mechanics`; a card with a payment of its own writes the
//! rule in its file, and gives it as a cost with `part`.
//!
//! The order the parts are paid in, taking a payment back, the receipts and when hidden cards are shown are the core's (CR
//! 601.2h, 734.1; `cantrip_rules`' `pay::executor`), which reads all it has to know from `PayRule::does`.

use crate::select::{Count, Selection};
use crate::{Asker, Event, Game, Query, Suspend};
use cantrip_state::{CounterKind, Goal, Linked, ObjectId, PlayerId, Zone};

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

/// What a part takes: objects chosen for it, or the one it is given, which nothing is asked for (CR 601.2h): the object whose
/// cost it is ("{T}", "Sacrifice this artifact"), or the permanent that gave it the ability ("Sacrifice Deconstruction Hammer",
/// CR 201.5a: `Payment::giver`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Chosen,
    Source,
    Giver,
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
}

impl Does {
    pub const NOTHING: Does = Does::new(Act::Nothing, Zones::NONE, Zones::NONE);

    pub const fn new(act: Act, from: Zones, to: Zones) -> Does {
        Does { act, from, to, last: false, what: What::Chosen, loyalty: false }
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
}

/// What a part may take, and the rule a choice of it must meet: the same rule a search or a target slot has.
pub struct Take {
    pub from: Vec<ObjectId>,
    pub rule: Selection,
}

impl Take {
    /// No objects.
    pub const fn nothing() -> Take {
        Take { from: Vec::new(), rule: Selection::new(Count::Exactly(0)) }
    }

    /// The one object a part is given (`What`), where it is there to take: nothing is asked for it, and with none the part
    /// can't be paid.
    pub fn given(object: Option<ObjectId>) -> Take {
        Take { from: object.into_iter().collect(), rule: Selection::new(Count::Exactly(1)) }
    }

    /// "Any number of" them "with total [of] `least` or more": each worth `worth` towards it, one worth less than nothing taking
    /// from it (CR 107.1b).
    pub fn adding_up(from: Vec<ObjectId>, of: &'static str, least: u32, worth: impl FnMut(ObjectId) -> i32) -> Take {
        let worth = from.iter().copied().map(worth).collect();
        Take { from, rule: Selection { goal: Some(Goal { least, of, worth }), ..Selection::new(Count::AnyNumber) } }
    }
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
    };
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
}

impl PartialEq for PayPart {
    fn eq(&self, other: &PayPart) -> bool {
        std::ptr::eq(self.rule, other.rule) && self.n == other.n && self.x == other.x && self.kind == other.kind
    }
}

/// The parts of one cost, in the order printed.
#[derive(Clone, Copy, PartialEq)]
pub struct PayParts {
    parts: [Option<PayPart>; PayParts::MOST],
    /// One of them taps the source ({T}, `Does::taps_source`): kept as the parts are joined, so that what asks it as often as the
    /// mana abilities are looked through (`Cost::taps_self`) reads a bit rather than the parts.
    taps_source: bool,
}

impl PayParts {
    /// The most one printed cost can have (`Cost::and` of a card's own pieces fails to compile past it). The most an
    /// implemented card's cost has, counting every piece that isn't mana as the part it is or will be, is three ({T},
    /// "Pay 1 life", "Sacrifice this land": the fetch lands; Blood tokens' "{T}, Discard a card, Sacrifice this token"), so
    /// four hold every printed cost with room for one more. What the core joins as it plays (a kicker on an additional
    /// cost) asks `try_and`, and a join past it is left to the payment, which pays each cost's parts as they are.
    pub const MOST: usize = 4;
    pub const NONE: PayParts = PayParts { parts: [None; PayParts::MOST], taps_source: false };

    pub const fn one(rule: &'static PayRule, n: u32) -> PayParts {
        PayParts::first(PayPart { rule, n, x: false, kind: None })
    }

    /// The part with the X chosen as its number.
    pub const fn one_x(rule: &'static PayRule) -> PayParts {
        PayParts::first(PayPart { rule, n: 0, x: true, kind: None })
    }

    /// The part with its number `n`, of counters of `kind` (`PayPart::kind`).
    pub const fn one_of(rule: &'static PayRule, n: u32, kind: CounterKind) -> PayParts {
        PayParts::first(PayPart { rule, n, x: false, kind: Some(kind) })
    }

    /// The part of counters of `kind`, with the X chosen as its number.
    pub const fn one_x_of(rule: &'static PayRule, kind: CounterKind) -> PayParts {
        PayParts::first(PayPart { rule, n: 0, x: true, kind: Some(kind) })
    }

    const fn first(part: PayPart) -> PayParts {
        let mut parts = PayParts::NONE;
        parts.taps_source = part.rule.does.taps_source();
        parts.parts[0] = Some(part);
        parts
    }

    pub const fn is_empty(&self) -> bool {
        self.parts[0].is_none()
    }

    /// Whether one of them taps the source: the {T} symbol (CR 107.5).
    pub const fn taps_source(&self) -> bool {
        self.taps_source
    }

    /// Whether they are none, or the one that taps the source and no other: what a cost of {T} alone has (`Cost::is_tap_only`).
    /// {T} asks nothing - nothing is chosen for it, it reads no instance of its ability - so what asks whether a cost has parts
    /// that ask leaves it out.
    pub const fn is_at_most_source_tap(&self) -> bool {
        self.parts[1].is_none() && (self.parts[0].is_none() || self.taps_source)
    }

    /// Both, in order. A part that takes what it is given (`What`) that is among them already is that part once: "{T}" and "{T}"
    /// are one tap, "sacrifice this" twice one sacrifice; not one that puts or removes counters, which are so many more. A
    /// printed cost with more than `MOST` doesn't compile; what the core adds together as it plays asks `try_and`, which never
    /// fails at a cost a card prints.
    pub const fn and(self, other: PayParts) -> PayParts {
        match self.try_and(other) {
            Some(parts) => parts,
            None => panic!("a cost holds at most PayParts::MOST parts"),
        }
    }

    /// `and`, or `None` where they come to more than `MOST` parts.
    pub const fn try_and(mut self, other: PayParts) -> Option<PayParts> {
        let mut at = 0;
        while at < PayParts::MOST && self.parts[at].is_some() {
            at += 1;
        }
        let mut i = 0;
        while i < PayParts::MOST {
            let Some(part) = other.parts[i] else { break };
            if !self.has_given(&part) {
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
        if does.what as u8 == What::Chosen as u8 || matches!(does.act, Act::PutCounters | Act::RemoveCounters) {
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

    pub fn iter(&self) -> impl Iterator<Item = PayPart> + '_ {
        self.parts.iter().map_while(|part| *part)
    }

    /// Those of them `keep` keeps, in order.
    pub fn retain(&self, mut keep: impl FnMut(&PayPart) -> bool) -> PayParts {
        let mut kept = PayParts::NONE;
        for part in self.iter().filter(|p| keep(p)) {
            kept = kept.and(PayParts::first(part));
        }
        kept
    }

    /// The parts with X put in.
    pub fn at_x(mut self, x: u32) -> PayParts {
        for part in self.parts.iter_mut().flatten().filter(|p| p.x) {
            (part.n, part.x) = (x, false);
        }
        self
    }

    pub fn has_x(&self) -> bool {
        self.iter().any(|p| p.x)
    }

    /// Whether one of them does `act` to what it is given as `what`, putting it into `to` (`Does::is`): "Sacrifice
    /// [the card that gives this ability]" is `(What::Giver, Act::Remove, Zones::GRAVEYARD)`.
    pub const fn any(&self, what: What, act: Act, to: Zones) -> bool {
        self.find(what, act, to).is_some()
    }

    /// The first of them that does `act` to what it is given as `what`, putting it into `to` (`Does::is`), but a loyalty cost
    /// (`loyalty`): "Remove a charge counter from this artifact", not "−2".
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
}

impl<'a> Payment<'a> {
    /// The payment of a part with its number `n`, where the others took `taken`, in order.
    pub fn new(asker: Asker, linked: Option<Linked>, n: u32, taken: &'a [ObjectId]) -> Payment<'a> {
        debug_assert!(taken.is_sorted(), "what the other parts took is looked up in order");
        Payment { asker, linked, n, taken, giver: None, with: &[], kind: None }
    }

    /// The payment of `part`, its number and its kind of counters, where the others took `taken`, in order.
    pub fn of(asker: Asker, linked: Option<Linked>, part: &PayPart, taken: &'a [ObjectId]) -> Payment<'a> {
        Payment { kind: part.kind, ..Payment::new(asker, linked, part.n, taken) }
    }

    /// The kind of counters the part puts or removes, where it says one: "Remove a charge counter" (`PayPart::kind`).
    pub fn kind(&self) -> Option<CounterKind> {
        self.kind
    }

    /// The payment, the ability whose cost it is given by `giver` (`Payment::giver`).
    pub fn given_by(self, giver: Option<ObjectId>) -> Payment<'a> {
        Payment { giver, ..self }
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
