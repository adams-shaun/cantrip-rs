//! What mana may pay which symbol of a cost (CR 106.6, 107.4, 609.4b): one relation, `pays`, which the search of what could be
//! paid, the pool's options, the check of an answer and the payment all take. A payment builds its `Spending` once from what it
//! is for and the "as though" permissions it has; each reader asks the relation of the units it holds.

use cantrip_api::*;
use cantrip_state::ManaPart;

/// A symbol of a cost as one unit of mana pays it (CR 107.4): a colored symbol or {C}, one mana of that type (CR 107.4b-c); a
/// hybrid symbol, one of either type (CR 107.4e); X's part where only some mana may pay it ("Spend only black mana on X", CR
/// 107.3, 601.2h); the rest of the generic mana, any mana (CR 107.4b); {S}, one mana from a snow source (CR 107.4h). A Phyrexian
/// or monocolored hybrid symbol is announced before any mana pays it (CR 601.2b), and is then one of these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Symbol {
    Type(Mana),
    Hybrid(Mana, Mana),
    X(XMana),
    Generic,
    Snow,
}

impl Symbol {
    /// The types of mana that pay it, a bit for each `Mana` (W U B R G C).
    pub(crate) const fn types(self) -> u8 {
        match self {
            Symbol::Type(m) => 1 << m as u8,
            Symbol::Hybrid(a, b) => 1 << a as u8 | 1 << b as u8,
            Symbol::X(x) => x.types,
            Symbol::Generic | Symbol::Snow => 0b11_1111,
        }
    }

    /// Whether only mana from a snow source pays it.
    pub(crate) const fn snow(self) -> bool {
        matches!(self, Symbol::Snow)
    }
}

/// The symbols mana pays of what is still owed, `owed`, each with how many: one for each type (W U B R G C), one for each kind
/// of hybrid symbol (`Hybrids::kinds`), X's part where only some mana may pay it, the rest of the generic mana, and {S}.
pub(crate) fn owed_symbols(owed: &ManaCost) -> impl Iterator<Item = (Symbol, u32)> + '_ {
    Mana::ALL
        .into_iter()
        .map(|m| (Symbol::Type(m), owed.symbols[m as usize]))
        .chain(owed.hybrid.kinds().map(|((a, b), n)| (Symbol::Hybrid(a, b), n)))
        .chain([(Symbol::X(owed.x_mana), owed.x_part()), (Symbol::Generic, owed.plain_generic()), (Symbol::Snow, owed.snow)])
        .filter(|&(_, n)| n > 0)
}

/// Mana of one kind in a pool, as a payment spends it (CR 106.3, 106.6, 107.4h): its type, whether a snow source made it, its
/// restriction, and the source a rule tells it apart by (`static_rules::mana_told_apart`), with how many units there are.
#[derive(Clone, Copy)]
pub(crate) struct ManaGroup {
    pub(crate) mana: Mana,
    pub(crate) snow: bool,
    pub(crate) restriction: Option<ManaRestriction>,
    pub(crate) from: Option<ManaPart>,
    pub(crate) n: u32,
}

/// How a payment may spend mana, built once for it (and again where what it reads may have changed, CR 611.3a): what it is for,
/// which restricted mana must allow (CR 106.6), and what mana may be spent as though it were - of any color or any type for the
/// whole cost (`AnyMana`: Mycosynth Lattice, a permission to cast a spell), or of one type as another for every payment
/// (`as_though`: Sunglasses of Urza's white as though red), CR 609.4b.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spending {
    /// What the mana pays for (CR 106.6): `None` where no restricted mana is judged - the player has none, or the question is of
    /// unrestricted mana alone.
    payment: Option<ManaPayment>,
    any: AnyMana,
    /// For each type, the other types a unit of it may be spent as though it were.
    as_though: [u8; 6],
    /// Whether some unit pays a symbol of a type not its own (`any` or `as_though`): only then is a unit's type widened.
    wide: bool,
}

impl Spending {
    /// Unrestricted mana, each unit as its own type.
    pub(crate) const PLAIN: Spending = Spending { payment: None, any: AnyMana::No, as_though: [0; 6], wide: false };

    pub(crate) fn new(payment: Option<ManaPayment>, any: AnyMana, as_though: [u8; 6]) -> Spending {
        Spending { payment, any, as_though, wide: any != AnyMana::No || as_though != [0; 6] }
    }

    /// For `payment`, each unit as its own type.
    pub(crate) fn of(payment: Option<ManaPayment>) -> Spending {
        Spending { payment, ..Spending::PLAIN }
    }

    /// For unrestricted mana alone, a type spent as though it were another as `as_though` says.
    pub(crate) fn as_though(as_though: [u8; 6]) -> Spending {
        Spending::new(None, AnyMana::No, as_though)
    }

    /// What mana may be spent as for the whole cost (`AnyMana`).
    pub(crate) fn any(&self) -> AnyMana {
        self.any
    }

    /// For each type, the other types the payer may choose to spend a unit of it as though it were (`ActionOption::spend_as`).
    pub(crate) fn as_though_of(&self) -> &[u8; 6] {
        &self.as_though
    }

    /// Whether some type may be spent as though it were another, unit by unit (`as_though`): such mana is matched as a flow.
    pub(crate) fn spends_as_though(&self) -> bool {
        self.as_though != [0; 6]
    }

    /// The same, a unit spent as itself: no type spent as though it were another, though mana of any color or type still is
    /// (that is how the whole cost is paid, never a choice for a unit).
    pub(crate) fn as_itself(&self) -> Spending {
        Spending::new(self.payment, self.any, [0; 6])
    }

    /// What matches the mana to what is left of a cost once it is viewed as such a payment asks for it (`view`): every symbol
    /// mana of any color or type pays is generic there, so what is left is matched by each unit's own type and what it may be
    /// spent as though it were.
    pub(crate) fn viewed(&self) -> Spending {
        Spending::new(self.payment, AnyMana::No, self.as_though)
    }

    /// The same, its restriction judged for `payment`.
    pub(crate) fn for_payment(&self, payment: Option<ManaPayment>) -> Spending {
        Spending { payment, ..*self }
    }

    /// Whether mana under `restriction` may be spent on this payment (CR 106.6).
    #[inline]
    pub(crate) fn admits(&self, restriction: Option<ManaRestriction>) -> bool {
        restriction.is_none_or(|r| self.payment.as_ref().is_some_and(|p| r.may_pay(p)))
    }

    /// The types of symbol a unit that may be one of `types` (a bit for each `Mana`) may pay: its own, those it may be spent as
    /// though it were (`as_though`), and any color or type where the whole cost may be paid so (`any`). Any higher bit is kept.
    #[inline]
    pub(crate) fn types(&self, types: u8) -> u8 {
        if self.wide { self.widened(types) } else { types }
    }

    #[cold]
    #[inline(never)]
    fn widened(&self, types: u8) -> u8 {
        (0..6).filter(|&m| types & (1 << m) != 0).fold(types | stands_for(self.any), |t, m| t | self.as_though[m])
    }

    /// The cost as such a payment asks for it: each symbol any unit pays (mana of any color or type, `AnyMana::view`) is paid as
    /// generic mana. The cost itself is not changed (CR 609.4b).
    pub(crate) fn view(&self, cost: &ManaCost) -> ManaCost {
        self.any.view(cost)
    }
}

/// What a unit spent while mana may be spent as `any` says stands for besides its own type: any color, any type, or nothing more.
pub(crate) const fn stands_for(any: AnyMana) -> u8 {
    match any {
        AnyMana::No => 0,
        AnyMana::Color => 0b0001_1111,
        AnyMana::Type => 0b0011_1111,
    }
}

/// The relation: whether one unit of the mana of `unit` pays `symbol` of a cost paid as `how` spends mana - its restriction lets
/// it be spent on what is paid for (CR 106.6), it comes from a snow source if the symbol is {S} (CR 107.4h), and its type, or a
/// type it may be spent as though it were (CR 609.4b), is one the symbol asks for (CR 107.4).
#[inline]
pub(crate) fn pays(unit: &ManaGroup, symbol: Symbol, how: &Spending) -> bool {
    takes(how, 1 << unit.mana as u8, unit.snow, unit.restriction, symbol.types(), symbol.snow())
}

/// `pays`, for mana that may be any one of `types` - a type yet to be chosen (`Supply`) - and a symbol that takes any one of
/// `asks` (a bit for each `Mana`; a higher bit is what pays instead of mana, `pay::mana::paid_with`): whether some choice of it
/// pays.
#[inline]
pub(crate) fn takes(how: &Spending, types: u8, snow: bool, restriction: Option<ManaRestriction>, asks: u8, asks_snow: bool) -> bool {
    (!asks_snow || snow) && how.types(types) & asks != 0 && how.admits(restriction)
}

/// Whether a unit of `unit`, spent as itself, pays some symbol of `owed` other than {S}.
pub(crate) fn pays_owed(unit: &ManaGroup, owed: &ManaCost, how: &Spending) -> bool {
    owed_symbols(owed).any(|(symbol, _)| !symbol.snow() && pays(unit, symbol, how))
}

/// Whether a unit of `unit` spent as though it were `spent_as` (CR 609.4b) pays a symbol of `owed` that it does not pay as itself:
/// a symbol of that type, a hybrid one with a half of it and none of its own, X's part where that type may pay it and its own
/// may not. What both pay (generic mana) it pays as itself.
pub(crate) fn pays_only_as(unit: &ManaGroup, owed: &ManaCost, spent_as: Mana) -> bool {
    let (itself, other) = (ManaGroup { restriction: None, ..*unit }, ManaGroup { mana: spent_as, restriction: None, ..*unit });
    owed_symbols(owed).any(|(symbol, _)| !symbol.snow() && pays(&other, symbol, &Spending::PLAIN) && !pays(&itself, symbol, &Spending::PLAIN))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(mana: Mana) -> ManaGroup {
        ManaGroup { mana, snow: false, restriction: None, from: None, n: 1 }
    }

    /// CR 107.4, 106.6, 107.4h, 609.4b: a unit pays a symbol of its type, a hybrid symbol with a half of it, X's part where its
    /// type may pay that, generic mana, and {S} only from a snow source; restricted mana only what its restriction allows; and a
    /// type it may be spent as though it were, or any color or type where the whole cost may be paid so - never {C} as though
    /// of any color.
    #[test]
    fn a_unit_pays_a_symbol_as_its_type_its_restriction_and_the_permissions_say() {
        let plain = Spending::PLAIN;
        assert!(pays(&unit(Mana::W), Symbol::Type(Mana::W), &plain));
        assert!(!pays(&unit(Mana::W), Symbol::Type(Mana::R), &plain));
        assert!(pays(&unit(Mana::W), Symbol::Hybrid(Mana::W, Mana::U), &plain));
        assert!(pays(&unit(Mana::C), Symbol::Generic, &plain));
        assert!(pays(&unit(Mana::B), Symbol::X(XMana::only(Mana::B)), &plain));
        assert!(!pays(&unit(Mana::R), Symbol::X(XMana::only(Mana::B)), &plain));
        assert!(!pays(&unit(Mana::G), Symbol::Snow, &plain));
        assert!(pays(&ManaGroup { snow: true, ..unit(Mana::G) }, Symbol::Snow, &plain));
        let creatures = ManaGroup { restriction: Some(ManaRestriction::CREATURE_SPELLS), ..unit(Mana::G) };
        assert!(!pays(&creatures, Symbol::Generic, &plain));
        assert!(!pays(&creatures, Symbol::Generic, &Spending::of(Some(ManaPayment::Other { x_cost: false }))));
        let mut white_as_red = [0u8; 6];
        white_as_red[Mana::W as usize] = 1 << Mana::R as u8;
        let sunglasses = Spending::as_though(white_as_red);
        assert!(pays(&unit(Mana::W), Symbol::Type(Mana::R), &sunglasses));
        assert!(!pays(&unit(Mana::U), Symbol::Type(Mana::R), &sunglasses));
        assert!(!pays(&unit(Mana::W), Symbol::Type(Mana::R), &sunglasses.as_itself()));
        let lattice = Spending::new(None, AnyMana::Color, [0; 6]);
        assert!(pays(&unit(Mana::C), Symbol::Type(Mana::U), &lattice));
        assert!(!pays(&unit(Mana::R), Symbol::Type(Mana::C), &lattice));
        assert!(pays(&unit(Mana::R), Symbol::Type(Mana::C), &Spending::new(None, AnyMana::Type, [0; 6])));
    }

    #[test]
    fn a_unit_spent_as_though_it_were_another_type_is_offered_only_where_that_pays_more() {
        // CR 609.4b: white as though red is offered for an {R}, a red hybrid without white, and X's part only red may pay;
        // not for generic mana (white pays that as itself) nor for {R/W} (white pays it as its own half).
        let white = unit(Mana::W);
        assert!(pays_only_as(&white, &mana("{R}"), Mana::R));
        assert!(pays_only_as(&white, &mana("{R/G}"), Mana::R));
        assert!(!pays_only_as(&white, &mana("{2}"), Mana::R));
        assert!(!pays_only_as(&white, &mana("{R/W}"), Mana::R));
        let x = ManaCost::ZERO.plus_x(2, XMana::only(Mana::R));
        assert!(pays_only_as(&white, &x, Mana::R));
        assert!(!pays_only_as(&white, &ManaCost::ZERO.plus_x(2, XMana::either(Mana::W, Mana::R)), Mana::R));
        // A unit's widening reaches every type each of its types may be spent as (`Spending::types`), and only those.
        let mut white_as_red = [0u8; 6];
        white_as_red[Mana::W as usize] = 1 << Mana::R as u8;
        let how = Spending::as_though(white_as_red);
        assert_eq!(how.types(1 << Mana::W as u8), 1 << Mana::W as u8 | 1 << Mana::R as u8);
        assert_eq!(how.types(1 << Mana::U as u8), 1 << Mana::U as u8);
    }
}
