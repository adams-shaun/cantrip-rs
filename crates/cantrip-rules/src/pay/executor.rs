//! Paying a total cost's parts in the order the payer chooses (CR 601.2h): whether the order matters, and what waits for the commit
//! because it would show a hidden card.

use cantrip_api::*;
use cantrip_api::pay::{self, PayPart, Payment};

use crate::{counters, Cx, ops, R, static_rules, Stop};
use crate::activate::reveal_if_hidden;
use crate::cast::announce::{announce_life_for, announce_symbol_life, announce_twobrids_for};
use crate::layers::{self, live, summoning_sick};
use crate::pay::bans::{self, may_sacrifice_for};
use crate::pay::mana::{commit_mana_helpers, Helpers, pay_mana_used, Paying};
use crate::pay::offer::parts_can_be_matched;
use crate::pay::parts::{
    add_revealed_to_item, ask_cards, atomic_costs, behold_candidates, behold_types, blight_candidates, blight_count,
    can_pay_life_for, choose_behold_apart, choose_blight, choose_candidates, choose_counters_among_by,
    choose_discards_apart, choose_exiles_by, choose_hand_exiles, choose_materials, choose_object,
    choose_permanents_apart, choose_variable_by, confirm_hand_exiles, counter_pools, Discarding, discards_payable,
    graveyard_exiles, hand_exiles_for_less, life_paid, life_restricted, mana_values, material_candidates, measured_label,
    measured_reaches, most_in_one_graveyard, part_count, pay_behold, pay_blight, pay_counters_among, pay_discards,
    pay_exiles, pay_materials, pay_permanents, pays_permanents, power_at_least, secret_type_of, tap_x_candidates, types_among, variable_candidates,
};
use crate::pay::window::{mana_activation_window, sacrificed_names};

/// What a payment is of: one spell, activation, special action, payment as something resolves, or combat declaration. Its receipts
/// belong to that (`record`), and its parts are asked as that (`asker`).
#[derive(Clone, Copy)]
pub(crate) enum PaymentScope {
    Spell,
    Resolution { payment: u32, asker: Asker },
    Combat { payment: u32, payer: PlayerId, attacker: ObjectId, by: Option<Linked> },
    Ability { serial: u32, linked: Linked, paid: Option<CostFor>, asker: Asker, granter: Option<ObjectId>, cycling: bool },
    ManaAbility { linked: Linked, asker: Asker, granter: Option<ObjectId>, colors: Option<(usize, Option<Color>, bool)> },
    /// A special action from an ability of `asker`'s source (CR 116.2): no ability is activated, so nothing on the stack and no
    /// receipts, which nothing can ask for.
    SpecialAction { asker: Asker },
}

impl PaymentScope {
    fn paid_for(self) -> Option<CostFor> {
        match self {
            Self::Spell => Some(CostFor::Spell),
            Self::Resolution { .. } | Self::Combat { .. } | Self::SpecialAction { .. } => None,
            Self::Ability { paid, .. } => paid,
            Self::ManaAbility { .. } => Some(CostFor::ManaAbility),
        }
    }
    fn linked(self) -> Option<Linked> {
        match self {
            Self::Spell | Self::Resolution { .. } | Self::Combat { .. } | Self::SpecialAction { .. } => None,
            Self::Ability { linked, .. } | Self::ManaAbility { linked, .. } => Some(linked),
        }
    }
    fn by(self) -> Option<Linked> {
        match self {
            Self::Spell => None,
            Self::Ability { asker, .. } | Self::ManaAbility { asker, .. } | Self::Resolution { asker, .. } | Self::SpecialAction { asker } => asker.by,
            Self::Combat { by, .. } => by,
        }
    }
    /// Where the spell `source` or the activated ability being paid for is on the stack.
    fn item(self, cx: &Cx, source: ObjectId) -> Option<usize> {
        cx.s().stack.iter().rposition(|item| match self {
            Self::Spell => item.kind == StackKind::Spell && item.object == source,
            Self::Ability { serial, .. } => item.kind == StackKind::Activated && item.serial == serial,
            _ => false,
        })
    }
    /// What a part of a cost of `source`'s paid by `player` is asked as: the spell or the ability it is the cost of. A cost to
    /// attack is a static ability's, which has no place in an ability list to name it by yet (`docs/payment-design.md`, stage 7).
    fn asker(self, source: ObjectId, player: PlayerId) -> Asker {
        match self {
            Self::Spell => Asker::spell(source, player),
            Self::Ability { asker, .. } | Self::ManaAbility { asker, .. } | Self::Resolution { asker, .. } | Self::SpecialAction { asker } => asker,
            Self::Combat { by, .. } => Asker { by, ..Asker::new(source, player) },
        }
    }
    /// The payment of `part` of a cost of `source`'s by `player`, those in `taken`, in order, being another's.
    fn paying<'t>(self, source: ObjectId, player: PlayerId, part: &PayPart, taken: &'t [ObjectId]) -> Payment<'t> {
        Payment::new(self.asker(source, player), self.linked(), part.n, taken)
    }
    pub(super) fn record(self, cx: &mut Cx, source: ObjectId, object: ObjectId, origin: CostOrigin, component: usize, part: CostPart) {
        match self {
            Self::SpecialAction { .. } => {}
            Self::ManaAbility { .. } => {
                if let Some(interval) = &mut cx.g.mana_interval { interval.cost_objects.push((component, part, object)); }
            }
            Self::Spell | Self::Resolution { .. } | Self::Combat { .. } | Self::Ability { .. } => {
                let receipt = cx.st().cost_receipt_push(cantrip_state::CostReceiptDetails { origin: matches!(self, Self::Spell).then_some(origin), component, part });
                match self {
                    Self::Spell => cx.record(Event::CostObjectPaid { spell: source, object, receipt }),
                    Self::Resolution { payment, asker } => cx.record(Event::ResolutionCostObjectPaid { payment, source, payer: asker.controller, object, receipt }),
                    Self::Ability { serial, .. } => cx.record(Event::AbilityCostObjectPaid { serial, object, receipt }),
                    Self::Combat { payment, payer, attacker, .. } => cx.record(Event::CombatCostObjectPaid { payment, source, attacker, payer, object, receipt }),
                    _ => unreachable!(),
                }
            }
        }
    }
}

/// Which part of the total cost a step of its payment comes from, as the question of the order they are paid in names it
/// (`source_label`): worded only when that question is asked.
#[derive(Clone, Copy)]
enum SourceText {
    /// The cost of the spell or ability itself.
    Own,
    /// A cost added to it (CR 601.2f), by where it comes from.
    Extra(CostOrigin),
    /// An optional cost an ability of `giver` gives it (CR 702.153b).
    Granted(AbilityRef, ObjectId),
    /// The life of Phyrexian mana symbols (CR 107.4f).
    ManaCost,
    /// The life an X is paid in.
    XLife,
    /// The static source and the attack for which this separate fixed cost is due.
    Combat { source: ObjectId, attacker: ObjectId, by: Option<Linked> },
}

/// The permanents the steps of `remaining` other than the one at `except` chose before the payment began (an enlist
/// ability's creature to tap), which no step choosing at payment may take.
fn reserved_by_others(remaining: &[SpellPayment<'_>], except: usize) -> Vec<ObjectId> {
    remaining.iter().enumerate().filter(|&(j, _)| j != except)
        .flat_map(|(_, step)| match step { SpellPayment::Permanent { objects, .. } => objects.iter().copied(), _ => [].iter().copied() })
        .collect()
}

/// A currently selected fixed cost operation. Grouped permanents stay one operation.
enum SpellPayment<'a> {
    Permanent { origin: CostOrigin, component: usize, cost: &'a Cost, objects: &'a [ObjectId], source_text: SourceText, combat_attackers: Option<&'a [ObjectId]> },
    Life { amount: u32, source_text: SourceText },
    Energy { amount: u32, source_text: SourceText },
    CountersAmong { origin: CostOrigin, component: usize, cost: &'a Cost, source_text: SourceText },
    Blight { origin: CostOrigin, component: usize, cost: &'a Cost, count: u32, source_text: SourceText },
    ZoneExile { origin: CostOrigin, component: usize, cost: Cost, part: CostPart, source_text: SourceText },
    /// The cards of the hand announced to pay less (`Cost::exile_from_hand_for_less`).
    HandForLess { origin: CostOrigin, cost: ExileFromHandForLess, announced: HandAnnounced<'a>, source_text: SourceText },
    Discard { origin: CostOrigin, component: usize, cost: Cost, part: CostPart, source_text: SourceText },
    Variable { origin: CostOrigin, component: usize, cost: &'a Cost, amount: u32, source_text: SourceText },
    Behold { origin: CostOrigin, component: usize, cost: &'a Cost, source_text: SourceText },
    ChooseObject { origin: CostOrigin, component: usize, declaration: usize, cost: &'a Cost, source_text: SourceText },
    /// A part that is a rule of its own (`cantrip_api::pay`), the `place`th of its component.
    Part { origin: CostOrigin, component: usize, place: usize, part: PayPart, source_text: SourceText },
    SourceCounters { origin: CostOrigin, component: usize, action: SourceCounters, source_text: SourceText },
    Craft { origin: CostOrigin, component: usize, cost: &'a Cost, source_text: SourceText },
    ExertSelf { origin: CostOrigin, component: usize, source_text: SourceText },
    UnattachSelf { origin: CostOrigin, component: usize, source_text: SourceText },
    RevealSecret { source_text: SourceText },
    TapSelf { origin: CostOrigin, component: usize, source_text: SourceText },
    TapGranter { origin: CostOrigin, component: usize, object: ObjectId, source_text: SourceText },
    SacrificeSelf { origin: CostOrigin, component: usize, object: ObjectId, part: CostPart, source_text: SourceText },
    MoveSelf { origin: CostOrigin, component: usize, action: MoveSelf, source_text: SourceText },
    /// The mana, once the mana abilities' window has closed (CR 601.2g-h): `by_life` where some of its symbols are paid with
    /// life as a static ability lets the payer (`SymbolLifePaid`), whose source must still be there as it is paid.
    Mana { by_life: bool },
    Reducer(ObjectId),
}

#[derive(Clone, Copy)]
pub(crate) enum MoveSelf { Return, Exile, ExileGranter(ObjectId), Discard, Library(LibraryPlace) }

#[derive(Clone, Copy)]
enum SourceCounters { Remove(CounterKind, u8), Put(CounterKind, u32), RemoveVariable(CounterKind, u32), Loyalty(i32), RemoveAny }

impl SpellPayment<'_> {
    /// A step done to the source itself that leaves it where it is (`footprint`): paid before the other steps when their
    /// order cannot matter.
    fn self_first(&self) -> bool {
        matches!(self, Self::SourceCounters { .. } | Self::ExertSelf { .. } | Self::UnattachSelf { .. } | Self::TapSelf { .. } | Self::RevealSecret { .. })
    }

    fn has_random_element(&self) -> bool {
        matches!(self, Self::MoveSelf { action: MoveSelf::Library(LibraryPlace::BottomInRandomOrder | LibraryPlace::ShuffledIn), .. })
            || matches!(self, Self::Discard { cost, .. } if cost.discard_at_random > 0)
            || matches!(self, Self::Part { part, .. } if part.rule.does.last)
    }
}

impl SpellPayment<'_> {
    fn context(&self, source: ObjectId, scope: PaymentScope) -> (ObjectId, PaymentScope) {
        match (self.source_text(), scope) {
            (SourceText::Combat { source, attacker, by }, PaymentScope::Combat { payment, payer, .. }) =>
                (source, PaymentScope::Combat { payment, payer, attacker, by }),
            _ => (source, scope),
        }
    }
    /// What it is asked as: the spell or ability `source` paid for, as `scope` says, or the permanent whose static ability applied
    /// it, where it is such an additional cost (CR 118.8, `CardDef::cost_additions`) - the words of that permanent's text name
    /// what pays it (CR 612).
    fn asker(&self, source: ObjectId, scope: PaymentScope, player: PlayerId) -> Asker {
        match self {
            Self::Permanent { origin: CostOrigin::Imposed(by), .. } => Asker::new(*by, player),
            _ => scope.asker(source, player),
        }
    }

    /// Until the guard drops, what is asked of it reads its own text: the permanent's whose static ability applied it, where
    /// it is such an additional cost (`asker`), and nothing changes for any other part.
    fn text<'c>(&self, cx: &'c Cx) -> Option<OthersText<'c>> {
        matches!(self, Self::Permanent { origin: CostOrigin::Imposed(_), .. }).then(|| cx.others_text())
    }

    /// Which part of the total cost it comes from, for its label (`source_label`).
    fn source_text(&self) -> SourceText {
        match self {
            Self::Permanent { source_text, .. } | Self::Life { source_text, .. } | Self::Energy { source_text, .. }
            | Self::CountersAmong { source_text, .. } | Self::Blight { source_text, .. } | Self::ZoneExile { source_text, .. }
            | Self::HandForLess { source_text, .. }
            | Self::Discard { source_text, .. } | Self::Variable { source_text, .. } | Self::Behold { source_text, .. }
            | Self::ChooseObject { source_text, .. } | Self::Part { source_text, .. } | Self::SourceCounters { source_text, .. }
            | Self::Craft { source_text, .. } | Self::ExertSelf { source_text, .. } | Self::UnattachSelf { source_text, .. } | Self::RevealSecret { source_text }
            | Self::TapSelf { source_text, .. } | Self::TapGranter { source_text, .. } | Self::SacrificeSelf { source_text, .. } | Self::MoveSelf { source_text, .. } => *source_text,
            Self::Mana { .. } | Self::Reducer(_) => SourceText::Own,
        }
    }
}

/// The words for where a step of a payment comes from (`SourceText`), as the question of their order shows them.
fn source_label(cx: &Cx, scope: PaymentScope, permission: Option<Grant>, name: &str, text: SourceText) -> String {
    match text {
        SourceText::Own => match scope {
            PaymentScope::Spell => format!("casting cost of {name}"),
            PaymentScope::Resolution { .. } => format!("resolution cost of {name}"),
            PaymentScope::Combat { .. } => format!("cost to attack — {name}"),
            PaymentScope::Ability { .. } | PaymentScope::ManaAbility { .. } => format!("activation cost of {name}"),
            PaymentScope::SpecialAction { .. } => format!("cost of {name}"),
        },
        SourceText::Extra(origin) => match origin {
            CostOrigin::PrintedAdditional | CostOrigin::AdditionalChoice(_) | CostOrigin::Targets => format!("additional cost of {name}"),
            CostOrigin::PermissionAdditional => permission.map_or_else(|| format!("additional cost to cast {name}"), |grant| format!("additional cost from {}", cx.chars(grant.object).name)),
            CostOrigin::Optional => format!("optional cost of {name}"),
            CostOrigin::Kicker(_) => format!("kicker cost of {name}"),
            CostOrigin::Modal(_) => format!("escalate cost of {name}"),
            CostOrigin::Imposed(by) => format!("additional cost from {}", cx.chars(by).name),
            _ => format!("cost of {name}"),
        },
        SourceText::Granted(ability, giver) => format!("{}: {}", cx.chars(giver).name, cx.cards().ability(ability).text()),
        SourceText::ManaCost => format!("mana cost of {name}"),
        SourceText::XLife => match scope {
            PaymentScope::Ability { .. } | PaymentScope::ManaAbility { .. } => format!("activation cost of {name}"),
            _ => format!("additional cost of {name}"),
        },
        SourceText::Combat { source, attacker, .. } => format!("{} attacking — {}", cx.chars(attacker).name, cx.chars(source).name),
    }
}

fn append_fixed_payments<'a>(out: &mut Vec<SpellPayment<'a>>, origin: CostOrigin, cost: &'a Cost, chosen: &'a [ObjectId], source_text: SourceText, x: u32, sacrificed_any_number: u32, scope: PaymentScope, source: ObjectId, crafting: bool, component_offset: usize) {
    let mut parts = Vec::new();
    atomic_costs(cost, &mut parts);
    let mut at = 0;
    let mut component_life = 0u32;
    let mut component_energy = 0u32;
    for (component, part) in parts.into_iter().enumerate() {
        let component = component + component_offset;
        let n = part.permanents.map_or(0, |p| p.count as usize);
        let objects = if chosen.is_empty() { &[] } else { &chosen[at..at + n] };
        at += n;
        if n > 0 { out.push(SpellPayment::Permanent { origin, component, cost: part, objects, source_text: source_text, combat_attackers: None }); }
        if part.life > 0 {
            component_life += part.life;
            out.push(SpellPayment::Life { amount: part.life, source_text: source_text });
        }
        if part.energy > 0 {
            component_energy += part.energy;
            out.push(SpellPayment::Energy { amount: part.energy, source_text: source_text });
        }
        if part.remove_counters_among.is_some() {
            out.push(SpellPayment::CountersAmong { origin, component, cost: part, source_text: source_text });
        }
        let count = blight_count(part, x);
        // Blight X still requires a creature when X is zero (CR 701.68a-b).
        if count > 0 || matches!(part.variable, Some(VariableCost::BlightX)) {
            out.push(SpellPayment::Blight { origin, component, cost: part, count, source_text: source_text });
        }
        if part.exile_from_graveyard > 0 {
            let cost = Cost {
                exile_from_graveyard: part.exile_from_graveyard,
                exile_from_graveyard_of: part.exile_from_graveyard_of,
                exile_from_a_graveyard: part.exile_from_a_graveyard,
                ..Cost::NONE
            };
            out.push(SpellPayment::ZoneExile { origin, component, cost, part: CostPart::GraveyardExile, source_text: source_text });
        }
        if part.exile_from_hand.is_some_and(|(n, _)| n > 0) {
            let cost = Cost { exile_from_hand: part.exile_from_hand, ..Cost::NONE };
            out.push(SpellPayment::ZoneExile { origin, component, cost, part: CostPart::HandExile, source_text: source_text });
        }
        for (index, (n, filter)) in part.discard.parts().enumerate() {
            if n > 0 {
                let cost = Cost { discard: Discards::one(n, filter), ..Cost::NONE };
                out.push(SpellPayment::Discard { origin, component, cost, part: CostPart::Discard(index), source_text: source_text });
            }
        }
        if part.discard_at_random > 0 {
            let cost = Cost { discard_at_random: part.discard_at_random, ..Cost::NONE };
            out.push(SpellPayment::Discard { origin, component, cost, part: CostPart::Discard(part.discard.parts().count()), source_text });
        }
        if part.discard_hand {
            let cost = Cost { discard_hand: true, ..Cost::NONE };
            out.push(SpellPayment::Discard { origin, component, cost, part: CostPart::DiscardHand, source_text: source_text });
        }
        if part.choose.is_some() { out.push(SpellPayment::ChooseObject { origin, component, declaration: 0, cost: part, source_text: source_text }); }
        if part.behold.is_some_and(|(n, _, _)| n > 0) {
            out.push(SpellPayment::Behold { origin, component, cost: part, source_text: source_text });
        }
        for (place, part) in part.parts.at_x(x).iter().enumerate() {
            out.push(SpellPayment::Part { origin, component, place, part, source_text });
        }
        if !matches!(scope, PaymentScope::Spell) {
            let granter = match scope { PaymentScope::Ability { granter, .. } | PaymentScope::ManaAbility { granter, .. } => granter, _ => None };
            if let Some((kind, n)) = part.remove_counters { out.push(SpellPayment::SourceCounters { origin, component, action: SourceCounters::Remove(kind, n), source_text: source_text }); }
            if let Some((kind, n)) = part.put_counters { out.push(SpellPayment::SourceCounters { origin, component, action: SourceCounters::Put(kind, n), source_text: source_text }); }
            if let Some(VariableCost::RemoveAnyNumberOfCounters(kind)) = part.variable && x > 0 { out.push(SpellPayment::SourceCounters { origin, component, action: SourceCounters::RemoveVariable(kind, x), source_text: source_text }); }
            if let Some(loyalty) = part.loyalty {
                let change = if loyalty == LOYALTY_MINUS_X { -(x as i32) } else { i32::from(loyalty) };
                out.push(SpellPayment::SourceCounters { origin, component, action: SourceCounters::Loyalty(change), source_text: source_text });
            }
            if part.remove_any_counter { out.push(SpellPayment::SourceCounters { origin, component, action: SourceCounters::RemoveAny, source_text: source_text }); }
            if part.materials.is_some() { out.push(SpellPayment::Craft { origin, component, cost: part, source_text: source_text }); }
            if part.exert { out.push(SpellPayment::ExertSelf { origin, component, source_text: source_text }); }
            if part.unattach_self { out.push(SpellPayment::UnattachSelf { origin, component, source_text: source_text }); }
            if part.reveal_secret_type { out.push(SpellPayment::RevealSecret { source_text: source_text }); }
            if part.tap { out.push(SpellPayment::TapSelf { origin, component, source_text: source_text }); }
            if part.sacrifice_self { out.push(SpellPayment::SacrificeSelf { origin, component, object: source, part: CostPart::SelfPermanent, source_text: source_text }); }
            if part.sacrifice_granter {
                let object = granter.unwrap_or(ObjectId::NONE);
                out.push(SpellPayment::SacrificeSelf { origin, component, object, part: CostPart::Granter, source_text: source_text });
            }
            if part.exile_granter {
                let object = granter.unwrap_or(ObjectId::NONE);
                out.push(SpellPayment::MoveSelf { origin, component, action: MoveSelf::ExileGranter(object), source_text: source_text });
            }
            if part.tap_granter {
                let object = granter.unwrap_or(ObjectId::NONE);
                out.push(SpellPayment::TapGranter { origin, component, object, source_text: source_text });
            }
            if let Some(place) = part.put_self_into_library { out.push(SpellPayment::MoveSelf { origin, component, action: MoveSelf::Library(place), source_text: source_text }); }
            if part.return_self { out.push(SpellPayment::MoveSelf { origin, component, action: MoveSelf::Return, source_text: source_text }); }
            if part.exile_self && !crafting { out.push(SpellPayment::MoveSelf { origin, component, action: MoveSelf::Exile, source_text: source_text }); }
            if part.discard_self { out.push(SpellPayment::MoveSelf { origin, component, action: MoveSelf::Discard, source_text: source_text }); }
        }
        if let Some(variable) = part.variable {
            let amount = if matches!(variable, VariableCost::SacrificeAnyNumber { .. }) { sacrificed_any_number } else { x };
            let nonempty = match variable {
                VariableCost::SacrificeX(_) | VariableCost::SacrificeAnyNumber { .. } => amount > 0,
                VariableCost::TapX(_) => amount > 0,
                // Taking none for X = 0 is no payment where X is a count; a mana value or a total of X takes one at least.
                VariableCost::Measured(m) => m.measure != CostMeasure::Count || amount > 0,
                VariableCost::BlightX | VariableCost::RemoveAnyNumberOfCounters(_) => false,
                _ => true,
            };
            if nonempty { out.push(SpellPayment::Variable { origin, component, cost: part, amount, source_text: source_text }); }
        }
    }
    // A cost increase can add life to the aggregate after its static components were constructed.
    let added = cost.life - component_life.min(cost.life);
    if added > 0 { out.push(SpellPayment::Life { amount: added, source_text: source_text }); }
    let added_energy = cost.energy - component_energy.min(cost.energy);
    if added_energy > 0 { out.push(SpellPayment::Energy { amount: added_energy, source_text }); }
}

/// What one step of a cost's payment may act on (`order_matters`): the objects it may choose or acts on, what it does to
/// them, and the zones it chooses from and puts cards into.
#[derive(PartialEq)]
struct Footprint {
    objects: Vec<ObjectId>,
    reads: u8,
    writes: u8,
    act: Act,
}

/// What a step of a payment does to the objects it acts on, as far as another step's choice could depend on it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Act {
    /// Nothing another step's choice reads: life, energy, mana, or only choosing.
    Nothing,
    /// Taps them.
    Tap,
    /// Chooses among tapped ones ("return a tapped creature you control").
    TakesTapped,
    /// Puts counters on them or removes counters from them.
    Counters,
    /// Takes them from where they are: sacrifices, exiles, discards or returns them.
    Removes,
}

#[cfg(test)]
thread_local! {
    /// How many times two steps' footprints have been judged (`Footprint::meets`), for a test to count the work a payment does.
    pub(crate) static FOOTPRINT_MEETINGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

const FOOT_HAND: u8 = 1;
const FOOT_GRAVEYARD: u8 = 2;
const FOOT_BATTLEFIELD: u8 = 4;

impl Footprint {
    const NONE: Footprint = Footprint { objects: Vec::new(), reads: 0, writes: 0, act: Act::Nothing };

    fn of(objects: Vec<ObjectId>, reads: u8, writes: u8, act: Act) -> Footprint {
        Footprint { objects, reads, writes, act }
    }

    /// Whether paying one of the two steps before the other could change what the other may be paid with, or what it
    /// does (CR 601.2h): one puts cards into a zone the other chooses from (a creature sacrificed, then exiled from the
    /// graveyard); one changes the counters, or taps what the other would choose tapped, of an object both may act on;
    /// or one takes a permanent with static abilities away while the other still chooses (a lord sacrificed before the
    /// creature it pumps). Otherwise every order pays the same: a tap and a sacrifice of one object are paid tap first,
    /// and choices from fixed candidates are the same in any order.
    fn meets(&self, other: &Footprint, statics: &dyn Fn(ObjectId, &[ObjectId]) -> bool, own: &dyn Fn(ObjectId) -> bool) -> bool {
        #[cfg(test)]
        FOOTPRINT_MEETINGS.with(|n| n.set(n.get() + 1));
        let overlap = || self.objects.iter().any(|o| other.objects.contains(o));
        // Taking a permanent away, or tapping one, can change what another object is: a lord's bonus gone, or a
        // characteristic-defining ability or "as long as" ability of the other's that reads the board (Nighthowler counting
        // the creature cards in graveyards, CR 604.3).
        let changes_others = |a: &Footprint, b: &Footprint| {
            matches!(a.act, Act::Removes | Act::Tap)
                && !b.objects.is_empty()
                && (a.objects.iter().any(|&o| statics(o, &b.objects)) || b.objects.iter().any(|&o| own(o)))
        };
        self.writes & other.reads != 0
            || other.writes & self.reads != 0
            // Different overlapping removal choices can strand the later
            // payment: sacrifice a land versus sacrifice an Island. Identical
            // candidate sets still commute and do not add an ordering prompt.
            || (self.act == Act::Removes && other.act == Act::Removes && overlap()
                && self.objects != other.objects
                && (self.objects.iter().any(|o| !other.objects.contains(o)) || other.objects.iter().any(|o| !self.objects.contains(o))))
            || ((self.act == Act::Counters || other.act == Act::Counters) && overlap())
            || (matches!((self.act, other.act), (Act::Tap, Act::TakesTapped) | (Act::TakesTapped, Act::Tap)) && overlap())
            // Taking away first an object the other step could choose without taking it (behold a creature card, then
            // discard it; tap a creature, then sacrifice it) can leave that step nothing to choose.
            || ((self.act == Act::Removes) != (other.act == Act::Removes) && overlap())
            || changes_others(self, other)
            || changes_others(other, self)
    }
}

/// What a step that pays life rests on, beside `objects`: life is paid only where nothing stops it as it is paid (CR 119.4,
/// 119.8, 601.2h), so where something does now - a ban on paying it, a life total that can't change - a step that takes a
/// permanent away first may take that with it (Village Rites sacrificing Platinum Emperion): every permanent, so that the
/// order of the two is the payer's (`Footprint::meets`).
fn life_footprint(cx: &Cx, player: PlayerId, paid: Option<CostFor>, mut objects: Vec<ObjectId>) -> Footprint {
    if life_restricted(cx, player, paid) {
        objects.extend(cx.s().battlefield().iter().copied());
    }
    Footprint::of(objects, 0, 0, Act::Nothing)
}

/// What a step of a cost's payment may act on, as `pay_scheduled_costs` would pay it now.
fn footprint(cx: &Cx, player: PlayerId, spell: ObjectId, scope: PaymentScope, taken: &[ObjectId], step: &SpellPayment<'_>) -> Footprint {
    let (spell, scope) = step.context(spell, scope);
    let _text = step.text(cx);
    let asker = step.asker(spell, scope, player);
    let hand = || -> Vec<ObjectId> { cx.s().zone(Zone::hand(player)).iter().copied().filter(|&id| id != spell && !taken.contains(&id)).collect() };
    let graveyard = || -> Vec<ObjectId> { cx.s().zone(Zone::graveyard(player)).iter().copied().filter(|&id| id != spell && !taken.contains(&id)).collect() };
    match step {
        SpellPayment::Energy { .. } | SpellPayment::Mana { by_life: false } => Footprint::NONE,
        // Life - a Phyrexian symbol's, a printed cost's - is paid only where nothing stops it then (`life_footprint`).
        SpellPayment::Life { .. } => life_footprint(cx, player, scope.paid_for(), Vec::new()),
        // The symbols paid with life are paid so only while the static abilities that let it are there (CR 601.2h): a step
        // that takes their source away first (K'rrik sacrificed for a spell's additional cost) leaves them to be paid with
        // mana, so the order is the payer's. So is it where something stops the life being paid now (`life_footprint`).
        SpellPayment::Mana { by_life: true } => life_footprint(cx, player, scope.paid_for(), static_rules::symbol_life_sources(cx, player)),
        SpellPayment::Permanent { cost, objects, .. } => {
            let Some(p) = cost.permanents else { return Footprint::NONE };
            let objects = if objects.is_empty() {
                cx.permanents_of(player).into_iter().filter(|&id| pays_permanents(cx, cost, &p, &asker, id, scope.paid_for())).collect()
            } else {
                objects.to_vec()
            };
            let (writes, act) = match (cost.tap_permanents, p.action) {
                (true, _) => (0, Act::Tap),
                (false, PermanentAction::Sacrifice) => (FOOT_GRAVEYARD, Act::Removes),
                (false, PermanentAction::ReturnToHand) => (FOOT_HAND, Act::Removes),
                (false, PermanentAction::Exile | PermanentAction::BeamUp) => (0, Act::Removes),
            };
            let act = if p.tapped && act != Act::Tap { Act::TakesTapped } else { act };
            Footprint::of(objects, FOOT_BATTLEFIELD, writes, act)
        }
        SpellPayment::CountersAmong { cost, .. } => match cost.remove_counters_among {
            Some(among) => Footprint::of(counter_pools(cx, spell, player, among, scope.by()).into_iter().map(|p| p.object).collect(), FOOT_BATTLEFIELD, 0, Act::Counters),
            None => Footprint::NONE,
        },
        SpellPayment::Blight { .. } => Footprint::of(blight_candidates(cx, player), FOOT_BATTLEFIELD, 0, Act::Counters),
        SpellPayment::ZoneExile { cost, part, .. } => match part {
            CostPart::HandExile => Footprint::of(hand(), FOOT_HAND, 0, Act::Removes),
            CostPart::GraveyardExile => Footprint::of(graveyard_exiles(cx, player, spell, cost, scope.by()), FOOT_GRAVEYARD, 0, Act::Removes),
            _ => Footprint::of(graveyard(), FOOT_GRAVEYARD, 0, Act::Removes),
        },
        SpellPayment::HandForLess { .. } => Footprint::of(hand(), FOOT_HAND, 0, Act::Removes),
        SpellPayment::Discard { .. } => Footprint::of(hand(), FOOT_HAND, FOOT_GRAVEYARD, Act::Removes),
        SpellPayment::Variable { cost, .. } => match cost.variable {
            Some(VariableCost::TapX(filter)) => Footprint::of(tap_x_candidates(cx, spell, player, filter, cost.tap, scope.by()), FOOT_BATTLEFIELD, 0, Act::Tap),
            Some(VariableCost::ExileFromGraveyardWithTypes(_)) => Footprint::of(graveyard(), FOOT_GRAVEYARD, 0, Act::Removes),
            Some(VariableCost::DiscardOneOrMore(_) | VariableCost::Measured(MeasuredCost { take: CostTake::Discard, .. })) => Footprint::of(hand(), FOOT_HAND, FOOT_GRAVEYARD, Act::Removes),
            Some(variable @ VariableCost::Measured(MeasuredCost { take: CostTake::ExileFromGraveyard, .. })) => Footprint::of(variable_candidates(cx, spell, player, variable, scope.paid_for(), scope.by()), FOOT_GRAVEYARD, 0, Act::Removes),
            Some(variable @ VariableCost::Measured(MeasuredCost { take: CostTake::ExilePermanents, .. })) => Footprint::of(variable_candidates(cx, spell, player, variable, scope.paid_for(), scope.by()), FOOT_BATTLEFIELD, 0, Act::Removes),
            Some(VariableCost::BlightX) => Footprint::of(blight_candidates(cx, player), FOOT_BATTLEFIELD, 0, Act::Counters),
            Some(variable) => Footprint::of(variable_candidates(cx, spell, player, variable, scope.paid_for(), scope.by()), FOOT_BATTLEFIELD, FOOT_GRAVEYARD, Act::Removes),
            None => Footprint::NONE,
        },
        // What a cost chooses may be anywhere its filter looks.
        SpellPayment::ChooseObject { cost, .. } => Footprint::of(
            choose_candidates(cx, player, cost, spell, scope.by(), matches!(scope, PaymentScope::Spell)),
            FOOT_HAND | FOOT_GRAVEYARD | FOOT_BATTLEFIELD,
            0,
            Act::Nothing,
        ),
        SpellPayment::Behold { cost, .. } => Footprint::of(
            behold_candidates(cx, None, player, cost, spell, scope.by()),
            FOOT_HAND | FOOT_BATTLEFIELD,
            0,
            if cost.behold_exile { Act::Removes } else { Act::Nothing },
        ),
        // What it says it does (`Does`), to what it may take now.
        SpellPayment::Part { part, .. } => {
            let does = part.rule.does;
            let mut apart = taken.to_vec();
            apart.sort_unstable();
            let objects = bans::takes(cx, scope.paid_for(), &scope.paying(spell, player, part, &apart), part.rule).from;
            let act = match does.act {
                pay::Act::Nothing => Act::Nothing,
                pay::Act::Tap => Act::Tap,
                pay::Act::Counters => Act::Counters,
                pay::Act::Remove => Act::Removes,
            };
            Footprint::of(objects, does.from.0, does.to.0, act)
        }
        SpellPayment::Craft { cost, .. } => {
            let mut objects = cost.materials.map_or_else(Vec::new, |m| material_candidates(cx, spell, player, &m, scope.by()));
            objects.push(spell);
            Footprint::of(objects, FOOT_GRAVEYARD | FOOT_BATTLEFIELD, 0, Act::Removes)
        }
        // What is done to the source itself without moving it is paid before the others (`SpellPayment::self_first`),
        // which only ever leaves them the more to choose from: a source tapped first may still be sacrificed, never the
        // other way round.
        SpellPayment::SourceCounters { .. } | SpellPayment::ExertSelf { .. } | SpellPayment::UnattachSelf { .. } | SpellPayment::TapSelf { .. } | SpellPayment::RevealSecret { .. } => {
            Footprint::NONE
        }
        SpellPayment::TapGranter { object, .. } => Footprint::of(vec![*object], FOOT_BATTLEFIELD, 0, Act::Tap),
        SpellPayment::SacrificeSelf { object, .. } => Footprint::of(vec![*object], 0, FOOT_GRAVEYARD, Act::Removes),
        SpellPayment::MoveSelf { action, .. } => match action {
            MoveSelf::Return => Footprint::of(vec![spell], 0, FOOT_HAND, Act::Removes),
            MoveSelf::Discard => Footprint::of(vec![spell], 0, FOOT_GRAVEYARD, Act::Removes),
            MoveSelf::ExileGranter(id) => Footprint::of(vec![*id], 0, 0, Act::Removes),
            MoveSelf::Exile | MoveSelf::Library(_) => Footprint::of(vec![spell], 0, 0, Act::Removes),
        },
        SpellPayment::Reducer(object) => Footprint::of(vec![*object], 0, 0, Act::Tap),
    }
}

/// Whether the order the payable steps of a cost are paid in could matter (CR 601.2h: the payer pays them in any order).
/// It can only where paying one first could change what another may be paid with (`Footprint::meets`); otherwise every
/// order pays the same, and they are paid in the order `canonical_step` gives without asking.
fn order_matters(cx: &mut Cx, player: PlayerId, spell: ObjectId, scope: PaymentScope, taken: &[ObjectId], remaining: &[SpellPayment<'_>], eligible: &[usize]) -> bool {
    let prints: Vec<Footprint> = eligible.iter().map(|&i| footprint(cx, player, spell, scope, taken, &remaining[i])).collect();
    // Life or energy paid first can change what another step may choose (Death's Shadow's power is 13 minus its
    // controller's life, CR 604.3): each is tried on a copy of the moment, and asked about where it changes anything.
    for (k, &i) in eligible.iter().enumerate() {
        let (life, energy) = match remaining[i] {
            SpellPayment::Life { amount, .. } => (amount, 0),
            SpellPayment::Energy { amount, .. } => (0, amount),
            _ => continue,
        };
        // What the other steps could choose, and what each of those is (a sacrificed creature's power is read as it is
        // paid, CR 608.2h), before and after.
        let seen = |cx: &Cx| -> Vec<(ObjectId, Chars)> {
            eligible.iter().enumerate().filter(|&(j, _)| j != k)
                .flat_map(|(_, &other)| footprint(cx, player, spell, scope, taken, &remaining[other]).objects)
                .map(|id| (id, cx.chars(id)))
                .collect()
        };
        // What a replacement effect makes of paying the life (Ashiok, Wicked Manipulator's exile of the top of the library in
        // its place, CR 119.4, 614.1a) is no change of life this copy of the moment can show. It is carried out as the action
        // is committed (`Later`), after the other steps, so its order matters only where another step could read what it
        // does (`blocks`: Cosmogoyf's power counts the cards its owner has in exile, and Fling then deals it). There the
        // payer is asked.
        if life > 0 {
            let by = crate::replace::paying_life_replacers(cx, player, life);
            let moves = Moves::replaced_life(by);
            if !moves.needs.is_empty() && eligible.iter().enumerate().any(|(j, &other)| j != k && blocks(cx, player, spell, scope, taken, &moves, &remaining[other], 0)) {
                return true;
            }
        }
        let before = seen(cx);
        let mark = cx.s().mark();
        cx.st().update_player(player, |p| {
            p.life -= life as i32;
            p.pay_energy(energy);
        });
        let changed = seen(cx) != before;
        cx.st().revert(mark);
        if changed {
            return true;
        }
    }
    // A permanent with static abilities may change what another object is (a lord's +1/+1, CR 613): taking it away first
    // can change what the other step is paid with.
    let cx: &Cx = cx;
    let statics = |id: ObjectId, others: &[ObjectId]| layers::statics_reach(cx.cards(), cx.s(), &cx.g.log, id, others);
    let own = |id: ObjectId| layers::statics_reach_itself(cx.cards(), cx.s(), &cx.g.log, id);
    // Whether any two of the steps meet. `meets` is symmetric and reads nothing but the two footprints and the position, so
    // equal footprints are judged once, and with themselves only where two steps have them: the many parts of a cost paid
    // separately (each kick of a multikicker that exiles cards from the graveyard) are as many equal footprints, and judging
    // every pair of them over the whole graveyard made each step of the payment cost the square of the parts left times
    // the square of the graveyard (#3823: 65 kicks of Ruthless Radrat's squad cost took 35 s).
    let mut distinct: Vec<(&Footprint, bool)> = Vec::new();
    for print in &prints {
        match distinct.iter_mut().find(|(seen, _)| *seen == print) {
            Some((_, repeated)) => *repeated = true,
            None => distinct.push((print, false)),
        }
    }
    distinct.iter().enumerate().any(|(i, &(a, repeated))| {
        (repeated && a.meets(a, &statics, &own)) || distinct[i + 1..].iter().any(|&(b, _)| a.meets(b, &statics, &own))
    })
}

/// Which of the payable steps is paid next where their order cannot matter (`order_matters`): the mana, once the window to
/// make it has closed (CR 601.2g-h); then what is done to the source itself; then what taps, which leaves every object
/// where it is for the steps that take one; then the rest as they are listed. But the mana last where what may pay X is
/// named by words of the spell's text (`mana_last`, "Spend only black mana on X"): another step may change those words (a
/// permanent whose effect changed them sacrificed), and the mana spent on X must be what the text allows as the cast is
/// committed (`x_spent_as_the_text_says`), so mana spent after every other step is never refused where mana spent before
/// one would be allowed.
fn canonical_step(remaining: &[SpellPayment<'_>], eligible: &[usize], mana_last: bool) -> usize {
    let rank = |step: &SpellPayment<'_>| match step {
        SpellPayment::Mana { .. } if mana_last => 4,
        SpellPayment::Mana { .. } => 0,
        step if step.self_first() => 1,
        SpellPayment::Permanent { cost, .. } if cost.tap_permanents => 2,
        SpellPayment::Part { part, .. } if part.rule.does.act == pay::Act::Tap => 2,
        SpellPayment::Reducer(_) => 2,
        SpellPayment::Variable { cost, .. } if matches!(cost.variable, Some(VariableCost::TapX(_))) => 2,
        _ => 3,
    };
    (0..eligible.len()).min_by_key(|&k| (rank(&remaining[eligible[k]]), k)).unwrap_or(0)
}

const FOOT_LIBRARY: u8 = 8;
const FOOT_EXILE: u8 = 16;

/// What a part of a payment carried out at the commit (`Later`) does, as far as a step paid before it could read it: the
/// zones whose contents it reads as it is carried out, and the zones it changes.
struct Moves {
    reads: u8,
    writes: u8,
    /// The objects that must still be where they are for it to do what it would: the sources of the replacement effects
    /// that make it another event.
    needs: Vec<ObjectId>,
}

impl Moves {
    /// Life paid that a replacement effect of `by` makes another event (Ashiok, Wicked Manipulator's exile of the top cards of
    /// the library, CR 119.4, 614.1a): what it does is the replacement's, a library read and changed and cards put into exile.
    fn replaced_life(by: Vec<ObjectId>) -> Moves {
        Moves { reads: FOOT_LIBRARY, writes: FOOT_LIBRARY | FOOT_EXILE, needs: by }
    }

    /// Cards taken from where they are and put into `to` (`FOOT_*`).
    fn of(cx: &Cx, objects: &[ObjectId], to: u8) -> Moves {
        let from = objects.iter().fold(0, |zones, &id| zones | foot_of(cx.s().obj(id).zone));
        Moves { reads: 0, writes: from | to, needs: Vec::new() }
    }
}

/// The footprint bit of a zone (`FOOT_*`): none for the stack or the command zone, which no step chooses from.
fn foot_of(zone: Zone) -> u8 {
    match zone.kind() {
        ZoneKind::Hand => FOOT_HAND,
        ZoneKind::Graveyard => FOOT_GRAVEYARD,
        ZoneKind::Battlefield => FOOT_BATTLEFIELD,
        ZoneKind::Library => FOOT_LIBRARY,
        ZoneKind::Exile => FOOT_EXILE,
        _ => 0,
    }
}

/// The zones a step chooses from, or reads as it is paid (`footprint`), where what a part carried out at the commit puts
/// there could be among them: a card discarded is a new object in the graveyard (CR 400.7), which a cost that exiles from
/// the graveyard may take. A hand is not one: the cards a part takes from it are the ones every step choosing from a hand
/// leaves out (`taken`, `Deferred::moving`). The object a cost chooses may be in exile (`choose_candidates`). `mana` is what
/// the mana's step reads (`mana_reads`).
fn untracked_reads(step: &SpellPayment<'_>, print: &Footprint, mana: u8) -> u8 {
    match step {
        SpellPayment::Mana { .. } => mana,
        SpellPayment::ChooseObject { .. } => (print.reads & !FOOT_HAND) | FOOT_EXILE,
        _ => print.reads & !FOOT_HAND,
    }
}

/// What the mana's step of a payment reads (`untracked_reads`): the graveyard delve exiles from (CR 702.66a), the creatures
/// and artifacts convoke, improvise and waterbend tap (CR 702.51a, 702.126a, 701.67b), and anything at all while the mana
/// abilities' window is still to come (CR 601.2g: Lion's Eye Diamond discards the hand).
fn mana_reads(helpers: &Helpers) -> u8 {
    if !helpers.abilities_closed {
        return u8::MAX;
    }
    (if helpers.with.delve { FOOT_GRAVEYARD } else { 0 }) | (if helpers.with.convoke || helpers.with.improvise || helpers.waterbend > 0 { FOOT_BATTLEFIELD } else { 0 })
}

/// Whether `step`, paid before the part `moves` is carried out at the commit although the payer paid it after (CR 601.2h),
/// could tell the difference: it chooses from or reads a zone the part changes, without leaving out what the part moves
/// (`untracked_reads`); it changes a zone the part reads; or the part changes a zone and what the step may choose among is
/// an object whose characteristics the board decides (a characteristic-defining ability, CR 604.3, or another permanent's
/// static ability, CR 613: Cosmogoyf's power counts the cards its owner has in exile, and Fling then deals it); or the step
/// may take away what the part needs to do what it would (the permanent whose replacement effect it is).
fn blocks(cx: &Cx, player: PlayerId, spell: ObjectId, scope: PaymentScope, taken: &[ObjectId], moves: &Moves, step: &SpellPayment<'_>, mana: u8) -> bool {
    let print = footprint(cx, player, spell, scope, taken, step);
    if moves.writes & untracked_reads(step, &print, mana) != 0
        || print.writes & moves.reads != 0
        || print.act == Act::Removes && moves.needs.iter().any(|o| print.objects.contains(o))
    {
        return true;
    }
    moves.writes != 0
        && !print.objects.is_empty()
        && (print.objects.iter().any(|&o| layers::statics_reach_itself(cx.cards(), cx.s(), &cx.g.log, o))
            || cx.s().battlefield().iter().any(|&p| layers::statics_reach(cx.cards(), cx.s(), &cx.g.log, p, &print.objects)))
}

/// A part of a payment that would make hidden information known as it is carried out - a card discarded, exiled or
/// revealed from a hand, a card put into a library, a face-down permanent moved, the top of a library exiled in place of
/// life paid - chosen as the payer pays it and carried out when the action is committed (`commit`), all such parts
/// together, in the order they were paid. The owner's ruling of 2026-11-21 (`docs/engine-design.md`): nothing hidden is
/// revealed for anything that can still be undone, as Magic Online reveals nothing until the spell or ability is on the
/// stack and the cancel window has closed. Until then the action may be given up, and nothing hidden has moved or been
/// shown to anyone.
pub(crate) enum Later {
    /// The card an ability is activated from, in a hand or a library (CR 602.2a).
    Reveal { player: PlayerId, source: ObjectId },
    /// The creature type chosen in secret, revealed as a cost (A Killer Among Us): read as it is paid, before the permanent
    /// that keeps it may be sacrificed by a later step, and told with the ability on the stack (`StackItem::announce_type`).
    RevealSecret { serial: u32, revealed: Subtype },
    Life { player: PlayerId, amount: u32 },
    Discard { spell: ObjectId, scope: PaymentScope, cards: Discarding, origin: CostOrigin, component: usize, part: CostPart },
    Exile { spell: ObjectId, scope: PaymentScope, cards: Vec<ObjectId>, origin: CostOrigin, component: usize, part: CostPart },
    Part { player: PlayerId, spell: ObjectId, scope: PaymentScope, part: PayPart, cards: Vec<ObjectId>, origin: CostOrigin, component: usize, place: usize },
    Behold { player: PlayerId, spell: ObjectId, scope: PaymentScope, exile: bool, cards: Vec<ObjectId>, origin: CostOrigin, component: usize },
    Variable { player: PlayerId, spell: ObjectId, scope: PaymentScope, sacrifices: Vec<ObjectId>, exiles: Vec<ObjectId>, discards: Discarding, origin: CostOrigin, component: usize },
    SacrificeSelf { player: PlayerId, spell: ObjectId, scope: PaymentScope, object: ObjectId, origin: CostOrigin, component: usize, part: CostPart },
    MoveSelf { player: PlayerId, spell: ObjectId, scope: PaymentScope, action: MoveSelf, with: Vec<ObjectId>, origin: CostOrigin, component: usize },
    Permanents { player: PlayerId, spell: ObjectId, cost: Cost, chosen: Vec<ObjectId>, exiled_by: Option<Linked>, origin: CostOrigin, component: usize, scopes: Vec<PaymentScope> },
}

impl Later {
    /// The objects it takes from where they are.
    fn moving(&self) -> Vec<ObjectId> {
        match self {
            Later::Reveal { .. } | Later::RevealSecret { .. } | Later::Life { .. } => Vec::new(),
            Later::Discard { cards, .. } => cards.cards.clone(),
            Later::Exile { cards, .. } | Later::Permanents { chosen: cards, .. } => cards.clone(),
            Later::Part { part, cards, .. } => if part.rule.does.act == pay::Act::Remove { cards.clone() } else { Vec::new() },
            Later::Behold { exile, cards, .. } => if *exile { cards.clone() } else { Vec::new() },
            Later::Variable { sacrifices, exiles, discards, .. } => sacrifices.iter().chain(exiles).chain(&discards.cards).copied().collect(),
            Later::SacrificeSelf { object, .. } => vec![*object],
            Later::MoveSelf { spell, action, with, .. } => match action {
                MoveSelf::ExileGranter(object) => vec![*object],
                MoveSelf::Exile => std::iter::once(*spell).chain(with.iter().copied()).collect(),
                _ => vec![*spell],
            },
        }
    }

    /// The objects it acts on, which must be where they were when it was paid as it is carried out.
    fn objects(&self) -> Vec<ObjectId> {
        match self {
            Later::Behold { cards, .. } | Later::Part { cards, .. } => cards.clone(),
            _ => self.moving(),
        }
    }

    /// Carries it out, and records what it paid with (`PaymentScope::record`), as the step would have been paid.
    fn run(self, cx: &mut Cx) -> R<()> {
        match self {
            Later::Reveal { player, source } => reveal_if_hidden(cx, player, source),
            Later::RevealSecret { serial, revealed } => {
                let at = cx.s().stack.iter().rposition(|item| item.serial == serial).ok_or(Stop::Cancel)?;
                let mut item = cx.s().stack[at];
                item.choice = StackItem::announce_type(revealed);
                cx.st().stack_set(at, item);
            }
            Later::Life { player, amount } => ops::pay_life(cx, player, life_paid(amount)),
            Later::Discard { spell, scope, cards, origin, component, part } => {
                pay_discards(cx, &cards);
                for object in cards.cards { scope.record(cx, spell, object, origin, component, part); }
            }
            Later::Exile { spell, scope, cards, origin, component, part } => {
                // An ability's cost exiles with the object whose ability it is (CR 607.2a), as the step paid at once does.
                match scope.linked() {
                    Some(by) => { ops::exile_with(cx, &cards, by, false); }
                    None => { pay_exiles(cx, &cards); }
                }
                for object in cards { scope.record(cx, spell, object, origin, component, part); }
            }
            Later::Part { player, spell, scope, part, cards, origin, component, place } => {
                let paying = scope.paying(spell, player, &part, &[]);
                let now = (part.rule.pay)(cx, &paying, &cards)?.ok_or(Stop::Cancel)?;
                for event in (part.rule.reports)(&paying, &now) { cx.emit(event); }
                // What an ability's cost took is kept with it, as it is now (`Query::cost_objects`).
                if matches!(scope, PaymentScope::Ability { .. }) && let Some(at) = scope.item(cx, spell) {
                    let mut item = cx.s().stack[at];
                    let members = [cx.s().members(item.members), &now].concat();
                    item.members = cx.st().members_push(&members);
                    cx.st().stack_set(at, item);
                }
                for object in cards { scope.record(cx, spell, object, origin, component, CostPart::Part(place)); }
            }
            Later::Behold { player, spell, scope, exile, cards, origin, component } => pay_beheld(cx, player, spell, scope, exile, &cards, origin, component),
            Later::Variable { player, spell, scope, sacrifices, exiles, discards, origin, component } => {
                let moved = ops::sacrifice(cx, player, &sacrifices);
                if sacrifices.iter().any(|id| !cx.s().obj(*id).became.is_some_and(|new| moved.contains(&new))) { return Err(Stop::Cancel); }
                pay_exiles(cx, &exiles);
                pay_discards(cx, &discards);
                for object in sacrifices.into_iter().chain(exiles).chain(discards.cards) {
                    scope.record(cx, spell, object, origin, component, CostPart::Variable);
                }
            }
            Later::SacrificeSelf { player, spell, scope, object, origin, component, part } => {
                let moved = ops::sacrifice(cx, player, &[object]);
                if !cx.s().obj(object).became.is_some_and(|id| moved.contains(&id)) { return Err(Stop::Cancel); }
                scope.record(cx, spell, object, origin, component, part);
            }
            Later::MoveSelf { player, spell, scope, action, with, origin, component } => move_self(cx, player, spell, scope, action, &with, origin, component),
            Later::Permanents { player, spell, cost, chosen, exiled_by, origin, component, scopes } => {
                let paid = pay_permanents(cx, player, &cost, &chosen, exiled_by, &mut Vec::new());
                if paid.len() != chosen.len() { return Err(Stop::Cancel); }
                for ((_, object), scope) in paid.into_iter().zip(scopes) {
                    scope.record(cx, spell, object, origin, component, CostPart::Permanents);
                }
            }
        }
        Ok(())
    }
}

/// The parts of a payment chosen and still to be carried out at the commit (`Later`), each with where its objects were as it
/// was paid.
#[derive(Default)]
pub(crate) struct Deferred {
    parts: Vec<(Later, Vec<(ObjectId, Zone)>)>,
}

impl Deferred {
    /// The objects the parts still to be carried out will take from where they are: none of them pays another part of the
    /// cost (CR 118.3), nor is it there for one to choose.
    fn moving(&self) -> Vec<ObjectId> {
        self.parts.iter().flat_map(|(part, _)| part.moving()).collect()
    }

    pub(crate) fn defer(&mut self, cx: &Cx, part: Later) {
        let at = part.objects().into_iter().map(|id| (id, cx.s().obj(id).zone)).collect();
        self.parts.push((part, at));
    }
}

/// Carries out the parts of a payment chosen to be carried out at the commit (`Later`), in the order they were paid: as the
/// action is committed (CR 601.2h-i, 602.2b), or before a part that can't wait (`pay_or_defer`). Nothing of them is done
/// unless every object each acts on is still where it was when it was chosen; then they are done, and no question they ask
/// may give the action up (`takeback::committing`).
pub(crate) fn commit(cx: &mut Cx, later: &mut Deferred) -> R<()> {
    if later.parts.is_empty() {
        return Ok(());
    }
    if later.parts.iter().flat_map(|(_, at)| at).any(|&(id, zone)| !live(cx.s(), id) || cx.s().obj(id).zone != zone) {
        return Err(Stop::Cancel);
    }
    crate::takeback::committing(cx.g, true);
    let mut out = Ok(());
    for (part, _) in std::mem::take(&mut later.parts) {
        out = part.run(cx);
        if out.is_err() {
            break;
        }
    }
    crate::takeback::committing(cx.g, false);
    out
}

/// A part of a payment that would make hidden information known (`Later`): carried out at the commit where `wait`, so that
/// nothing hidden is shown before the action can no longer be given up; otherwise, where a step paid after it could read
/// what it does (`blocks`), carried out now, after the parts paid before it, and the action is past giving up
/// (`takeback::paid`).
fn pay_or_defer(cx: &mut Cx, later: &mut Deferred, part: Later, wait: bool) -> R<()> {
    if wait {
        later.defer(cx, part);
        return Ok(());
    }
    commit(cx, later)?;
    crate::takeback::committing(cx.g, true);
    let out = part.run(cx);
    crate::takeback::committing(cx.g, false);
    out
}

/// Whether moving `id` makes hidden information known (`takeback::reveals`): a card in a hand or a library, or anything face
/// down (CR 406.3, 708.9).
fn hidden(cx: &Cx, id: ObjectId) -> bool {
    let obj = cx.s().obj(id);
    obj.zone.kind().is_hidden() || obj.face_down
}

/// Pays a behold (CR 701.4a): the cards from the hand revealed, and exiled where the cost says (`pay_behold`); the cards
/// revealed are kept on the spell or ability on the stack (`add_revealed_to_item`).
#[allow(clippy::too_many_arguments)]
fn pay_beheld(cx: &mut Cx, player: PlayerId, spell: ObjectId, scope: PaymentScope, exile: bool, cards: &[ObjectId], origin: CostOrigin, component: usize) {
    let revealed = pay_behold(cx, player, spell, exile, cards);
    if let Some(at) = scope.item(cx, spell) {
        add_revealed_to_item(cx, at, &revealed);
    }
    let part = if exile { CostPart::BeholdExile } else { CostPart::Behold };
    for &object in cards {
        scope.record(cx, spell, object, origin, component, part);
    }
}

/// Pays a cost that moves its source, or the permanent that gave it the ability (CR 602.2b, 118.3): `with`, the objects
/// "exile it" takes along.
#[allow(clippy::too_many_arguments)]
fn move_self(cx: &mut Cx, player: PlayerId, spell: ObjectId, scope: PaymentScope, action: MoveSelf, with: &[ObjectId], origin: CostOrigin, component: usize) {
    let part = match action {
        MoveSelf::Return => { ops::return_to_hand(cx, &[spell]); CostPart::ReturnSelf }
        MoveSelf::Exile => {
            let it: Vec<ObjectId> = std::iter::once(spell).chain(with.iter().copied()).collect();
            ops::exile_all(cx, &it);
            CostPart::ExileSelf
        }
        MoveSelf::ExileGranter(object) => {
            ops::move_to_for(cx, object, Zone::exile(cx.s().obj(object).owner), ZoneReason::Exile);
            scope.record(cx, spell, object, origin, component, CostPart::Granter);
            return;
        }
        MoveSelf::Discard => {
            if matches!(scope, PaymentScope::Ability { cycling: true, .. }) { ops::cycle(cx, player, spell); }
            else { ops::discard(cx, spell); }
            CostPart::DiscardSelf
        }
        MoveSelf::Library(place) => { ops::put_into_library(cx, &[spell], place); CostPart::LibrarySelf }
    };
    scope.record(cx, spell, spell, origin, component, part);
}

/// How a part that does this (`Does`) is told of: where the order of the parts is asked, and where its objects are.
fn part_kind(does: &pay::Does) -> (CostPaymentKind, Purpose) {
    use pay::Zones;
    match does.act {
        pay::Act::Nothing => (CostPaymentKind::Choose, Purpose::Choose),
        pay::Act::Tap => (CostPaymentKind::Tap, Purpose::TapToPay),
        pay::Act::Counters => (CostPaymentKind::Counters, Purpose::Choose),
        pay::Act::Remove if does.to == Zones::HAND => (CostPaymentKind::Return, Purpose::ReturnToHand),
        pay::Act::Remove if does.to == Zones::LIBRARY => (CostPaymentKind::Library, Purpose::PutOnLibrary),
        pay::Act::Remove if does.to == Zones::GRAVEYARD && does.from == Zones::HAND => (CostPaymentKind::Discard, Purpose::Discard),
        pay::Act::Remove if does.to == Zones::GRAVEYARD => (CostPaymentKind::Sacrifice, Purpose::SacrificeCost),
        pay::Act::Remove => (CostPaymentKind::Exile, Purpose::ExileToPay),
    }
}

/// Asks which objects a part takes (`PayRule::takes`, less what the rules forbid it, `bans::takes`), always, even when the choice
/// is forced. Where no answer would do, the cost can't be paid (CR 601.2h) and the action is taken back (CR 734.1), nothing
/// asked; nor is anything asked where there is nothing to take. `paid` is what the cost is paid for (`PaymentScope::paid_for`).
pub(crate) fn choose_part(cx: &mut Cx, paid: Option<CostFor>, paying: &Payment, part: &PayPart) -> R<Vec<ObjectId>> {
    if !bans::payable(cx, paid, paying, part.rule) {
        return Err(Stop::Cancel);
    }
    let pay::Take { from, mut rule } = bans::takes(cx, paid, paying, part.rule);
    if from.is_empty() {
        return Ok(Vec::new());
    }
    rule.pays = Some((part.rule.words)(cx, paying));
    let ask = RequestKind::ChooseCards { source: paying.asker.source, purpose: part_kind(&part.rule.does).1, cards: from, rule: Box::new(rule) };
    match cx.ask_core(paying.payer(), ask, true)? {
        Answer::Cards(cards) => Ok(cards),
        _ => Err(Stop::Cancel),
    }
}

/// What a payment pays: a total cost as it was locked in (CR 601.2f), each part of it with where it came from.
pub(crate) struct Bill<'a> {
    pub player: PlayerId,
    /// The spell, or the object whose ability, the cost is of.
    pub source: ObjectId,
    pub scope: PaymentScope,
    /// The spell's or the ability's own cost, or the one paid instead of it. Its mana is `mana`.
    pub cost: &'a Cost,
    /// The permanents `cost` takes, where they were chosen before: emerge's, with the decision to cast for it (CR 702.119c), and
    /// those a mana ability's option names.
    pub chosen: &'a [ObjectId],
    /// The costs added to it (CR 601.2f).
    pub extra: &'a [(CostOrigin, Cost)],
    /// The optional costs abilities give it that its controller chose to pay (CR 601.2b), each with the ability and its giver.
    pub options: &'a [(CostOrigin, Cost, (AbilityRef, ObjectId))],
    /// What lets the spell be cast.
    pub permission: Option<Grant>,
    /// The mana owed, and how it may be paid.
    pub mana: ManaCost,
    pub helpers: &'a Helpers<'a>,
    /// Life owed beside what the costs print: that of Phyrexian symbols and of cost changes; and an X paid in life.
    pub life: u32,
    pub x_life: u32,
    pub x: u32,
    /// How many an "any number" sacrifice announced takes.
    pub sacrificed_any_number: u32,
    /// The creature harmonize taps, chosen before the total was determined.
    pub reducer: Option<ObjectId>,
    /// The cards an exile from the hand to pay less takes, as they were announced (`confirm_hand_exiles`).
    pub hand: HandAnnounced<'a>,
    /// The costs to attack, each locked in for its attacker (CR 508.1h).
    pub combat: &'a [static_rules::LockedAttackPayment],
}

/// "You may exile any number of [white] cards from your hand" as it was announced (CR 601.2b): the cards chosen, and those that
/// could have been.
#[derive(Clone, Copy, Default)]
pub(crate) struct HandAnnounced<'a> {
    pub chosen: &'a [ObjectId],
    pub could: &'a [ObjectId],
}

impl<'a> Bill<'a> {
    /// `cost` of `source`'s paid by `player` with `mana` owed, and nothing beside it.
    pub(crate) fn of(player: PlayerId, source: ObjectId, scope: PaymentScope, cost: &'a Cost, mana: ManaCost, helpers: &'a Helpers<'a>) -> Bill<'a> {
        Bill {
            player, source, scope, cost, mana, helpers, chosen: &[], extra: &[], options: &[], permission: None, life: 0, x_life: 0, x: 0,
            sacrificed_any_number: 0, reducer: None, hand: HandAnnounced::default(), combat: &[],
        }
    }
}

/// What a payment did that what it paid for keeps.
#[derive(Default)]
pub(crate) struct Paid {
    /// The permanents the cost itself took, in the order it prints them.
    pub members: Vec<ObjectId>,
    /// What the first of them was attacking.
    pub attacking: Option<Target>,
    /// The mana spent, and what it does to what it paid for (`ManaRestriction::effects`, CR 106.6).
    pub spent: ManaPool,
    pub restrictions: u8,
    /// How many the variable part took.
    pub variable: Option<u32>,
    pub beheld_type: Option<Subtype>,
    /// Whether a mana ability whose color is the sacrificed object's adds nothing.
    pub adds_nothing: Option<bool>,
}

/// Pays the parts of a total cost in the order the payer chooses (CR 601.2h): every kind of cost a spell's, an ability's or
/// a resolving payment's total holds is one step, its mana one step paid from the pool once the mana abilities have had
/// their window (CR 601.2g), and the order is asked only where it could matter (`order_matters`). What would show a hidden card
/// is left in `later` for the action's commit (`commit`).
pub(crate) fn pay_scheduled_costs(cx: &mut Cx, bill: &Bill, later: &mut Deferred) -> R<Paid> {
    let &Bill { player, source: spell, scope, cost, chosen, extra, options, permission, mana: owed, helpers, life, x_life, x, sacrificed_any_number, reducer, hand, combat } = bill;
    let mut remaining = Vec::new();
    let crafting = cost.materials.is_some();
    append_fixed_payments(&mut remaining, CostOrigin::CastingWay, cost, chosen, SourceText::Own, x, sacrificed_any_number, scope, spell, crafting, 0);
    let mut ability_offset = part_count(cost);
    for (origin, part) in extra {
        let label = SourceText::Extra(*origin);
        let offset = if matches!(scope, PaymentScope::Ability { .. } | PaymentScope::ManaAbility { .. }) { ability_offset } else { 0 };
        append_fixed_payments(&mut remaining, *origin, part, &[], label, x, sacrificed_any_number, scope, spell, crafting, offset);
        if offset > 0 { ability_offset += part_count(part); }
    }
    for (origin, part, (ability, giver)) in options {
        append_fixed_payments(&mut remaining, *origin, part, &[], SourceText::Granted(*ability, *giver), x, sacrificed_any_number, scope, spell, crafting, 0);
    }
    if !hand.chosen.is_empty() {
        let for_less = extra.iter().find_map(|(origin, part)| Some((*origin, part.exile_from_hand_for_less?)));
        if let Some((origin, cost)) = for_less {
            remaining.push(SpellPayment::HandForLess { origin, cost, announced: hand, source_text: SourceText::Extra(origin) });
        }
    }
    let mut combat_offset = 0;
    for payment in combat {
        let text = SourceText::Combat { source: payment.source, attacker: payment.attacker, by: payment.by };
        let combat_scope = PaymentScope::Combat { payment: match scope { PaymentScope::Combat { payment, .. } => payment, _ => unreachable!() }, payer: player, attacker: payment.attacker, by: payment.by };
        let start = remaining.len();
        append_fixed_payments(&mut remaining, CostOrigin::PrintedAdditional, &payment.cost, payment.chosen.as_slice(), text, 0, 0, combat_scope, payment.source, false, combat_offset);
        if !payment.grouped_attackers.is_empty() {
            for step in &mut remaining[start..] {
                if let SpellPayment::Permanent { combat_attackers, .. } = step { *combat_attackers = Some(&payment.grouped_attackers); }
            }
        }
        combat_offset += part_count(&payment.cost);
    }
    for (position, payment) in remaining.iter_mut().enumerate() {
        if let SpellPayment::ChooseObject { declaration, .. } = payment { *declaration = position; }
    }
    if life > 0 { remaining.push(SpellPayment::Life { amount: life, source_text: SourceText::ManaCost }); }
    if x_life > 0 { remaining.push(SpellPayment::Life { amount: x_life, source_text: SourceText::XLife }); }
    // The mana, and with it the life of the symbols paid with life rather than mana (`SymbolLifePaid`), however few are left.
    let by_life = helpers.symbol_life.life > 0;
    if !owed.is_zero() || by_life { remaining.push(SpellPayment::Mana { by_life }); }
    if let Some(object) = reducer { remaining.push(SpellPayment::Reducer(object)); }
    let mut way_paid: Vec<(usize, ObjectId)> = Vec::new();
    let mut paid = Paid::default();
    // The objects "exile it" takes with the source are no other part's to take (CR 118.3).
    let mut taken = helpers.exiled_with_source.to_vec();
    let mut chosen_object_members: Vec<(usize, ObjectId)> = Vec::new();
    // What would make hidden information known is carried out as the action is committed (`Later`): a cast's, an
    // activation's, a resolution's or a declaration's payment. A mana ability's own payment is no part of what is committed:
    // a mana ability that reveals stays activated through a take-back (`takeback::kept`).
    let defers = !matches!(scope, PaymentScope::ManaAbility { .. });
    let mana = mana_reads(helpers);
    let mut pay_next = |cx: &mut Cx, remaining: &mut Vec<SpellPayment<'_>>| -> R<bool> {
        // The objects the parts still to be carried out will move, as gone from where they are (`Deferred::moving`).
        let moving = later.moving();
        // CR 601.2h: every cost with a random element is paid after all other costs.
        let has_nonrandom = remaining.iter().any(|step| !step.has_random_element());
        let source_tap_pending = remaining.iter().any(|step| matches!(step, SpellPayment::TapSelf { .. }));
        // What the earlier steps took, looked up once for each candidate of each step still to pay: a payment of many parts
        // takes many cards, and each step's graveyard searched through all of them made a step cost the parts left times the
        // graveyard times the cards taken (#3823).
        let in_order = { let mut sorted = taken.clone(); sorted.sort_unstable(); sorted };
        let is_taken = |id: &ObjectId| in_order.binary_search(id).is_ok();
        let eligible: Vec<usize> = remaining.iter().enumerate().filter_map(|(i, step)| {
            let (spell, scope) = step.context(spell, scope);
            // Whether `player` controls the permanent `id` (`Query::permanents_of`), asked without listing them.
            let controls = |id: ObjectId| live(cx.s(), id) && cx.s().obj(id).zone.is(ZoneKind::Battlefield) && cx.s().obj(id).controller == player;
            let source_usable = || live(cx.s(), spell) && cx.s().obj(spell).zone.is(ZoneKind::Battlefield)
                && (controls(spell) || matches!(scope, PaymentScope::Ability { .. } | PaymentScope::ManaAbility { .. } | PaymentScope::SpecialAction { .. }));
            let _text = step.text(cx);
            let asker = step.asker(spell, scope, player);
            match step {
            SpellPayment::Life { amount, .. } => can_pay_life_for(cx, player, *amount, scope.paid_for()).then_some(i),
            SpellPayment::Energy { amount, .. } => (cx.s().player(player).energy() >= *amount).then_some(i),
            SpellPayment::CountersAmong { cost, .. } => {
                let among = cost.remove_counters_among?;
                let available = counter_pools(cx, spell, player, among, scope.by()).iter().map(|p| p.count).sum::<u32>();
                (available >= among.count).then_some(i)
            }
            SpellPayment::Blight { .. } => (!blight_candidates(cx, player).is_empty()).then_some(i),
            SpellPayment::ZoneExile { cost, part, .. } => {
                let available = match part {
                    CostPart::GraveyardExile => {
                        let eligible: Vec<ObjectId> = graveyard_exiles(cx, player, spell, cost, scope.by()).into_iter().filter(|id| !is_taken(id)).collect();
                        most_in_one_graveyard(cx, cost, &eligible) >= cost.exile_from_graveyard as usize
                    }
                    CostPart::HandExile => {
                        let (n, filter) = cost.exile_from_hand.expect("hand exile component");
                        cx.s().zone(Zone::hand(player)).iter().filter(|&&id| id != spell && !is_taken(&id) && filter(cx, &asker, id)).count() >= n as usize
                    }
                    _ => false,
                };
                available.then_some(i)
            }
            SpellPayment::HandForLess { cost, announced, .. } => {
                let have = hand_exiles_for_less(cx, spell, player, *cost, None).into_iter().filter(|id| !is_taken(id)).count();
                (have >= announced.chosen.len()).then_some(i)
            }
            SpellPayment::Discard { cost, .. } => {
                let hand: Vec<ObjectId> = cx.s().zone(Zone::hand(player)).iter().copied().filter(|id| *id != spell && !is_taken(id)).collect();
                let available = if cost.discard_hand { cx.s().zone(Zone::hand(player)).iter().all(|id| !is_taken(id) || moving.contains(id)) }
                    else { hand.len() >= cost.discard_at_random as usize && discards_payable(cx, &asker, &hand, &cost.discard) };
                (available && !(step.has_random_element() && has_nonrandom)).then_some(i)
            }
            SpellPayment::Variable { cost, amount, .. } => {
                let variable = cost.variable.expect("variable component");
                let candidates: Vec<ObjectId> = match variable {
                    VariableCost::TapX(filter) => tap_x_candidates(cx, spell, player, filter, cost.tap, scope.by()),
                    _ => variable_candidates(cx, spell, player, variable, scope.paid_for(), scope.by()).into_iter().filter(|id| !is_taken(id)).collect(),
                };
                let available = match variable {
                    VariableCost::SacrificeX(_) | VariableCost::SacrificeAnyNumber { .. } | VariableCost::TapX(_) => candidates.len() >= *amount as usize,
                    VariableCost::SacrificeWithPowerX(_) => candidates.iter().any(|id| power_at_least(cx, *id, *amount)),
                    VariableCost::SacrificeOneOrMore(_) | VariableCost::DiscardOneOrMore(_) => !candidates.is_empty(),
                    VariableCost::Measured(m) => measured_reaches(m.measure, &mana_values(cx, &candidates), *amount),
                    VariableCost::ExileFromGraveyardWithTypes(n) => types_among(cx, &candidates) >= usize::from(n.max(1)),
                    VariableCost::ExileAnyNumber(spec) => {
                        let by = cx.resolving().map(|item| Query::linked(cx, item));
                        let asker = Asker { instance: None, source: spell, controller: player, by, spell: false };
                        (spec.valid)(cx, &asker, &candidates)
                    }
                    _ => false,
                };
                available.then_some(i)
            }
            SpellPayment::ChooseObject { cost, .. } => (!choose_candidates(cx, player, cost, spell, scope.by(), matches!(scope, PaymentScope::Spell)).is_empty()).then_some(i),
            SpellPayment::Behold { cost, .. } => {
                let n = cost.behold.expect("behold component").0;
                let have: Vec<ObjectId> = behold_candidates(cx, None, player, cost, spell, scope.by()).into_iter().filter(|id| (!cost.behold_exile || !is_taken(id)) && !moving.contains(id)).collect();
                let available = if cost.behold_type { !behold_types(cx, &have, n).is_empty() } else { have.len() >= usize::from(n) };
                available.then_some(i)
            }
            SpellPayment::Part { part, .. } => (bans::payable(cx, scope.paid_for(), &scope.paying(spell, player, part, &in_order), part.rule) && !(step.has_random_element() && has_nonrandom)).then_some(i),
            SpellPayment::SourceCounters { action, .. } => (live(cx.s(), spell) && match action {
                SourceCounters::Remove(kind, n) => cx.s().obj(spell).counters(*kind) >= *n as i32,
                SourceCounters::RemoveVariable(kind, n) => i64::from(cx.s().obj(spell).counters(*kind)) >= i64::from(*n),
                SourceCounters::Put(kind, n) => *n == 0 || !static_rules::counters_banned(cx, cx.cards(), spell, cx.s().obj(spell).controller, *kind),
                SourceCounters::Loyalty(change) => if *change < 0 {
                    i32::from(cx.s().obj(spell).counters(CounterKind::Loyalty)) >= -*change
                } else { *change == 0 || !static_rules::counters_banned(cx, cx.cards(), spell, cx.s().obj(spell).controller, CounterKind::Loyalty) },
                SourceCounters::RemoveAny => cx.s().obj(spell).counter_array().iter().any(|n| *n > 0),
            }).then_some(i),
            SpellPayment::Craft { cost, .. } => {
                let m = cost.materials.expect("craft component");
                let candidates = material_candidates(cx, spell, player, m, scope.by());
                (live(cx.s(), spell) && candidates.len() >= usize::from(m.count) && parts_can_be_matched(cx, spell, player, m, &candidates, scope.by())).then_some(i)
            }
            SpellPayment::ExertSelf { .. } => source_usable().then_some(i),
            SpellPayment::RevealSecret { .. } => secret_type_of(cx, spell, scope.by()).is_some_and(|(_, chooser)| chooser == player).then_some(i),
            SpellPayment::UnattachSelf { .. } => (source_usable() && cx.s().obj(spell).attached_to.is_some_and(|id| live(cx.s(), id) && cx.s().obj(id).zone.is(ZoneKind::Battlefield))).then_some(i),
            SpellPayment::TapSelf { .. } => (source_usable() && !cx.s().obj(spell).tapped
                && (!summoning_sick(cx.cards(), cx.s(), &cx.g.log, spell) || static_rules::activates_as_though_haste(cx, player, spell))).then_some(i),
            SpellPayment::TapGranter { object, .. } => (live(cx.s(), *object) && cx.s().obj(*object).zone.is(ZoneKind::Battlefield) && !cx.s().obj(*object).tapped).then_some(i),
            SpellPayment::SacrificeSelf { object, .. } => {
                // A successful sacrifice moves this exact object. It cannot later pay its own {T} cost (CR 400.7).
                // Keep the independent mana/life/other-object choices available; no filter behavior is inferred here.
                let blocks_own_tap = matches!(scope, PaymentScope::ManaAbility { .. }) && *object == spell && source_tap_pending;
                (!blocks_own_tap && controls(*object) && may_sacrifice_for(cx, player, *object, scope.paid_for())).then_some(i)
            }
            SpellPayment::MoveSelf { action, .. } => {
                let object = match action { MoveSelf::ExileGranter(id) => *id, _ => spell };
                let payable = live(cx.s(), object) && match action {
                    MoveSelf::Return => source_usable(),
                    MoveSelf::Exile => !cx.s().obj(spell).zone.is(ZoneKind::PhasedOut)
                        && helpers.exiled_with_source.iter().all(|&o| live(cx.s(), o) && !cx.s().obj(o).zone.is(ZoneKind::PhasedOut)),
                    MoveSelf::ExileGranter(id) => cx.s().obj(*id).zone.is(ZoneKind::Battlefield),
                    MoveSelf::Discard => cx.s().obj(spell).zone == Zone::hand(player),
                    MoveSelf::Library(_) => !cx.s().obj(spell).zone.is(ZoneKind::PhasedOut),
                };
                (payable && !(step.has_random_element() && has_nonrandom)).then_some(i)
            }
            SpellPayment::Mana { .. } => Some(i),
            SpellPayment::Reducer(object) => (controls(*object) && !cx.s().obj(*object).tapped).then_some(i),
            SpellPayment::Permanent { cost, objects, .. } => {
                let p = cost.permanents?;
                let conflicts = !objects.is_empty() && !cost.tap_permanents && remaining.iter().any(|other| matches!(other,
                    SpellPayment::Permanent { cost: other_cost, objects: other_objects, .. }
                    if other_cost.tap_permanents && other_objects.iter().any(|id| objects.contains(id))));
                let eligible = |id: ObjectId| controls(id)
                    && (!cost.tap_permanents || !cx.s().obj(id).tapped)
                    && (!p.tapped || cx.s().obj(id).tapped)
                    && pays_permanents(cx, cost, &p, &asker, id, scope.paid_for());
                // A choice made at payment never takes a permanent another step of the payment already chose (enlist's
                // creature to tap, CR 702.154a): moved or tapped first, it would leave that step unpayable and the whole
                // payment taken back with nothing asked (CR 601.2h, 508.1j). That step goes first instead.
                let reserved = reserved_by_others(remaining, i);
                let can_pay = if objects.is_empty() { cx.s().battlefield().iter().copied().filter(|&id| !reserved.contains(&id) && eligible(id)).count() >= p.count as usize }
                    else { objects.iter().copied().all(eligible) };
                (!conflicts && can_pay).then_some(i)
            }
        }}).collect();
        if eligible.is_empty() { return Err(Stop::Cancel); }
        // Whether the payer chose this step to be paid before the others still to pay (CR 601.2h), or the order was left
        // to the engine as one that cannot matter.
        let mut asked = false;
        let position = if eligible.len() == 1 { 0 } else if !order_matters(cx, player, spell, scope, &taken, remaining, &eligible) {
            canonical_step(remaining, &eligible, helpers.x_mana.color_words && owed.x_part() > 0)
        } else {
            asked = true;
            let choices = eligible.iter().map(|&i| { let (spell, scope) = remaining[i].context(spell, scope); let name = cx.chars(spell).name; let source_text = source_label(cx, scope, permission, name, remaining[i].source_text()); match &remaining[i] {
                SpellPayment::Life { amount, .. } => CostPaymentChoice { label: format!("Pay {amount} life — {source_text}"), objects: Vec::new(), kind: CostPaymentKind::Life },
                SpellPayment::Energy { amount, .. } => CostPaymentChoice { label: format!("Pay {amount} energy — {source_text}"), objects: Vec::new(), kind: CostPaymentKind::Energy },
                SpellPayment::CountersAmong { cost, .. } => CostPaymentChoice { label: format!("Remove {} counters — {source_text}", cost.remove_counters_among.expect("counter component").count), objects: Vec::new(), kind: CostPaymentKind::Counters },
                SpellPayment::Blight { count, .. } => CostPaymentChoice { label: format!("Blight {count} — {source_text}"), objects: Vec::new(), kind: CostPaymentKind::Counters },
                SpellPayment::ZoneExile { cost, part, .. } => {
                    let action = match part {
                        CostPart::GraveyardExile => format!(
                            "Exile {} card{} from {}graveyard",
                            cost.exile_from_graveyard,
                            if cost.exile_from_graveyard == 1 { "" } else { "s" },
                            if cost.exile_from_a_graveyard { "a single " } else { "" }
                        ),
                        CostPart::HandExile => {
                            let n = cost.exile_from_hand.expect("hand exile component").0;
                            format!("Exile {n} card{} from hand", if n == 1 { "" } else { "s" })
                        }
                        _ => unreachable!("no other part exiles from a zone here"),
                    };
                    CostPaymentChoice { label: format!("{action} — {source_text}"), objects: Vec::new(), kind: CostPaymentKind::Exile }
                },
                SpellPayment::HandForLess { announced, .. } => {
                    let n = announced.chosen.len();
                    CostPaymentChoice { label: format!("Exile {n} card{} from hand — {source_text}", if n == 1 { "" } else { "s" }), objects: announced.chosen.to_vec(), kind: CostPaymentKind::Exile }
                }
                SpellPayment::Discard { cost, .. } => {
                    let action = if cost.discard_hand { "Discard your hand".to_owned() }
                        else if cost.discard_at_random > 0 { format!("Discard {} card(s) at random", cost.discard_at_random) }
                        else { let n = cost.discard.count(); format!("Discard {n} card{}", if n == 1 { "" } else { "s" }) };
                    CostPaymentChoice { label: format!("{action} — {source_text}"), objects: Vec::new(), kind: CostPaymentKind::Discard }
                },
                SpellPayment::Variable { cost, amount, .. } => {
                    let variable = cost.variable.expect("variable component");
                    let (action, kind) = match variable {
                        VariableCost::SacrificeX(_) | VariableCost::SacrificeAnyNumber { .. } => (format!("Sacrifice {amount} permanent{}", if *amount == 1 { "" } else { "s" }), CostPaymentKind::Sacrifice),
                        VariableCost::TapX(_) => (format!("Tap {amount} permanent{}", if *amount == 1 { "" } else { "s" }), CostPaymentKind::Tap),
                        VariableCost::SacrificeWithPowerX(_) => (format!("Sacrifice a permanent with power {amount} or greater"), CostPaymentKind::Sacrifice),
                        VariableCost::SacrificeOneOrMore(_) => ("Sacrifice one or more permanents".into(), CostPaymentKind::Sacrifice),
                        VariableCost::ExileFromGraveyardWithTypes(n) => (format!("Exile cards with {n} card types"), CostPaymentKind::Exile),
                        VariableCost::ExileAnyNumber(_) => ("Exile chosen objects".into(), CostPaymentKind::Exile),
                        VariableCost::Measured(m) => (measured_label(m, *amount), match m.take {
                            CostTake::Sacrifice => CostPaymentKind::Sacrifice,
                            CostTake::ExilePermanents | CostTake::ExileFromGraveyard => CostPaymentKind::Exile,
                            CostTake::Discard => CostPaymentKind::Discard,
                        }),
                        VariableCost::DiscardOneOrMore(_) => ("Discard one or more cards".into(), CostPaymentKind::Discard),
                        _ => unreachable!("other variable costs are not scheduled here"),
                    };
                    CostPaymentChoice { label: format!("{action} — {source_text}"), objects: Vec::new(), kind }
                },
                SpellPayment::ChooseObject { cost, .. } => {
                    let label = cost.choose.expect("choose component").1;
                    CostPaymentChoice { label: format!("Choose {label} — {source_text}"), objects: Vec::new(), kind: CostPaymentKind::Choose }
                },
                SpellPayment::Behold { cost, .. } => {
                    let (n, _, quality) = cost.behold.expect("behold component");
                    CostPaymentChoice { label: format!("Behold {n} {quality}{} — {source_text}", if cost.behold_exile && n == 1 { " and exile it" } else if cost.behold_exile { " and exile them" } else { "" }), objects: Vec::new(), kind: CostPaymentKind::Behold }
                },
                SpellPayment::Part { part, .. } => CostPaymentChoice {
                    label: format!("{} — {source_text}", (part.rule.words)(cx, &scope.paying(spell, player, part, &in_order))),
                    objects: Vec::new(),
                    kind: part_kind(&part.rule.does).0,
                },
                SpellPayment::SourceCounters { action, .. } => {
                    let label = match action {
                        SourceCounters::Remove(kind, n) => format!("Remove {n} {} counter{} from {name} — {source_text}", kind.name(), if *n == 1 { "" } else { "s" }),
                        SourceCounters::RemoveVariable(kind, n) => format!("Remove {n} {} counter{} from {name} — {source_text}", kind.name(), if *n == 1 { "" } else { "s" }),
                        SourceCounters::Put(kind, n) => format!("Put {n} {} counter{} on {name} — {source_text}", kind.name(), if *n == 1 { "" } else { "s" }),
                        SourceCounters::Loyalty(change) => format!("Pay loyalty {change:+} — {source_text}"),
                        SourceCounters::RemoveAny => format!("Remove a counter from {name} — {source_text}"),
                    };
                    CostPaymentChoice { label, objects: vec![spell], kind: CostPaymentKind::Counters }
                },
                SpellPayment::Craft { .. } => CostPaymentChoice { label: format!("Exile {name} and craft materials — {source_text}"), objects: vec![spell], kind: CostPaymentKind::Exile },
                SpellPayment::ExertSelf { .. } => CostPaymentChoice { label: format!("Exert {name} — {source_text}"), objects: vec![spell], kind: CostPaymentKind::Exert },
                SpellPayment::RevealSecret { .. } => CostPaymentChoice { label: format!("Reveal the creature type you chose — {source_text}"), objects: Vec::new(), kind: CostPaymentKind::Reveal },
                SpellPayment::UnattachSelf { .. } => CostPaymentChoice { label: format!("Unattach {name} — {source_text}"), objects: vec![spell], kind: CostPaymentKind::Unattach },
                SpellPayment::TapSelf { .. } => CostPaymentChoice { label: format!("Tap {name} — {source_text}"), objects: vec![spell], kind: CostPaymentKind::Tap },
                SpellPayment::TapGranter { object, .. } => CostPaymentChoice { label: format!("Tap {} — {source_text}", cx.chars(*object).name), objects: vec![*object], kind: CostPaymentKind::Tap },
                SpellPayment::SacrificeSelf { object, .. } => CostPaymentChoice { label: format!("Sacrifice {} — {source_text}", cx.chars(*object).name), objects: vec![*object], kind: CostPaymentKind::Sacrifice },
                SpellPayment::MoveSelf { action, .. } => {
                    let (description, kind) = match action {
                        MoveSelf::Return => (format!("Return {name} to hand"), CostPaymentKind::Return),
                        MoveSelf::Exile => (format!("Exile {name}"), CostPaymentKind::Exile),
                        MoveSelf::ExileGranter(id) => (format!("Exile {}", cx.chars(*id).name), CostPaymentKind::Exile),
                        MoveSelf::Discard => (format!("Discard {name}"), CostPaymentKind::Discard),
                        MoveSelf::Library(place) => (match place {
                            LibraryPlace::Top => format!("Put {name} on top of its owner's library"),
                            LibraryPlace::Bottom => format!("Put {name} on the bottom of its owner's library"),
                            LibraryPlace::BottomInRandomOrder => format!("Put {name} on the bottom of its owner's library in random order"),
                            LibraryPlace::ShuffledIn => format!("Shuffle {name} into its owner's library"),
                            LibraryPlace::FromTop(n) => format!("Put {name} {n} cards below the top of its owner's library"),
                        }, CostPaymentKind::Library),
                    };
                    let object = match action { MoveSelf::ExileGranter(id) => *id, _ => spell };
                    CostPaymentChoice { label: format!("{description} — {source_text}"), objects: vec![object], kind }
                },
                SpellPayment::Mana { .. } => CostPaymentChoice { label: format!("Pay mana — cost of {name}"), objects: Vec::new(), kind: CostPaymentKind::Mana },
                SpellPayment::Reducer(object) => CostPaymentChoice { label: format!("Tap {} — cost of {name}", cx.chars(*object).name), objects: vec![*object], kind: CostPaymentKind::Tap },
                SpellPayment::Permanent { cost, objects, .. } => {
                    let verb = if cost.tap_permanents { "Tap" } else {
                        match cost.permanents.expect("a permanent component").action {
                            PermanentAction::Sacrifice => "Sacrifice",
                            PermanentAction::ReturnToHand | PermanentAction::BeamUp => "Return to hand",
                            PermanentAction::Exile => "Exile",
                        }
                    };
                    let names = if objects.is_empty() {
                        let count = cost.permanents.expect("a permanent component").count;
                        format!("{count} permanent{}", if count == 1 { "" } else { "s" })
                    } else { objects.iter().map(|&id| cx.chars(id).name).collect::<Vec<_>>().join(", ") };
                    let kind = if cost.tap_permanents { CostPaymentKind::Tap } else { match cost.permanents.expect("a permanent component").action {
                        PermanentAction::Sacrifice => CostPaymentKind::Sacrifice,
                        PermanentAction::ReturnToHand | PermanentAction::BeamUp => CostPaymentKind::Return,
                        PermanentAction::Exile => CostPaymentKind::Exile,
                    }};
                    CostPaymentChoice { label: format!("{verb} {names} — {source_text}"), objects: objects.to_vec(), kind }
                }
            }}).collect();
            match cx.ask_core(player, RequestKind::ChooseCostPayment { source: spell, choices }, true)? {
                Answer::CostPayment(index) => index,
                _ => return Err(Stop::Cancel),
            }
        };
        let step = remaining.remove(eligible[position]);
        let (spell, scope) = step.context(spell, scope);
        let asker = step.asker(spell, scope, player);
        // What the other steps still to pay chose already (`reserved_by_others`), which this one may not take.
        let reserved: Vec<ObjectId> = reserved_by_others(remaining, usize::MAX);
        // Whether a part that would make hidden information known may wait for the commit (`Later`): nothing still to be paid
        // after it could tell (`blocks`).
        // A step the payer chose to pay first is not paid after one still to pay that puts cards into a graveyard or a
        // library it puts cards into too: the order they arrive in is theirs (CR 404.2, 401.1). Where the engine chose the
        // order, it pays this part last.
        let wait = |cx: &Cx, taken: &[ObjectId], remaining: &[SpellPayment<'_>], moves: &Moves| {
            let ordered = if asked { moves.writes & (FOOT_GRAVEYARD | FOOT_LIBRARY) } else { 0 };
            defers && !remaining.iter().any(|r| blocks(cx, player, spell, scope, taken, moves, r, mana)
                || ordered != 0 && footprint(cx, player, spell, scope, taken, r).writes & ordered != 0)
        };
        match step {
            // Life a replacement effect would make another event (Ashiok, Wicked Manipulator's exile of the top of the
            // library, CR 119.4, 614.1a) is paid as the rest is committed.
            SpellPayment::Life { amount, .. } if defers && !crate::replace::paying_life_replacers(cx, player, amount).is_empty() => {
                let wait = wait(cx, &taken, remaining, &Moves::replaced_life(crate::replace::paying_life_replacers(cx, player, amount)));
                pay_or_defer(cx, later, Later::Life { player, amount }, wait)?;
            }
            SpellPayment::Life { amount, .. } => { ops::pay_life(cx, player, life_paid(amount)); }
            SpellPayment::Energy { amount, .. } => { ops::pay_energy(cx, player, amount); }
            SpellPayment::CountersAmong { origin, component, cost, .. } => {
                let taken = choose_counters_among_by(cx, player, spell, cost, scope.by())?;
                pay_counters_among(cx, &taken);
                let mut objects = Vec::new();
                for (object, _, n) in taken {
                    if n > 0 && !objects.contains(&object) {
                        objects.push(object);
                        scope.record(cx, spell, object, origin, component, CostPart::CountersAmong);
                    }
                }
            }
            SpellPayment::Blight { origin, component, cost, .. } => {
                let chosen = choose_blight(cx, player, spell, cost, x)?;
                pay_blight(cx, player, cost, chosen, x);
                if let Some(object) = chosen { scope.record(cx, spell, object, origin, component, CostPart::Blight); }
            }
            SpellPayment::ZoneExile { origin, component, cost, part, .. } if defers && part == CostPart::HandExile => {
                let selected = choose_hand_exiles(cx, player, spell, &cost, scope.by(), &taken)?;
                taken.extend_from_slice(&selected);
                let wait = wait(cx, &taken, remaining, &Moves::of(cx, &selected, FOOT_EXILE));
                pay_or_defer(cx, later, Later::Exile { spell, scope, cards: selected, origin, component, part }, wait)?;
            }
            SpellPayment::HandForLess { origin, cost, announced, .. } => {
                let selected = confirm_hand_exiles(cx, player, spell, cost, announced.chosen, announced.could, &taken)?;
                taken.extend_from_slice(&selected);
                let wait = wait(cx, &taken, remaining, &Moves::of(cx, &selected, FOOT_EXILE));
                pay_or_defer(cx, later, Later::Exile { spell, scope, cards: selected, origin, component: 0, part: CostPart::HandExile }, wait)?;
            }
            SpellPayment::ZoneExile { origin, component, cost, part, .. } => {
                let selected = if part == CostPart::HandExile { choose_hand_exiles(cx, player, spell, &cost, scope.by(), &taken)? }
                    else { choose_exiles_by(cx, player, spell, &cost, &taken, scope.by())? };
                // What an ability's cost exiles is exiled with the object whose ability it is (CR 607.2a), where a linked
                // ability that says "exiled with it" finds it.
                match scope.linked() {
                    Some(by) => { ops::exile_with(cx, &selected, by, false); }
                    None => { pay_exiles(cx, &selected); }
                }
                for object in selected {
                    taken.push(object);
                    scope.record(cx, spell, object, origin, component, part);
                }
            }
            SpellPayment::Discard { origin, component, cost, part, .. } => {
                // "Discard your hand" discards what the parts still to be carried out leave of it (CR 601.2h: paid after them).
                let apart: Vec<ObjectId> = if cost.discard_hand { taken.iter().copied().filter(|id| !moving.contains(id)).collect() } else { taken.clone() };
                let mut discarded = choose_discards_apart(cx, player, spell, &cost, scope.by(), &apart)?;
                discarded.cards.retain(|id| !moving.contains(id));
                taken.extend_from_slice(&discarded.cards);
                if defers {
                    let wait = wait(cx, &taken, remaining, &Moves::of(cx, &discarded.cards, FOOT_GRAVEYARD));
                    pay_or_defer(cx, later, Later::Discard { spell, scope, cards: discarded, origin, component, part }, wait)?;
                } else {
                    pay_discards(cx, &discarded);
                    for object in discarded.cards {
                        scope.record(cx, spell, object, origin, component, part);
                    }
                }
            }
            SpellPayment::Variable { origin, component, cost, amount, .. } => {
                if let Some(VariableCost::TapX(filter)) = cost.variable {
                    let candidates = tap_x_candidates(cx, spell, player, filter, cost.tap, scope.by());
                    let selected = ask_cards(cx, player, spell, Purpose::TapToPay, candidates, amount as usize, false)?;
                    let tapped = ops::tap_together_with(cx, &mut Vec::new(), &selected, player);
                    if tapped.len() != selected.len() { return Err(Stop::Cancel); }
                    for object in tapped { scope.record(cx, spell, object, origin, component, CostPart::Variable); }
                    return Ok(false);
                }
                // An ability's "sacrifice one or more" announced how many with its X (`activate`): that many are chosen.
                let paying = match (scope, cost.variable) {
                    (PaymentScope::Ability { .. }, Some(VariableCost::SacrificeOneOrMore(filter))) => Cost { variable: Some(VariableCost::SacrificeX(filter)), ..*cost },
                    _ => *cost,
                };
                let (sacrifices, exiles, discards) = choose_variable_by(cx, player, spell, &paying, amount, scope.paid_for(), &taken, scope.by())?;
                if matches!(scope, PaymentScope::Resolution { .. }) {
                    paid.variable = Some(count_u32(sacrifices.len() + exiles.len() + discards.cards.len()));
                }
                if origin != CostOrigin::CastingWay && matches!(cost.variable, Some(VariableCost::SacrificeOneOrMore(_))) {
                    paid.variable = Some(count_u32(sacrifices.len()));
                }
                let all: Vec<ObjectId> = sacrifices.iter().chain(&exiles).chain(&discards.cards).copied().collect();
                taken.extend_from_slice(&all);
                let part = Later::Variable { player, spell, scope, sacrifices, exiles, discards, origin, component };
                if defers && all.iter().any(|&id| hidden(cx, id)) {
                    let to = match cost.variable {
                        Some(VariableCost::DiscardOneOrMore(_) | VariableCost::Measured(MeasuredCost { take: CostTake::Discard, .. })) => FOOT_GRAVEYARD,
                        _ => FOOT_GRAVEYARD | FOOT_EXILE,
                    };
                    let wait = wait(cx, &taken, remaining, &Moves::of(cx, &all, to));
                    pay_or_defer(cx, later, part, wait)?;
                } else {
                    part.run(cx)?;
                }
            }
            SpellPayment::ChooseObject { origin, component, declaration, cost, .. } => {
                let object = choose_object(cx, player, spell, cost, scope.by(), matches!(scope, PaymentScope::Spell))?.ok_or(Stop::Cancel)?;
                if let Some(at) = scope.item(cx, spell) {
                    let mut item = cx.s().stack[at];
                    let old_count = chosen_object_members.len();
                    let existing = cx.s().members(item.members);
                    // A spell's first data[0] members are splice cards; preserve that prefix so the copied text and
                    // targets remain intact. Cost choices follow it and precede any cards revealed to pay costs.
                    let splice_count = if item.kind == StackKind::Spell { (item.data[0] as usize).min(existing.len()) } else { 0 };
                    let mut members = existing[..splice_count].to_vec();
                    let tail = existing.iter().skip(splice_count + old_count).copied().collect::<Vec<_>>();
                    chosen_object_members.push((declaration, object));
                    chosen_object_members.sort_by_key(|&(position, _)| position);
                    members.extend(chosen_object_members.iter().map(|&(_, id)| id));
                    members.extend(tail);
                    item.members = cx.st().members_push(&members);
                    cx.st().stack_set(at, item);
                }
                scope.record(cx, spell, object, origin, component, CostPart::Choose);
            }
            SpellPayment::Behold { origin, component, cost, .. } => {
                let (selected, announced) = choose_behold_apart(cx, player, spell, cost, &taken, &moving, scope.by())?;
                if let Some(announced) = announced && let Some(at) = scope.item(cx, spell) {
                    paid.beheld_type = Some(announced);
                    let mut item = cx.s().stack[at];
                    item.choice = StackItem::announce_type(announced);
                    cx.st().stack_set(at, item);
                }
                if cost.behold_exile { taken.extend_from_slice(&selected); }
                let hides = selected.iter().any(|&id| hidden(cx, id));
                let moves = if cost.behold_exile { Moves::of(cx, &selected, FOOT_EXILE) } else { Moves { reads: 0, writes: 0, needs: Vec::new() } };
                let part = Later::Behold { player, spell, scope, exile: cost.behold_exile, cards: selected, origin, component };
                if defers && hides {
                    let wait = wait(cx, &taken, remaining, &moves);
                    pay_or_defer(cx, later, part, wait)?;
                } else {
                    part.run(cx)?;
                }
            }
            // The part's own functions say what it may take now and pay it; the order, what waits for the commit, the
            // take-back and the receipts are the core's.
            SpellPayment::Part { origin, component, place, part, .. } => {
                let cards = choose_part(cx, scope.paid_for(), &scope.paying(spell, player, &part, &in_order), &part)?;
                let does = part.rule.does;
                // The library's cards are taken by where they lie ("exile the top card"), so `pay` finds them itself.
                let library = does.from.0 & FOOT_LIBRARY;
                let mut moves = Moves { reads: library, writes: 0, needs: Vec::new() };
                if does.act == pay::Act::Remove {
                    taken.extend_from_slice(&cards);
                    moves.writes = Moves::of(cx, &cards, does.to.0).writes | library;
                }
                // A card of a hand or a library shown or moved, and a face-down one moved, tells what it is.
                let hides = matches!(does.act, pay::Act::Remove | pay::Act::Nothing) && (library != 0 || cards.iter().any(|&id| hidden(cx, id)));
                let part = Later::Part { player, spell, scope, part, cards, origin, component, place };
                if defers && hides {
                    let wait = wait(cx, &taken, remaining, &moves);
                    pay_or_defer(cx, later, part, wait)?;
                } else {
                    part.run(cx)?;
                }
            }
            SpellPayment::SourceCounters { origin, component, action, .. } => {
                let part = match action {
                    SourceCounters::Remove(kind, n) => { counters::remove(cx, spell, kind, n as i32); CostPart::RemoveSourceCounters }
                    SourceCounters::RemoveVariable(kind, n) => { counters::remove(cx, spell, kind, n as i32); CostPart::VariableSourceCounters }
                    SourceCounters::Put(kind, n) => { counters::put(cx, spell, kind, n as i32, player, counters::How::Cost); CostPart::PutSourceCounters }
                    SourceCounters::Loyalty(change) => {
                        let turn = cx.s().turn.number;
                        cx.st().update_obj(spell, |o| o.loyalty_turn = turn);
                        if change > 0 { counters::put(cx, spell, CounterKind::Loyalty, change as i32, player, counters::How::Cost); }
                        else if change < 0 { counters::remove(cx, spell, CounterKind::Loyalty, -change as i32); }
                        CostPart::Loyalty
                    }
                    SourceCounters::RemoveAny => {
                        let kind = counters::choose_kind(cx, player, spell, spell, true)?.ok_or(Stop::Cancel)?;
                        counters::remove(cx, spell, kind, 1);
                        CostPart::RemoveAnySourceCounter
                    }
                };
                scope.record(cx, spell, spell, origin, component, part);
            }
            SpellPayment::Craft { origin, component, cost, .. } => {
                let materials = choose_materials(cx, player, spell, cost, scope.by())?;
                pay_materials(cx, spell, &materials);
                scope.record(cx, spell, spell, origin, component, CostPart::CraftSource);
                for object in materials { scope.record(cx, spell, object, origin, component, CostPart::CraftMaterial); }
            }
            SpellPayment::ExertSelf { origin, component, .. } => {
                ops::exert(cx, spell, player);
                scope.record(cx, spell, spell, origin, component, CostPart::ExertSelf);
            }
            SpellPayment::RevealSecret { .. } => {
                // The type is told to everyone with the ability put on the stack (CR 601.2h): it goes with the ability, which the
                // permanent's sacrifice, paid after it, no longer reads it from (CR 400.7, 608.2h). It is read now and told as
                // the activation is committed (`Later`, the owner's ruling of 2026-11-21): a hidden choice is not shown while
                // the activation may still be given up. No step reads what it tells, so it always waits.
                let (revealed, _) = secret_type_of(cx, spell, scope.by()).ok_or(Stop::Cancel)?;
                let PaymentScope::Ability { serial, .. } = scope else { return Err(Stop::Cancel) };
                let wait = wait(cx, &taken, remaining, &Moves { reads: 0, writes: 0, needs: Vec::new() });
                pay_or_defer(cx, later, Later::RevealSecret { serial, revealed }, wait)?;
            }
            SpellPayment::UnattachSelf { origin, component, .. } => {
                ops::unattach(cx, spell);
                scope.record(cx, spell, spell, origin, component, CostPart::UnattachSelf);
            }
            SpellPayment::TapSelf { origin, component, .. } => {
                if matches!(scope, PaymentScope::Ability { .. }) && let Some(at) = scope.item(cx, spell) {
                    let mut current = cx.s().stack[at];
                    current.tapped_since = cx.g.log.len() as u32;
                    cx.st().stack_set(at, current);
                }
                if matches!(scope, PaymentScope::ManaAbility { .. }) {
                    let head = cx.g.log.len() as u32;
                    if let Some(interval) = &mut cx.g.mana_interval { interval.tapped_since = head; }
                }
                if !ops::tap_quietly(cx, spell) { return Err(Stop::Cancel); }
                cx.emit(Event::Tapped { permanent: spell, player });
                scope.record(cx, spell, spell, origin, component, CostPart::TapSelf);
            }
            SpellPayment::TapGranter { origin, component, object, .. } => {
                if !ops::tap_quietly(cx, object) { return Err(Stop::Cancel); }
                cx.emit(Event::Tapped { permanent: object, player });
                scope.record(cx, spell, object, origin, component, CostPart::Granter);
            }
            SpellPayment::SacrificeSelf { origin, component, object, part, .. } => {
                if let PaymentScope::ManaAbility { colors: Some((which, color, colorless)), .. } = scope && which == component {
                    paid.adds_nothing = Some(sacrificed_names(cx, &[object], color, colorless)?);
                }
                let part = Later::SacrificeSelf { player, spell, scope, object, origin, component, part };
                // A face-down permanent is revealed as it leaves the battlefield (CR 708.9).
                if defers && hidden(cx, object) {
                    let wait = wait(cx, &taken, remaining, &Moves::of(cx, &[object], FOOT_GRAVEYARD));
                    pay_or_defer(cx, later, part, wait)?;
                } else {
                    part.run(cx)?;
                }
            }
            SpellPayment::MoveSelf { origin, component, action, .. } => {
                let with = if matches!(action, MoveSelf::Exile) { helpers.exiled_with_source.to_vec() } else { Vec::new() };
                let part = Later::MoveSelf { player, spell, scope, action, with, origin, component };
                // A card leaving a hand or a library, or face down, or put into a library (CR 734.1), shows what it is.
                let moved = part.moving();
                if defers && (matches!(action, MoveSelf::Library(_)) || moved.iter().any(|&id| hidden(cx, id))) {
                    let to = match action {
                        MoveSelf::Return => FOOT_HAND,
                        MoveSelf::Exile | MoveSelf::ExileGranter(_) => FOOT_EXILE,
                        MoveSelf::Discard => FOOT_GRAVEYARD,
                        MoveSelf::Library(_) => FOOT_LIBRARY,
                    };
                    let wait = wait(cx, &taken, remaining, &Moves::of(cx, &moved, to));
                    pay_or_defer(cx, later, part, wait)?;
                } else {
                    part.run(cx)?;
                }
            }
            SpellPayment::Mana { .. } => return Ok(true),
            SpellPayment::Reducer(object) => {
                if !ops::tap_quietly(cx, object) { return Err(Stop::Cancel); }
                cx.emit(Event::Tapped { permanent: object, player });
            }
            SpellPayment::Permanent { origin, component, cost, objects, combat_attackers, .. } => {
                let selected = if objects.is_empty() {
                    let choose = |cx: &mut Cx| choose_permanents_apart(cx, player, asker.source, cost, scope.paid_for(), asker.by, &reserved);
                    // One a static ability applied is chosen in that ability's text (`SpellPayment::asker`).
                    if matches!(origin, CostOrigin::Imposed(_)) { cx.own_text(false, choose)? } else { choose(cx)? }
                } else { objects.to_vec() };
                if let PaymentScope::ManaAbility { colors: Some((which, color, colorless)), .. } = scope && which == component
                    && !cost.tap_permanents && cost.permanents.is_some_and(|p| p.action == PermanentAction::Sacrifice) {
                    paid.adds_nothing = Some(sacrificed_names(cx, &selected, color, colorless)?);
                }
                if origin == CostOrigin::CastingWay {
                    if paid.attacking.is_none() {
                        paid.attacking = selected.first().and_then(|id| cx.s().attackers.iter().find(|a| a.id == *id)).map(|a| a.target);
                    }
                    way_paid.extend(selected.iter().copied().map(|id| (component, id)));
                }
                // A permanent spell's cost exile is linked to the spell, so to the permanent it becomes (CR 607.2q,
                // `ExileLink::is_by_in`); an instant's or sorcery's is not, a spell being no ability (CR 607.2a).
                let exiled_by = match scope {
                    PaymentScope::Spell if { let chars = cx.chars(spell); !chars.is(CardType::Instant) && !chars.is(CardType::Sorcery) } => {
                        Some(Query::text_linked(cx, spell))
                    }
                    _ => scope.linked(),
                };
                let scopes: Vec<PaymentScope> = (0..selected.len()).map(|index| match (scope, combat_attackers.and_then(|a| a.get(index)).copied()) {
                    (PaymentScope::Combat { payment, payer, by, .. }, Some(attacker)) => PaymentScope::Combat { payment, payer, attacker, by },
                    _ => scope,
                }).collect();
                // A face-down permanent sacrificed, exiled or returned is revealed as it leaves the battlefield (CR 708.9).
                let hides = !cost.tap_permanents && selected.iter().any(|&id| hidden(cx, id));
                let moves = Moves::of(cx, &selected, FOOT_GRAVEYARD | FOOT_EXILE | FOOT_HAND);
                let part = Later::Permanents { player, spell, cost: *cost, chosen: selected, exiled_by, origin, component, scopes };
                if defers && hides {
                    let wait = wait(cx, &taken, remaining, &moves);
                    pay_or_defer(cx, later, part, wait)?;
                } else {
                    part.run(cx)?;
                }
            }
        }
        Ok(false)
    };
    while !remaining.is_empty() {
        // What each step did that may not be reversed puts the action past taking back (`takeback::paid`, CR 734.1).
        let from = cx.g.log.len();
        let mana = pay_next(cx, &mut remaining)?;
        crate::takeback::paid(cx.g, from);
        if mana {
            if remaining.is_empty() {
                (paid.spent, paid.restrictions) = pay_mana_used(cx, player, spell, owed, helpers, scope, None)?;
            } else {
                let mut checkpoint = |cx: &mut Cx, tapped: &mut Vec<Event>, helper_receipts: &mut Vec<(ObjectId, CostPart)>, delved: &mut Vec<ObjectId>| -> R<bool> {
                    if !tapped.is_empty() || !delved.is_empty() {
                        let objects = tapped.iter().filter_map(|event| match event { Event::Tapped { permanent, .. } => Some(*permanent), _ => None }).chain(delved.iter().copied()).collect();
                        let name = cx.chars(spell).name;
                        let choices = vec![
                            CostPaymentChoice { label: format!("Continue paying mana — cost of {name}"), objects: Vec::new(), kind: CostPaymentKind::Mana },
                            CostPaymentChoice { label: format!("Commit selected helper payments — cost of {name}"), objects, kind: CostPaymentKind::CommitHelpers },
                        ];
                        match cx.ask_core(player, RequestKind::ChooseCostPayment { source: spell, choices }, true)? {
                            Answer::CostPayment(0) => return Ok(true),
                            Answer::CostPayment(1) => {
                                commit_mana_helpers(cx, spell, scope, tapped, helper_receipts, delved);
                            }
                            _ => return Err(Stop::Cancel),
                        }
                    }
                    remaining.push(SpellPayment::Mana { by_life });
                    loop {
                        let from = cx.g.log.len();
                        let mana = pay_next(cx, &mut remaining)?;
                        crate::takeback::paid(cx.g, from);
                        if mana { break; }
                    }
                    Ok(!remaining.is_empty())
                };
                (paid.spent, paid.restrictions) = pay_mana_used(cx, player, spell, owed, helpers, scope, Some(&mut checkpoint))?;
            }
            crate::takeback::paid(cx.g, from);
        }
    }
    drop(pay_next);
    // The permanents an ability's cost took are in declaration order, even when the payer chose a different payment order.
    // Provenance-specific receipts retain each component separately.
    way_paid.sort_by_key(|(component, _)| *component);
    paid.members = way_paid.into_iter().map(|(_, id)| id).collect();
    // Each way to forage paid is a forage (CR 701.61a), recorded as the whole payment is made.
    let forages = usize::from(cost.forage) + extra.iter().filter(|(_, part)| part.forage).count() + options.iter().filter(|(_, part, _)| part.forage).count();
    for _ in 0..forages {
        cx.emit(Event::Foraged { player, by: spell });
    }
    // Each waterbend cost paid is a waterbend (CR 701.67c), however it was paid, tapping nothing included.
    for _ in 0..helpers.waterbends {
        cx.emit(Event::Bent { player, bending: Bending::Water });
    }
    Ok(paid)
}

/// Pays `bill`, all there is to an action's paying, and commits it: the symbols a static ability lets be paid with life are
/// announced, the mana abilities have their window (CR 601.2g), then every part is paid (CR 601.2h), and what that chose that would
/// show a hidden card is carried out. A spell's and an ability's payment does more between these.
pub(crate) fn pay_bill(cx: &mut Cx, bill: &Bill) -> R<Paid> {
    let mut mana = bill.mana;
    let life = bill.helpers.life;
    let symbol_life = announce_symbol_life(cx, bill.player, bill.source, &mut mana, bill.helpers.purpose, None, life, true)?;
    let mut helpers = Helpers { life: life + symbol_life.life, symbol_life, ..*bill.helpers };
    if !mana.is_zero() {
        mana_activation_window(cx, bill.player, bill.source, mana, &helpers, 0)?;
    }
    helpers.abilities_closed = true;
    let mut later = Deferred::default();
    let paid = pay_scheduled_costs(cx, &Bill { mana, helpers: &helpers, ..*bill }, &mut later)?;
    commit(cx, &mut later)?;
    Ok(paid)
}

/// Pays the total cost to attack (CR 508.1h-j) or to block (CR 509.1d-f) as it was locked in, though a permanent asking for some of
/// it leaves while mana is being made: `total`, its mana, and `fixed`, what else it asks for each creature. `Stop::Cancel` when the
/// player gives it up. It contains {X} where a cost to attack or block in it does (CR 107.3c: Sphere of Safety's "{X} for each of
/// those creatures, where X is ..."), its {X} symbols kept and its X already among the generic mana (`ManaCost::defined_x`): the
/// mana for costs that contain {X} may pay it (CR 106.6), and the total is paid as the generic mana it comes to.
pub(crate) fn pay_combat_costs(cx: &mut Cx, player: PlayerId, source: ObjectId, mut total: ManaCost, fixed: &[static_rules::LockedAttackPayment], attackers: &[ObjectId], blockers: &[ObjectId]) -> R<()> {
    let purpose = Paying::Other { x_cost: total.x > 0 };
    total.x = 0;
    let life = if total.has_phyrexian() { announce_life_for(cx, player, source, &mut total, AnyMana::No, None, Some(purpose), true)? } else { 0 };
    if total.twobrid != [0; 5] {
        announce_twobrids_for(cx, player, source, &mut total, AnyMana::No, Some(purpose), None)?;
    }
    let payment = cx.g.log.len() as u32;
    if !fixed.is_empty() {
        cx.record(Event::CombatPaymentBegan { payment, payer: player });
    }
    let scope = PaymentScope::Combat { payment, payer: player, attacker: ObjectId::NONE, by: None };
    let helpers = Helpers { attackers, blockers, purpose, life, ..Helpers::NONE };
    pay_bill(cx, &Bill { life, combat: fixed, ..Bill::of(player, source, scope, &Cost::NONE, total, &helpers) })?;
    Ok(())
}

#[cfg(test)]
#[path = "../pay_part_tests.rs"]
mod pay_part_tests;
