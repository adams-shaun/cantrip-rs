//! All the mana a player has to pay with (`Available`, advice for CR 601.2g-h): the pool, and what each source could add, with what
//! its use takes.

use cantrip_api::*;

use crate::{Cx, later_boards as later, static_rules};
use crate::activate::{
    ability_text, ability_words, activated, activation_permitted, activation_source, activations_left, cost_asker, instance_nth,
    limit_reached,
};
use crate::cast::cost::{at_least, change_any, cost_change_sources, mana_activation_cost, phyrexian_with_life};
use crate::cast::payable::{pay_with_grantors, spell_x_cost};
use crate::layers;
use crate::mana::search::{ANY_COLOR, any_types, Demand, spent_as, Supply};
use crate::mana::yields::{effect_productions_as, producible_types};
use crate::pay::mana::{ability_payment, restriction_from, spell_payment};
use crate::pay::offer::{
    can_pay_other_as, imposed_any, imposed_payable, Judged, life_by_payment, mana_ability_payable, takes_a_permanent,
};
use crate::pay::parts::{
    atomic_costs, graveyard_exiles, life_fixed, life_restricted, parts_of, payable_life_for, pays_permanents,
    source_counter_x_cost,
};
use crate::pay::window::{ManaWindow, UnderWay};
use crate::special::{granted_special_actions, SPECIAL_ACTION_LIMIT};

/// Whether `player` could pay `total`, a declaration's total cost to attack (CR 508.1h-j), with `a`, what they have to pay
/// with (advice, as a cast's cost is judged): as anything else is paid (`ManaPayment::Other`, `pay_combat_costs`), the
/// restricted mana that may be spent on it counted - mana for costs that contain {X} where `x_cost` - and its Phyrexian
/// symbols paid with life as the life total allows (`phyrexian_with_life`, CR 107.4f). None where it could not be judged: some
/// mana ability's yield is not known (`Available::unknown`, which covers any cost), or the search of the choices ran out of
/// steps and guessed that it might be covered (`Available::guessed`) - never an answer that it could be paid that was not
/// judged.
pub(crate) fn attack_total_payable(cx: &Cx, a: &Available, player: PlayerId, total: &ManaCost, x_cost: bool) -> Option<bool> {
    if total.mana_value() == 0 {
        return Some(true);
    }
    if a.unknown {
        return None;
    }
    a.guessed.set(false);
    let paid = phyrexian_with_life(cx, player, *total, 0, None, &|| false, &mut |cost, _| a.covers_for(&cost, &ManaPayment::Other { x_cost }));
    // A guess only ever answers yes, and ends the search there.
    (!(paid && a.guessed.get())).then_some(paid)
}

/// Whether `player` could pay `cost` from the mana pool and what the mana abilities they could activate add (advice,
/// CR 601.2g): a mana ability whose yield is not stated is taken to be able to pay anything.
///
/// `source` is what the cost is for: a spell on the stack may be paid with the restricted mana its kind allows, anything
/// else with the restricted mana an ability may spend (CR 106.6); and the spell with mana spent as though it were mana of
/// any color where a static ability lets `player` do so to cast it (CR 609.4b).
///
/// The cost contains {X} where `cost` still has one (`ManaCost::x`), or, for a spell, where its additional cost or kicker
/// could add one (`spell_x_cost`).
///
/// Every symbol `outer` reaches is paid with any mana (`AnyMana::view`, CR 609.4b) - what a permission to cast the spell says,
/// or a static ability of the ability being activated (`activation_any`): the cost is still judged on its own symbols first,
/// for those a static ability lets be paid with life (`Available::covers_viewed`).
pub(crate) fn can_afford_as(cx: &Cx, player: PlayerId, source: ObjectId, cost: &ManaCost, outer: AnyMana) -> bool {
    let x_cost = cost.x > 0 || cx.s().obj(source).zone.is(ZoneKind::Stack) && spell_x_cost(cx.card(cx.s().obj(source).card), cost, false);
    cost.mana_value() == 0 || affordable_with(cx, &available(cx, player), player, source, cost, x_cost, outer)
}

/// `can_afford_as` with no such permission.
#[cfg(test)]
pub fn can_afford(cx: &Cx, player: PlayerId, source: ObjectId, cost: &ManaCost) -> bool {
    can_afford_as(cx, player, source, cost, AnyMana::No)
}

/// Whether `a` covers `cost`, the activation of an ability of `source` (`payment`, CR 602.2b): `any` what mana may be spent as
/// to pay it on the board as it is (CR 609.4b), as what it is spent for (`purpose`) is asked on each other there could be by then.
#[allow(clippy::too_many_arguments)]
pub(crate) fn activation_covered(cx: &Cx, a: &Available, player: PlayerId, source: ObjectId, cost: &ManaCost, payment: &ManaPayment, purpose: SpendingFor, any: AnyMana, takes: &dyn Fn() -> bool) -> bool {
    a.on_each(cx, &|elsewhere, a| {
        let any = elsewhere.map_or(any, |cx| static_rules::lets_spend_any_mana(cx, &a.spenders, &Spending { player, source: Some(source), purpose }));
        a.covers_here(cost, payment, &|cost| any.view(cost), takes)
    })
}

/// `can_afford_as`, with `a` what `player` has to pay with; `x_cost`, whether the cost contains {X} (CR 107.3); `outer`, as
/// it reads it. Mana alone: what a spell being cast may be paid with besides is `covers_spell`'s to judge.
pub(crate) fn affordable_with(cx: &Cx, a: &Available, player: PlayerId, source: ObjectId, cost: &ManaCost, x_cost: bool, outer: AnyMana) -> bool {
    if cost.mana_value() == 0 {
        return true;
    }
    let chars = cx.chars(source);
    if cx.s().obj(source).zone.is(ZoneKind::Stack) {
        let subtypes = a.reads_subtypes_or_colors();
        a.on_each(cx, &|elsewhere, a| {
            let cx = elsewhere.unwrap_or(cx);
            let any = if a.spenders.is_empty() || a.any == AnyMana::Type {
                AnyMana::No
            } else {
                static_rules::lets_spend_any_mana(cx, &a.spenders, &Spending { player, source: Some(source), purpose: SpendingFor::Casting })
            };
            a.covers_here(cost, &spell_payment(cx, player, source, subtypes, x_cost), &|cost| any.max(outer).view(cost), &|| false)
        })
    } else {
        a.covers_viewed(cost, &ability_payment(cx, source, &chars, false, x_cost), &|cost| outer.view(cost))
    }
}

/// The mana a player has to pay with: the pool and what their mana abilities add, summed once for every cost judged.
#[derive(Clone)]
pub struct Available {
    /// Supplies with captured snow quality; ordinary games allocate nothing for this vector.
    pub(crate) snow: Vec<Supply>,
    pub(crate) fixed: [u32; 6],
    /// Mana of a type to be chosen, by the mana types it may be (a bit for each `Mana`, W U B R G C): a land with
    /// "{T}: Add {W}" and "{T}: Add {R}" is one mana that is white or red, never blue.
    pub(crate) flex: [u32; 64],
    /// Some mana ability's yield is not stated: anything may be payable.
    pub(crate) unknown: bool,
    /// Some mana ability counted takes a permanent off the battlefield, or a card from their hand (`later::Taking`): what that
    /// may let another player pay for whose spell this one assists with is asked only then. Not told where `unknown`.
    pub(crate) takes: bool,
    /// The permanents that change what things cost.
    pub(crate) changers: Vec<ObjectId>,
    /// The permanents that give spells convoke, delve or improvise (`CardDef::grants_pay_with`).
    pub(crate) grantors: Vec<ObjectId>,
    /// Restricted mana the pool and the mana sources hold, one entry per restriction (CR 106.6): its mana of stated kinds,
    /// and its mana of any one color a mana ability adds (Great Hall of the Biblioplex, Delighted Halfling). Each pays
    /// only what `Available::covers_for` says it may. Mana that pays anything (`ManaRestriction::limits`) is in `fixed`.
    pub(crate) restricted: Vec<(ManaRestriction, [u32; 6], u32)>,
    /// What the player may spend as though it were mana of another kind for every payment (CR 609.4b: Mycosynth Lattice).
    pub(crate) any: AnyMana,
    /// The permanents whose static abilities may let the player spend mana as though it were mana of any color for some
    /// payments (CR 609.4b: Oath of Nissa's planeswalker spells), asked of each spell judged (`spell_covers`). Empty in nearly
    /// every game.
    pub(crate) spenders: Vec<(ObjectId, PlayerId, &'static CardDef, Option<Linked>)>,
    /// For each type of mana, the other types the player may spend it as though it were for every payment (CR 609.4b:
    /// Sunglasses of Urza, `static_rules::spend_as_though`). All zero, and never read, unless such an ability is in force:
    /// then each unit pays as any of them (`spend_as_though`), found as a flow.
    pub(crate) as_though: [u8; 6],
    /// Mana that comes in groups of one type chosen once, by the mana types it may be and how many: a tap whose type the
    /// player chooses (Shivan Reef's {U} or {R}) and the "one mana of any type that land produced" it triggers (Mana Flare)
    /// are one choice, {U}{U} or {R}{R} and never {U}{R} (CR 106.12a, 605.1b). Empty unless such a trigger waits.
    pub(crate) linked: Vec<(u8, u32)>,
    /// The mana sources whose yield is a choice the independent counts above can't say exactly - a choice between abilities
    /// that make different amounts or kinds (Shivan Reef's {C} or {U}/{R} with Mana Flare out; a land with a restricted
    /// and an unrestricted ability), "three mana of any one color" (Black Lotus), an ability with a mana cost of its own
    /// (Chromatic Star's {1}, paid before what it adds is there) - each with how many alike: whether a cost is covered is
    /// then found by trying each one's choices (`Available::exact`). Empty on most boards.
    pub(crate) complex: Vec<(Vec<Alternative>, u32)>,
    /// The permanents a mana ability that can be activated again would spend (`Repeat`: sacrifice or tap): one whose own {T}
    /// is in a cost being paid stays for it, so its mana is worked out without it (`available_without`).
    pub(crate) spent: Vec<ObjectId>,
    /// The permanent left out of it (`available_without`), for `Available::tapping` to leave out too: `ObjectId::NONE` for
    /// none (no option, so the struct copied for every judgment stays the size it was).
    pub(crate) skip: ObjectId,
    /// The artifacts and creatures to be tapped for the cost judged rather than make mana for it (`TapFor`), each sure to be
    /// (none of its mana abilities would spend it), by the colors whose symbols it may pay besides generic mana (a bit for
    /// each `Color`, convoke's creatures): those that could make mana instead are `complex` sources, one of whose
    /// alternatives is being tapped for it (`Alternative::taps`). Empty but for a cost something may pay that way.
    pub(crate) tapped: [u32; 32],
    /// The artifacts and creatures sure to be tapped for a waterbend cost alone (`Tap::Bends`): each pays {1} of its generic
    /// mana, together no more than `tap_cap`.
    pub(crate) bent: u32,
    /// The most generic mana of the cost the permanents tapped for a waterbend cost may pay together (`TapFor::bend`).
    pub(crate) tap_cap: u32,
    /// Set where `Available::exact` ran out of its steps (`SEARCH_BUDGET`) and answered that a cost might be covered: a guess,
    /// not a judgment, which a question that must not claim more than was judged reads (`attack_total_payable`).
    pub(crate) guessed: std::cell::Cell<bool>,
    /// What only a board with gangs or sacrifices after a tap has (`More`): `None` on nearly every board, so what an ordinary
    /// board's judgment copies is no larger for it.
    pub(crate) more: Option<Box<More>>,
}

/// What `Available` holds besides on a board that has it, kept out of its inline layout.
#[derive(Default, Clone)]
pub(crate) struct More {
    /// The mana abilities whose costs tap other permanents that some `complex` source may be spent for (`Join`), each a
    /// group of the search whose size its choices decide (`Search::group`). Empty on nearly every board: one whose
    /// permanents have no other use is counted as it is found.
    gangs: Vec<Gang>,
    /// What the sacrifices that may follow a tap make, each once (`Alternative::then`, `source_units`). Empty but where a
    /// permanent could be tapped and then sacrificed for mana.
    seconds: Vec<Alternative>,
    /// In a choice of the search (`Leaf::with`): for each gang, how many sources the choice spends for it - tapped for its
    /// cost, and its sources tapped by its {T} (`Join`).
    pub(super) joined: Vec<[u32; 2]>,
    /// The parts of the cost it was judged for that tap permanents (`Claim`), for what is worked out again from it
    /// (`Available::tapping`) to keep them too.
    claims: Vec<Claim>,
    /// What a static ability lets the player pay with life rather than the mana of a colored symbol (CR 601.2h,
    /// `static_rules::symbol_life`: K'rrik's), and the most life they could pay so for each thing a cost is paid for
    /// (`SymbolBudget`): a cost is covered where it is with some of those symbols paid with life (`Available::covers_for`).
    /// `SymbolLife::NONE` on nearly every board; the copies the search judges a cost already announced with keep none
    /// (`covers_as`, `without_complex`).
    pub(super) symbol_life: static_rules::SymbolLife,
    pub(super) symbol_budget: SymbolBudget,
    /// The mana abilities that each turn one mana into one other, as often as there is mana to pay them (`Filter`).
    filters: Vec<Filter>,
    /// The cards in their hand some mana ability of which is counted (Elvish Spirit Guide's "Exile this card from your hand"), and those
    /// of it or of a graveyard that another's takes (`Repeat::Card`): one of them being cast, or whose own ability is being
    /// activated, makes no mana for that (`Available::apart_from`).
    cards: Vec<ObjectId>,
    /// What they would have with mana abilities that take permanents off the battlefield activated first, where that lets mana
    /// be made which could not be before (`later`): each judged whole, so a cost is covered where it is by the board as it is or by
    /// one of these. Empty on nearly every board.
    later: Vec<Available>,
    /// For one of those: the board it is of, where what a cost may be paid with has to be asked on it rather than on the board
    /// as it is (`Available::on_each`).
    pub(crate) board: Option<later::Board>,
    /// There are boards to reach so, whether or not they let more mana be made: what may be tapped for a cost is asked on each.
    reached: bool,
}

/// The most life a player could pay for mana symbols a static ability lets be paid with life (`More::symbol_life`), by what
/// the cost is paid for, as a ban on paying life reads it (`payable_life_for`: none to cast or activate under Yasharn,
/// Implacable Earth; none to activate an ability that isn't a mana ability under Karn's Sylex): `u64::MAX` where a mana
/// ability they could activate first might gain them life (`gains`). The life is paid after the mana abilities' window
/// (CR 601.2g-h), so where one of them may take off the battlefield what bans it or stops their life changing (`leaves`:
/// Phyrexian Altar sacrificing Platinum Emperion), the ban is not counted: whatever it came from, an upper bound, which the
/// payment judges (`pay_mana_used` refuses what is then not allowed, and the action is taken back).
#[derive(Clone, Copy, Default)]
pub(super) struct SymbolBudget {
    spell: u64,
    ability: u64,
    mana_ability: u64,
    other: u64,
    /// With no ban counted: for a cost that may itself take away what bans it (`Available::covers_taking`).
    pub(super) unbanned: u64,
}

impl SymbolBudget {
    fn of(cx: &Cx, player: PlayerId, gains: bool, leaves: bool) -> SymbolBudget {
        // A life total that can't change all the while (`life_fixed`) pays nothing, whatever the window does.
        let unbanned = if life_fixed(cx, player) { 0 } else if gains { u64::MAX } else { cx.s().player(player).life.max(0) as u64 };
        let budget = |paid: Option<CostFor>| match payable_life_for(cx, player, paid) {
            // Banned, or no life to lose (CR 119.8), and nothing activated in the window could take that away.
            0 if !leaves && life_restricted(cx, player, paid) => 0,
            _ => unbanned,
        };
        SymbolBudget { spell: budget(Some(CostFor::Spell)), ability: budget(Some(CostFor::Ability)), mana_ability: budget(Some(CostFor::ManaAbility)), other: budget(None), unbanned }
    }

    /// The budget for a cost paid for `payment`. An activation's payment doesn't say whether the ability is a mana ability:
    /// the larger of the two, so that no activation that can be paid goes unoffered (the payment itself is exact,
    /// `announce_symbol_life`).
    pub(super) fn for_payment(&self, payment: &ManaPayment) -> u64 {
        match payment {
            ManaPayment::Spell { .. } => self.spell,
            ManaPayment::Ability { .. } | ManaPayment::PlayerAbility { .. } => self.ability.max(self.mana_ability),
            ManaPayment::UnlockDoor | ManaPayment::TurnFaceUp { .. } | ManaPayment::Other { .. } | ManaPayment::CumulativeUpkeep => self.other,
        }
    }
}

/// A mana ability whose whole cost is one mana, that makes one mana of no restriction, and that nothing limits (Farrelite
/// Priest's "{1}: Add {W}", Agent of Stromgald's "{R}: Add {B}", Skyshroud Elf's "{1}: Add {R} or {W}"): activated again for
/// as long as its cost can be paid (CR 605.3a), it turns any number of mana it may be paid with into as many of what it makes,
/// each by itself, whatever else is done. So it is no source to choose for but what each mana there is may be spent as, through
/// any run of such abilities (`turned`): the payment's flow then settles how many are turned, exactly, with no count to bound
/// and no loop to walk.
#[derive(Clone, Copy)]
pub(super) struct Filter {
    /// The mana types that may pay its cost (a bit for each `Mana`), and whether only snow mana may ({S}).
    pub(super) from: u8,
    from_snow: bool,
    /// What paying it is (CR 106.6: restricted mana that may be spent so becomes mana of no restriction).
    pub(super) source: ManaPayment,
    /// The types it makes, one of them chosen each time, snow mana where its source is snow (CR 106.3, 107.4h).
    types: u8,
    snow: bool,
}

/// What one unit of `supply` may be turned into by `filters`, one after another as often as it takes: the types it may then
/// be, as mana that isn't snow and as snow mana, each spendable as though it were another type where a static ability lets it
/// (`as_though`, CR 609.4b). Finite: each step adds a type or is the last.
pub(super) fn turned(filters: &[Filter], as_though: &[u8; 6], supply: &Supply) -> [u8; 2] {
    let mut made = [0u8; 2];
    loop {
        let before = made;
        for f in filters {
            let itself = supply.types & f.from != 0 && (!f.from_snow || supply.snow) && supply.restriction.is_none_or(|r| r.may_pay(&f.source));
            let again = if f.from_snow { made[1] } else { made[0] | made[1] } & f.from != 0;
            if itself || again {
                made[usize::from(f.snow)] |= spent_as(as_though, f.types);
            }
        }
        if made == before {
            return made;
        }
    }
}

/// The types a unit of which may be spent as one of `types`, as it is (`as_though`, CR 609.4b) or turned by `filters`: an upper
/// bound, which asks no restriction and no snow of it.
pub(super) fn turned_into(filters: &[Filter], as_though: &[u8; 6], types: u8) -> u8 {
    let reaches = |m: usize| {
        let [plain, snow] = turned(filters, as_though, &Supply { snow: true, stage: 0, types: spent_as(as_though, 1 << m), restriction: None, n: 1 });
        (spent_as(as_though, 1 << m) | plain | snow) & types != 0
    };
    (0..6).filter(|&m| reaches(m)).fold(0, |t, m| t | 1 << m)
}

impl More {
    /// `None` where it would hold nothing.
    pub(super) fn of(gangs: Vec<Gang>, seconds: Vec<Alternative>, joined: Vec<[u32; 2]>, claims: Vec<Claim>) -> Option<Box<More>> {
        (!gangs.is_empty() || !seconds.is_empty() || !joined.is_empty() || !claims.is_empty())
            .then(|| Box::new(More { gangs, seconds, joined, claims, ..More::default() }))
    }

    /// `more` with what a static ability lets the player pay with life rather than mana (`symbol_life`), where there is some.
    fn with_symbol_life(more: Option<Box<More>>, symbol_life: static_rules::SymbolLife, symbol_budget: SymbolBudget) -> Option<Box<More>> {
        if symbol_life.is_none() {
            return more;
        }
        let mut more = more.unwrap_or_default();
        more.symbol_life = symbol_life;
        more.symbol_budget = symbol_budget;
        Some(more)
    }
}

impl Available {
    /// How payable a play looks whose cost this was judged against (`ActionOption::looks`): `covered`, what the judgment came
    /// to - unsure where it could not be told, some mana ability stating no yield or a search out of steps.
    pub(crate) fn looks(&self, covered: bool) -> Looks {
        match covered {
            false => Looks::Unpayable,
            true if self.unknown || self.guessed.get() => Looks::Unsure,
            true => Looks::Payable,
        }
    }

    /// No mana at all.
    pub(crate) fn nothing() -> Available {
        Available {
            snow: Vec::new(), fixed: [0; 6], flex: [0; 64], unknown: false, takes: false, changers: Vec::new(), grantors: Vec::new(), restricted: Vec::new(), any: AnyMana::No,
            spenders: Vec::new(), as_though: [0; 6], linked: Vec::new(), complex: Vec::new(), spent: Vec::new(), skip: ObjectId::NONE, tapped: [0; 32],
            bent: 0, tap_cap: 0, guessed: Default::default(), more: None,
        }
    }

    /// The same for a cost whose symbols paid with life are announced already (`More::symbol_life`): the rest is owed in mana.
    pub(crate) fn of_mana_alone(mut self) -> Available {
        if let Some(more) = &mut self.more {
            more.symbol_life = static_rules::SymbolLife::NONE;
            more.later = std::mem::take(&mut more.later).into_iter().map(Available::of_mana_alone).collect();
        }
        self
    }

    /// The most mana all of it could make together, or None where some yield can't be told (`unknown`): every unit of the
    /// pool and of each source's largest alternative, with what its tap triggers add. An upper bound, never less.
    /// A source whose mana costs as much as it makes adds none. Where permanents taken for mana could leave more boards than
    /// are judged (`later::MOST_BOARDS`), it is the most on those that are.
    pub(crate) fn most(&self) -> Option<u32> {
        let net = |a: &Alternative| if a.cost.mana_value() >= a.units() { 0 } else { a.units() };
        let here = (!self.unknown).then(|| self.total(63, net))?;
        Some(self.later().iter().filter_map(Available::most).fold(here, u32::max))
    }

    /// What all of it could make together of `types`, each alternative counted as `made` says: each source's largest.
    fn total(&self, types: u8, made: impl Fn(&Alternative) -> u32 + Copy) -> u32 {
        let sum = |p: &[u32; 6]| (0..6).filter(|&m| types & (1 << m) != 0).map(|m| p[m]).sum::<u32>();
        let mut most = sum(&self.fixed) + self.flex.iter().enumerate().filter(|&(of, _)| of as u8 & types != 0).map(|(_, n)| n).sum::<u32>();
        for s in self.snow.iter().filter(|s| s.types & types != 0) {
            most += s.n;
        }
        for (_, pool, flex) in &self.restricted {
            most += sum(pool) + if types & ANY_COLOR != 0 { *flex } else { 0 };
        }
        for &(_, n) in self.linked.iter().filter(|&&(of, _)| of & types != 0) {
            most += n;
        }
        for (alternatives, n) in &self.complex {
            let one = alternatives.iter().map(|a| made(a) + self.second(a).map_or(0, made)).max().unwrap_or(0);
            most += one * *n;
        }
        for (i, gang) in self.gangs().iter().enumerate() {
            let one = gang.makes.iter().map(made).max().unwrap_or(0);
            most += one * self.gang_most(i);
        }
        most
    }

    /// The abilities that turn mana into other mana (`Filter`).
    pub(super) fn filters(&self) -> &[Filter] {
        self.more.as_ref().map_or(&[], |m| &m.filters)
    }

    /// Whether all the mana there is or could be pays for anything (CR 106.6).
    pub(crate) fn unrestricted(&self) -> bool {
        self.restricted.is_empty() && self.snow.iter().all(|s| s.restriction.is_none()) && self.choosing().all(|a| a.restriction.is_none())
    }

    /// Adds the mana abilities that cost mana and may be activated more than once (`Repeated`), the rest already counted.
    ///
    /// One that costs one mana and makes one, with no other limit, is a `Filter`. The others are sources of the search, as many
    /// alike as activations could be of use: no more than their limit, and no more than the mana everything else makes pays for
    /// (`total`), symbol by symbol. The proof: take a way of paying with the fewest activations. Each such ability makes one
    /// mana, so what an activation makes has one use; were it, through other such abilities, part of what pays for the same
    /// ability again, the first could have made what the second does and the rest been left out. So none of the mana paid for
    /// an ability comes from itself, and each of its activations spends as many units made by something else as its cost has,
    /// none of them twice. The search then holds those that cost more than they make to what is left over (`exact`).
    ///
    /// One printed ability that costs mana makes more than one: Grinning Ignus's "{R}, Return this creature to its owner's
    /// hand: Add {C}{C}{R}". It can't pay for itself, activated once (`activations_paid`), but the proof leaves out what its
    /// mana pays for beyond what it cost. It is activated only as a sorcery, so never while a cost is paid: its card is to
    /// say so (`ActivatedDef::priority_only`).
    #[cold]
    #[inline(never)]
    fn add_repeated(&mut self, repeated: Vec<Repeated>) {
        let mut costed: Vec<(Repeated, Vec<Demand>)> = Vec::new();
        for r in repeated {
            let Some(&Alternative { cost, source, .. }) = r.makes.first() else { continue };
            let mut asks = Vec::new();
            Demand::of(&cost, 0, None, &mut asks);
            asks.retain(|d| d.n > 0);
            if r.limit.is_none()
                && let [Demand { n: 1, types, snow, .. }] = asks[..]
                && r.makes.iter().all(|a| a.units() == 1 && a.triggered() == 0 && a.restriction.is_none())
            {
                let filters = r.makes.iter().map(|a| Filter { from: types, from_snow: snow, source, types: a.types | a.produces(None), snow: a.snow });
                self.more.get_or_insert_default().filters.extend(filters);
            } else {
                costed.push((r, asks));
            }
        }
        // Another just like one that nothing limits adds nothing to it, where whatever may pay for the one may pay for the other.
        let kinds: Vec<ManaRestriction> = self.restricted.iter().map(|&(r, ..)| r).chain(self.snow.iter().filter_map(|s| s.restriction)).chain(self.choosing().filter_map(|a| a.restriction)).collect();
        let alike = |a: &Alternative| Alternative { source: ManaPayment::OTHER, ..*a };
        let mut at = 0;
        while at < costed.len() {
            let (of, before) = (&costed[at].0, &costed[..at]);
            let again = before.iter().any(|(by, _)| {
                of.limit.is_none() && by.limit.is_none() && by.makes.iter().map(alike).eq(of.makes.iter().map(alike)) && kinds.iter().all(|r| !r.may_pay(&of.makes[0].source) || r.may_pay(&by.makes[0].source))
            });
            if again {
                costed.remove(at);
            } else {
                at += 1;
            }
        }
        // How often each could be paid for, of what there is before any of them is counted: where another makes mana a symbol
        // may be paid with, of everything, since that mana was paid for with as much or more.
        let times: Vec<u32> = costed
            .iter()
            .enumerate()
            .map(|(i, (r, asks))| {
                let of = |types: u8| {
                    let types = turned_into(self.filters(), &self.as_though, types);
                    let others = costed.iter().enumerate().any(|(j, (by, _))| j != i && by.makes.iter().any(|a| (a.types | a.produces(None)) & types != 0));
                    self.total(if others { 63 } else { types }, |a| a.units_of(if others { 63 } else { types }))
                };
                let whole = self.total(63, Alternative::units) / asks.iter().map(|d| d.n).sum::<u32>().max(1);
                asks.iter().map(|d| of(d.types) / d.n).chain([whole]).chain(r.limit).min().unwrap_or(0)
            })
            .collect();
        for ((r, _), n) in costed.into_iter().zip(times) {
            account(&r.makes, n, &mut self.fixed, &mut self.flex, &mut self.restricted, &mut self.linked, &mut self.complex);
        }
    }

    /// What `player` has to pay with for a cost whose parts `claims` tap permanents of theirs (`Claim`): worked out again with
    /// those permanents kept for it, where one of them could be spent otherwise - make mana, be tapped or sacrificed by another
    /// mana ability (`spent`), or, `may_tap`, be tapped to pay for the cost by convoke, improvise or a waterbend cost. `None`
    /// where none could: then it is as it is, and the permanents are judged apart (`permanent_costs_payable`), as before.
    pub(crate) fn claiming(&self, cx: &Cx, player: PlayerId, claims: &[Claim], may_tap: bool) -> Option<Available> {
        if claims.is_empty() || self.unknown {
            return None;
        }
        let shared = claims.iter().any(|claim| {
            let asker = Asker { instance: None, source: claim.source, controller: player, by: claim.by, spell: false };
            cx.permanents_of(player).into_iter().any(|t| {
                !cx.s().obj(t).tapped
                    && pays_permanents(cx, &claim.cost, &claim.p, &asker, t, None)
                    && (self.spent.contains(&t) || has_mana_source(cx, t, player) || may_tap && {
                        let chars = cx.chars(t);
                        chars.is(CardType::Creature) || chars.is(CardType::Artifact)
                    })
            })
        });
        let skip = (self.skip != ObjectId::NONE).then_some(self.skip);
        shared.then(|| available_judged(cx, player, skip, ManaWindow::Payment, true, None, Untold::Anything, claims))
    }

    /// What they would have once permanents had left (`More::later`).
    pub(crate) fn later(&self) -> &[Available] {
        self.more.as_ref().map_or(&[], |m| &m.later)
    }

    /// The board it is of, where it is to be asked of that (`More::board`).
    pub(crate) fn board(&self) -> Option<&later::Board> {
        self.more.as_ref().and_then(|m| m.board.as_ref())
    }

    /// Whether a mana ability could take a permanent that may hold mana back first (`More::reached`).
    pub(crate) fn reached(&self) -> bool {
        self.more.as_ref().is_some_and(|m| m.reached)
    }

    /// The cards in their hand that make some of it (`More::cards`).
    fn cards(&self) -> &[ObjectId] {
        self.more.as_ref().map_or(&[], |m| &m.cards)
    }

    /// It without the mana of `card`, a card in the player's hand being cast or whose own ability is being activated (CR 601.2a,
    /// 602.2a: it has left the hand, or is to pay for that, before any mana ability is activated): `None` where it makes none, or
    /// where a permanent is left out already (`skip`).
    pub(crate) fn apart_from(&self, cx: &Cx, player: PlayerId, card: ObjectId) -> Option<Available> {
        if self.skip != ObjectId::NONE || !self.cards().contains(&card) {
            return None;
        }
        Some(self.again(cx, player, Some(card)))
    }

    /// The same worked out of `cx`'s board, `skip` left out of it.
    pub(crate) fn again(&self, cx: &Cx, player: PlayerId, skip: Option<ObjectId>) -> Available {
        available_judged(cx, player, skip, ManaWindow::Payment, false, self.tap(), Untold::Anything, self.claims())
    }

    /// What may be tapped for the waterbend cost it was worked out for (`tap_cap`).
    fn tap(&self) -> Option<TapFor> {
        (self.tap_cap > 0).then(|| TapFor::bending(self.tap_cap))
    }

    /// The parts of the cost it was judged for that tap permanents (`More::claims`).
    pub(super) fn claims(&self) -> &[Claim] {
        self.more.as_ref().map_or(&[], |m| &m.claims)
    }

    /// The gangs (`More::gangs`).
    pub(super) fn gangs(&self) -> &[Gang] {
        self.more.as_ref().map_or(&[], |m| &m.gangs)
    }

    /// The sacrifices after a tap (`More::seconds`).
    fn seconds(&self) -> &[Alternative] {
        self.more.as_ref().map_or(&[], |m| &m.seconds)
    }

    /// The most times gang `i` could be activated (`Gang`): every source that may be spent for it spent so. An upper bound.
    pub(super) fn gang_most(&self, i: usize) -> u32 {
        let (mut tapped, mut sources) = (0u32, 0u32);
        for (alternatives, n) in &self.complex {
            if alternatives.iter().any(|a| a.join() == Some(Join::Tapped(i as u32))) {
                tapped += n;
            }
            if alternatives.iter().any(|a| a.join() == Some(Join::Source(i as u32))) {
                sources += n;
            }
        }
        self.gangs()[i].activations(tapped, sources)
    }

    /// The alternatives the search chooses among (`exact`): every `complex` source's, what each gang's activations make, and
    /// the sacrifices that follow a tap.
    pub(super) fn choosing(&self) -> impl Iterator<Item = &Alternative> {
        self.complex.iter().flat_map(|(alternatives, _)| alternatives).chain(self.gangs().iter().flat_map(|g| &g.makes)).chain(self.seconds())
    }

    /// What the sacrifice after `a` makes, where one follows it (`Alternative::then`).
    pub(super) fn second(&self, a: &Alternative) -> Option<&Alternative> {
        a.then.map(|j| &self.seconds()[j.get()])
    }
}

/// What may be tapped to pay for part of the cost being judged rather than make mana for it (CR 601.2h): untapped artifacts
/// for improvise (CR 702.126a), untapped creatures for convoke (CR 702.51a), each paying {1} of any of the generic mana or a
/// convoke creature one mana of one of its colors; and untapped artifacts and creatures for a waterbend cost (CR 701.67a-b),
/// each paying {1}, together no more than `bend` of the generic mana: the waterbend cost's own, never a tax on it. A spell
/// with improvise or convoke cast by waterbending (Hama, the Bloodbender) has both: each permanent is tapped for one of them
/// only (CR 601.2h), and one that improvise or convoke may tap pays at least what it would for the waterbend cost, so that is
/// how it is judged (`payer`). A permanent tapped or sacrificed for mana can't then be tapped for it, mana abilities being
/// activated before the cost is paid (CR 601.2g-h): one that could make mana is judged with being tapped for it as one more
/// of its alternatives (`available_as`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct TapFor {
    pub(crate) artifacts: bool,
    pub(crate) creatures: bool,
    pub(crate) convoke: bool,
    pub(crate) bend: u32,
}

/// What tapping a permanent for the cost judged pays (`TapFor::payer`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tap {
    /// Convoke's or improvise's: {1} of any of the generic mana, or a symbol of these colors (convoke's creature).
    Pays(ColorSet),
    /// A waterbend cost's: {1} of its generic mana (`TapFor::bend`).
    Bends,
}

impl TapFor {
    /// A spell's own convoke and improvise, and those it is given (`pay_with`).
    pub(crate) fn spell(with: PayWith) -> TapFor {
        TapFor { artifacts: with.improvise, creatures: with.convoke, convoke: with.convoke, bend: 0 }
    }

    /// A waterbend cost's alone, of `bend` generic mana (CR 701.67a-b).
    pub(crate) fn bending(bend: u32) -> TapFor {
        TapFor { artifacts: false, creatures: false, convoke: false, bend }
    }

    /// What tapping `id` for it would pay: what convoke or improvise would (a creature's own colors, for convoke - an
    /// artifact creature is one too, which pays more than improvise would), or else {1} of the waterbend cost; `None` where
    /// it can't be tapped for it.
    pub(crate) fn payer(&self, cx: &Cx, id: ObjectId, chars: &Chars) -> Option<Tap> {
        if cx.s().obj(id).tapped {
            return None;
        }
        if self.creatures && chars.is(CardType::Creature) {
            return Some(Tap::Pays(if self.convoke { chars.colors } else { ColorSet::NONE }));
        }
        if self.artifacts && chars.is(CardType::Artifact) {
            return Some(Tap::Pays(ColorSet::NONE));
        }
        (self.bend > 0 && (chars.is(CardType::Artifact) || chars.is(CardType::Creature))).then_some(Tap::Bends)
    }
}

/// One mana ability a source could be activated for, as the advice counts it: what it adds - fixed mana, and `k` mana of
/// one type chosen from `types` (or of types chosen from them each apart, `combination`) - and what restricts it, the mana
/// it costs (paid as activating an ability of `source`, CR 602.2b, 605.3a), and what the triggered mana abilities its tap or
/// its cost's sacrifice would trigger add (`extra`, `produced` mana of one of the types the activation produced, CR 106.12a,
/// and `any`, each unit of a color chosen apart, CR 106.1a) - each also `_snow`, where the triggered ability's source is snow.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Alternative {
    pub(crate) snow: bool,
    pub(crate) extra_snow: [u32; 6],
    pub(crate) produced_snow: u32,
    pub(crate) any: u32,
    pub(crate) any_snow: u32,
    pub(crate) fixed: [u32; 6],
    pub(crate) k: u32,
    pub(crate) types: u8,
    /// Its `k` are "in any combination" of `types` (Orcish Lumberjack, `Adds::yields_any`) rather than all of one (Black
    /// Lotus): {R}{G} as well as {R}{R}.
    pub(crate) combination: bool,
    pub(crate) restriction: Option<ManaRestriction>,
    /// Its mana cost, as the mana that may pay for this ability pays it: each symbol mana of any color or type may pay as
    /// generic mana (CR 609.4b, `AnyMana::view`).
    pub(crate) cost: ManaCost,
    pub(crate) source: ManaPayment,
    pub(crate) extra: [u32; 6],
    pub(crate) produced: u32,
    /// Its cost has {T} (CR 107.5): it taps its source, as an ability that taps an untapped permanent would.
    pub(crate) tapped: bool,
    /// Its cost sacrifices its source: it can't then be tapped for the cost judged (CR 601.2g-h), though it may be sacrificed
    /// once tapped for another cost.
    pub(crate) sacrificed: bool,
    /// Not mana: the source tapped for the cost being judged (`TapFor`), paying what `Tap` says.
    pub(crate) taps: Option<Tap>,
    /// Not mana: the source tapped for an activation of a gang's ability, or as its source ({T}) - `Gang`, `Join`
    /// (`Alternative::join`).
    pub(crate) joins: Option<Joined>,
    /// What a sacrifice of its source after it makes besides (`source_units`): an alternative of its own, by its index in
    /// `More::seconds` (in `Search::seconds` once its type is chosen), with its own restriction, snow and triggers.
    pub(crate) then: Option<Then>,
}

/// What a permanent does for the activations of a mana ability whose cost taps other untapped permanents (`Gang`, the index
/// its `u32` is): it is one of the permanents tapped for that cost, or the ability's source, tapped by its own {T}.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Join {
    Tapped(u32),
    Source(u32),
}

/// A `Join` as an alternative holds it: the gang's index plus one in the low 15 bits, and whether it is the source's {T} in
/// the top one - two bytes, so that `Alternative`, copied for every source of every judgment, is no larger for it. No more
/// gangs than `Joined::MOST` are told apart; a board with more is judged as one whose yield is unknown (`available_judged`),
/// more gangs than any game could have.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Joined(std::num::NonZeroU16);

impl Joined {
    /// The largest index a `Joined` holds.
    pub(crate) const MOST: u32 = 0x7FFE;

    pub(crate) fn of(join: Join) -> Joined {
        let (i, source) = match join {
            Join::Tapped(i) => (i, 0),
            Join::Source(i) => (i, 0x8000),
        };
        Joined(std::num::NonZeroU16::MIN.saturating_add(i.min(Joined::MOST) as u16) | source)
    }

    fn get(self) -> Join {
        let i = u32::from((self.0.get() & 0x7FFF) - 1);
        if self.0.get() & 0x8000 != 0 { Join::Source(i) } else { Join::Tapped(i) }
    }
}

/// The index of a sacrifice after a tap (`Alternative::then`) plus one, in two bytes, as `Joined` is. No more than
/// `Then::MOST` are told apart: more make the board's yield unknown, or the search's judgment a guess.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Then(std::num::NonZeroU16);

impl Then {
    /// The largest index a `Then` holds.
    pub(super) const MOST: usize = 0xFFFE;

    pub(super) fn of(j: usize) -> Then {
        Then(std::num::NonZeroU16::MIN.saturating_add(j.min(Then::MOST) as u16))
    }

    pub(super) fn get(self) -> usize {
        usize::from(self.0.get() - 1)
    }
}

/// A mana ability whose cost taps other untapped permanents of its controller's besides, at most, its own {T} and mana (CR
/// 602.2, 605.3a): Supportive Parents' "Tap two untapped creatures you control" (and Baylen's two tokens), activated again for
/// as long as two more are untapped; Springleaf Drum's "{T}, Tap an untapped creature you control", once for each such source
/// untapped. Each permanent its cost could tap is a source of its own, one of whose alternatives is being tapped for it
/// (`Join::Tapped`) - it is then neither tapped for its own mana, nor for the cost judged (convoke), nor by another such cost
/// (CR 601.2g-h, 602.2b) - and a source with {T} one of whose alternatives is that tap (`Join::Source`): how many activations
/// a choice of them allows is worked out once that choice is made (`Search::group`), so each permanent is spent once, for one
/// of its uses. Abilities alike - what they make, how many they tap, their {T}, the permanents they could tap - are one
/// (two Supportive Parents).
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Gang {
    /// What one activation could add, as a source's alternatives are.
    pub(super) makes: Vec<Alternative>,
    /// How many other permanents one activation taps.
    taps: u32,
    /// Whether one activation taps its source too ({T}): no more activations than sources tapped so.
    sourced: bool,
    /// The permanents its cost could tap that nothing else would spend, and the sources ({T}) that nothing else would: sure to
    /// be spent for it.
    pub(super) fodder: u32,
    sources: u32,
    /// Not a mana ability but a part of the cost being judged (`Claim`): how many of the permanents it could tap it needs, a
    /// choice of the search passing only where that many are kept for it (`Search::group`). 0 for a mana ability's.
    pub(super) need: u32,
}

impl Gang {
    /// How many times it can be activated with `tapped` permanents more tapped for its cost and `sources` more of its sources
    /// tapped for it: each activation taps `taps` of them, and with {T} one source.
    pub(super) fn activations(&self, tapped: u32, sources: u32) -> u32 {
        let by_taps = (self.fodder + tapped) / self.taps;
        if self.sourced { by_taps.min(self.sources + sources) } else { by_taps }
    }
}

/// The permanents a mana ability's cost taps where they make it a gang's (`Gang`), with whether it has {T}: a cost of tapping
/// untapped permanents, with {T} or of more than one (one alone, without {T}, is `Repeat::Tap`), and mana, and nothing else.
fn gang_shape(cost: &Cost) -> Option<(PermanentCost, bool)> {
    let p = cost.permanents?;
    (cost.tap_permanents
        && !p.tapped
        && p.together.is_none()
        && (cost.tap || p.count > 1)
        && cost.mana.x == 0
        && Cost { permanents: None, tap_permanents: false, tap: true, mana: ManaCost::ZERO, ..*cost }.is_tap_only())
    .then_some((p, cost.tap))
}

/// A mana ability that neither taps nor sacrifices its source, nor taps or sacrifices another permanent (`Gang`, `Repeat`): it is
/// activated whatever else the source is spent for, and again for as long as its cost can be paid (CR 602.2, 605.3a) and its own
/// limit allows (CR 602.5b): Farrelite Priest's {1}, Prismite's {2}, Blood Celebrant's "{B}, Pay 1 life", Manaforge Cinder's "no
/// more than three times each turn", Wall of Roots's once, Cryptic Trilobite's for each counter.
#[derive(Clone)]
pub(crate) struct Repeated {
    /// The permanent and the ability of it.
    pub(crate) of: (ObjectId, AbilityInstance),
    /// What one activation could add, as a source's alternatives are.
    pub(crate) makes: Vec<Alternative>,
    /// How many times it could be activated whatever mana there were: what its own limit and the rest of its cost leave of it
    /// (`activations_paid`).
    /// `None` where only mana limits it.
    pub(crate) limit: Option<u32>,
}

impl Alternative {
    /// How much mana it makes, with what its activation triggers.
    fn units(&self) -> u32 {
        self.units_of(63)
    }

    /// How much of it could be of `types`.
    pub(crate) fn units_of(&self, types: u8) -> u32 {
        let of = |may_be: u8, n: u32| if may_be & types != 0 { n } else { 0 };
        let produced = self.types | self.produces(None);
        (0..6).map(|m| of(1 << m, self.fixed[m] + self.extra[m] + self.extra_snow[m])).sum::<u32>()
            + of(self.types, self.k)
            + of(produced, self.produced + self.produced_snow)
            + of(ANY_COLOR, self.any + self.any_snow)
    }

    /// How much more mana it costs than it makes; 0 for one a sacrifice may follow, which makes more (`then`).
    pub(super) fn loss(&self) -> u32 {
        if self.then.is_some() { 0 } else { self.cost.mana_value().saturating_sub(self.units()) }
    }

    /// The source tapped for the cost being judged (`TapFor::payer`) rather than making mana.
    pub(crate) fn tapping(colors: Tap) -> Alternative {
        Alternative {
            snow: false, extra_snow: [0; 6], produced_snow: 0, any: 0, any_snow: 0,
            fixed: [0; 6],
            k: 0,
            types: 0,
            combination: false,
            restriction: None,
            cost: ManaCost::ZERO,
            source: ManaPayment::OTHER,
            extra: [0; 6],
            produced: 0,
            tapped: true,
            sacrificed: false,
            taps: Some(colors),
            joins: None,
            then: None,
        }
    }

    /// The source tapped for a gang's activations (`Join`) rather than making mana.
    fn joining(join: Join) -> Alternative {
        Alternative { taps: None, joins: Some(Joined::of(join)), ..Alternative::tapping(Tap::Bends) }
    }

    /// What it is for a gang, if anything (`Joined`).
    pub(crate) fn join(&self) -> Option<Join> {
        self.joins.map(Joined::get)
    }

    /// The mana it adds (before what its tap triggers) with `chosen` the type of its `k`.
    pub(super) fn made(&self, chosen: Option<usize>) -> [u32; 6] {
        let mut made = self.fixed;
        if let Some(m) = chosen {
            made[m] = made[m].saturating_add(self.k);
        }
        made
    }

    /// The mana types it adds with `chosen` the type of its `k`.
    pub(crate) fn produces(&self, chosen: Option<usize>) -> u8 {
        let mut types = (0..6).filter(|&m| self.fixed[m] > 0).fold(0u8, |t, m| t | 1 << m);
        if let Some(m) = chosen.filter(|_| self.k > 0) {
            types |= 1 << m;
        }
        types
    }

    /// How much the triggered mana abilities its activation triggers add, snow or not.
    pub(super) fn triggered(&self) -> u32 {
        self.extra.iter().chain(&self.extra_snow).sum::<u32>() + self.produced + self.produced_snow + self.any + self.any_snow
    }

    /// It with `n` times the triggered mana `by` adds besides.
    fn with_triggered(mut self, by: &Alternative, n: u32) -> Alternative {
        for m in 0..6 {
            self.extra[m] += by.extra[m] * n;
            self.extra_snow[m] += by.extra_snow[m] * n;
        }
        self.produced += by.produced * n;
        self.produced_snow += by.produced_snow * n;
        self.any += by.any * n;
        self.any_snow += by.any_snow * n;
        self
    }
}

/// The choices of an ability whose `k` mana are in any combination of `types` (`Alternative::combination`): one for each way
/// they split among the types, as so much fixed mana.
pub(super) fn combinations(types: &[usize], k: u32, made: [u32; 6], a: &Alternative, out: &mut Vec<Option<(Alternative, Option<usize>)>>) {
    match types {
        [] => {}
        [last] => {
            let mut made = made;
            made[*last] += k;
            out.push(Some((Alternative { fixed: made, k: 0, types: 0, combination: false, ..*a }, None)));
        }
        [first, rest @ ..] => {
            for n in 0..=k {
                let mut made = made;
                made[*first] += n;
                combinations(rest, k - n, made, a, out);
            }
        }
    }
}

/// Adds restricted mana to the entry of its restriction in `Available::restricted`.
pub(super) fn add_available(list: &mut Vec<(ManaRestriction, [u32; 6], u32)>, restriction: ManaRestriction, fixed: [u32; 6], flex: u32) {
    let at = match list.iter().position(|(r, ..)| *r == restriction) {
        Some(at) => at,
        None => {
            list.push((restriction, [0; 6], 0));
            list.len() - 1
        }
    };
    for m in 0..6 {
        list[at].1[m] = list[at].1[m].saturating_add(fixed[m]);
    }
    list[at].2 = list[at].2.saturating_add(flex);
}

/// What a mana ability whose yield is not stated makes, worked out by running it for each answer it asks (`effect_productions`),
/// where every answer was judged: only while a card is played with the mana of lands alone (`available_as`), off the ordinary
/// path. It is judged by what `viewer` may know (CR 400.2). One that makes mana for the counters removed for it (a storage land's
/// "Add {G} for each storage counter removed this way") is run for each number of them there are to remove (CR 118.3); one whose
/// X is paid in mana is not worked out. `combined`: the rest of what it makes, where that is more than there are runs to list
/// (`EffectProductions::combined`).
#[cold]
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn worked_out_yields(cx: &Cx, id: ObjectId, player: PlayerId, viewer: PlayerId, ability: AbilityRef, index: usize, by: Option<Linked>, into: &mut Vec<[u32; 6]>, combined: &mut Option<([u32; 6], u32, u8)>) -> bool {
    into.clear();
    let amount = activated(cx, ability).filter(|def| def.x_is_mana_amount);
    let most_x = match amount.map(|def| source_counter_x_cost(cx, id, &def.cost).filter(|_| def.cost.total_mana().x == 0)) {
        Some(Some(Some(most))) => Some(most),
        Some(_) => return false,
        None => None,
    };
    match effect_productions_as(cx, id, player, cx.cards().ability(ability), ability, index, by, Some(viewer), most_x).filter(|p| !p.unjudged && p.terminal_types == 0) {
        Some(made) => {
            *combined = match made.combined {
                Some((k, types)) => match uncombined(&made.pools, k, types) {
                    Some(base) => Some((base, k, types)),
                    None => return false,
                },
                None => None,
            };
            *into = made.pools;
            true
        }
        None => false,
    }
}

/// What an ability makes besides `k` mana in any combination of `types`, of the `pools` it made with all of those one color: the
/// same each time, or `None` where the colors chosen do more than that.
fn uncombined(pools: &[[u32; 6]], k: u32, types: u8) -> Option<[u32; 6]> {
    let least = |m: usize| pools.iter().map(|p| p[m]).min();
    let base = [least(0)?, least(1)?, least(2)?, least(3)?, least(4)?, least(5)?];
    let with = |m: usize| { let mut made = base; made[m] += k; made };
    let colors = || (0..6).filter(|&m| types & (1 << m) != 0);
    (pools.len() == colors().count() && colors().all(|m| pools.contains(&with(m)))).then_some(base)
}

/// The most a cost reduction takes off the cost of the mana ability `costed` (CR 601.2f), whatever the size of the cost: what "{X},
/// {T}, Sacrifice this artifact: Add X mana in any combination of colors" (Wizard's Rockets) makes more than is paid for it.
#[cold]
#[inline(never)]
fn most_off(cx: &Cx, changers: &[ObjectId], player: PlayerId, costed: Costed) -> u32 {
    const MUCH: u32 = 1 << 20;
    let mut off = 0;
    change_any(cx, changers, player, costed, ManaCost { generic: MUCH, ..ManaCost::ZERO }, None, &[], None, &mut |total, least| {
        off = off.max(MUCH.saturating_sub(at_least(total, least).mana_value()));
        false
    });
    off
}

/// The alternatives of a mana ability whose yields were worked out (`worked_out_yields`): one for each pool it could make,
/// as `alternative` otherwise is, each once.
#[cold]
#[inline(never)]
fn worked_out_alternatives(alternatives: &mut Vec<Alternative>, alternative: Alternative, pools: &[[u32; 6]], tapped: bool) {
    for &pool in pools {
        let each = Alternative { fixed: pool, k: 0, types: 0, combination: false, tapped, ..alternative };
        if !alternatives.contains(&each) {
            alternatives.push(each);
        }
    }
}

/// Mana that can pay a cost after its announcement (CR 601.2g, 605.3a): priority-only sources must be floated first.
pub fn available(cx: &Cx, player: PlayerId) -> Available {
    available_without(cx, player, None, ManaWindow::Payment)
}

/// How a mana ability that doesn't say what it makes, or whose cost isn't told before it is paid, is counted in what a player has
/// to pay with (`available_on`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Untold {
    /// It may pay anything (`Available::unknown`).
    Anything,
    /// What it makes is worked out (`worked_out_yields`); with a cost not told it may pay anything.
    WorkedOut,
    /// For a cast its player has to make if able (`required`): what it makes is worked out, and where its cost is not told (a
    /// symbol its player may pay with life or with mana) it is counted as costing no mana. Paying changes the board, so it is
    /// counted as well with what each mana ability could make once others had changed what it reads (`later::changed`: their
    /// damage, their life paid or gained, whatever else they do) or taken a permanent (`later::availables`). So what is counted is
    /// never less than there could be, and what it doesn't cover can't be paid.
    AtMost,
}

/// What `player` has to pay with, `skip` kept untapped: a permanent whose own {T} is in the cost being paid cannot also be
/// tapped or sacrificed for mana to pay it (CR 602.2b, 605.3b). Its other mana abilities count.
pub(crate) fn available_without(cx: &Cx, player: PlayerId, skip: Option<ObjectId>, window: ManaWindow) -> Available {
    available_as(cx, player, skip, window, false, None)
}

/// `available`, with the yield of a mana ability that states none (Gaea's Cradle's "Add {G} for each creature you control")
/// worked out by running it for every answer it asks (`worked_out_yields`), as it is while a card is played with the mana of
/// lands alone: off the ordinary path - for a question a client asks of one proposal (`turn::declaration_payment`), never for
/// every request. A yield that can't be worked out so leaves the reading not known (`Available::unknown`), as ever.
pub(crate) fn available_worked_out(cx: &Cx, player: PlayerId) -> Available {
    available_judged(cx, player, None, ManaWindow::Payment, false, None, Untold::WorkedOut, &[])
}

/// Whether `player` could pay `mana` together with `cost`'s parts that tap permanents (`Claim`), for an ability of `source` - and,
/// `convoke`, with convoke's creatures besides: the judgment a cast or an activation makes of them, for a test.
#[cfg(test)]
pub(crate) fn claimed_covers(cx: &Cx, player: PlayerId, source: ObjectId, cost: &Cost, mana: &ManaCost, convoke: bool) -> bool {
    let claims = claims_of(&[cost], source, None);
    let plain = available(cx, player);
    let claimed = plain.claiming(cx, player, &claims, convoke).unwrap_or(plain);
    let a = if convoke { claimed.tapping(cx, player, TapFor::spell(PayWith { convoke: true, ..PayWith::NONE })) } else { claimed };
    a.covers(mana)
}

/// A part of the cost being judged that taps untapped permanents of its payer's (CR 601.2h, 118.3): Sephara's "tap four untapped
/// creatures you control with flying", "Tap an untapped creature you control" in an ability's cost - the part, the permanents
/// it taps (`p`), and what it is paid for (`source`, asked as `by`). The permanents are tapped as the cost is paid, after the
/// mana abilities (CR 601.2g-h): one tapped for mana, or sacrificed for it, can't be one of them, so the mana judged for that
/// cost is what is left once `p.count` of them are kept for it (`Available::claiming`, `Gang::need`).
#[derive(Clone, Copy)]
pub(crate) struct Claim {
    cost: Cost,
    pub(crate) p: PermanentCost,
    source: ObjectId,
    by: Option<Linked>,
}

impl Claim {
    /// The untapped permanents of `player`'s it could tap, `skip` apart.
    pub(crate) fn eligible(&self, cx: &Cx, player: PlayerId, skip: Option<ObjectId>) -> Vec<ObjectId> {
        let asker = Asker { instance: None, source: self.source, controller: player, by: self.by, spell: false };
        let taps = |t: &ObjectId| skip != Some(*t) && !cx.s().obj(*t).tapped && pays_permanents(cx, &self.cost, &self.p, &asker, *t, None);
        cx.permanents_of(player).into_iter().filter(taps).collect()
    }
}

/// The parts of `costs`, paid together for `source`, that tap untapped permanents (`Claim`): each with whether the source's
/// own {T} is in any of them, which keeps it out of them (`pays_permanents`). A part whose permanents must already be tapped
/// pays nothing here, nor does a tap of X permanents (`VariableCost::TapX`): those are judged as they were.
pub(crate) fn claims_of(costs: &[&Cost], source: ObjectId, by: Option<Linked>) -> Vec<Claim> {
    fn taps_permanents(cost: &Cost) -> bool {
        cost.tap_permanents || cost.components.iter().any(taps_permanents)
    }
    // Nearly every cost taps none: nothing allocated for it.
    if !costs.iter().any(|c| taps_permanents(c)) {
        return Vec::new();
    }
    let mut parts = Vec::new();
    for cost in costs {
        atomic_costs(cost, &mut parts);
    }
    let tap = costs.iter().any(|c| c.tap);
    parts
        .into_iter()
        .filter(|part| part.tap_permanents)
        .filter_map(|part| part.permanents.filter(|p| !p.tapped && p.count > 0).map(|p| Claim { cost: Cost { tap: part.tap || tap, ..*part }, p, source, by }))
        .collect()
}

/// `available_without`. `defer`: each source's own abilities are kept until those that could tap it are known
/// (`Repeat::Tap`); without it they are counted as they are found, and finding such an ability starts over with it - so a
/// board with none pays nothing for them. `tap`: what may be tapped for the cost judged rather than make mana for it - each
/// such permanent sure to be tapped for it where none of its mana abilities would spend it, and otherwise one more
/// alternative of what would (its own abilities, the abilities that would tap or sacrifice it).
pub(crate) fn available_as(cx: &Cx, player: PlayerId, skip: Option<ObjectId>, window: ManaWindow, defer: bool, tap: Option<TapFor>) -> Available {
    available_judged(cx, player, skip, window, defer, tap, Untold::Anything, &[])
}

/// `available_as`, with what is not told counted as `work_out` says - at the most it could be (`Untold::AtMost`) while a cast that
/// must be made is being made, or only lands' mana may be spent on one; `claims`, the parts of the cost being judged that tap
/// permanents, each a requirement of the search (`Claim`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn available_judged(cx: &Cx, player: PlayerId, skip: Option<ObjectId>, window: ManaWindow, defer: bool, tap: Option<TapFor>, work_out: Untold, claims: &[Claim]) -> Available {
    available_on(cx, player, skip, window, defer, tap, work_out, claims, player, later::View::Whole)
}

/// What `viewer`, another player, may be told `player` has to pay with: nothing hidden from `viewer` tells of it (CR 400.2). The cards
/// in their hand are left out of it (Elvish Spirit Guide's mana), and a permanent of theirs face down that may be sacrificed for
/// mana leaves it unknown, whatever its card is (CR 708.5; `later`).
pub(crate) fn available_in_public(cx: &Cx, player: PlayerId, viewer: PlayerId) -> Available {
    available_on(cx, player, None, ManaWindow::Payment, false, None, Untold::Anything, &[], viewer, later::View::Whole)
}

/// `available_judged` as `viewer` may be told it: the mana abilities of cards in `player`'s hand counted where that is they;
/// `view`: the board judged whole, with what it would be once permanents had left, or a step of that judgment (`later`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn available_on(cx: &Cx, player: PlayerId, skip: Option<ObjectId>, window: ManaWindow, defer: bool, tap: Option<TapFor>, work_out: Untold, claims: &[Claim], viewer: PlayerId, view: later::View) -> Available {
    // The permanents a part of the cost being judged taps are kept for it as its own abilities are (`Gang::need`): judged
    // with every source's abilities known, as gangs are.
    let defer = defer || !claims.is_empty() || !matches!(view, later::View::Whole);
    let view_is_step = !matches!(view, later::View::Whole);
    let mut fixed = cx.s().player(player).pool.0;
    // What changes costs, read once for every mana ability judged (empty, so unallocated, in nearly every game).
    let changers = cost_change_sources(cx);
    // What the player may pay with life rather than the mana of a colored symbol (CR 601.2h, K'rrik's): none in nearly every
    // game. Some mana ability's activatable with it may gain them life before the life is paid (`gains`), or take off the
    // battlefield what stops them paying life (`leaves`).
    let symbol_life = static_rules::symbol_life(cx, player);
    let mut gains = false;
    let mut leaves = false;
    let mut restricted: Vec<(ManaRestriction, [u32; 6], u32)> = Vec::new();
    for (restriction, pool) in cx.s().restricted_of(player) {
        if !restriction.limits() {
            // Mana that pays anything is not a limit (CR 106.6): it is spent as ordinary mana is.
            for m in 0..6 {
                fixed[m] += pool.0[m];
            }
        } else {
            add_available(&mut restricted, restriction, pool.0, 0);
        }
    }
    let mut snow = Vec::new();
    for entry in cx.s().mana_from_of(player).filter(|e| e.snow()) {
        let restriction = entry.restriction.filter(|r| r.limits());
        for m in 0..6 {
            let n = entry.pool.0[m];
            if n == 0 { continue; }
            match restriction {
                None => fixed[m] -= n,
                Some(r) => if let Some((_, pool, _)) = restricted.iter_mut().find(|(kind, ..)| *kind == r) { pool[m] -= n; },
            }
            snow.push(Supply { stage: 0, types: 1 << m, restriction, n, snow: true });
        }
    }
    let mut flex = [0u32; 64];
    // The special actions effects let the player take at mana-ability times (CR 116.2c, 117.1d; Channel's): paid with life, as
    // often as the life there could be by then allows (CR 119.4, `life_by_payment`).
    // While a card is played with the mana of lands alone (Word of Command, CR 724.7), none of these, and only the player's lands
    // make mana for it (`lands_only` below).
    let lands_only = static_rules::land_mana_only(cx, player);
    let work_out = if lands_only || crate::required::under_way(cx.g) { Untold::AtMost } else { work_out };
    if !lands_only {
        let mut from_actions = [0; 6];
        for action in granted_special_actions(cx.s(), player).take(SPECIAL_ACTION_LIMIT) {
            if action.timing == SpecialActionTiming::ManaAbility
                && let Some(def) = activated(cx, action.ability)
                && def.cost.life > 0
            {
                let times = life_activations(life_by_payment(cx, player, None, &|| false), def.cost.life);
                for (available, &adds) in from_actions.iter_mut().zip(&def.adds.0) {
                    // Multiple grants compete for the same life total.
                    *available = adds.saturating_mul(times).max(*available);
                }
            }
        }
        for (available, adds) in fixed.iter_mut().zip(from_actions) {
            *available = available.saturating_add(adds);
        }
    }
    let forbidders = static_rules::activation_forbidders(cx);
    // The mana abilities under way make no mana now: none can be activated again until it has resolved, nor a {T} ability of
    // a source whose {T} one of them is to pay (`UnderWay`, CR 605.3a, 605.3c). Empty, nearly always.
    let under_way = UnderWay::of(cx);
    // The triggered mana abilities waiting on a tap or a sacrifice (CR 605.1b): nearly always none, and then nothing more is
    // asked. With the static abilities that stop them triggering or make them trigger again, found once one triggers.
    let waiting = waiting_mana_triggers(cx);
    let statics = std::cell::RefCell::new(crate::settle::TriggerStatics::new(None));
    // A replacement effect that could change what a permanent tapped for mana produces (CR 106.12b): nearly always none.
    let replaceable = crate::replace::mana_may_be_replaced(cx);
    let mut linked: Vec<(u8, u32)> = Vec::new();
    let mut complex: Vec<(Vec<Alternative>, u32)> = Vec::new();
    // Each source's mana abilities, one list kept for all of them.
    let mut alternatives: Vec<Alternative> = Vec::new();
    // The mana abilities without {T} that may be activated again for as long as their cost can be paid (CR 602.2, 605):
    // each with the source and what one activation spends (`Repeat`).
    // Each with the ability as it is asked (`Asker::by`) and the words of its text (`ability_words`).
    let mut repeatable: Vec<(Alternative, ObjectId, Repeat, Option<Linked>, WordsKey)> = Vec::new();
    // Each source's own mana abilities, kept until the repeatable ones that could tap it are known (`Repeat::Tap`).
    // Kept in one list, each source's a run of it: no list of its own for each source.
    let mut kept: Vec<Alternative> = Vec::new();
    // With whether its alternatives are more than one choice as they are (`source_units`).
    let mut own: Vec<(ObjectId, usize, usize, bool)> = Vec::new();
    let mut spent: Vec<ObjectId> = Vec::new();
    // The permanents that may be tapped for the cost (`tap`), with what each pays; and those whose tap is already one
    // alternative of a source's.
    let mut payers: Vec<(ObjectId, Tap)> = Vec::new();
    let mut placed: Vec<ObjectId> = Vec::new();
    // The mana abilities whose costs tap other permanents (`Gang`), each with the untapped permanents its cost could tap.
    let mut gangs: Vec<Gang> = Vec::new();
    let mut tappable: Vec<Vec<ObjectId>> = Vec::new();
    // The mana abilities that leave their source as it is, with how often each may be activated (`Repeated`).
    let mut repeated: Vec<Repeated> = Vec::new();
    // What the sacrifices that follow a tap make (`Alternative::then`).
    let mut seconds: Vec<Alternative> = Vec::new();
    // More gangs or sacrifices after a tap than an alternative can tell apart (`Joined::MOST`, `Then::MOST`): no game has as
    // many, and one that did would be judged as a board whose yield is unknown, every cost payable.
    let mut too_many = false;
    // What the mana abilities counted take off the battlefield, for what its leaving lets be made (`later`): some of them another
    // permanent, or only themselves; and whether one could not be activated for want of what a permanent's leaving may bring.
    let mut takes = later::Taking::default();
    // Whether one of them takes cards of the hand; and whether one that could be activated or not takes any, or cards of a graveyard.
    let (mut hand_taken, mut card_takers) = (false, false);
    let mut takers: Vec<later::Taker> = Vec::new();
    // Each part of the cost being judged that taps permanents (`Claim`): a gang that makes nothing and needs `p.count` of the
    // permanents it could tap kept for it (`Gang::need`), as `permanent_costs_payable` reads them.
    for claim in claims {
        let eligible = claim.eligible(cx, player, skip);
        gangs.push(Gang { makes: Vec::new(), taps: 1, sourced: false, fodder: 0, sources: 0, need: claim.p.count });
        tappable.push(eligible);
    }
    let given = layers::acquisition_possible(cx.cards(), cx.s());
    // The most life there could be to pay for a mana ability's cost, with what another gains first: asked of one that costs life.
    let life_first = std::cell::OnceCell::new();
    let life_first = || *life_first.get_or_init(|| life_by_payment(cx, player, Some(CostFor::ManaAbility), &|| false));
    // The permanents that may let mana be spent as though it were mana of another kind (CR 609.4b), found once: first asked of
    // a mana ability with a mana cost of its own.
    let spenders = std::cell::OnceCell::new();
    // The yields of a land's mana ability worked out while a card is played with the mana of lands alone (`worked_out_yields`).
    let mut worked: Vec<[u32; 6]> = Vec::new();
    // The abilities that make as much mana as is paid for them (Wizard's Rockets), as there are then.
    let mut turned: Vec<Filter> = Vec::new();
    for &id in cx.s().battlefield() {
        // One whose mana abilities may not be activated may still be tapped for the cost (convoke, CR 702.51a).
        let closed = lands_only && !static_rules::land_of(cx, id, player);
        if !activation_source(cx, id, player, given) || closed && tap.is_none() {
            continue;
        }
        let chars = cx.chars(id);
        // Each mana ability the source could be activated for now: alternatives, of which one is (CR 605.3b).
        alternatives.clear();
        // Some mana ability sacrifices it without tapping it (an Eldrazi Spawn's): whether its alternatives are more than one
        // choice as they are (`source_units`). Read from the abilities, so a source with none of these pays nothing for it.
        let mut sacrifices_it = false;
        for (index, ability) in chars.abilities().enumerate().take(if closed { 0 } else { usize::MAX }) {
            // Asked as the ability it is (CR 607.5): one an effect gave the source reads only its own links.
            let by = if given { cx.link_nth(id, &chars, index) } else { None };
            let Some(def) = activated(cx, ability) else { continue };
            if !activation_permitted(cx, id, player, ability, index, def, by) { continue; }
            // One kept for its own {T} (`skip`) makes the mana that neither taps nor takes it: a counter off Cryptic Trilobite.
            if !def.is_mana_ability()
                || skip == Some(id) && (def.cost.tap || def.cost.sacrifice_self)
                || !window.allows(def)
                || def.from != ZoneKind::Battlefield
                || under_way.bars(cx, id, &chars, index, ability, def)
                || limit_reached(cx, id, &chars, index, def)
                || static_rules::activation_barred(cx, &forbidders, player, id, def)
            {
                continue;
            }
            let _text = ability_text(cx, id, index);
            let costed = Costed::Ability(id, ability, by);
            let cost = mana_activation_cost(cx, &changers, player, costed, def);
            let payable = |cost: &Cost| mana_ability_payable(cx, &cost_asker(cx, player, id, &chars, index, ability, by, def, cost), def, cost, Judged::Activation);
            let from_hand = takes_from_hand(&cost);
            card_takers |= from_hand || later::pays_from_graveyard(def, &cost);
            // One whose life falls short now may be activated once another has gained it (CR 601.2g: The Great Henge's).
            if !payable(&cost) && !(cost.life > 0 && life_first() >= i64::from(cost.life) && payable(&Cost { life: 0, ..cost })) {
                takes.unmet |= later::pays_from_graveyard(def, &cost);
                continue;
            }
            // The additional costs static abilities apply to it (CR 118.8, 605.3a), judged where its cost changes are.
            if !imposed_payable(cx, &changers, cx, player, costed, Some(CostFor::ManaAbility), false) {
                continue;
            }
            // "Activate only if ..." (CR 602.5b): a Verge's second color is not there without its land type.
            if let Some(condition) = def.condition
                && !condition(cx, &Asker { instance: Some(AbilityInstance {ability,acquisition:instance_nth(cx,id,&chars,index)}), source: id, controller: player, by, spell: false })
            {
                takes.unmet = true;
                continue;
            }
            // The card being cast, or whose own ability is being activated, is none of those it could take.
            if from_hand && cards_of_hand(&cost) > hand_beside(cx, player, skip) {
                continue;
            }
            hand_taken |= from_hand;
            let discards = later::discards(def, &cost);
            takes.discards |= discards;
            let taken = takes.note(cx, &changers, player, costed, id, def) || discards;
            // Each card there is one activation, and one more there another.
            takes.unmet |= cost.exile_from_graveyard > 0 && matches!(Repeat::of(&cost, def), Some(Repeat::Card(_)));
            // It makes more where its source's power is greater.
            takes.unmet |= matches!(def.mana_capability, Some(ManaCapability::CurrentPowerOneColor));
            // Whether its effect sacrifices its source: run only where the answer is used, for the boards reached from this one or a
            // trigger that waits on the sacrifice, and otherwise once the source is seen to hold something back (`later::may_free`).
            let mut goes = false;
            let mut effect_untold = false;
            if cx.cards().mana_effect_sacrifices[ability.card.0 as usize] && def.mana.is_some() && !def.cost.sacrifice_self {
                let asker = Asker { instance: Some(AbilityInstance { ability, acquisition: instance_nth(cx, id, &chars, index) }), source: id, controller: player, by, spell: false };
                let used = || view_is_step || !waiting.is_empty() && sacrifice_waited_on(cx, &waiting, &statics, id);
                match used().then(|| later::sacrificed_by_effect(cx, &asker, def, &cost)) {
                    Some(Some(does)) => goes = does,
                    Some(None) => effect_untold = true,
                    None => takes.by_effect.push((asker, def, cost)),
                }
                if goes {
                    takes.themselves.push(id);
                }
            }
            // A yield not stated, a cost in mana paid in a way announced (Phyrexian, {2/W}), or a cost of tapped permanents
            // (chosen once its mana is paid, and paid again for each, CR 601.2g-h), is not judged.
            // Its mana of one color named: so many (`Adds::any`), the power of its source (`ManaCapability::CurrentPowerOneColor`), or by
            // the permanent it takes, which each of those says where that is all its cost is (`ByTaken::ManaValue`).
            let one_color = match def.mana_capability {
                Some(ManaCapability::CurrentPowerOneColor) => chars.power.unwrap_or(0).max(0) as u32,
                Some(ManaCapability::TakenManaValue(_)) => u32::from(matches!(Repeat::of(&cost, def), Some(Repeat::Take(..)))),
                _ => u32::from(def.adds_any),
            };
            let unstated = def.adds.0.iter().all(|&n| n == 0) && one_color == 0
                && !matches!(def.mana_capability, Some(ManaCapability::FiniteBundles(..) | ManaCapability::CurrentPowerOneColor))
                // What a mana battery lists is the least it makes.
                || work_out == Untold::AtMost && def.x_is_mana_amount;
            // While a card is played with the mana of lands alone (Word of Command, `EffectKind::LandManaOnly`), what such an
            // ability makes is worked out by running it for every answer it asks (`effect_productions`): the few lands there
            // are, judged exactly, as whether the card can be played at all asks (owner ruling 2026-11-27).
            // For a cast that must be made, so is one that does more than add what it lists, which may make more than that (Nykthos's
            // devotion, listed as one mana of the color named). For any payment, so is a mana battery with counters on it, which makes
            // more for each (CR 601.2g).
            let more = work_out == Untold::AtMost
                && def.mana.is_some()
                && !matches!(def.mana_capability, Some(ManaCapability::FiniteBundles(..) | ManaCapability::CurrentPowerOneColor | ManaCapability::TakenManaValue(_)))
                || def.x_is_mana_amount && !unstated && matches!(def.cost.variable, Some(VariableCost::RemoveAnyNumberOfCounters(kind)) if cx.s().obj(id).counters(kind) > 0);
            let turns = match def.mana_capability {
                Some(ManaCapability::AnnouncedXCombination(colors)) if work_out == Untold::AtMost && (def.cost.tap || def.cost.sacrifice_self) => Some(colors),
                _ => None,
            };
            let mut combined = None;
            let worked_out = (unstated && work_out != Untold::Anything || more)
                && turns.is_none()
                && worked_out_yields(cx, id, player, viewer, ability, index, by, &mut worked, &mut combined);
            // One that works out how much it makes may make more once a permanent has left (The Core's, for each permanent card in its
            // owner's graveyard).
            takes.unmet |= worked_out && work_out == Untold::AtMost && {
                let listed = def.adds.0.iter().sum::<u32>() + one_color;
                unstated || worked.iter().any(|made| made.iter().sum::<u32>() > listed)
            };
            // A mana ability that does more than add its mana (The Great Henge's life) may gain life for symbols paid with it.
            gains |= def.mana.is_some();
            // One whose cost takes a permanent off the battlefield (Phyrexian Altar's sacrifice), or whose effect may do
            // anything, may take away what stops its controller paying life (Platinum Emperion, Yasharn) before it is paid.
            leaves |= !symbol_life.is_none()
                && (def.mana.is_some() || takes_a_permanent(&def.cost) || def.cost_choice.iter().any(|way| takes_a_permanent(&way.cost)));
            let cost_untold = cost.mana.has_phyrexian()
                || cost.mana.twobrid != [0; 5]
                // A symbol of its cost that may be paid with life rather than mana (CR 601.2h, K'rrik's), as a Phyrexian one.
                || symbol_life.reaches(&cost.mana)
                // A way of paying chosen as it is activated that has mana of its own or taps permanents (as the cost's own does)
                // adds what is judged here; one that does neither (forage) leaves the yield as stated.
                || def.cost_choice.iter().any(|way| way.cost.mana != ManaCost::ZERO)
                // A reduction may give the payer several distinct totals. As with a yield not stated, leave advice
                // open rather than treating its first hybrid announcement as the only payable one.
                || (!changers.is_empty() || def.cost_change.is_some()) && change_any(cx, &changers, player, costed, def.cost.mana, None, &[], None,
                    &mut |other, least| at_least(other, least) != cost.mana);
            // One its source's {T} or sacrifice pays for is activated once, so it makes no more than it would for nothing.
            let for_nothing = cost_untold && work_out == Untold::AtMost && (def.cost.tap || def.cost.sacrifice_self);
            if unstated && !worked_out && turns.is_none()
                || effect_untold
                || cost_untold && !for_nothing
                || def.cost.permanents.is_some_and(|p| p.tapped)
                || def.cost_choice.iter().any(|way| way.cost.permanents.is_some_and(|p| p.tapped))
            {
                return Available {
                    snow,
                    fixed,
                    flex,
                    unknown: true,
                    takes: false,
                    changers,
                    grantors: pay_with_grantors(cx),
                    restricted,
                    any: AnyMana::No,
                    spenders: Vec::new(),
                    as_though: [0; 6],
                    linked,
                    complex: Vec::new(),
                    spent: Vec::new(),
                    skip: skip.unwrap_or(ObjectId::NONE),
                    tapped: [0; 32],
                    bent: 0,
                    tap_cap: 0,
                    guessed: Default::default(),
                    more: None,
                };
            }
            let source = ability_payment(cx, id, &chars, false, cost.mana.x > 0);
            // Its own cost, as the mana that may pay for this ability pays it (CR 609.4b, 605.3a).
            let mut owed = if for_nothing || turns.is_some() { ManaCost::ZERO } else { ManaCost { x: 0, ..cost.mana } };
            if !owed.is_zero() {
                let spenders = spenders.get_or_init(|| static_rules::any_mana_spenders(cx));
                if !spenders.is_empty() {
                    let purpose = SpendingFor::Activating(source, AbilityInstance { ability, acquisition: instance_nth(cx, id, &chars, index) });
                    owed = static_rules::lets_spend_any_mana(cx, spenders, &Spending { player, source: Some(id), purpose }).view(&owed);
                }
            }
            let mut alternative = Alternative {
                snow: chars.supertypes.snow, extra_snow: [0; 6], produced_snow: 0, any: 0, any_snow: 0,
                fixed: def.adds.0,
                k: one_color,
                types: if one_color > 0 { any_types(cx, id, player, def, by) } else { 0 },
                combination: one_color > 1 && !def.any_color && def.mana_capability.is_none(),
                restriction: def.restricted.filter(|r| r.limits()).map(|r| restriction_from(cx, id, r, by)),
                cost: owed,
                source,
                extra: [0; 6],
                produced: 0,
                tapped: false,
                sacrificed: def.cost.sacrifice_self || goes,
                taps: None,
                joins: None,
                then: None,
            };
            // Its cost's sacrifice of its source, or its effect's, triggers what waits on one (CR 605.1b: Crime Novelist's, with a
            // Treasure), whatever it adds.
            if (def.cost.sacrifice_self || goes) && !waiting.is_empty() {
                sacrifice_triggers(cx, &waiting, &statics, id, &mut alternative);
            }
            sacrifices_it |= def.cost.sacrifice_self && !def.cost.tap;
            // A cost that taps other permanents (`Gang`): what one activation makes is worked out as a source's alternatives
            // are, apart from the source's own, and is the gang's; the source's own {T}, where it has one, is its alternative.
            let gang = gang_shape(&cost);
            // What the later questions of it below read (`Repeat`).
            let words = if cx.s().text_changed { Query::words(cx, id).key() } else { WordsKey::PRINTED };
            if gang.is_some() && !defer {
                return available_on(cx, player, skip, window, true, tap, work_out, claims, viewer, view);
            }
            // One that neither taps nor sacrifices its source leaves it for its other abilities, each activated for itself (CR
            // 113.2c, 602.5b-c: two a Necrotic Ooze has): a source of its own, as often as it may be (`Repeated`).
            let own_source = gang.is_none() && !def.cost.tap && !def.cost.sacrifice_self;
            let earlier = (gang.is_some() || own_source).then(|| std::mem::take(&mut alternatives));
            let from = alternatives.len();
            'yields: {
            // "{X}, ...: Add X mana in any combination of colors" turns as much mana as is put into it into as much (`Filter`), of
            // any type where a replacement effect may change it, and makes besides what a reduction takes off its cost and what
            // its tap triggers: counted at the most it could be.
            if let Some(colors) = turns {
                let of_colors = Color::ALL.into_iter().filter(|&c| colors.has(c)).fold(0, |types, c| types | 1 << c.mana() as u8);
                let types = if replaceable && def.cost.tap { 63 } else { of_colors };
                turned.push(Filter { from: 63, from_snow: false, source, types, snow: chars.supertypes.snow });
                if def.cost.tap && !waiting.is_empty() {
                    tap_triggers(cx, &waiting, &statics, id, player, types, &mut alternative);
                }
                let k = most_off(cx, &changers, player, costed) + alternative.produced + alternative.produced_snow;
                alternatives.push(Alternative { k, types, combination: true, produced: 0, produced_snow: 0, tapped: def.cost.tap, ..alternative });
                break 'yields;
            }
            if worked_out {
                // What the replacement effects on its mana would leave of each pool (CR 106.12b), as of a yield stated below.
                if replaceable && def.cost.tap {
                    let restriction = def.restricted.map(|r| restriction_from(cx, id, r, by));
                    let replaced = |made: &[u32; 6]| replaced_yields(cx, id, player, *made, 0, 0, restriction);
                    worked = worked.iter().flat_map(|made| replaced(made).map_or_else(|| vec![*made], |out| out.iter().map(|o| o.mana.0).collect())).collect();
                }
                worked_out_alternatives(&mut alternatives, alternative, &worked, def.cost.tap);
                if let Some((made, k, types)) = combined {
                    alternatives.push(Alternative { fixed: made, k, types, combination: true, tapped: def.cost.tap, ..alternative });
                }
                // Its tap triggers what waits on one, as below: the effect worked out is the ability's alone.
                if def.cost.tap && !waiting.is_empty() {
                    for a in &mut alternatives[from..] {
                        let types = a.produces(None) | a.types;
                        if types != 0 {
                            tap_triggers(cx, &waiting, &statics, id, player, types, a);
                        }
                    }
                }
                break 'yields;
            }
            if let Some(ManaCapability::FiniteBundles(bundles, _)) = def.mana_capability {
                for bundle in bundles {
                    let outcomes = if replaceable && def.cost.tap {
                        replaced_yields(cx, id, player, bundle.0, 0, 0,
                            def.restricted.map(|r| restriction_from(cx, id, r, by)))
                    } else { None };
                    let outcomes = outcomes.unwrap_or_else(|| vec![ManaProduction { permanent: id, player, to: player,
                        mana: *bundle, restriction: def.restricted.map(|r| restriction_from(cx, id, r, by)), lasts: ManaLasts::Step }]);
                    for outcome in outcomes {
                        let mut each = Alternative { fixed: outcome.mana.0, k: 0, types: 0,
                            restriction: outcome.restriction.filter(|&r| r != ManaRestriction::GainsHaste),
                            tapped: def.cost.tap, ..alternative };
                        let types = each.produces(None);
                        if !waiting.is_empty() && def.cost.tap && types != 0 {
                            tap_triggers(cx, &waiting, &statics, id, player, types, &mut each);
                        }
                        if let Some(repeat) = Repeat::of(&cost, def) {
                            if !defer {
                                return available_on(cx, player, skip, window, true, tap, work_out, claims, viewer, view);
                            }
                            repeatable.push((each, id, repeat, by, words));
                        } else if !alternatives.contains(&each) {
                            alternatives.push(each);
                        }
                    }
                }
                break 'yields;
            }
            // Mana of a type chosen from none is no mana (Thespian's Stage copying Sunken Citadel has no chosen color).
            if alternative.types == 0 {
                alternative.k = 0;
            }
            alternative.tapped = def.cost.tap;
            // What the replacement effects on its mana would leave of it (CR 106.12b), where any would change it: one
            // alternative for each outcome, with the triggers its tap would trigger judged on that (CR 106.12a).
            if replaceable
                && def.cost.tap
                && let Some(outcomes) = replaced_yields(
                    cx,
                    id,
                    player,
                    alternative.fixed,
                    alternative.k,
                    alternative.types,
                    def.restricted.map(|r| restriction_from(cx, id, r, by)),
                )
            {
                for o in outcomes {
                    let mut replaced = Alternative {
                        fixed: o.mana.0,
                        k: 0,
                        types: 0,
                        restriction: o.restriction.filter(|r| r.limits()),
                        ..alternative
                    };
                    let types = replaced.produces(None);
                    if !waiting.is_empty() && types != 0 {
                        tap_triggers(cx, &waiting, &statics, id, player, types, &mut replaced);
                    }
                    if !alternatives.contains(&replaced) {
                        alternatives.push(replaced);
                    }
                }
                break 'yields;
            }
            // Only a mana ability with {T} in its cost taps the permanent for mana (CR 106.12), and so triggers what waits on
            // a tap.
            if !waiting.is_empty() && def.cost.tap {
                let types = alternative.produces(None) | alternative.types;
                if types != 0 {
                    tap_triggers(cx, &waiting, &statics, id, player, types, &mut alternative);
                }
            }
            if let Some(repeat) = Repeat::of(&cost, def) {
                // One that taps or sacrifices other permanents shares them with their own abilities: theirs are kept until
                // it is known (`source_units`).
                if !defer {
                    return available_on(cx, player, skip, window, true, tap, work_out, claims, viewer, view);
                }
                repeatable.push((alternative, id, repeat, by, words));
                break 'yields;
            }
            alternatives.push(alternative);
            } // 'yields
            if !waiting.is_empty()
                && from < alternatives.len()
                && let Some(p) = cost.permanents.filter(|p| p.action == PermanentAction::Sacrifice)
            {
                sacrificed_alternatives(cx, &waiting, &statics, player, id, &cost, &p, by, from, &mut alternatives);
            }
            if taken && let later::View::Sources(_) = view {
                let takes = later::Taker::of(cx, player, skip, &changers, id, def, &cost, costed, by, gang.is_none());
                takers.extend(takes.map(|mut t| {
                    t.instance = Some(AbilityInstance { ability, acquisition: instance_nth(cx, id, &chars, index) });
                    t.makes = alternatives[from..].to_vec();
                    t
                }));
            }
            if let Some(earlier) = earlier {
                let makes = std::mem::replace(&mut alternatives, earlier);
                let Some((p, sourced)) = gang else {
                    // None made where each activation takes something else (`Repeat`), counted by what there is of it.
                    if !makes.is_empty() {
                        let by_cost = activations_paid(cx, id, def, &cost, life_first);
                        let of = (id, AbilityInstance { ability, acquisition: instance_nth(cx, id, &chars, index) });
                        repeated.push(Repeated { of, makes, limit: activations_left(cx, id, &chars, index, def).into_iter().chain(by_cost).min() });
                    }
                    continue;
                };
                let i = join_gang(cx, player, skip, id, &cost, &p, by, sourced, makes, &mut gangs, &mut tappable);
                too_many |= i > Joined::MOST;
                if sourced {
                    alternatives.push(Alternative::joining(Join::Source(i)));
                }
            }
        }
        // Tapped for the cost, or for its mana: one alternative more of a source some of whose mana abilities tap or sacrifice
        // it - one of those (`source_units`).
        if let Some(colors) = tap.filter(|_| skip != Some(id) && cx.s().obj(id).controller == player).and_then(|t| t.payer(cx, id, &chars)) {
            payers.push((id, colors));
            if !alternatives.is_empty() {
                alternatives.push(Alternative::tapping(colors));
                placed.push(id);
            }
        }
        if !defer {
            if sacrifices_it {
                let spending = source_units(&alternatives, &[], &[], &[], &mut seconds, &mut too_many);
                account_uses(&spending, &mut gangs, &seconds, &mut fixed, &mut flex, &mut restricted, &mut linked, &mut complex);
            } else {
                account(&alternatives, 1, &mut fixed, &mut flex, &mut restricted, &mut linked, &mut complex);
            }
        } else if !alternatives.is_empty() {
            own.push((id, kept.len(), kept.len() + alternatives.len(), sacrifices_it));
            kept.extend_from_slice(&alternatives);
        }
    }
    // The mana abilities of the cards in their hand (CR 113.6, 605.1a: Elvish Spirit Guide's "Exile this card from your hand"): a
    // source each, as a permanent is, whose one use takes the card. None for a card played with the mana of lands alone.
    let mut cards = if viewer == player && !lands_only { hand_sources(cx, player, skip, window, &changers, &forbidders, &under_way, &mut too_many) } else { Vec::new() };
    if card_takers {
        // A mana ability that draws or mills may bring a card for one of these to take (Millikin's for Molt Tender): which, nobody knows.
        too_many |= moves_unknown_cards(cx, player);
        // Each card one of those above could take, for its one use: among the uses of its own it has.
        for &(each, source, repeat, by, words) in &repeatable {
            let Repeat::Card(cost) = repeat else { continue };
            let _text = cx.ability_text(source, || words.words());
            for id in cards_to_take(cx, player, source, &cost, by).into_iter().filter(|&id| skip != Some(id)) {
                let i = cards.iter().position(|card| card.id == id).unwrap_or_else(|| {
                    cards.push(later::Uses::of(id));
                    cards.len() - 1
                });
                // One that discards it puts it into the graveyard, as one that sacrifices a permanent does.
                let card = &mut cards[i];
                if !cost.discard.is_none() {
                    if !card.takes.contains(&(later::Taken::Discarded, each)) {
                        card.takes.push((later::Taken::Discarded, each));
                    }
                } else if !card.own.contains(&each) {
                    card.own.push(each);
                }
            }
        }
    }
    if matches!(view, later::View::Whole) {
        for card in &cards {
            let spending = [&card.own[..], &later::makes(&card.takes)].concat();
            account(&spending, 1, &mut fixed, &mut flex, &mut restricted, &mut linked, &mut complex);
        }
    }
    // An ability that taps an untapped permanent of its controller's (Urza, Lord High Artificer's "Tap an untapped artifact
    // you control: Add {U}") is activated once for each such permanent, and taps it as the permanent's own {T} would: each
    // is a source whose alternatives are its own {T} mana abilities and those that could tap it - one of them, never both -
    // each then followed by one that sacrifices it (`source_units`). Its mana abilities that neither tap nor sacrifice it are
    // a source apart; one with only such abilities has the tap counted on its own.
    let taps: Vec<(Alternative, ObjectId, Cost, PermanentCost, Option<Linked>, WordsKey)> = repeatable
        .iter()
        .filter_map(|&(a, source, repeat, by, words)| match repeat {
            Repeat::Tap(cost, p) => Some((a, source, cost, p, by, words)),
            _ => None,
        })
        .collect();
    let tapping = |target: ObjectId| -> Vec<Alternative> {
        if cx.s().obj(target).tapped {
            return Vec::new();
        }
        taps.iter()
            .filter(|(_, source, cost, p, by, words)| {
                let _text = cx.ability_text(*source, || words.words());
                pays_permanents(cx, cost, p, &Asker { instance: None, source: *source, controller: player, by: *by, spell: false }, target, Some(CostFor::ManaAbility))
            })
            .map(|&(a, ..)| a)
            .collect()
    };
    // So, each permanent a gang's cost could tap (`Gang`): one more alternative of it is being tapped for that cost. One with
    // no other use is sure to be (`sure`). Tapped for a part of the cost being judged (`Claim`) is another, apart: that tap
    // comes with the cost, after every mana ability (CR 601.2h), so no sacrifice for mana follows it (`source_units`).
    let needs: Vec<bool> = gangs.iter().map(|g| g.need > 0).collect();
    let joining = |target: ObjectId, into: &mut Vec<Alternative>, claimed: &mut Vec<Alternative>| {
        for (i, eligible) in tappable.iter().enumerate() {
            if eligible.contains(&target) {
                let join = Alternative::joining(Join::Tapped(i as u32));
                if needs[i] { claimed.push(join) } else { into.push(join) }
            }
        }
    };
    // A repeatable ability is activated once for each thing its cost spends: each permanent it could sacrifice (Ashnod's
    // Altar, Krark-Clan Ironworks) or exile (Food Chain) has the abilities that could take it among its alternatives - so one
    // taken by one is not by another, nor sacrificed for its own mana as well - and each counter it could remove one
    // activation. Each with what that permanent's sacrifice triggers (`sacrifice_triggers`: an artifact's, with Crime Novelist).
    let taking = |target: ObjectId| -> Vec<(later::Taken, Alternative)> {
        let mut triggered = None;
        repeatable
            .iter()
            .filter_map(|&(a, source, repeat, by, words)| match repeat {
                Repeat::Take(cost, p, makes) if {
                    let _text = cx.ability_text(source, || words.words());
                    pays_permanents(cx, &cost, &p, &Asker { instance: None, source, controller: player, by, spell: false }, target, Some(CostFor::ManaAbility))
                } => {
                    let how = later::Taken::by(p.action);
                    let a = if waiting.is_empty() || how != later::Taken::Sacrificed {
                        a
                    } else {
                        a.with_triggered(triggered.get_or_insert_with(|| {
                            let mut y = Alternative::tapping(Tap::Bends);
                            sacrifice_triggers(cx, &waiting, &statics, target, &mut y);
                            y
                        }), 1)
                    };
                    let a = match makes {
                        ByTaken::Listed => a,
                        ByTaken::ManaValue(more) => Alternative { k: if a.types == 0 { 0 } else { more + Query::mana_value(cx, target) }, ..a },
                        // The types this land could produce (CR 106.7), not every land's.
                        ByTaken::Types => {
                            let (colors, colorless) = producible_types(cx, target);
                            let types = colors.0 | if colorless { 1 << Mana::C as u8 } else { 0 };
                            Alternative { types, k: if types == 0 { 0 } else { a.k }, ..a }
                        }
                    };
                    Some((how, a))
                }
                _ => None,
            })
            .collect()
    };
    let taken = repeatable.iter().any(|&(_, _, repeat, ..)| matches!(repeat, Repeat::Take(..)));
    // A source with a mana ability that taps or sacrifices it has the abilities that could tap or sacrifice it otherwise
    // among the same alternatives (`source_units`): its tap is spent once and its sacrifice once, and a sacrifice may follow
    // any tap but convoke's.
    let others = !taps.is_empty() || !gangs.is_empty() || taken;
    // What each source could do here, apart: for the boards reached from this one, or with what could be done on those this one
    // was reached from (`later`).
    if !matches!(view, later::View::Whole) {
        let use_of = |id: ObjectId, own: &[Alternative], split: bool| {
            let mut uses = later::Uses { own: own.to_vec(), split, ..later::Uses::of(id) };
            if others && skip != Some(id) {
                uses.taps = tapping(id);
                joining(id, &mut uses.taps, &mut uses.claimed);
                uses.takes = taking(id);
            }
            uses
        };
        let mut uses: Vec<later::Uses> = own.iter().map(|&(id, from, to, split)| use_of(id, &kept[from..to], split)).collect();
        for target in cx.permanents_of(player).into_iter().filter(|&t| skip != Some(t) && !own.iter().any(|&(id, ..)| id == t)) {
            let tapped_for: Vec<Alternative> = payers.iter().filter(|&&(p, _)| p == target && !placed.contains(&p)).map(|&(_, colors)| Alternative::tapping(colors)).collect();
            let each = use_of(target, &tapped_for, false);
            if !each.taps.is_empty() || !each.takes.is_empty() || !each.claimed.is_empty() {
                placed.extend((!tapped_for.is_empty()).then_some(target));
                uses.push(each);
            }
        }
        uses.extend(cards.iter().cloned());
        let mut seen = later::Seen { uses, gangs: std::mem::take(&mut gangs), repeated: std::mem::take(&mut repeated), takers, gains, unmet: takes.unmet, many: too_many };
        match view {
            later::View::Sources(out) => {
                *out = Some(seen);
                return Available::nothing();
            }
            later::View::After(before) => {
                seen.merge(before);
                gains |= seen.gains;
                too_many |= seen.many;
                gangs = seen.gangs;
                repeated = seen.repeated;
                for uses in &seen.uses {
                    if uses.taps.is_empty() && uses.takes.is_empty() && uses.claimed.is_empty() && !uses.split {
                        if !sure(&uses.own, &mut gangs) {
                            account(&uses.own, 1, &mut fixed, &mut flex, &mut restricted, &mut linked, &mut complex);
                        }
                        continue;
                    }
                    spent.push(uses.id);
                    let spending = source_units(&uses.own, &uses.taps, &later::makes(&uses.takes), &uses.claimed, &mut seconds, &mut too_many);
                    account_uses(&spending, &mut gangs, &seconds, &mut fixed, &mut flex, &mut restricted, &mut linked, &mut complex);
                }
            }
            later::View::Whole => {}
        }
        own.clear();
    }
    let others = others && matches!(view, later::View::Whole);
    for &(id, from, to, split) in &own {
        let alternatives = &kept[from..to];
        let (mut tap_outlets, mut sacrifice_outlets, mut claimed) = (Vec::new(), Vec::new(), Vec::new());
        if others {
            tap_outlets = tapping(id);
            joining(id, &mut tap_outlets, &mut claimed);
            if taken {
                sacrifice_outlets = later::makes(&taking(id));
            }
            if !tap_outlets.is_empty() || !sacrifice_outlets.is_empty() || !claimed.is_empty() {
                spent.push(id);
            }
        }
        if tap_outlets.is_empty() && sacrifice_outlets.is_empty() && claimed.is_empty() && !split {
            if !sure(alternatives, &mut gangs) {
                account(alternatives, 1, &mut fixed, &mut flex, &mut restricted, &mut linked, &mut complex);
            }
            continue;
        }
        let spending = source_units(alternatives, &tap_outlets, &sacrifice_outlets, &claimed, &mut seconds, &mut too_many);
        account_uses(&spending, &mut gangs, &seconds, &mut fixed, &mut flex, &mut restricted, &mut linked, &mut complex);
    }
    if others {
        for target in cx.permanents_of(player) {
            // A permanent whose own {T} is in the cost being paid stays to be tapped for it (CR 602.2b, 605.3b).
            if skip == Some(target) || own.iter().any(|&(id, ..)| id == target) {
                continue;
            }
            let (mut tap_outlets, mut claimed) = (tapping(target), Vec::new());
            joining(target, &mut tap_outlets, &mut claimed);
            let sacrifice_outlets = if taken { later::makes(&taking(target)) } else { Vec::new() };
            if tap_outlets.is_empty() && sacrifice_outlets.is_empty() && claimed.is_empty() {
                continue;
            }
            spent.push(target);
            let mut alternatives = Vec::new();
            if let Some(&(_, colors)) = payers.iter().find(|&&(p, _)| p == target && !placed.contains(&p)) {
                alternatives.push(Alternative::tapping(colors));
                placed.push(target);
            }
            let spending = source_units(&alternatives, &tap_outlets, &sacrifice_outlets, &claimed, &mut seconds, &mut too_many);
            account_uses(&spending, &mut gangs, &seconds, &mut fixed, &mut flex, &mut restricted, &mut linked, &mut complex);
        }
    }
    // A gang no source may be chosen for (every permanent it could spend sure to be spent for it) is activated as often as
    // those allow, counted as any source is; the rest are chosen for in the search (`Search::group`), renumbered.
    let mut chosen: Vec<Gang> = Vec::new();
    if !gangs.is_empty() {
        let mut renumbered: Vec<Option<u32>> = Vec::with_capacity(gangs.len());
        for (i, gang) in gangs.into_iter().enumerate() {
            let i = i as u32;
            if complex.iter().flat_map(|(alternatives, _)| alternatives).any(|a| matches!(a.join(), Some(Join::Tapped(j) | Join::Source(j)) if j == i)) {
                renumbered.push(Some(chosen.len() as u32));
                chosen.push(gang);
            } else {
                renumbered.push(None);
                account(&gang.makes, gang.activations(0, 0), &mut fixed, &mut flex, &mut restricted, &mut linked, &mut complex);
            }
        }
        for a in complex.iter_mut().flat_map(|(alternatives, _)| alternatives.iter_mut()) {
            let join = match a.join() {
                Some(Join::Tapped(j)) => renumbered[j as usize].map(Join::Tapped),
                Some(Join::Source(j)) => renumbered[j as usize].map(Join::Source),
                None => None,
            };
            a.joins = join.map(Joined::of);
        }
    }
    // One that costs no mana is activated as often as it may be; one that does is counted once everything that could pay for it
    // is (`Available::add_repeated`).
    // Of those that nothing would stop (`activations_paid`), another just like one adds nothing, and is not added up: what such a
    // one counts for is no count of play's, and a couple of thousand of them (tokens) would come to more than 32 bits hold.
    let mut unending: Vec<Vec<Alternative>> = Vec::new();
    repeated.retain(|r| {
        let mana = r.makes.iter().any(|a| !a.cost.is_zero());
        if !mana && r.limit == Some(crate::MAX_GAME_EVENTS as u32) {
            let makes: Vec<Alternative> = r.makes.iter().map(|a| Alternative { source: ManaPayment::OTHER, ..*a }).collect();
            if unending.contains(&makes) {
                return false;
            }
            unending.push(makes);
        }
        if !mana {
            account(&r.makes, r.limit.unwrap_or(1), &mut fixed, &mut flex, &mut restricted, &mut linked, &mut complex);
        }
        mana
    });
    // The rest are tapped for the cost: nothing else would spend them.
    let (mut tapped, mut bent) = ([0u32; 32], 0u32);
    for &(id, pays) in &payers {
        if !placed.contains(&id) {
            match pays {
                Tap::Pays(colors) => tapped[colors.0 as usize] += 1,
                Tap::Bends => bent += 1,
            }
        }
    }
    let spenders = spenders.into_inner().unwrap_or_else(|| static_rules::any_mana_spenders(cx));
    let mut available = Available {
        snow,
        fixed,
        flex,
        unknown: too_many,
        takes: takes.any() || takes.discards,
        changers,
        grantors: pay_with_grantors(cx),
        restricted,
        any: static_rules::spend_any_mana_always(cx, &spenders, player),
        as_though: if spenders.is_empty() { [0; 6] } else { static_rules::spend_as_though(cx, &spenders, player) },
        spenders,
        linked,
        complex,
        spent,
        skip: skip.unwrap_or(ObjectId::NONE),
        tapped,
        bent,
        tap_cap: tap.map_or(0, |t| t.bend),
        guessed: Default::default(),
        more: More::with_symbol_life(
            More::of(chosen, seconds, Vec::new(), claims.to_vec()),
            symbol_life,
            // An additional cost a static ability applies to mana abilities takes a permanent too (CR 118.8, 605.3a: Brutal
        // Suppression's "Sacrifice a land"), counted wherever one is applied to anything (`imposed_any`).
        if symbol_life.is_none() { SymbolBudget::default() } else { SymbolBudget::of(cx, player, gains, leaves || imposed_any(cx)) },
        ),
    };
    if !turned.is_empty() {
        available.more.get_or_insert_default().filters.extend(turned);
    }
    if !repeated.is_empty() {
        available.add_repeated(repeated);
    }
    if !cards.is_empty() || hand_taken {
        let mut cards: Vec<ObjectId> = cards.into_iter().map(|card| card.id).collect();
        // One that isn't cast is there to be taken by any of them.
        if hand_taken {
            let hand = cx.s().zone(Zone::hand(player)).iter().copied().filter(|&id| skip != Some(id) && !cards.contains(&id)).collect::<Vec<_>>();
            cards.extend(hand);
        }
        available.more.get_or_insert_default().cards = cards;
    }
    // For a cast that must be made, with what could be made once mana abilities have changed what others read (`later::changed`).
    if work_out == Untold::AtMost && !view_is_step && !available.unknown {
        match later::changed(cx, player, skip, window, work_out, viewer) {
            Some(Some(changed)) => available = available_on(cx, player, skip, window, true, tap, work_out, claims, viewer, later::View::After(&[changed])),
            Some(None) => {}
            None => available.unknown = true,
        }
    }
    if !view_is_step && !available.unknown && (takes.any() || takes.discards) && later::may_free(cx, player, viewer, skip, &takes, work_out) {
        match later::availables(cx, player, skip, window, tap, work_out, claims, viewer) {
            Some(later) => {
                let more = available.more.get_or_insert_default();
                (more.later, more.reached) = (later, true);
            }
            // Not every board could be judged: anything may be payable.
            None => available.unknown = true,
        }
    }
    available
}

/// The mana abilities `player` could activate of cards in their hand (CR 113.6, 605.1a: Elvish Spirit Guide's), as the menu of
/// mana abilities offers them (`mana_ability_options_as`), but for one whose mana they may be short of, which is judged with the
/// rest of it: each card with its alternatives, one of which is made as its cost takes the card. `unknown` is set where one
/// makes mana its text doesn't state, or has a cost announced as it is paid, as a permanent's does. Nothing but a look at the
/// cards of the hand where none has one.
#[allow(clippy::too_many_arguments)]
fn hand_sources(cx: &Cx, player: PlayerId, skip: Option<ObjectId>, window: ManaWindow, changers: &[ObjectId], forbidders: &[ObjectId], under_way: &UnderWay, unknown: &mut bool) -> Vec<later::Uses> {
    let mut sources = Vec::new();
    for &id in cx.s().zone(Zone::hand(player)) {
        let card = cx.s().obj(id).card;
        if !cx.cards().hand_mana[card.0 as usize] || skip == Some(id) {
            continue;
        }
        let chars = cx.chars(id);
        let mut alternatives: Vec<Alternative> = Vec::new();
        for (index, ability) in cx.card(card).abilities.iter().enumerate() {
            let AbilityDef::Activated(def) = ability else { continue };
            let ability = AbilityRef { card, index: index as u8 };
            if !def.is_mana_ability()
                || !window.allows(def)
                || def.from != ZoneKind::Hand
                || static_rules::activation_barred(cx, forbidders, player, id, def)
                || !under_way.abilities.is_empty() && under_way.bars(cx, id, &chars, index, ability, def)
            {
                continue;
            }
            let cost = mana_activation_cost(cx, changers, player, Costed::Ability(id, ability, None), def);
            if !can_pay_other_as(cx, &cost_asker(cx, player, id, &chars, index, ability, None, def, &cost), &cost, Judged::Nested, Some(CostFor::ManaAbility))
                || def.condition.is_some_and(|condition| !condition(cx, &Asker { instance: None, source: id, controller: player, by: None, spell: false }))
            {
                continue;
            }
            let k = u32::from(def.adds_any);
            *unknown |= def.mana.is_some() || def.adds.0.iter().all(|&n| n == 0) && k == 0 || cost.mana.has_phyrexian() || cost.mana.twobrid != [0; 5] || !changers.is_empty() && !cost.mana.is_zero();
            let each = Alternative {
                snow: chars.supertypes.snow,
                fixed: def.adds.0,
                k,
                types: if k > 0 { any_types(cx, id, player, def, None) } else { 0 },
                combination: k > 1 && !def.any_color,
                restriction: def.restricted.filter(|r| r.limits()).map(|r| restriction_from(cx, id, r, None)),
                cost: ManaCost { x: 0, ..cost.mana },
                source: ability_payment(cx, id, &chars, false, cost.mana.x > 0),
                tapped: false,
                taps: None,
                ..Alternative::tapping(Tap::Bends)
            };
            if !alternatives.contains(&each) {
                alternatives.push(each);
            }
        }
        if !alternatives.is_empty() {
            sources.push(later::Uses { own: alternatives, ..later::Uses::of(id) });
        }
    }
    sources
}

/// How many times the cost `cost` of a mana ability that neither taps nor sacrifices its source could be paid in one window
/// (CR 605.3a), whatever mana there is (`Repeated`): `None` where only mana limits it. `life` is the most life there could be to
/// pay with (`life_by_payment`), judged for it alone, as any life cost is (KI-108).
///
/// Counters it removes from its source `id` are counted by those there are (Cryptic Trilobite, Ramos's five). A cost that is
/// nothing, or puts a counter on its source, never runs out: as often as a game records events (`MAX_GAME_EVENTS`, RX-1), each
/// activation being one. Every ability printed so is limited to once each turn (Vivi Ornitier's {0}, Wall of Roots's counter),
/// but a cost is the cost as changed, and one of {1} may be nothing (Farrelite Priest's, a Forest by Maskwood Nexus and Life and
/// Limb, with Blossoming Tortoise). Any other is paid once: it exiles or returns its source (Grinning Ignus), which nothing does
/// twice. ({Q} can be paid again and again beside something that taps the permanent, CR 107.6: it is counted here with the first
/// card that has it, Pili-Pala, beside Grand Architect.) Those that tap or sacrifice another permanent are counted apart (`Repeat`, `Gang`).
///
/// To be counted with the first card that has it: Petalmane Baku's "{1}, Remove X ki counters", whose counters may be split between
/// activations, each of its own color.
fn activations_paid(cx: &Cx, id: ObjectId, def: &ActivatedDef, cost: &Cost, life: impl Fn() -> i64) -> Option<u32> {
    let counters = cost.remove_counters.filter(|&(_, each)| each > 0);
    let again = def.cost_choice.is_empty()
        && def.cost.mana.x == 0
        && Cost { tap: true, mana: ManaCost::ZERO, life: 0, remove_counters: None, put_counters: None, ..*cost }.is_tap_only();
    if !again {
        return Some(1);
    }
    let by_life = (cost.life > 0).then(|| life_activations(life(), cost.life));
    let by_counters = counters.map(|(kind, each)| cx.s().obj(id).counters(kind).max(0) as u32 / u32::from(each));
    let unending = cost.mana.is_zero().then_some(crate::MAX_GAME_EVENTS as u32);
    by_life.into_iter().chain(by_counters).chain(unending).min()
}

/// How many times `each` life could be paid out of `life`: no more than a game records events (`MAX_GAME_EVENTS`, RX-1), each
/// activation being one, where there could be any amount of it.
fn life_activations(life: i64, each: u32) -> u32 {
    (life / i64::from(each)).min(crate::MAX_GAME_EVENTS as i64) as u32
}

/// A permanent's own alternatives, `taps` - what other mana abilities could make of its tap (Urza's, a gang's) - and
/// `sacrifices` - what those that could sacrifice it would make (Ashnod's Altar's, Krark-Clan Ironworks's) - as the sources
/// the search chooses for (CR 601.2g-h, 602.2b): a choice of the uses that spend it. Its abilities that neither tap nor
/// sacrifice it are sources of their own (`Repeated`). Asked only of a permanent whose alternatives need it: another's ability
/// may tap or sacrifice it, or one of its own only sacrifices it.
///
/// Its tap is spent once: its own {T} abilities, its tap for another's cost, its tap for the cost judged (convoke's,
/// improvise's, waterbend's: `Alternative::taps`), one of them. So is its sacrifice: an ability of its own that sacrifices it
/// ("Sacrifice this token: Add {C}", an Eldrazi Spawn's) or another's that sacrifices it, one of them. And a sacrifice may
/// follow a tap: the uses chosen are a set, payable if some order pays them, and in the order that taps it first and then
/// sacrifices it both are made, the mana abilities of CR 601.2g in the order the player chooses - a permanent sacrificed first
/// can't be tapped after, but no set needs that order. Not after convoke's tap, which is paid with the cost, after every mana
/// ability (CR 601.2h), when a permanent sacrificed for mana is gone; nor after an ability that taps and sacrifices it together
/// ({T}, Sacrifice), which is both. So each tap a sacrifice may follow is an alternative with each sacrifice after it
/// (`Alternative::then`): the two manas each as its own ability makes it - its restriction, snow, triggered mana - so every
/// such pair is one alternative, none left out.
///
/// A tap alone is left out where a sacrifice that costs nothing may follow it, and a sacrifice alone where a tap that costs
/// nothing may come before it: the pair dominates it. The proof: the pair spends what the one alone spends - the
/// permanent's tap, its sacrifice, and for a gang's tap (`Join`) one permanent more tapped for that gang, whose activations
/// never fall as more are tapped for it (`Gang::activations`) - and adds mana to it, costing no mana more. Nothing else
/// could use what the one alone leaves: every use of this permanent's tap and of its sacrifice is an alternative of this one
/// choice - its own abilities, the abilities that could tap or sacrifice it, and its tap for the cost judged - and the uses
/// convoke's tap or a {T}, Sacrifice ability excludes stay beside them, alone. And more mana never makes a cost harder to
/// pay: what a choice can pay is a flow from the mana to the symbols (`transports`), each restricted unit only to what it
/// may pay (CR 106.6) and none of it ever owed (no mana burn: unspent mana empties, CR 500.4), a mana ability's own cost
/// paid with mana there before it (`Search::orders`), X's part in any of the shapes it could be paid in, the permanents tapped
/// for the cost taken off first (`less_taps`); a unit more only adds a path. Every question asked of it is one of
/// "could this be paid" or "at most how much" (`covers_for`, `most_for`, `attack_total_payable`), none "exactly", and the
/// permanents a cost itself taps or sacrifices are judged apart from it (#3848). A tap or sacrifice that costs mana is no
/// such dominance (it may net nothing, or a color the cost can't use): both are kept.
fn source_units(
    alternatives: &[Alternative],
    taps: &[Alternative],
    sacrifices: &[Alternative],
    claimed: &[Alternative],
    seconds: &mut Vec<Alternative>,
    too_many: &mut bool,
) -> Vec<Alternative> {
    let is_first = |a: &Alternative| a.tapped && !a.sacrificed && a.taps.is_none();
    let is_after = |a: &Alternative| a.sacrificed && !a.tapped;
    let all_after: Vec<Alternative> = alternatives.iter().copied().filter(is_after).chain(sacrifices.iter().copied()).collect();
    // A sacrifice another dominates is left out, as the one alone is below: the other spends the same - this permanent's
    // sacrifice - and makes at least the same mana, of no fewer kinds, for no more (`sacrifice_dominates`). Of two alike, the
    // first is kept.
    let after: Vec<Alternative> = all_after
        .iter()
        .enumerate()
        .filter(|&(i, s)| !all_after.iter().enumerate().any(|(j, by)| j != i && sacrifice_dominates(by, s) && (j < i || !sacrifice_dominates(s, by))))
        .map(|(_, s)| *s)
        .collect();
    let sacrifices: Vec<Alternative> = sacrifices.iter().copied().filter(|s| after.contains(s)).collect();
    let first: Vec<Alternative> = alternatives.iter().copied().filter(is_first).chain(taps.iter().copied()).collect();
    let free_after = after.iter().any(|s| s.cost.is_zero());
    let free_first = !after.is_empty() && first.iter().any(|t| t.cost.is_zero());
    let mut spending: Vec<Alternative> = alternatives
        .iter()
        .copied()
        .filter(|a| !(free_after && is_first(a)) && !(is_after(a) && (free_first || !after.contains(a))))
        .collect();
    if !free_after {
        spending.extend_from_slice(taps);
    }
    if !free_first {
        spending.extend_from_slice(&sacrifices);
    }
    // Tapped for a part of the cost being judged (`Claim`): with the cost, after every mana ability (CR 601.2h), so after no
    // tap for mana and before no sacrifice for it - alone, as convoke's tap is.
    spending.extend_from_slice(claimed);
    for tap in &first {
        for &sacrifice in &after {
            let j = match seconds.iter().position(|s| *s == sacrifice) {
                Some(j) => j,
                None if seconds.len() > Then::MOST => {
                    *too_many = true;
                    continue;
                }
                None => {
                    seconds.push(sacrifice);
                    seconds.len() - 1
                }
            };
            let both = Alternative { then: Some(Then::of(j)), ..*tap };
            if !spending.contains(&both) {
                spending.push(both);
            }
        }
    }
    spending
}

/// Whether sacrifice `by` dominates sacrifice `s` of the same permanent (`source_units`): it costs no mana, and makes at least
/// as much of each type as `s` does, none of it restricted nor of a type chosen, snow wherever `s`'s is (snow mana pays what
/// other mana does and {S} besides, CR 107.4h), and neither adds mana by a trigger. Any choice that sacrifices the permanent
/// for `s` pays no less sacrificing it for `by` instead: the same spent, more mana, the proof `source_units` gives.
fn sacrifice_dominates(by: &Alternative, s: &Alternative) -> bool {
    let plain = |a: &Alternative| a.k == 0 && a.triggered() == 0 && a.then.is_none();
    plain(by)
        && plain(s)
        && by.cost.is_zero()
        && by.restriction.is_none()
        && (by.snow || !s.snow)
        && (0..6).all(|m| by.fixed[m] >= s.fixed[m])
}

/// Adds a permanent's uses `spending` (`source_units`), one of them, to what the player has to pay with: as any source is
/// (`account`), but one alone, its only choice, is no choice - its tap counted as sure for a gang (`sure`), and the
/// sacrifice after it, if any, as a source of its own.
#[allow(clippy::too_many_arguments)]
fn account_uses(
    spending: &[Alternative],
    gangs: &mut [Gang],
    seconds: &[Alternative],
    fixed: &mut [u32; 6],
    flex: &mut [u32; 64],
    restricted: &mut Vec<(ManaRestriction, [u32; 6], u32)>,
    linked: &mut Vec<(u8, u32)>,
    complex: &mut Vec<(Vec<Alternative>, u32)>,
) {
    let [only] = spending else {
        account(spending, 1, fixed, flex, restricted, linked, complex);
        return;
    };
    let first = [Alternative { then: None, ..*only }];
    if !sure(&first, gangs) {
        account(&first, 1, fixed, flex, restricted, linked, complex);
    }
    if let Some(j) = only.then {
        account(&[seconds[j.get()]], 1, fixed, flex, restricted, linked, complex);
    }
}

/// Whether a source whose alternatives are `alternatives` is sure to be spent for a gang (`Gang`), its one use: then counted
/// with it, one permanent more its cost taps or one source more, and no choice of the search. Not where that use makes mana of
/// its own besides (a sacrifice after it, `Alternative::then`).
fn sure(alternatives: &[Alternative], gangs: &mut [Gang]) -> bool {
    let [only] = alternatives else { return false };
    if only.fixed != [0; 6] || only.k > 0 || only.then.is_some() {
        return false;
    }
    match only.join() {
        Some(Join::Tapped(i)) => gangs[i as usize].fodder += 1,
        Some(Join::Source(i)) => gangs[i as usize].sources += 1,
        None => return false,
    }
    true
}

/// The gang (`Gang`) an ability of `source` whose cost taps permanents `p` (`gang_shape`) is, by its index in `gangs`, with the
/// untapped permanents its cost could tap in `tappable` (`skip`'s left out, its {T} in the cost being paid): one alike joined
/// rather than another added.
#[allow(clippy::too_many_arguments)]
fn join_gang(
    cx: &Cx,
    player: PlayerId,
    skip: Option<ObjectId>,
    source: ObjectId,
    cost: &Cost,
    p: &PermanentCost,
    by: Option<Linked>,
    sourced: bool,
    makes: Vec<Alternative>,
    gangs: &mut Vec<Gang>,
    tappable: &mut Vec<Vec<ObjectId>>,
) -> u32 {
    let asker = Asker { instance: None, source, controller: player, by, spell: false };
    let eligible: Vec<ObjectId> = cx
        .permanents_of(player)
        .into_iter()
        .filter(|&t| skip != Some(t) && !cx.s().obj(t).tapped && pays_permanents(cx, cost, p, &asker, t, Some(CostFor::ManaAbility)))
        .collect();
    let gang = Gang { makes, taps: p.count.max(1), sourced, fodder: 0, sources: 0, need: 0 };
    match gangs.iter().zip(tappable.iter()).position(|(g, e)| *g == gang && *e == eligible) {
        Some(i) => i as u32,
        None => {
            gangs.push(gang);
            tappable.push(eligible);
            (gangs.len() - 1) as u32
        }
    }
}

/// What one activation of a mana ability without {T} spends, where its cost is that alone and so may be paid again for as
/// long as there is more of it (CR 602.2): a permanent taken - sacrificed (Ashnod's Altar, Phyrexian Altar, Krark-Clan
/// Ironworks), exiled (Food Chain) or returned -, an untapped permanent tapped (Urza, Lord High Artificer), or a card taken
/// from the hand (Skirge Familiar's discard, Cadaverous Bloom) or from a graveyard (Titans' Nest).
#[derive(Clone, Copy)]
pub(crate) enum Repeat {
    Take(Cost, PermanentCost, ByTaken),
    Tap(Cost, PermanentCost),
    Card(Cost),
}

/// What a mana ability that takes one permanent adds by which one it is.
#[derive(Clone, Copy)]
pub(crate) enum ByTaken {
    /// What it lists, whichever it is.
    Listed,
    /// A type that permanent could produce (Squandered Resources, CR 106.7).
    Types,
    /// So many and as many again as its mana value (Food Chain, `ManaCapability::TakenManaValue`).
    ManaValue(u32),
}

impl Repeat {
    /// Of the ability `def`, its cost `cost` as changed.
    pub(crate) fn of(cost: &Cost, def: &ActivatedDef) -> Option<Repeat> {
        if cost.tap {
            return None;
        }
        match (cost.permanents, cost.remove_counters) {
            (Some(p), None) if p.count == 1 && !p.tapped && Cost { permanents: None, tap: true, ..*cost }.is_tap_only() => {
                let makes = match def.mana_capability {
                    Some(ManaCapability::TakenManaValue(more)) => ByTaken::ManaValue(u32::from(more)),
                    _ if def.colors_from_sacrifice => ByTaken::Types,
                    _ => ByTaken::Listed,
                };
                Some(Repeat::Take(*cost, p, makes))
            }
            (Some(p), None)
                if p.count == 1
                    && cost.tap_permanents
                    && !p.tapped
                    && Cost { permanents: None, tap_permanents: false, tap: true, ..*cost }.is_tap_only() =>
            {
                Some(Repeat::Tap(*cost, p))
            }
            (None, None) if cards_taken(cost) == 1 && Cost { discard: Discards::NONE, exile_from_hand: None, exile_from_graveyard: 0, exile_from_graveyard_of: None, exile_from_a_graveyard: false, tap: true, ..*cost }.is_tap_only() => {
                Some(Repeat::Card(*cost))
            }
            _ => None,
        }
    }
}

/// Whether paying `cost` takes cards of the hand.
fn takes_from_hand(cost: &Cost) -> bool {
    parts_of(cost).any(|p| !p.discard.is_none() || p.discard_hand || p.discard_at_random > 0 || p.exile_from_hand.is_some())
}

/// How many cards of the hand `cost` has to take.
pub(crate) fn cards_of_hand(cost: &Cost) -> u32 {
    parts_of(cost).map(|p| p.discard.count() + p.discard_at_random + p.exile_from_hand.map_or(0, |(n, _)| n)).sum()
}

/// How many cards are in the player's hand, `skip` left out.
fn hand_beside(cx: &Cx, player: PlayerId, skip: Option<ObjectId>) -> u32 {
    cx.s().zone(Zone::hand(player)).iter().filter(|&&id| skip != Some(id)).count() as u32
}

/// Whether some mana ability of the player's permanents may put a card nobody has seen into a hand or a graveyard (`ManaChanges::unseen`).
#[cold]
fn moves_unknown_cards(cx: &Cx, player: PlayerId) -> bool {
    cx.permanents_of(player).into_iter().any(|id| {
        cx.chars(id).abilities().any(|ability| cx.cards().mana_changes[ability.card.0 as usize].unseen && activated(cx, ability).is_some_and(|def| def.is_mana_ability()))
    })
}

/// How many cards `cost` takes from the hand and from a graveyard, by the parts of it that say how many.
fn cards_taken(cost: &Cost) -> u32 {
    cost.discard.count() + cost.exile_from_hand.map_or(0, |(n, _)| n) + cost.exile_from_graveyard
}

/// The cards that one activation of the mana ability of `source` could take for `cost` (`Repeat::Card`).
fn cards_to_take(cx: &Cx, player: PlayerId, source: ObjectId, cost: &Cost, by: Option<Linked>) -> Vec<ObjectId> {
    if cost.exile_from_graveyard > 0 {
        return graveyard_exiles(cx, player, source, cost, by);
    }
    let asker = Asker { instance: None, source, controller: player, by, spell: false };
    let filter = cost.exile_from_hand.map(|(_, filter)| filter).or_else(|| cost.discard.parts().find_map(|(_, filter)| filter));
    let takes = |id: &ObjectId| !crate::ops::moves_already(cx, *id) && filter.is_none_or(|f| f(cx, &asker, *id));
    cx.s().zone(Zone::hand(player)).iter().copied().filter(takes).collect()
}

/// Adds `n` sources alike, each one of `alternatives`, to what a player has to pay with (`available_without`).
#[inline]
fn account(
    alternatives: &[Alternative],
    n: u32,
    fixed: &mut [u32; 6],
    flex: &mut [u32; 64],
    restricted: &mut Vec<(ManaRestriction, [u32; 6], u32)>,
    linked: &mut Vec<(u8, u32)>,
    complex: &mut Vec<(Vec<Alternative>, u32)>,
) {
    if n == 0 {
        return;
    }
    // Snow mana, a source that may be spent for a gang (`Join`), and one sacrificed after a tap (`Alternative::then`), are
    // chosen for in the search.
    if alternatives.iter().any(|a| a.snow || a.extra_snow != [0; 6] || a.produced_snow > 0 || a.any_snow > 0 || a.cost.snow > 0 || a.joins.is_some() || a.then.is_some()) {
        match complex.iter_mut().find(|(alike, _)| alike.as_slice() == alternatives) {
            Some((_, count)) => *count = count.saturating_add(n),
            None => complex.push((alternatives.to_vec(), n)),
        }
        return;
    }
    let times = |x: u32| x.saturating_mul(n);
    match alternatives {
        [] => {}
        // One ability: its fixed mana, and one mana of a chosen type, are independent of anything else; its triggered
        // mana of a type it produced is too where that type is fixed, and one choice with it where the type is chosen.
        [one]
            if one.cost.is_zero()
                && one.k <= 1
                && !(one.k == 1 && one.restriction.is_some() && one.types != ANY_COLOR)
                && !(one.k == 1 && one.produced > 0 && (one.restriction.is_some() || one.produces(None) != 0)) =>
        {
            match one.restriction {
                Some(kind) => add_available(restricted, kind, one.fixed.map(times), times(one.k)),
                None => {
                    for m in 0..6 {
                        fixed[m] = fixed[m].saturating_add(times(one.fixed[m]));
                    }
                    if one.k == 1 && one.produced == 0 {
                        flex[one.types as usize] = flex[one.types as usize].saturating_add(n);
                    }
                }
            }
            for m in 0..6 {
                fixed[m] = fixed[m].saturating_add(times(one.extra[m]));
            }
            if one.any > 0 {
                flex[ANY_COLOR as usize] = flex[ANY_COLOR as usize].saturating_add(times(one.any));
            }
            if one.produced > 0 {
                if one.k == 1 {
                    linked.extend(std::iter::repeat_n((one.types, 1 + one.produced), n as usize));
                } else {
                    let types = one.produces(None) as usize;
                    flex[types] = flex[types].saturating_add(times(one.produced));
                }
            }
        }
        // Several abilities each making one unrestricted mana for nothing: one mana of a type chosen among theirs
        // (a dual land), and triggered mana of that type one choice with it.
        several
            if several.len() > 1
                && several.iter().all(|a| {
                    a.restriction.is_none()
                        && a.cost.is_zero()
                        && a.fixed.iter().sum::<u32>() + a.k == 1
                        && a.extra == several[0].extra
                        && a.produced == several[0].produced
                        && a.any == several[0].any
                }) =>
        {
            let types = several.iter().fold(0u8, |t, a| t | a.produces(None) | a.types);
            for m in 0..6 {
                fixed[m] = fixed[m].saturating_add(times(several[0].extra[m]));
            }
            if several[0].any > 0 {
                flex[ANY_COLOR as usize] = flex[ANY_COLOR as usize].saturating_add(times(several[0].any));
            }
            if several[0].produced > 0 {
                linked.extend(std::iter::repeat_n((types, 1 + several[0].produced), n as usize));
            } else {
                flex[types as usize] = flex[types as usize].saturating_add(n);
            }
        }
        // Anything else is a choice the counts can't say: tried exactly (`Available::exact`).
        _ => match complex.iter_mut().find(|(alike, _)| alike.as_slice() == alternatives) {
            Some((_, count)) => *count = count.saturating_add(n),
            None => complex.push((alternatives.to_vec(), n)),
        },
    }
}

/// The permanents that could have a triggered mana ability (CR 605.1b) now, however it was given (`settle::could_have`): the
/// only ones looked at when a permanent is tapped for mana. Unallocated while there are none.
pub(crate) fn mana_trigger_holders(cx: &Cx) -> Vec<ObjectId> {
    let could = crate::settle::could_have(cx, &cx.cards().mana_triggers, |t| t.mana_ability);
    let holders: Vec<ObjectId> = cx.s().battlefield().iter().copied().filter(|&id| could(id)).collect();
    // With `CANTRIP_VERIFY`: a permanent left out has no triggered mana ability now - a way of giving one that the set misses
    // is found here, not as mana that silently never comes.
    if crate::layers::verifying() {
        for &id in cx.s().battlefield().iter().filter(|&&id| !could(id)) {
            assert!(
                !cx.chars(id).abilities().any(|a| matches!(cx.cards().ability(a), AbilityDef::Triggered(t) if t.mana_ability)),
                "{id:?} has a triggered mana ability that nothing counted as able to give it (CR 605.1b)"
            );
        }
    }
    holders
}

/// The triggered mana abilities that a permanent's being tapped for mana could trigger (CR 605.1b): those of the permanents
/// that could have one (`mana_trigger_holders`), and the delayed ones (High Tide's). Empty, and unallocated, while there are none.
/// Each asked as the ability it is, where an effect gave it (CR 607.5, `Cx::link_nth`), in the words of its text
/// (`ability_words`; a delayed one's are its own, `Delayed::words`).
type WaitingManaTrigger = (Asker, &'static TriggeredDef, ObjectId, Option<cantrip_state::Delayed>, WordsKey);

pub(crate) fn waiting_mana_triggers(cx: &Cx) -> Vec<WaitingManaTrigger> {
    let mut waiting = Vec::new();
    let cards = cx.cards();
    for id in mana_trigger_holders(cx) {
        let controller = cx.s().obj(id).controller;
        let chars = cx.chars(id);
        for (nth, ability) in chars.abilities().enumerate() {
            if let AbilityDef::Triggered(t) = cards.ability(ability)
                && t.mana_ability
            {
                waiting.push((cx.triggered_asker(id, controller, &chars, nth, ability), t, id, None, ability_words(cx, id, nth).key()));
            }
        }
    }
    for d in cx.s().delayed.iter().filter(|d| d.when.is_event() && d.when != DelayedWhen::AnyOfObjectsLeaves) {
        if let AbilityDef::Triggered(t) = cards.ability(d.ability)
            && t.mana_ability
        {
            let by = layers::given_link(cards, cx.s(), d.source, d.ability, d.acquired);
            waiting.push((Asker { instance: Some(AbilityInstance::new(d.ability, d.acquired)), source: d.watched(), controller: d.controller, by, spell: false }, t, d.source, Some(*d), WordsKey::PRINTED));
        }
    }
    waiting
}

/// What `id`, tapped for mana by `player` with a mana ability that adds `fixed` and `k` mana of one type chosen from `types`
/// (bits as `Mana` orders them), would produce once the replacement effects on its mana have applied (CR 106.12b): every
/// outcome, for each type its chosen mana may be, in each order its player could apply them (`replace::mana_outcomes`). None
/// where no effect would change what it produces, whatever is chosen. A choice that adds nothing produces no mana, and is no
/// event to replace (CR 106.12b).
pub(crate) fn replaced_yields(cx: &Cx, id: ObjectId, player: PlayerId, fixed: [u32; 6], k: u32, types: u8, restriction: Option<ManaRestriction>) -> Option<Vec<ManaProduction>> {
    let mut out: Vec<ManaProduction> = Vec::new();
    let mut changed = false;
    let mut each = |made: [u32; 6]| {
        let production = ManaProduction { permanent: id, player, to: player, mana: ManaPool(made), restriction, lasts: ManaLasts::Step };
        if production.mana.is_empty() {
            out.push(production);
            return;
        }
        for o in crate::replace::mana_outcomes(cx, production) {
            changed |= o != production;
            if !out.contains(&o) {
                out.push(o);
            }
        }
    };
    if k > 0 && types != 0 {
        for m in (0..6).filter(|&m| types & (1 << m) != 0) {
            let mut made = fixed;
            made[m] = made[m].saturating_add(k);
            each(made);
        }
    } else {
        each(fixed);
    }
    changed.then_some(out)
}

/// What the triggered mana abilities `waiting` would add as `id` is tapped for mana of one of `types` by `player`, added to
/// `a` (`triggered_mana`): so a cast High Tide's extra {U} pays for is offered before the Islands are tapped.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tap_triggers(cx: &Cx, waiting: &[WaitingManaTrigger], statics: &std::cell::RefCell<crate::settle::TriggerStatics<'_>>, id: ObjectId, player: PlayerId, types: u8, a: &mut Alternative) {
    let first = (0..6).find(|&m| types & (1 << m) != 0).unwrap_or(5);
    let mut produced = ManaTally([0; 6]);
    produced.0[first] = 1;
    triggered_mana(cx, waiting, statics, &Event::TappedForMana { permanent: id, player, produced }, a);
}

/// Whether some mana trigger waits on the sacrifice of `id` (`sacrifice_triggers`).
#[cold]
#[inline(never)]
fn sacrifice_waited_on(cx: &Cx, waiting: &[WaitingManaTrigger], statics: &std::cell::RefCell<crate::settle::TriggerStatics<'_>>, id: ObjectId) -> bool {
    let mut triggered = Alternative::tapping(Tap::Bends);
    sacrifice_triggers(cx, waiting, statics, id, &mut triggered);
    triggered.triggered() > 0
}

/// What the triggered mana abilities `waiting` would add as `id`, a permanent of `player`'s, is sacrificed to pay the cost of a
/// mana ability `player` activates (CR 605.1b: "whenever you sacrifice an artifact", Crime Novelist's, is then a mana ability),
/// added to `a` (`triggered_mana`). The sacrifice is asked of the board as it is, which is the board just before the event,
/// as an ability that triggers on a sacrifice looks back on it (CR 603.10a).
pub(crate) fn sacrifice_triggers(cx: &Cx, waiting: &[WaitingManaTrigger], statics: &std::cell::RefCell<crate::settle::TriggerStatics<'_>>, id: ObjectId, a: &mut Alternative) {
    let to = Zone::graveyard(cx.s().obj(id).owner);
    let event = Event::ZoneChange { old: id, new: ObjectId::NONE, from: Zone::BATTLEFIELD, to, reason: ZoneReason::Sacrifice, part: false,
        put_by: None, enchanted_left: None, from_revealed_hand: false, to_revealed_hand: false, shuffled_in: false, arranged: false,
        arranged_first: false, sent_by: ObjectId::NONE };
    triggered_mana(cx, waiting, statics, &event, a);
}

/// The alternatives from `from` on of a mana ability of `source` whose cost sacrifices permanents chosen as it is paid
/// (Phyrexian Tower's "{T}, Sacrifice a creature"), with what the sacrifice of those chosen triggers (`sacrifice_triggers`):
/// one more for each different yield one of the permanents it could sacrifice would bring. Where it sacrifices more than one,
/// each is counted as bringing the most any could of every type: more than the choice may make, never less, so that nothing
/// it could pay for goes unoffered. One activated again for each permanent taken (`Repeat::Take`) is not here: its
/// permanents are judged each apart (`source_units`).
#[cold]
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn sacrificed_alternatives(
    cx: &Cx,
    waiting: &[WaitingManaTrigger],
    statics: &std::cell::RefCell<crate::settle::TriggerStatics<'_>>,
    player: PlayerId,
    source: ObjectId,
    cost: &Cost,
    p: &PermanentCost,
    by: Option<Linked>,
    from: usize,
    alternatives: &mut Vec<Alternative>,
) {
    let asker = Asker { instance: None, source, controller: player, by, spell: false };
    // Only the triggered mana of these is read.
    let mut yields: Vec<Alternative> = Vec::new();
    for t in cx.permanents_of(player) {
        if !pays_permanents(cx, cost, p, &asker, t, Some(CostFor::ManaAbility)) {
            continue;
        }
        let mut y = Alternative::tapping(Tap::Bends);
        sacrifice_triggers(cx, waiting, statics, t, &mut y);
        if y.triggered() > 0 && !yields.contains(&y) {
            yields.push(y);
        }
    }
    if p.count > 1 && !yields.is_empty() {
        let mut most = Alternative::tapping(Tap::Bends);
        for y in &yields {
            for m in 0..6 {
                most.extra[m] = most.extra[m].max(y.extra[m]);
                most.extra_snow[m] = most.extra_snow[m].max(y.extra_snow[m]);
            }
            most.produced = most.produced.max(y.produced);
            most.produced_snow = most.produced_snow.max(y.produced_snow);
            most.any = most.any.max(y.any);
            most.any_snow = most.any_snow.max(y.any_snow);
        }
        yields = vec![Alternative::tapping(Tap::Bends).with_triggered(&most, p.count)];
    }
    for i in from..alternatives.len() {
        for y in &yields {
            let each = alternatives[i].with_triggered(y, 1);
            if !alternatives.contains(&each) {
                alternatives.push(each);
            }
        }
    }
}

/// What the triggered mana abilities `waiting` would add as `event`, a thing a mana ability's activation does, happens (CR
/// 605.1b, 605.4a: they resolve at once, as part of the mana ability): advice, added to `a`, what that activation adds itself.
/// Each one `event` would trigger - its intervening "if" true (CR 603.4), no static ability stopping it (CR 603.2) - counts as
/// many times as it would trigger, an ability of a permanent made to trigger an additional time (Wizard's Staff's, CR 603.2d)
/// counted again, by what it says it adds (`TriggeredMana`): fixed mana; how many add "one mana of any type that land
/// produced", which is a type the activation produced (CR 106.12a) - the type it chose, where it chose one; and how many add
/// one mana of any color (CR 106.1a). Mana a snow source's ability adds is snow (CR 106.3, 107.4h), kept apart.
fn triggered_mana(cx: &Cx, waiting: &[WaitingManaTrigger], statics: &std::cell::RefCell<crate::settle::TriggerStatics<'_>>, event: &Event, a: &mut Alternative) {
    for (asker, t, source, delayed, words) in waiting {
        let times = match delayed {
            Some(d) => {
                if crate::settle::delayed_fires(cx, d, t, asker, event).is_none() {
                    continue;
                }
                // A delayed one is no ability of a permanent: it is never made to trigger an additional time.
                let condition = |e: &Event| crate::settle::delayed_fires(cx, d, t, asker, e).is_some();
                let triggering = Triggering { source: d.source, controller: d.controller, def: t, permanent: false, looks_back: false, condition: Some(&condition) };
                if statics.borrow_mut().stop(cx, event, &triggering) {
                    continue;
                }
                1
            }
            None => {
                let given_text = crate::resolve::Given::worded(cx, cx.s().text_changed.then(|| (*source, words.words())));
                let own: &dyn Query = if given_text.text.is_some() { &given_text } else { cx };
                if t.fires(own, asker, event).is_none() || t.condition.is_some_and(|c| !c(own, asker)) {
                    continue;
                }
                // The board asked is the one just before the event: a look-back reads the same one (CR 603.10a).
                let condition = |e: &Event| t.fires(own, asker, e).is_some();
                let triggering = Triggering { source: *source, controller: asker.controller, def: t, permanent: true, looks_back: false, condition: Some(&condition) };
                let mut statics = statics.borrow_mut();
                if statics.stop(cx, event, &triggering) {
                    continue;
                }
                let mut again = crate::settle::Again::new();
                statics.additional(cx, event, &triggering, &mut again);
                t.occurrences(event) * (1 + again.len() as u32)
            }
        };
        let snow = *source != ObjectId::NONE && cx.chars(*source).supertypes.snow;
        let (extra, produced, any) = if snow { (&mut a.extra_snow, &mut a.produced_snow, &mut a.any_snow) } else { (&mut a.extra, &mut a.produced, &mut a.any) };
        match t.mana_yield {
            TriggeredMana::One(mana) => extra[mana as usize] += times,
            TriggeredMana::OneOfProduced => *produced += times,
            TriggeredMana::ChosenColor => {
                if let Some(color) = cx.s().chosen_color(cx.linked_to(asker)) {
                    extra[color.mana() as usize] += times;
                }
            }
            TriggeredMana::OneOfAnyColor => *any += times,
            TriggeredMana::Unstated => {}
        }
    }
}

/// Whether a permanent has a mana ability that could be activated now: one more way to spend its tap, which a creature
/// or artifact tapped to pay for convoke or improvise cannot also be used for.
pub(crate) fn has_mana_source(cx: &Cx, id: ObjectId, player: PlayerId) -> bool {
    let forbidders = static_rules::activation_forbidders(cx);
    let chars = cx.chars(id);
    let given = layers::acquisition_possible(cx.cards(), cx.s());
    // Not one under way (`UnderWay`, CR 605.3a, 605.3c).
    let under_way = UnderWay::of(cx);
    chars.abilities().enumerate().any(|(index, ability)| {
        let by = if given { cx.link_nth(id, &chars, index) } else { None };
        activated(cx, ability).is_some_and(|def| {
            def.is_mana_ability()
                && ManaWindow::Payment.allows(def)
                && !under_way.bars(cx, id, &chars, index, ability, def)
                && !limit_reached(cx, id, &chars, index, def)
                && mana_ability_payable(cx, &cost_asker(cx, player, id, &chars, index, ability, by, def, &def.cost), def, &def.cost, Judged::Activation)
                && !static_rules::activation_barred(cx, &forbidders, player, id, def)
        })
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::cast::ways::tests::{cx, ME};
    use crate::mana::search::Leaf;
    use crate::Game;

    /// What every judgment of what a player has to pay with copies, source by source and choice by choice: a mana source's
    /// alternative, the mana at hand and one choice of the search. What only some boards have is held apart (`More`, behind
    /// one pointer, allocated only where there is some) or packed (`Joined`, `Then`): box or pack what grows, rather than
    /// raise these. An alternative's triggered mana of any color (`Alternative::any`, snow and not) is the one exception: 8
    /// bytes, measured with no slowdown beyond noise, where holding it apart would mean a table for it read by every judgment.
    /// The 16 bytes of an alternative over 432 are the ninth word of a `SubtypeSet`, in its restriction and its source.
    #[test]
    fn an_alternative_the_mana_at_hand_and_a_choice_keep_their_size() {
        assert_eq!(std::mem::size_of::<Alternative>(), 448);
        assert_eq!(std::mem::size_of::<Available>(), 632);
        assert_eq!(std::mem::size_of::<Leaf>(), 912);
    }

    /// What `fixed` mana and the choosing sources `complex` could pay, as the advice counts it.
    pub(crate) fn pool(fixed: [u32; 6], complex: Vec<(Vec<Alternative>, u32)>) -> Available {
        Available {
            snow: Vec::new(),
            fixed,
            flex: [0; 64],
            unknown: false,
            takes: false,
            changers: Vec::new(),
            grantors: Vec::new(),
            restricted: Vec::new(),
            any: AnyMana::No,
            spenders: Vec::new(),
            as_though: [0; 6],
            linked: Vec::new(),
            complex,
            spent: Vec::new(),
            skip: ObjectId::NONE,
            tapped: [0; 32],
            bent: 0,
            tap_cap: 0,
            guessed: Default::default(),
            more: None,
        }
    }
    pub(crate) fn adds(fixed: [u32; 6]) -> Alternative {
        Alternative { snow: false, extra_snow: [0; 6], produced_snow: 0, any: 0, any_snow: 0, fixed, k: 0, types: 0, combination: false, restriction: None, cost: ManaCost::ZERO, source: ManaPayment::OTHER, extra: [0; 6], produced: 0, tapped: false, sacrificed: false, taps: None, joins: None, then: None }
    }
    pub(crate) fn one(mana: Mana, n: u32) -> [u32; 6] {
        let mut out = [0; 6];
        out[mana as usize] = n;
        out
    }

    /// A declaration's total to attack is said to be payable only where that was judged (`attack_total_payable`): two mana
    /// pay {2} and not {3}; a reading with some yield not known (`Available::unknown`, which covers any cost) judges nothing,
    /// and costing nothing is paid.
    #[test]
    fn an_attack_total_is_said_payable_only_where_it_was_judged() {
        let table: &'static CardTable = Box::leak(Box::new(CardTable::new(std::iter::empty())));
        let mut game = Game::new(table, &crate::Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
        let cx = cx(&mut game);
        let two = pool(one(Mana::C, 2), Vec::new());
        assert_eq!(attack_total_payable(&cx, &two, ME, &mana("{2}"), false), Some(true));
        assert_eq!(attack_total_payable(&cx, &two, ME, &mana("{3}"), false), Some(false));
        let unknown = Available { unknown: true, ..pool([0; 6], Vec::new()) };
        assert_eq!(attack_total_payable(&cx, &unknown, ME, &mana("{3}"), false), None);
        assert_eq!(attack_total_payable(&cx, &unknown, ME, &ManaCost::ZERO, false), Some(true));
    }
}

#[cfg(test)]
mod delayed_watched_mana_tests {
    use super::*;
    use crate::pay::window::delayed_mana_abilities;
    use crate::{Game, Setup};
    use cantrip_state::Span;

    fn watched_tap(q: &dyn Query, a: &Asker, e: &Event) -> Option<Fired> {
        if matches!(e, Event::TappedForMana { permanent, .. } if *permanent == a.source)
            && q.words(a.source).subtype(Subtype::Goblin) == Subtype::Elf { Fired::PLAIN } else { None }
    }
    fn snow_creator(q: &dyn Query, a: &Asker) -> bool {
        q.chars(a.source).supertypes.snow && q.words(a.source).subtype(Subtype::Goblin) == Subtype::Elf
    }
    fn add_green(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
        g.add_mana(item.controller, Mana::G, 1); Ok(())
    }
    static SOURCE: CardDef = CardDef {
        name: "Snow delayed mana source", supertypes: Supertypes { basic: false, legendary: false, snow: true, world: false },
        delayed: &[triggered(when_asked(EventMask::TAPPED, watched_tap), add_green, "Whenever it is tapped for mana this turn, add {G}.")
            .mana_ability(TriggeredMana::One(Mana::G)).condition(snow_creator).only_if(snow_creator)], ..CardDef::BLANK
    };
    static WATCHED: CardDef = CardDef { name: "Ordinary watched mana source", types: TypeSet::of(&[CardType::Artifact]), ..CardDef::BLANK };

    #[test]
    fn captured_group_departure_never_fires_for_mana_taps_or_advice() {
        let cards = Box::leak(Box::new(CardTable::new([&SOURCE, &WATCHED])));
        let mut g = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let you = PlayerId(0);
        let source = g.state.push_obj(Obj::new(cards.id_of(&SOURCE), you, Zone::BATTLEFIELD));
        g.state.zone_push(Zone::BATTLEFIELD, source);
        let ability = AbilityRef::delayed(cards.id_of(&SOURCE), 0);
        let members = g.state.members_push(&[source]);
        let words = Some(Words::NONE.changed(Word::Subtype(Subtype::Goblin), Word::Subtype(Subtype::Elf)));
        // This deliberately pairs the fixed departure mode with a mana definition whose matcher accepts the tap.
        // A wrong route through the ordinary matcher would add mana, so the existing delay is a positive control.
        let group = cantrip_state::Delayed { chosen: None, when: DelayedWhen::AnyOfObjectsLeaves, source, controller: you,
            ability, subject: Target::None, members, since: 0, acquired: Acquired::OWN, words, unless: None };
        let ordinary = cantrip_state::Delayed { when: DelayedWhen::WatchingThisTurn, subject: Target::Object(source), ..group };
        g.state.delayed_push(group); g.state.delayed_push(ordinary);
        let mut c = Cx { g: &mut g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: vec![], damage: None, asked_at: None, doer: None, producing: None, reached: None };
        let waiting = waiting_mana_triggers(&c);
        assert_eq!(waiting.iter().filter(|(_, _, _, d, _)| d.is_some()).count(), 1);
        let mut a = Alternative::tapping(Tap::Bends);
        tap_triggers(&c, &waiting, &std::cell::RefCell::new(crate::settle::TriggerStatics::new(None)), source, you, 1 << Mana::G as usize, &mut a);
        assert_eq!(a.extra_snow[Mana::G as usize], 1);
        let event = Event::TappedForMana { permanent: source, player: you, produced: ManaTally([0, 0, 0, 0, 1, 0]) };
        let mut statics = crate::settle::TriggerStatics::new(None);
        delayed_mana_abilities(&mut c, &event, &mut statics).unwrap();
        assert_eq!(c.s().player(you).pool.get(Mana::G), 1);
        assert_eq!(c.s().delayed.len(), 2);
        c.st().delayed_remove(1);
        let waiting = waiting_mana_triggers(&c);
        let mut a = Alternative::tapping(Tap::Bends);
        tap_triggers(&c, &waiting, &std::cell::RefCell::new(crate::settle::TriggerStatics::new(None)), source, you, 1 << Mana::G as usize, &mut a);
        assert_eq!(a.extra_snow[Mana::G as usize], 0);
        let mut statics = crate::settle::TriggerStatics::new(None);
        delayed_mana_abilities(&mut c, &event, &mut statics).unwrap();
        assert_eq!(c.s().player(you).pool.get(Mana::G), 1);
        assert_eq!(c.s().delayed, vec![group]);
    }

    #[test]
    fn delayed_mana_advice_reads_creators_words_and_snow_quality() {
        let cards = Box::leak(Box::new(CardTable::new([&SOURCE, &WATCHED])));
        let mut g = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let you = PlayerId(0);
        let source = g.state.push_obj(Obj::new(cards.id_of(&SOURCE), you, Zone::graveyard(you)));
        g.state.zone_push(Zone::graveyard(you), source);
        let watched = g.state.push_obj(Obj::new(cards.id_of(&WATCHED), you, Zone::BATTLEFIELD));
        g.state.zone_push(Zone::BATTLEFIELD, watched);
        g.state.delayed_push(cantrip_state::Delayed { chosen: None,
            when: DelayedWhen::WatchingThisTurn, source, controller: you,
            ability: AbilityRef::delayed(cards.id_of(&SOURCE), 0), subject: Target::Object(watched),
            members: Span::default(), since: 0, acquired: Acquired::OWN,
            words: Some(Words::NONE.changed(Word::Subtype(Subtype::Goblin), Word::Subtype(Subtype::Elf))), unless: None,
        });
        let mut c = Cx { g: &mut g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: vec![], damage: None, asked_at: None, doer: None, producing: None, reached: None };
        let waiting = waiting_mana_triggers(&c);
        let mut a = Alternative::tapping(Tap::Bends);
        tap_triggers(&c, &waiting, &std::cell::RefCell::new(crate::settle::TriggerStatics::new(None)), watched, you, 1 << Mana::G as usize, &mut a);
        assert_eq!(a.extra[Mana::G as usize], 0);
        assert_eq!(a.extra_snow[Mana::G as usize], 1);
        let event = Event::TappedForMana { permanent: watched, player: you, produced: ManaTally([0, 0, 0, 0, 1, 0]) };
        let mut statics = crate::settle::TriggerStatics::new(None);
        delayed_mana_abilities(&mut c, &event, &mut statics).unwrap();
        assert_eq!(c.s().player(you).pool.get(Mana::G), 1);
        assert!(c.s().mana_from_of(you).any(|entry| entry.snow()));
    }
}
