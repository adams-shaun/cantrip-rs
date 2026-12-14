//! Whether the mana available pays a cost: the search over the uses of each source, and the matching of mana to symbols.

use cantrip_api::*;

use crate::Cx;
use crate::mana::available::{
    add_available, Alternative, Available, available_judged, combinations, Filter, Gang, Join, More, Tap, TapFor, Then,
    turned, turned_into, Untold,
};
use crate::pay::mana::{convoked, pool_announcements_pay, symbols_paid_with_life};
use crate::pay::window::ManaWindow;

impl Available {
    /// Whether some of its restricted mana is limited by the spell's subtypes or colors.
    pub(crate) fn reads_subtypes_or_colors(&self) -> bool {
        self.restricted.iter().any(|(r, ..)| r.reads_subtypes_or_colors())
            || self.choosing().any(|a| a.restriction.is_some_and(|r| r.reads_subtypes_or_colors()))
            || self.later().iter().any(Available::reads_subtypes_or_colors)
    }

    /// The least mana value of a spell that each kind of its mana limited by mana value may pay for (CR 106.6). The kinds its
    /// snow mana is limited to are among its restricted mana's.
    pub(crate) fn mana_values_asked(&self) -> impl Iterator<Item = u32> {
        let asked = |a: &Available| -> Vec<u32> {
            let complex = a.choosing().filter_map(|a| a.restriction);
            a.restricted.iter().map(|&(r, ..)| r).chain(complex).filter_map(|r| r.least_mana_value()).map(u32::from).collect()
        };
        asked(self).into_iter().chain(self.later().iter().flat_map(asked))
    }

    /// Whether some of its restricted mana is limited by the spell's colors (`ManaRestriction::reads_colors`).
    pub(crate) fn reads_colors(&self) -> bool {
        self.restricted.iter().any(|(r, ..)| r.reads_colors())
            || self.choosing().any(|a| a.restriction.is_some_and(|r| r.reads_colors()))
            || self.later().iter().any(Available::reads_colors)
    }

    /// Whether `cost` could be paid for `payment` (casting a spell of a kind, activating an ability of a source): the
    /// restricted mana that may be spent on it counts (CR 106.6, 601.2g, 602.2b).
    pub fn covers_for(&self, cost: &ManaCost, payment: &ManaPayment) -> bool {
        self.covers_viewed(cost, payment, &|cost| *cost)
    }

    /// `covers_for`, with `cost` paid as `view` lets it be (`AnyMana::view`, `as_paid_on`: mana spent as though it were mana
    /// of any color or type, CR 609.4b, which pays its colored symbols as generic). Some of its colored symbols are paid with
    /// life rather than mana where a static ability lets the player (CR 601.2h, K'rrik's, `announce_symbol_life`), within
    /// the life they could pay: judged on `cost` itself, before the view - the symbol is in the cost whatever mana may pay
    /// it, and the announcement takes it out before any mana is spent - and only what is left is viewed.
    pub fn covers_viewed(&self, cost: &ManaCost, payment: &ManaPayment, view: &dyn Fn(&ManaCost) -> ManaCost) -> bool {
        self.covers_taking(cost, payment, view, &|| false)
    }

    /// `covers_viewed` for a cost that `takes` a permanent off the battlefield in another part of it (Village Rites'
    /// sacrifice, `takes_a_permanent`): paid before the life where its payer orders it so (CR 601.2h, "in any order"), it may
    /// take away what bans paying life or stops their life total changing (Platinum Emperion), so neither is counted
    /// (`SymbolBudget::unbanned`): an upper bound, which the payment judges. `takes` is asked only of a cost some of whose
    /// symbols may be paid with life.
    pub fn covers_taking(&self, cost: &ManaCost, payment: &ManaPayment, view: &dyn Fn(&ManaCost) -> ManaCost, takes: &dyn Fn() -> bool) -> bool {
        self.somewhere(&|a| a.covers_here(cost, payment, view, takes))
    }

    /// `somewhere`, what a cost is paid for and what may be spent on it asked on each board: `elsewhere`, where that may be
    /// otherwise than on the board as it is (`More::board`).
    pub(crate) fn on_each(&self, cx: &Cx, covers: &dyn Fn(Option<&Cx>, &Available) -> bool) -> bool {
        self.somewhere(&|a| match a.board() {
            Some(board) => board.ask(cx, &|elsewhere| covers(Some(elsewhere), a)),
            None => covers(None, a),
        })
    }

    /// Whether `covers` says so of what there is, or of what there would be once permanents had left (`More::later`), the guess
    /// one of those made (`guessed`) this one's too.
    fn somewhere(&self, covers: &dyn Fn(&Available) -> bool) -> bool {
        covers(self)
            || self.later().iter().any(|later| {
                later.guessed.set(false);
                let covered = covers(later);
                if covered && later.guessed.get() {
                    self.guessed.set(true);
                }
                covered
            })
    }

    /// `covers_taking` of what there is, no permanent gone first.
    pub(crate) fn covers_here(&self, cost: &ManaCost, payment: &ManaPayment, view: &dyn Fn(&ManaCost) -> ManaCost, takes: &dyn Fn() -> bool) -> bool {
        if let Some(more) = self.more.as_deref()
            && more.symbol_life.reaches(cost)
        {
            let budget = if takes() { more.symbol_budget.unbanned } else { more.symbol_budget.for_payment(payment) };
            return symbols_paid_with_life(cost, &more.symbol_life, budget, &mut |rest, _| {
                self.covers_announced(&view(rest), payment)
            });
        }
        self.covers_announced(&view(cost), payment)
    }

    /// `covers_for` with no symbol paid with life: its monocolored hybrid symbols ({2/W}) paid as {W} or as {2}, as
    /// announced (CR 601.2b), covered if some announcement is.
    fn covers_announced(&self, cost: &ManaCost, payment: &ManaPayment) -> bool {
        if cost.twobrid != [0; 5] {
            let n = cost.twobrids().min(8) as usize;
            return (0u32..1 << n).any(|mask| {
                let generic: Vec<bool> = (0..n).map(|i| mask & (1 << i) != 0).collect();
                self.covers_announced(&cost.with_twobrids_paid(&generic), payment)
            });
        }
        self.covers_with_mana(cost, payment)
    }

    /// `covers_for` once each symbol's way of paying is announced, every symbol left paid with mana.
    pub(crate) fn covers_with_mana(&self, cost: &ManaCost, payment: &ManaPayment) -> bool {
        // CR 609.4b: a player who may spend mana as though it were mana of any color pays a colored symbol with any mana, one
        // who may spend mana of any type every symbol.
        let as_paid;
        let cost = if self.any != AnyMana::No {
            as_paid = self.any.view(cost);
            &as_paid
        } else {
            cost
        };
        self.covers_as(cost, payment)
    }

    /// `covers_for` at the cost as it is.
    fn covers_as(&self, cost: &ManaCost, payment: &ManaPayment) -> bool {
        // Whatever the sources that could be told come to: the search of their choices (`exact`) would count those alone.
        if self.unknown {
            return true;
        }
        if !self.complex.is_empty() || !self.gangs().is_empty() || !self.filters().is_empty() {
            return self.exact(cost, Some(payment));
        }
        let cost = &self.less_taps(cost);
        if !self.restricted.iter().any(|(r, ..)| r.may_pay(payment)) && self.snow.iter().all(|s| s.restriction.is_none()) {
            return self.covers_left(cost);
        }
        let mut with = Available {
            snow: self.snow.iter().filter(|s| s.restriction.is_none_or(|r| r.may_pay(payment))).map(|s| Supply { restriction: None, ..*s }).collect(),
            fixed: self.fixed,
            flex: self.flex,
            unknown: self.unknown,
            takes: self.takes,
            changers: Vec::new(),
            grantors: Vec::new(),
            restricted: Vec::new(),
            any: AnyMana::No,
            spenders: Vec::new(),
            as_though: self.as_though,
            linked: self.linked.clone(),
            complex: Vec::new(),
            spent: Vec::new(),
            skip: ObjectId::NONE,
            tapped: [0; 32],
            bent: 0,
            tap_cap: 0,
            guessed: Default::default(),
            more: None,
        };
        for (r, fixed, flex) in &self.restricted {
            if r.may_pay(payment) {
                for m in 0..6 {
                    with.fixed[m] = with.fixed[m].saturating_add(fixed[m]);
                }
                with.flex[ANY_COLOR as usize] += flex;
            }
        }
        with.covers_left(cost)
    }

    /// The same, with the artifacts and creatures `tap` names to be tapped for the cost (`available_as`).
    pub(crate) fn tapping(&self, cx: &Cx, player: PlayerId, tap: TapFor) -> Available {
        available_judged(cx, player, (self.skip != ObjectId::NONE).then_some(self.skip), ManaWindow::Payment, false, Some(tap), Untold::Anything, self.claims())
    }

    /// What of `cost` is left once the permanents sure to be tapped for it (`tapped`) pay what they may of it: each {1} of its
    /// generic mana, no more than `tap_cap` together, or a convoke creature a symbol of one of its colors, as many symbols
    /// as there can be (`convoked`). Mana pays the rest; it could pay whatever they did, so this is the best they can do.
    fn less_taps(&self, cost: &ManaCost) -> ManaCost {
        // Those tapped for a waterbend cost pay only generic mana (CR 701.67b), so they pay it first: convoke's creatures then
        // pay what they best may of the rest.
        let mut left = *cost;
        left.generic -= left.generic.min(self.bent).min(self.tap_cap);
        if self.tapped == [0; 32] {
            return left;
        }
        if self.tapped[1..] == [0; 31] {
            left.generic -= left.generic.min(self.tapped[0]);
            return left;
        }
        let creatures: Vec<ColorSet> = (0..32u8).flat_map(|c| std::iter::repeat_n(ColorSet(c), self.tapped[c as usize] as usize)).collect();
        convoked(&left, &creatures)
    }

    /// How much mana of no restriction it could pay at most (advice): the pool's and what the mana abilities add, less
    /// what those abilities cost themselves; `u32::MAX` when some ability's yield is not stated.
    pub fn most_unrestricted(&self) -> u32 {
        self.most_paying(None)
    }

    /// How much mana could pay for `payment` at most (advice): as `most_unrestricted`, with the restricted mana that may be
    /// spent on it (CR 106.6) - what may pay a cost to attack (`ManaPayment::Other`), for one.
    pub fn most_for(&self, payment: &ManaPayment) -> u32 {
        self.most_paying(Some(payment))
    }

    /// `most_unrestricted`, and the restricted mana that may pay for `payment` where there is one.
    fn most_paying(&self, payment: Option<&ManaPayment>) -> u32 {
        if self.unknown {
            return u32::MAX;
        }
        let later = self.later().iter().map(|a| a.most_paying(payment)).max().unwrap_or(0);
        // Restricted mana that may pay for turning it into other mana (`Filter`) pays as that.
        let pays = |r: Option<ManaRestriction>| r.is_none_or(|r| payment.is_some_and(|p| r.may_pay(p)) || self.filters().iter().any(|f| r.may_pay(&f.source)));
        // What an alternative could pay of it, net of its own cost: nothing where its mana may not.
        // What its activation triggers is mana of no restriction of its own (`Search::within`).
        let net = |a: &Alternative| {
            let own = if pays(a.restriction) { a.fixed.iter().sum::<u32>() + a.k } else { 0 };
            let made = own + a.triggered();
            made - a.cost.mana_value().min(made)
        };
        let one = |alternatives: &[Alternative]| alternatives.iter().map(|a| net(a) + self.second(a).map_or(0, net)).max().unwrap_or(0);
        let complex: u32 = self
            .complex
            .iter()
            .map(|(alternatives, n)| one(alternatives).saturating_mul(*n))
            .chain(self.gangs().iter().enumerate().map(|(i, gang)| one(&gang.makes).saturating_mul(self.gang_most(i))))
            .fold(0u32, u32::saturating_add);
        let snow: u32 = self.snow.iter().filter(|s| pays(s.restriction)).map(|s| s.n).sum();
        let restricted: u32 = self.restricted.iter().filter(|&&(r, ..)| pays(Some(r))).map(|(_, pool, flex)| pool.iter().sum::<u32>() + flex).sum();
        (snow + self.fixed.iter().sum::<u32>() + self.flex.iter().sum::<u32>() + self.linked.iter().map(|&(_, n)| n).sum::<u32>() + complex + restricted)
            .max(later)
    }

    /// Whether `cost` could be paid (for `payment`, or with unrestricted mana alone) by some choice of the `complex` sources:
    /// each one an ability of its own, or none where an ability costs mana, and the type of each "one type chosen" it makes;
    /// sources alike are tried by how many make each choice. The rest is judged as it is.
    fn exact(&self, cost: &ManaCost, payment: Option<&ManaPayment>) -> bool {
        // The types some symbol asks for by name: mana of any other type pays only generic mana, so of the types a source
        // may choose that none asks for, one stands for them all.
        let mut named = cost.hybrid.types();
        for a in self.choosing() {
            named |= a.cost.hybrid.types();
            named |= (0..6).filter(|&m| a.cost.symbols[m] > 0).fold(0u8, |t, m| t | 1 << m);
        }
        named |= (0..6).filter(|&m| cost.symbols[m] > 0).fold(0u8, |t, m| t | 1 << m);
        for f in self.filters().iter().filter(|f| f.from != 0b11_1111) {
            named |= f.from;
        }
        // The types X's part asks for, where only some may pay it (CR 107.3, 601.2h).
        if cost.x_part() > 0 {
            named |= cost.x_mana.types;
        }
        // A type the player may spend as though it were a named one is asked for too (CR 609.4b).
        let as_though = self.as_though != [0; 6];
        if as_though {
            named |= named_as_though(&self.as_though, named);
        }
        // The choices of one ability: the type of its chosen mana.
        let expand = |a: &Alternative, out: &mut Vec<Option<(Alternative, Option<usize>)>>| {
            if a.k > 0 {
                let other = (0..6).find(|&m| a.types & !named & (1 << m) != 0);
                let types = (0..6).filter(|&m| a.types & named & (1 << m) != 0 || Some(m) == other);
                if a.combination {
                    combinations(&types.collect::<Vec<_>>(), a.k, a.fixed, a, out);
                    return;
                }
                out.extend(types.map(|m| Some((*a, Some(m)))));
            } else {
                out.push(Some((*a, None)));
            }
        };
        // Each source's choices: the ability, and the type of its chosen mana; `None` for leaving it unactivated. Then each
        // gang's, for each of its activations (`Search::group`). A tap a sacrifice follows (`Alternative::then`) is chosen
        // with that sacrifice's type too: the sacrifice's mana, its type chosen, is one of `seconds`.
        let mut seconds: Vec<Alternative> = Vec::new();
        let mut choices: Vec<Vec<Option<(Alternative, Option<usize>)>>> = Vec::new();
        for alternatives in self.complex.iter().map(|(alternatives, _)| alternatives.as_slice()).chain(self.gangs().iter().map(|g| g.makes.as_slice())) {
            let mut out = Vec::new();
            if alternatives.iter().any(|a| !a.cost.is_zero() || self.second(a).is_some_and(|s| !s.cost.is_zero())) {
                out.push(None);
            }
            for a in alternatives {
                let Some(second) = self.second(a) else {
                    expand(a, &mut out);
                    continue;
                };
                let (mut firsts, mut afters) = (Vec::new(), Vec::new());
                expand(&Alternative { then: None, ..*a }, &mut firsts);
                expand(second, &mut afters);
                for after in afters.into_iter().flatten() {
                    let (s, chosen) = after;
                    let concrete = Alternative { fixed: s.made(chosen), k: 0, types: 0, combination: false, ..s };
                    let j = match seconds.iter().position(|c| *c == concrete) {
                        Some(j) => j,
                        // More than an alternative tells apart, which no game has: a guess that it is covered.
                        None if seconds.len() > Then::MOST => {
                            self.guessed.set(true);
                            return true;
                        }
                        None => {
                            seconds.push(concrete);
                            seconds.len() - 1
                        }
                    };
                    out.extend(firsts.iter().flatten().map(|&(f, chosen)| Some((Alternative { then: Some(Then::of(j)), ..f }, chosen))));
                }
            }
            if out.is_empty() {
                out.push(None);
            }
            choices.push(out);
        }
        // The activations some choice pays for with mana: restricted mana that may not pay the cost might pay for them.
        let mut costed: Vec<ManaPayment> = Vec::new();
        for a in self.choosing().filter(|a| !a.cost.is_zero()) {
            if !costed.contains(&a.source) {
                costed.push(a.source);
            }
        }
        // So may mana turned into other mana (`Filter`): for the bounds, the types that could be turned into one of each set.
        let filters = self.filters();
        let mut reach: [u8; 64] = std::array::from_fn(|types| types as u8);
        if !filters.is_empty() {
            costed.extend(filters.iter().map(|f| f.source));
            reach = std::array::from_fn(|types| turned_into(filters, &self.as_though, types as u8));
        }
        let mut search = Search {
            cost,
            payment,
            choices: &choices,
            counts: &[],
            gangs: self.gangs(),
            first_gang: self.complex.len(),
            seconds: &seconds,
            // The bound that prunes choices counts mana by its own type (`Search::might`); with mana that may be spent as though
            // it were another type it is no bound, so nothing is pruned and every choice is judged.
            demand: if as_though { [0; 64] } else { demand_by_types(cost) },
            costed,
            filters,
            as_though: self.as_though,
            reach,
            later: Vec::new(),
            each: Vec::new(),
            unrestricted: self.any == AnyMana::No && self.unrestricted(),
            budget: std::cell::Cell::new(SEARCH_BUDGET),
        };
        // At most what a source of each group could make of each set of types, its best choice for that set; and the sum
        // over the groups after each.
        // The first 64: of each set of types; the next 64: of each set and of all types, added (one choice makes both, so a
        // choice that makes the most of one may not of the other - Cavern of Souls under Mana Flare: {C}{C}, or one colored).
        search.each = choices
            .iter()
            .map(|options| {
                let mut most = [0u32; 128];
                for option in options {
                    let all = search.within(*option, 63);
                    for types in 0..64 {
                        let n = search.within(*option, types as u8);
                        most[types] = most[types].max(n);
                        most[64 + types] = most[64 + types].max(n.saturating_add(all));
                    }
                }
                most
            })
            .collect();
        // A gang's activations: as many as its choices could allow at most, for the bounds (`later`); the choices made say
        // how many there are (`Search::group`).
        let mut counts: Vec<u32> = self.complex.iter().map(|&(_, n)| n).chain((0..self.gangs().len()).map(|i| self.gang_most(i))).collect();
        let mut with = self.without_complex();
        // What each choice spends for each gang (`More::joined`): nothing yet.
        with.more = More::of(Vec::new(), Vec::new(), vec![[0; 2]; self.gangs().len()], Vec::new());
        let held = search.held(&with);
        // An ability that costs more mana than it makes (Prismite's {2}) leaves less to pay with each time: no more of them than
        // what could pay the cost (as `within` counts it, those adding nothing) can spare.
        let most = search.each.iter().zip(&counts).fold(held[63], |most, (each, &n)| most.saturating_add(each[63].saturating_mul(n)));
        let spare = most.saturating_sub(demand_by_types(cost)[63]);
        for ((alternatives, _), n) in self.complex.iter().zip(&mut counts).filter(|(_, n)| **n > 1) {
            if let Some(loss) = alternatives.iter().map(Alternative::loss).min().filter(|&loss| loss > 0) {
                *n = (*n).min(spare / loss);
            }
        }
        search.later = vec![[0u32; 128]; choices.len() + 1];
        for g in (0..choices.len()).rev() {
            for i in 0..128 {
                search.later[g][i] = search.later[g + 1][i].saturating_add(search.each[g][i].saturating_mul(counts[g]));
            }
        }
        search.counts = &counts;
        let covered = search.group(0, &Leaf { with, costed: Vec::new(), held });
        // Out of steps, it answered that the cost might be covered: a guess (`guessed`).
        if covered && search.budget.get() == 0 {
            self.guessed.set(true);
        }
        covered
    }

    /// A copy with no `complex` sources (nor the permanents that change costs, which the copy doesn't judge).
    fn without_complex(&self) -> Available {
        Available {
            snow: self.snow.clone(),
            fixed: self.fixed,
            flex: self.flex,
            unknown: self.unknown,
            takes: self.takes,
            changers: Vec::new(),
            grantors: Vec::new(),
            restricted: self.restricted.clone(),
            any: self.any,
            spenders: Vec::new(),
            as_though: self.as_though,
            linked: self.linked.clone(),
            complex: Vec::new(),
            spent: Vec::new(),
            skip: ObjectId::NONE,
            tapped: self.tapped,
            bent: self.bent,
            tap_cap: self.tap_cap,
            guessed: Default::default(),
            // A choice of the search keeps what it spent for each gang (`More::joined`); nothing else of it.
            more: self.more.as_ref().and_then(|m| More::of(Vec::new(), Vec::new(), m.joined.clone(), Vec::new())),
        }
    }

    /// Whether `cost` could be paid with it (advice, CR 601.2g).
    pub fn covers(&self, cost: &ManaCost) -> bool {
        self.somewhere(&|a| a.covers_unpaid(cost))
    }

    /// `covers` of what there is, no permanent gone first.
    fn covers_unpaid(&self, cost: &ManaCost) -> bool {
        if self.unknown || cost.mana_value() == 0 {
            return true;
        }
        if !self.complex.is_empty() || !self.gangs().is_empty() || !self.filters().is_empty() {
            return self.exact(cost, None);
        }
        self.covers_left(&self.less_taps(cost))
    }

    /// `covers` with no `complex` sources, for what the permanents tapped for the cost leave of it (`less_taps`).
    fn covers_left(&self, cost: &ManaCost) -> bool {
        if self.unknown || cost.mana_value() == 0 {
            return true;
        }
        // X's part that only some mana may pay (CR 107.3, 601.2h): covered if one of the shapes it could be paid in is
        // (`ManaCost::x_shapes`), what is tapped for the cost having paid what it could of it first (`less_taps`).
        if cost.x_part() > 0 {
            return cost.x_shapes().iter().any(|shape| self.covers_left(shape));
        }
        if self.linked.is_empty() {
            return self.covers_with(cost, self.fixed);
        }
        // Each group of one chosen type is that many of one of its types: covered if some choice for every group is. Groups
        // alike are interchangeable, so only how many of them choose each type is tried.
        let mut kinds: Vec<((u8, u32), u32)> = Vec::new();
        for &group in &self.linked {
            match kinds.iter_mut().find(|(g, _)| *g == group) {
                Some((_, n)) => *n += 1,
                None => kinds.push((group, 1)),
            }
        }
        fn choose(this: &Available, cost: &ManaCost, kinds: &[((u8, u32), u32)], fixed: [u32; 6]) -> bool {
            let Some((&((types, each), count), rest)) = kinds.split_first() else { return this.covers_with(cost, fixed) };
            let options: Vec<usize> = (0..6).filter(|&m| types & (1 << m) != 0).collect();
            // `count` groups among `options`' types, as many to each as `share` says.
            fn spread(this: &Available, cost: &ManaCost, rest: &[((u8, u32), u32)], fixed: [u32; 6], options: &[usize], left: u32, each: u32) -> bool {
                let Some((&m, others)) = options.split_first() else { return left == 0 && choose(this, cost, rest, fixed) };
                if others.is_empty() {
                    let mut with = fixed;
                    with[m] = with[m].saturating_add(left.saturating_mul(each));
                    return choose(this, cost, rest, with);
                }
                (0..=left).any(|here| {
                    let mut with = fixed;
                    with[m] = with[m].saturating_add(here.saturating_mul(each));
                    spread(this, cost, rest, with, others, left - here, each)
                })
            }
            spread(this, cost, rest, fixed, &options, count, each)
        }
        choose(self, cost, &kinds, self.fixed)
    }

    /// `covers` with this mana of fixed types.
    fn covers_with(&self, cost: &ManaCost, fixed: [u32; 6]) -> bool {
        // A hybrid symbol may be paid by either of two types: which mana pays which symbol is found as a flow (a symbol paid
        // greedily may take the mana another needed - Leyline of the Guildpact off a Forest, Plains, Island and Mountain).
        if cost.snow > 0 || !self.snow.is_empty() || !cost.hybrid.is_empty() || self.as_though != [0; 6] {
            let mut supply: Vec<Supply> = (0..6).map(|m| Supply { snow: false, stage: 0, types: 1 << m, restriction: None, n: fixed[m] }).collect();
            supply.extend(self.flex.iter().enumerate().filter(|&(_, &n)| n > 0).map(|(types, &n)| Supply { snow: false, stage: 0, types: types as u8, restriction: None, n }));
            supply.extend_from_slice(&self.snow);
            // A unit the player may spend as though it were another type pays as either (CR 609.4b).
            if self.as_though != [0; 6] {
                spend_as_though(&mut supply, &self.as_though);
            }
            let mut demand = Vec::new();
            Demand::of(cost, 1, None, &mut demand);
            supply.retain(|s| s.n > 0 && s.types != 0);
            demand.retain(|d| d.n > 0);
            return transports(&supply, &demand);
        }
        let flex: u32 = self.flex.iter().sum();
        let mut left = fixed;
        // The symbols the fixed mana leaves unpaid, by the mana types that could pay each.
        let mut unpaid = [0u32; 64];
        let mut flex_needed: u32 = 0;
        for m in 0..6 {
            let need = cost.symbols[m];
            let have = left[m];
            let used = need.min(have);
            left[m] -= used;
            if need > used {
                unpaid[1 << m] += need - used;
                flex_needed += need - used;
            }
        }
        for ((a, b), n) in cost.hybrid.kinds() {
            let by_a = n.min(left[a as usize]);
            left[a as usize] -= by_a;
            let by_b = (n - by_a).min(left[b as usize]);
            left[b as usize] -= by_b;
            unpaid[(1 << a as usize) | (1 << b as usize)] += n - by_a - by_b;
            flex_needed += n - by_a - by_b;
        }
        if flex_needed > 0 && !flex_pays(&unpaid, &self.flex) {
            return false;
        }
        let spare: u32 = left.iter().map(|&n| n as u32).sum::<u32>() + (flex - flex_needed);
        spare >= cost.generic
    }
}

/// One choice of the `complex` sources, made so far: the mana of those that cost nothing to activate, added to `with`, and
/// the activations that cost mana, each how many times.
pub(super) struct Leaf {
    with: Available,
    costed: Vec<(Alternative, Option<usize>, u32)>,
    /// What it could make at most of each set of types (`Search::held`, `Search::within`).
    held: [u32; 64],
}

impl Leaf {
    /// How many sources the choice spends for gang `g` (`More::joined`): tapped for its cost, and its sources tapped by its
    /// {T} (`Join`).
    fn joined(&self, g: usize) -> [u32; 2] {
        self.with.more.as_ref().and_then(|m| m.joined.get(g).copied()).unwrap_or([0; 2])
    }
}

/// How many steps `Available::exact` takes at most - choices weighed and payments tried - before it stops and answers that
/// the cost might be covered: advice that offers a cast whose payment then fails, and is taken back (CR 734.1), never one
/// that withholds a cast that could be made. Rare heavy boards reach it (about 1 ms of search: several Caverns of Souls and
/// Chromatic Stars under two Mana Flares with a Black Lotus), and get that over-offer.
const SEARCH_BUDGET: u32 = 768;

/// How many symbols of `cost` only mana of the types in each set (a bit for each `Mana`) may pay: a colored symbol its
/// type, a hybrid one either, the generic mana every type.
fn demand_by_types(cost: &ManaCost) -> [u32; 64] {
    std::array::from_fn(|types| demand_of(cost, types))
}

/// `demand_by_types` for one set of types.
fn demand_of(cost: &ManaCost, types: usize) -> u32 {
    let mut n: u32 = (0..6).filter(|&m| types & (1 << m) != 0).map(|m| cost.symbols[m]).sum();
    n += cost.hybrid.kinds().filter(|&((a, b), _)| types & (1 << a as usize) != 0 && types & (1 << b as usize) != 0).map(|(_, k)| k).sum::<u32>();
    if types == 63 {
        n += cost.generic;
    }
    n
}

/// `Available::exact`'s search over the choices of the complex sources, group by group.
struct Search<'a> {
    cost: &'a ManaCost,
    payment: Option<&'a ManaPayment>,
    choices: &'a [Vec<Option<(Alternative, Option<usize>)>>],
    /// How many sources each group has: for a gang's, the most activations its choices could allow (`Available::gang_most`).
    counts: &'a [u32],
    /// The gangs, whose groups are the last of `choices`, from `first_gang` on: how many activations each has is what the
    /// choices before them allow (`Leaf::joined`, `Gang::activations`).
    gangs: &'a [Gang],
    first_gang: usize,
    /// What a sacrifice after a tap makes, its type chosen (`Alternative::then`, as `Available::exact` chose it).
    seconds: &'a [Alternative],
    /// `demand_by_types` of the cost.
    demand: [u32; 64],
    /// What the activations some choice pays mana for are paid as (`Alternative::source`, `Filter::source`).
    costed: Vec<ManaPayment>,
    /// The abilities that turn mana into other mana (`Filter`), and what mana may be spent as though it were (CR 609.4b).
    filters: &'a [Filter],
    as_though: [u8; 6],
    /// Whether all the mana pays for the cost and for each activation alike (`Available::unrestricted`), by its own type.
    unrestricted: bool,
    /// For each set of types, the types a mana of which is one of them or may be turned into one (`turned`): what `within` and
    /// `held` count of each set, an upper bound.
    reach: [u8; 64],
    /// For each group, what one of its sources could make at most of each set of types (`Search::within`).
    each: Vec<[u32; 128]>,
    /// For each group, what all the groups from it on could make at most of each set of types.
    later: Vec<[u32; 128]>,
    /// The steps left (`SEARCH_BUDGET`).
    budget: std::cell::Cell<u32>,
}

impl Search<'_> {
    /// Takes `n` steps of the budget: false once it is spent.
    fn spend(&self, n: u32) -> bool {
        let left = self.budget.get();
        self.budget.set(left.saturating_sub(n));
        left > 0
    }

    /// Whether mana restricted to `kind` may pay for some activation a choice costs mana for.
    fn pays_activation(&self, kind: ManaRestriction) -> bool {
        self.costed.iter().any(|p| kind.may_pay(p))
    }

    /// Whether mana restricted to `kind` may pay the cost.
    fn may_pay(&self, kind: ManaRestriction) -> bool {
        self.payment.is_some_and(|p| kind.may_pay(p))
    }

    /// How much mana `choice` could make that is one of `types` and could pay the cost: for every type, what it makes less
    /// what its activation costs; restricted mana that may not pay the cost only where some activation costs mana it might
    /// pay instead.
    fn within(&self, choice: Option<(Alternative, Option<usize>)>, types: u8) -> u32 {
        let Some((a, chosen)) = choice else { return 0 };
        // A tap and a sacrifice after it: both manas, each as its own ability makes it.
        if let Some(j) = a.then {
            let first = self.within(Some((Alternative { then: None, ..a }, chosen)), types);
            return first.saturating_add(self.within(Some((self.seconds[j.get()], None)), types));
        }
        // Spent for a gang, it makes no mana of its own: the gang's activations are a group of their own. Tapped for the
        // cost: {1} of its generic mana, or a symbol of the colors it may pay.
        match a.taps {
            Some(Tap::Pays(colors)) => return u32::from(types == 63 || types & colors.0 != 0),
            Some(Tap::Bends) => return u32::from(types == 63),
            None => {}
        }
        let made = a.made(chosen);
        let asked = types;
        let any_use = asked == 63 || !self.filters.is_empty();
        let types = self.reach[usize::from(asked)];
        let own = if a.restriction.is_none_or(|r| self.may_pay(r) || (any_use && self.pays_activation(r))) {
            (0..6).filter(|&m| types & (1 << m) != 0).map(|m| made[m]).fold(0u32, u32::saturating_add)
        } else {
            0
        };
        let extra = (0..6).filter(|&m| types & (1 << m) != 0).map(|m| a.extra[m] + a.extra_snow[m]).sum::<u32>();
        let produced = if a.produces(chosen) & types != 0 { a.produced + a.produced_snow } else { 0 };
        let any = if types & ANY_COLOR != 0 { a.any + a.any_snow } else { 0 };
        let n = own.saturating_add(extra).saturating_add(produced).saturating_add(any);
        // Less what only mana of those types pays of what it costs, where that mana might have paid the cost judged instead.
        match asked {
            63 => n.saturating_sub(a.cost.mana_value()),
            _ if self.unrestricted && !a.cost.is_zero() => n.saturating_sub(demand_of(&a.cost, usize::from(asked))),
            _ => n,
        }
    }

    /// What `with` holds of each set of types that could pay the cost (Hall's condition, as `flex_pays`).
    fn held(&self, with: &Available) -> [u32; 64] {
        let mut held = [0u32; 64];
        let flex: Vec<(usize, u32)> = with.flex.iter().enumerate().filter(|&(_, &k)| k > 0).map(|(mask, &k)| (mask, k)).collect();
        for (asked, held) in held.iter_mut().enumerate() {
            let any_use = asked == 63 || !self.filters.is_empty();
            let types = usize::from(self.reach[asked]);
            let mut n: u32 = (0..6).filter(|&m| types & (1 << m) != 0).map(|m| with.fixed[m]).fold(0, u32::saturating_add);
            n = flex.iter().filter(|&&(mask, _)| mask & types != 0).fold(n, |n, &(_, k)| n.saturating_add(k));
            for &(kind, fixed, k) in &with.restricted {
                if self.may_pay(kind) || (any_use && self.pays_activation(kind)) {
                    n = (0..6).filter(|&m| types & (1 << m) != 0).fold(n, |n, m| n.saturating_add(fixed[m]));
                    if types & ANY_COLOR as usize != 0 {
                        n = n.saturating_add(k);
                    }
                }
            }
            for snow in &with.snow {
                if snow.types as usize & types != 0 && snow.restriction.is_none_or(|r| self.may_pay(r) || (any_use && self.pays_activation(r))) {
                    n += snow.n;
                }
            }
            n = with.linked.iter().filter(|&&(mask, _)| mask as usize & types != 0).fold(n, |n, &(_, k)| n.saturating_add(k));
            // The permanents tapped for the cost, as `within` counts one.
            for (colors, &k) in with.tapped.iter().enumerate().filter(|&(_, &k)| k > 0) {
                if asked == 63 || asked & colors != 0 {
                    n = n.saturating_add(k);
                }
            }
            if asked == 63 {
                n = n.saturating_add(with.bent.min(with.tap_cap));
            }
            *held = n;
        }
        held
    }

    /// Whether some choice for the groups from `at` on covers the cost.
    fn group(&self, at: usize, leaf: &Leaf) -> bool {
        if at == self.choices.len() {
            return self.judge(leaf);
        }
        // A gang's group: as many activations as the sources chosen for it allow, every group that could spend one chosen.
        let n = match at.checked_sub(self.first_gang) {
            Some(g) => {
                let [tapped, sources] = leaf.joined(g);
                let gang = &self.gangs[g];
                // A part of the cost being judged (`Claim`): the choice passes only with as many permanents kept for it as it
                // taps, and it makes nothing.
                if gang.need > 0 {
                    return gang.fodder + tapped >= gang.need && self.group(at + 1, leaf);
                }
                gang.activations(tapped, sources)
            }
            None => self.counts[at],
        };
        self.spread(at, 0, n, leaf)
    }

    /// Whether some spread of `left` sources of group `at` over its choices from `option` on covers the cost.
    fn spread(&self, at: usize, option: usize, left: u32, leaf: &Leaf) -> bool {
        if !self.spend(1) {
            return true;
        }
        if !self.might(at, left, leaf) {
            return false;
        }
        let options = &self.choices[at];
        if option + 1 >= options.len() {
            return match left {
                0 => self.group(at + 1, leaf),
                _ => self.group(at + 1, &self.take(leaf, options[option], left)),
            };
        }
        (0..=left).rev().any(|here| match here {
            0 => self.spread(at, option + 1, left, leaf),
            _ => self.spread(at, option + 1, left - here, &self.take(leaf, options[option], here)),
        })
    }

    /// Whether the cost might still be covered with `leaf`, `left` sources of group `at` and those of the groups after it to
    /// be chosen for: for every set of types, the symbols only those types may pay are no more than the mana of them there
    /// could be if each source made the most of them it could (Hall's condition on a bound), and those symbols and all the
    /// cost no more than the most a source could make of both together - a choice that fails it fails.
    fn might(&self, at: usize, left: u32, leaf: &Leaf) -> bool {
        let could = |i: usize, held: u32| held.saturating_add(self.each[at][i].saturating_mul(left)).saturating_add(self.later[at + 1][i]);
        (1..64).all(|types| {
            self.demand[types] <= could(types, leaf.held[types])
                && self.demand[types].saturating_add(self.demand[63]) <= could(64 + types, leaf.held[types].saturating_add(leaf.held[63]))
        })
    }

    /// `leaf` with `n` sources more making `choice`.
    fn take(&self, leaf: &Leaf, choice: Option<(Alternative, Option<usize>)>, n: u32) -> Leaf {
        // A tap and a sacrifice after it: each taken as its own ability is.
        if let Some((a, chosen)) = choice.filter(|_| n > 0)
            && let Some(j) = a.then
        {
            let first = self.take(leaf, Some((Alternative { then: None, ..a }, chosen)), n);
            return self.take(&first, Some((self.seconds[j.get()], None)), n);
        }
        let mut next = Leaf { with: leaf.with.without_complex(), costed: leaf.costed.clone(), held: leaf.held };
        let Some((a, chosen)) = choice.filter(|_| n > 0) else { return next };
        // Spent for a gang: what the choice spends for it (`More::joined`), there wherever a choice may join one.
        if let Some(join) = a.join()
            && let Some(more) = next.with.more.as_mut()
        {
            match join {
                Join::Tapped(g) => more.joined[g as usize][0] += n,
                Join::Source(g) => more.joined[g as usize][1] += n,
            }
        }
        for (types, held) in next.held.iter_mut().enumerate() {
            *held = held.saturating_add(self.within(choice, types as u8).saturating_mul(n));
        }
        // What it costs beyond what it makes comes out of the rest.
        next.held[63] = next.held[63].saturating_sub(a.loss().saturating_mul(n));
        if let Some(pays) = a.taps {
            match pays {
                Tap::Pays(colors) => next.with.tapped[colors.0 as usize] += n,
                Tap::Bends => next.with.bent += n,
            }
            return next;
        }
        if !a.cost.is_zero() {
            next.costed.push((a, chosen, n));
            return next;
        }
        let with = &mut next.with;
        let made = a.made(chosen).map(|x| x.saturating_mul(n));
        if a.snow {
            for m in 0..6 { if made[m] > 0 { with.snow.push(Supply { stage: 0, types: 1 << m, restriction: a.restriction, n: made[m], snow: true }); } }
        } else { match a.restriction {
            Some(kind) => add_available(&mut with.restricted, kind, made, 0),
            None => {
                for m in 0..6 {
                    with.fixed[m] = with.fixed[m].saturating_add(made[m]);
                }
            }
        }
        }
        for m in 0..6 {
            if a.extra_snow[m] > 0 { with.snow.push(Supply { stage: 0, types: 1 << m, restriction: None, n: a.extra_snow[m] * n, snow: true }); }
            with.fixed[m] = with.fixed[m].saturating_add(a.extra[m].saturating_mul(n));
        }
        if a.produced > 0 {
            let types = a.produces(chosen) as usize;
            with.flex[types] = with.flex[types].saturating_add(a.produced.saturating_mul(n));
        }
        if a.produced_snow > 0 { with.snow.push(Supply { stage: 0, types: a.produces(chosen), restriction: None, n: a.produced_snow * n, snow: true }); }
        if a.any > 0 { with.flex[ANY_COLOR as usize] = with.flex[ANY_COLOR as usize].saturating_add(a.any.saturating_mul(n)); }
        if a.any_snow > 0 { with.snow.push(Supply { stage: 0, types: ANY_COLOR, restriction: None, n: a.any_snow * n, snow: true }); }
        next
    }

    /// Whether the mana of one full choice covers the cost: as it is where no activation costs mana, and otherwise in some
    /// order of the activations, each paid with mana there before it (CR 605.3a: a mana ability's cost is paid as it is
    /// activated, never with its own mana).
    fn judge(&self, leaf: &Leaf) -> bool {
        if leaf.costed.is_empty() && self.filters.is_empty() || leaf.with.unknown {
            return match self.payment {
                Some(payment) => leaf.with.covers_as(self.cost, payment),
                None => leaf.with.covers(self.cost),
            };
        }
        let with = &leaf.with;
        let mut supply: Vec<Supply> = Vec::new();
        for m in 0..6 {
            supply.push(Supply { snow: false, stage: 0, types: 1 << m, restriction: None, n: with.fixed[m] });
        }
        for (types, &n) in with.flex.iter().enumerate().filter(|(_, n)| **n > 0) {
            supply.push(Supply { snow: false, stage: 0, types: types as u8, restriction: None, n });
        }
        for &(kind, fixed, n) in &with.restricted {
            for m in 0..6 {
                supply.push(Supply { snow: false, stage: 0, types: 1 << m, restriction: Some(kind), n: fixed[m] });
            }
            supply.push(Supply { snow: false, stage: 0, types: ANY_COLOR, restriction: Some(kind), n });
        }
        supply.extend_from_slice(&with.snow);
        let mut linked = with.linked.clone();
        linked.sort_unstable();
        let mut left: Vec<u32> = leaf.costed.iter().map(|&(_, _, n)| n).collect();
        self.linked_types(leaf, &mut supply, &linked, 0, 0, &mut Vec::new(), &mut left)
    }

    /// `judge`, with a type chosen for each group of `linked` from `at` on (groups alike in a type order no lower than the
    /// one before, the same choices in another order being the same mana).
    #[allow(clippy::too_many_arguments)]
    fn linked_types(&self, leaf: &Leaf, supply: &mut Vec<Supply>, linked: &[(u8, u32)], at: usize, least: usize, order: &mut Vec<usize>, left: &mut [u32]) -> bool {
        let Some(&(types, n)) = linked.get(at) else {
            return self.orders(leaf, supply, order, left);
        };
        let floor = if at > 0 && linked[at - 1] == linked[at] { least } else { 0 };
        (floor..6).filter(|&m| types & (1 << m) != 0).any(|m| {
            supply.push(Supply { snow: false, stage: 0, types: 1 << m, restriction: None, n });
            let covered = self.linked_types(leaf, supply, linked, at + 1, m, order, left);
            supply.pop();
            covered
        })
    }

    /// Whether, in some order of the activations that cost mana (those alike interchangeable), each is paid with mana there
    /// before it and the cost with what is left.
    fn orders(&self, leaf: &Leaf, supply: &[Supply], order: &mut Vec<usize>, left: &mut [u32]) -> bool {
        if order.is_empty() {
            // With every activation's mana there before any is paid for, no order can do better: tried first, and the
            // orders only where it pays.
            let all: Vec<usize> = left.iter().enumerate().flat_map(|(i, &n)| std::iter::repeat_n(i, n as usize)).collect();
            if !self.staged(leaf, supply, &all, true) {
                return false;
            }
            if all.is_empty() {
                return true;
            }
        }
        if left.iter().all(|&n| n == 0) {
            return self.staged(leaf, supply, order, false);
        }
        for i in 0..left.len() {
            if left[i] == 0 {
                continue;
            }
            left[i] -= 1;
            order.push(i);
            let covered = self.orders(leaf, supply, order, left);
            order.pop();
            left[i] += 1;
            if covered {
                return true;
            }
        }
        false
    }

    /// Whether the activations in `order` and then the cost can all be paid, each with mana made before it: each mana sent
    /// to a symbol it may pay (CR 106.6, 601.2h), found as a maximum flow.
    /// `at_once`: every activation's mana there before any is paid for (its own too) - a bound no order passes if it fails.
    fn staged(&self, leaf: &Leaf, base: &[Supply], order: &[usize], at_once: bool) -> bool {
        if !self.spend(4) {
            return true;
        }
        let mut supply: Vec<Supply> = base.to_vec();
        let mut demand: Vec<Demand> = Vec::new();
        for (step, &i) in order.iter().enumerate() {
            let stage = if at_once { 0 } else { step as u32 + 1 };
            let (a, chosen, _) = leaf.costed[i];
            // Its cost is already as the mana that may pay for it pays it (CR 609.4b, `available_judged`).
            Demand::of(&a.cost, if at_once { 1 } else { stage }, Some(a.source), &mut demand);
            let made = a.made(chosen);
            for m in 0..6 {
                supply.push(Supply { snow: a.snow, stage, types: 1 << m, restriction: a.restriction, n: made[m] });
                supply.push(Supply { snow: false, stage, types: 1 << m, restriction: None, n: a.extra[m] });
                supply.push(Supply { snow: true, stage, types: 1 << m, restriction: None, n: a.extra_snow[m] });
            }
            supply.push(Supply { snow: false, stage, types: a.produces(chosen), restriction: None, n: a.produced });
            supply.push(Supply { snow: true, stage, types: a.produces(chosen), restriction: None, n: a.produced_snow });
            if a.any + a.any_snow > 0 {
                supply.push(Supply { snow: false, stage, types: ANY_COLOR, restriction: None, n: a.any });
                supply.push(Supply { snow: true, stage, types: ANY_COLOR, restriction: None, n: a.any_snow });
            }
        }
        supply.retain(|s| s.n > 0 && s.types != 0);
        // A unit the player may spend as though it were another type pays as either, the activations' costs too (CR 609.4b).
        if leaf.with.as_though != [0; 6] {
            spend_as_though(&mut supply, &leaf.with.as_though);
        }
        // What each unit may be turned into first by the abilities that do only that (`Filter`), activated whenever it is there.
        let turned: Vec<[u8; 2]> = if self.filters.is_empty() { Vec::new() } else { supply.iter().map(|s| turned(self.filters, &self.as_though, s)).collect() };
        // X's part that only some mana may pay (CR 107.3, 601.2h): paid in one of the shapes it could be (`x_shapes`).
        let owed = leaf.with.less_taps(self.cost);
        let pays = |shape: &ManaCost, mut demand: Vec<Demand>| {
            Demand::of(shape, u32::MAX, self.payment.copied(), &mut demand);
            demand.retain(|d| d.n > 0);
            transport_flow_by(&supply, &demand, false, &|i, d| d.takes(&supply[i]) || turned.get(i).is_some_and(|&made| d.takes_turned(&supply[i], made))).is_some()
        };
        if owed.x_part() == 0 {
            return pays(&owed, demand);
        }
        owed.x_shapes().iter().any(|shape| pays(shape, demand.clone()))
    }
}

/// Mana, for `Search::staged`: made at a `stage` (0 for what is there before any activation that costs mana), of one of
/// `types`, how much.
#[derive(Clone, Copy)]
pub(crate) struct Supply {
    pub(crate) snow: bool,
    pub(crate) stage: u32,
    pub(crate) types: u8,
    pub(crate) restriction: Option<ManaRestriction>,
    pub(crate) n: u32,
}

/// Symbols to pay, for `Search::staged`: paid at a `stage` with mana made before it, by mana of one of `types`, for
/// `payment` (none: unrestricted mana only), how many.
#[derive(Clone)]
pub(crate) struct Demand {
    pub(crate) snow: bool,
    pub(crate) stage: u32,
    pub(crate) types: u8,
    pub(crate) payment: Option<ManaPayment>,
    pub(crate) n: u32,
}

impl Demand {
    /// The symbols of `cost` (its X at 0): each colored one paid by its type, a hybrid one by either, the generic by any. One
    /// demand for each type, then one for each kind of hybrid symbol (in its order, `Hybrids::kinds`), then the generic and
    /// the snow mana.
    pub(crate) fn of(cost: &ManaCost, stage: u32, payment: Option<ManaPayment>, out: &mut Vec<Demand>) {
        for m in 0..6 {
            out.push(Demand { snow: false, stage, types: 1 << m, payment, n: cost.symbols[m] });
        }
        for ((a, b), n) in cost.hybrid.kinds() {
            out.push(Demand { snow: false, stage, types: (1 << a as usize) | (1 << b as usize), payment, n });
        }
        out.push(Demand { snow: false, stage, types: 0b11_1111, payment, n: cost.generic });
        out.push(Demand { snow: true, stage, types: 0b11_1111, payment, n: cost.snow });
    }

    /// Whether a unit of `supply` may pay it once turned into mana of one of the types of `made` (`turned`), which has no
    /// restriction.
    fn takes_turned(&self, supply: &Supply, made: [u8; 2]) -> bool {
        supply.stage < self.stage && if self.snow { made[1] } else { made[0] | made[1] } & self.types != 0
    }

    /// Whether `supply` may pay it.
    fn takes(&self, supply: &Supply) -> bool {
        supply.stage < self.stage && (!self.snow || supply.snow) && supply.types & self.types != 0 && supply.restriction.is_none_or(|r| self.payment.is_some_and(|p| r.may_pay(&p)))
    }
}

/// Each unit of mana of `supply` widened to the types the player may spend it as though it were (CR 609.4b, `as_though` by
/// type, `static_rules::spend_as_though`): a unit that may be one of some types may be spent as though it were any type one
/// of them may. Only mana is supplied here - what pays instead of mana (a creature convoking) is never widened. Off the
/// ordinary path: asked only while such an ability is in force.
#[cold]
#[inline(never)]
fn spend_as_though(supply: &mut [Supply], as_though: &[u8; 6]) {
    for s in supply {
        s.types = spent_as(as_though, s.types);
    }
}

/// The types that may be spent as though they were one of the `named` types (`as_though` by type, CR 609.4b): off the ordinary
/// path, asked only while such an ability is in force.
#[cold]
#[inline(never)]
fn named_as_though(as_though: &[u8; 6], named: u8) -> u8 {
    (0..6).filter(|&m| as_though[m] & named != 0).fold(0u8, |t, m| t | 1 << m)
}

/// `types`, and every type a unit of one of them may be spent as though it were (`spend_as_though`).
pub(crate) fn spent_as(as_though: &[u8; 6], types: u8) -> u8 {
    (0..6).filter(|&m| types & (1 << m) != 0).fold(types, |t, m| t | as_though[m])
}

/// Whether all of `demand` can be paid from `supply`: a maximum flow from the mana to the symbols (Edmonds-Karp).
pub(crate) fn transports(supply: &[Supply], demand: &[Demand]) -> bool {
    transport_flow(supply, demand).is_some()
}

/// `Query::mana_could_pay`: whether some or all of `mana` (units of a type, how many, from a snow source or not), `at_most`
/// units of it in all, could pay `cost` (CR 601.2h): its Phyrexian symbols with their colors, no life (CR 107.4f), each
/// monocolored hybrid symbol either way (CR 107.4e), an {X} as 0 (CR 107.3g), and the rest by the flow every payment is
/// judged by (`Demand::of`). A payment spends one unit for each symbol and each generic mana it pays, so the bound is on what
/// the cost asks, as each way of paying its monocolored hybrid symbols has it ask.
pub(crate) fn mana_could_pay(mana: &[(Mana, u32, bool)], at_most: u32, cost: &ManaCost) -> bool {
    let supply: Vec<Supply> =
        mana.iter().filter(|m| m.1 > 0).map(|&(m, n, snow)| Supply { snow, stage: 0, types: 1 << m as u8, restriction: None, n }).collect();
    pool_announcements_pay(cost, 0, AnyMana::No, &|cost| {
        let mut demand = Vec::new();
        Demand::of(cost, 1, None, &mut demand);
        demand.retain(|d| d.n > 0);
        demand.iter().map(|d| u64::from(d.n)).sum::<u64>() <= u64::from(at_most) && transports(&supply, &demand)
    })
}

pub(crate) fn transport_flow(supply: &[Supply], demand: &[Demand]) -> Option<Vec<Vec<u64>>> {
    transport_flow_as(supply, demand, false)
}

/// A maximum partial allocation is also the advice shown when the pool does not yet cover a cost.
pub(crate) fn transport_flow_as(supply: &[Supply], demand: &[Demand], partial: bool) -> Option<Vec<Vec<u64>>> {
    transport_flow_by(supply, demand, partial, &|i, d| d.takes(&supply[i]))
}

/// `transport_flow_as`, with `takes` whether a unit of the supply of an index may pay a demand.
fn transport_flow_by(supply: &[Supply], demand: &[Demand], partial: bool, takes: &dyn Fn(usize, &Demand) -> bool) -> Option<Vec<Vec<u64>>> {
    let need: u64 = demand.iter().map(|d| u64::from(d.n)).sum();
    if need == 0 {
        return Some(vec![vec![0; supply.len() + demand.len() + 2]; supply.len() + demand.len() + 2]);
    }
    if !partial && supply.iter().map(|s| u64::from(s.n)).sum::<u64>() < need {
        return None;
    }
    // Nodes: the source, each supply, each demand, the sink.
    let size = supply.len() + demand.len() + 2;
    let (source, sink, first_demand) = (0, size - 1, 1 + supply.len());
    let mut capacity = vec![vec![0u64; size]; size];
    for (i, s) in supply.iter().enumerate() {
        capacity[source][1 + i] = u64::from(s.n);
        for (j, d) in demand.iter().enumerate() {
            if takes(i, d) {
                capacity[1 + i][first_demand + j] = u64::from(s.n);
            }
        }
    }
    for (j, d) in demand.iter().enumerate() {
        capacity[first_demand + j][sink] = u64::from(d.n);
    }
    let mut flow = 0u64;
    loop {
        let mut parent = vec![usize::MAX; size];
        parent[source] = source;
        let mut queue = std::collections::VecDeque::from([source]);
        while let Some(u) = queue.pop_front() {
            for v in 0..size {
                if parent[v] == usize::MAX && capacity[u][v] > 0 {
                    parent[v] = u;
                    queue.push_back(v);
                }
            }
        }
        if parent[sink] == usize::MAX {
            return partial.then_some(capacity);
        }
        let mut push = u64::MAX;
        let mut v = sink;
        while v != source {
            push = push.min(capacity[parent[v]][v]);
            v = parent[v];
        }
        let mut v = sink;
        while v != source {
            let u = parent[v];
            capacity[u][v] -= push;
            capacity[v][u] += push;
            v = u;
        }
        flow += push;
        if flow >= need {
            return Some(capacity);
        }
    }
}

/// `ColorSet`'s five colors as mana types: what "mana of any color" may be.
pub(super) const ANY_COLOR: u8 = 0b11111;

/// Whether the mana of a type to be chosen in `flex` could pay the symbols in `unpaid`, both counted by the mana types
/// each may be. Hall's condition (each symbol matched to a mana that may pay it): for every set of types, the symbols
/// payable only within it are no more than the mana that can be one of them.
fn flex_pays(unpaid: &[u32; 64], flex: &[u32; 64]) -> bool {
    let needs: Vec<usize> = (1..64).filter(|&m| unpaid[m] > 0).collect();
    let sources: Vec<usize> = (1..64).filter(|&m| flex[m] > 0).collect();
    for set in 1..64usize {
        let need: u32 = needs.iter().filter(|&&m| m & !set == 0).map(|&m| unpaid[m]).sum();
        if need > 0 && need > sources.iter().filter(|&&m| m & set != 0).map(|&m| flex[m]).sum::<u32>() {
            return false;
        }
    }
    true
}

/// The colors a mana ability's "mana of any color" may be: those it names, or all five.
pub(crate) fn any_types(cx: &Cx, id: ObjectId, player: PlayerId, def: &ActivatedDef, by: Option<Linked>) -> u8 {
    match def.colors_from {
        Some(from) => from(cx, &Asker { instance: None, source: id, controller: player, by, spell: false }).0,
        None if def.colors.is_empty() => ANY_COLOR,
        None => def.colors.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mana::available::tests::{adds, one, pool};

    #[test]
    fn the_advice_counts_white_as_red_where_the_player_may_spend_it_so() {
        // CR 609.4b: a pool's {W}, and a source that makes {W} or {U} (judged by trying its choices, `Available::exact`), pay
        // {R} only where white may be spent as though it were red; a {U} never does.
        let mut white = pool([1, 0, 0, 0, 0, 0], Vec::new());
        assert!(!white.covers(&mana("{R}")));
        white.as_though[Mana::W as usize] = 1 << Mana::R as u8;
        assert!(white.covers(&mana("{R}")));
        assert!(!white.covers(&mana("{W}{R}")), "one white unit paid two symbols");
        let mut source = pool([0; 6], vec![(vec![adds([1, 0, 0, 0, 0, 0]), adds([0, 1, 0, 0, 0, 0])], 1)]);
        assert!(!source.covers(&mana("{R}")));
        source.as_though[Mana::W as usize] = 1 << Mana::R as u8;
        assert!(source.covers(&mana("{R}")));
        let mut blue = pool([0, 1, 0, 0, 0, 0], Vec::new());
        blue.as_though[Mana::W as usize] = 1 << Mana::R as u8;
        assert!(!blue.covers(&mana("{R}")));
    }
    const CREATURE_SPELL: ManaPayment = ManaPayment::Spell {
        types: TypeSet::of(&[CardType::Creature]),
        subtypes: SubtypeSet::NONE,
        colors: ColorSet::NONE,
        legendary: false,
        mana_value: 2,
        x: false,
        from: ZoneKind::Hand,
        commander: false,
        card: ObjectId::NONE,
        face_down: false,
        x_cost: false,
    };

    #[test]
    fn three_mana_of_one_color_is_never_three_colors() {
        // Black Lotus: "Add three mana of any one color" - {B}{B}{B}, never {W}{U}{B} (CR 106.1b).
        let lotus = Alternative { k: 3, types: ANY_COLOR, ..adds([0; 6]) };
        let alone = pool([0; 6], vec![(vec![lotus], 1)]);
        assert!(alone.covers(&mana("{B}{B}{B}")));
        assert!(alone.covers(&mana("{1}{U}{U}")));
        assert!(!alone.covers(&mana("{W}{U}{B}")));
        assert!(!alone.covers(&mana("{4}")));
        // A Mox Pearl beside it is the {W}; a second Lotus, two colors of three each.
        assert!(!pool(one(Mana::W, 1), vec![(vec![lotus], 1)]).covers(&mana("{W}{U}{B}")));
        assert!(pool(one(Mana::W, 1), vec![(vec![lotus], 1)]).covers(&mana("{W}{B}{B}{B}")));
        let two = pool([0; 6], vec![(vec![lotus], 2)]);
        assert!(two.covers(&mana("{U}{U}{U}{B}{B}{B}")));
        assert!(!two.covers(&mana("{W}{U}{B}")));
    }

    #[test]
    fn mana_in_any_combination_of_colors_is_several_colors() {
        // Thornvault Forager's forage: "Add two mana in any combination of colors" - {U}{R} as well as {R}{R} (CR 106.1b).
        let forage = Alternative { k: 2, types: ANY_COLOR, combination: true, ..adds([0; 6]) };
        let alone = pool([0; 6], vec![(vec![forage], 1)]);
        assert!(alone.covers(&mana("{U}{R}")));
        assert!(alone.covers(&mana("{R}{R}")));
        assert!(alone.covers(&mana("{1}{W}")));
        assert!(!alone.covers(&mana("{U}{R}{G}")));
        assert!(!alone.covers(&mana("{3}")));
        // Beside its "{T}: Add {G}", one of the two.
        let forager = vec![adds(one(Mana::G, 1)), forage];
        assert!(pool([0; 6], vec![(forager.clone(), 1)]).covers(&mana("{U}{R}")));
        assert!(!pool([0; 6], vec![(forager, 1)]).covers(&mana("{G}{U}{R}")));
    }

    #[test]
    fn a_choice_of_abilities_makes_one_of_them() {
        // A land with "{T}: Add {C}" and "{T}: Add {U}{U}" (a Shivan Reef under Mana Flare for {C}{C} or {U}{U}): one of
        // the two, never {C} and {U} from the one tap.
        let land = vec![adds(one(Mana::C, 1)), adds(one(Mana::U, 2))];
        let alone = pool([0; 6], vec![(land.clone(), 1)]);
        assert!(alone.covers(&mana("{U}{U}")));
        assert!(alone.covers(&mana("{C}")));
        assert!(!alone.covers(&mana("{C}{U}")));
        assert!(!alone.covers(&mana("{3}")));
        let two = pool([0; 6], vec![(land, 2)]);
        assert!(two.covers(&mana("{C}{U}{U}")));
        assert!(!two.covers(&mana("{C}{C}{U}")));
    }

    #[test]
    fn a_restricted_and_an_unrestricted_ability_of_one_land_make_one_mana() {
        // Cavern of Souls: "{T}: Add {C}" or one mana of any color only for creature spells of the chosen type - one or the
        // other, so {1}{U} for such a creature is not paid by the Cavern alone.
        let creatures = ManaRestriction::Spells(TypeSet::of(&[CardType::Creature]));
        let cavern = vec![adds(one(Mana::C, 1)), Alternative { k: 1, types: ANY_COLOR, restriction: Some(creatures), ..adds([0; 6]) }];
        let alone = pool([0; 6], vec![(cavern.clone(), 1)]);
        assert!(alone.covers_as(&mana("{U}"), &CREATURE_SPELL));
        assert!(!alone.covers_as(&mana("{1}{U}"), &CREATURE_SPELL));
        assert!(!alone.covers(&mana("{U}")));
        assert!(alone.covers(&mana("{1}")));
        let island = pool(one(Mana::U, 1), vec![(cavern.clone(), 1)]);
        assert!(island.covers_as(&mana("{1}{U}"), &CREATURE_SPELL));
        assert!(island.covers_as(&mana("{U}{U}"), &CREATURE_SPELL));
        assert!(!island.covers(&mana("{U}{U}")));
        // Under Mana Flare, each tap adds another mana of the type it produced, unrestricted (CR 106.12a): the creature's
        // {U}{U} from the colored tap, and the colorless tap's {C}{C} pays {2} for anything.
        let flared: Vec<Alternative> = cavern.iter().map(|a| Alternative { produced: 1, ..*a }).collect();
        let flared = pool([0; 6], vec![(flared, 1)]);
        assert!(flared.covers_as(&mana("{U}{U}"), &CREATURE_SPELL));
        assert!(flared.covers(&mana("{2}")));
        assert!(flared.covers(&mana("{U}")));
        assert!(!flared.covers(&mana("{U}{U}")));
        assert!(!flared.covers_as(&mana("{2}{U}"), &CREATURE_SPELL));
    }

    #[test]
    fn an_ability_that_costs_mana_is_paid_with_mana_there_before_it() {
        // "{1}, {T}: Add {B}{B}" beside "{T}: Add {C}" - and a Swamp: {B}{B} (the Swamp pays the {1}), or the Swamp's {B}
        // and the {C}; never three from the two (CR 605.3a).
        let filter = vec![adds(one(Mana::C, 1)), Alternative { cost: mana("{1}"), ..adds(one(Mana::B, 2)) }];
        let with_swamp = pool(one(Mana::B, 1), vec![(filter.clone(), 1)]);
        assert!(with_swamp.covers(&mana("{B}{B}")));
        assert!(with_swamp.covers(&mana("{C}{B}")));
        assert!(!with_swamp.covers(&mana("{B}{B}{B}")));
        assert_eq!(with_swamp.most_unrestricted(), 2);
        // Alone, it can't pay its own {1}: only its {C}.
        let alone = pool([0; 6], vec![(filter, 1)]);
        assert!(alone.covers(&mana("{1}")));
        assert!(!alone.covers(&mana("{B}")));
        // A colored cost is paid with that color (Arena of Glory's "{R}, {T}, Exert: Add {R}{R}" beside "{T}: Add {R}"): an
        // Island can't pay it, a Mountain can.
        let arena = vec![adds(one(Mana::R, 1)), Alternative { cost: mana("{R}"), ..adds(one(Mana::R, 2)) }];
        assert!(!pool(one(Mana::U, 1), vec![(arena.clone(), 1)]).covers(&mana("{R}{R}")));
        assert!(pool(one(Mana::U, 1), vec![(arena.clone(), 1)]).covers(&mana("{U}{R}")));
        assert!(pool(one(Mana::R, 1), vec![(arena.clone(), 1)]).covers(&mana("{R}{R}")));
        assert!(!pool(one(Mana::R, 1), vec![(arena, 1)]).covers(&mana("{R}{R}{R}")));
        // Two Signet-like sources ("{1}, {T}: Add {W}{U}") and one land: the land pays the first, the first's {W} the
        // second's {1}, leaving {U}{W}{U} - never {W}{W}{U}{U}.
        let signet = vec![Alternative { cost: mana("{1}"), ..adds([1, 1, 0, 0, 0, 0]) }];
        let two = pool(one(Mana::C, 1), vec![(signet, 2)]);
        assert!(two.covers(&mana("{W}{U}{U}")));
        assert!(!two.covers(&mana("{W}{W}{U}{U}")));
        assert!(!two.covers(&mana("{4}")));
    }

    #[test]
    fn hybrid_symbols_are_matched_to_the_mana_that_pays_them_all() {
        // Leyline of the Guildpact's {G/W}{G/U}{B/G}{R/G} off a Forest, a Plains, an Island and a Mountain: the Forest must
        // pay the {B/G}, not the {G/W} it could pay first (CR 107.4e).
        let lands = pool([1, 1, 0, 1, 1, 0], Vec::new());
        assert!(lands.covers(&mana("{G/W}{G/U}{B/G}{R/G}")));
        assert!(!lands.covers(&mana("{G/W}{G/U}{B/G}{B/G}")));
        // A Black Lotus for three of one color beside them: still one choice.
        let lotus = Alternative { k: 3, types: ANY_COLOR, ..adds([0; 6]) };
        assert!(pool([1, 1, 0, 1, 1, 0], vec![(vec![lotus], 1)]).covers(&mana("{G/W}{G/U}{B/G}{R/G}{B}{B}{B}")));
        assert!(!pool([1, 1, 0, 1, 1, 0], vec![(vec![lotus], 1)]).covers(&mana("{G/W}{G/U}{B/G}{R/G}{B}{B}{W}{W}")));
    }
}
