//! The game's vocabulary as enums and bitsets: nothing here is a string at runtime.

use std::fmt;

/// A player, by seat: 0 is the first seat (Bot1 in a scenario).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PlayerId(pub u8);

/// The most seats a game deals: every table the server and the tools deal seats eight at most (a queue's table, a draft
/// pod's game). A set of seats is a bit each in a `u8` (`Obj::seen_by`, `Chars::protection_players`), which this fills; a
/// deal of more is refused (the host's `Session::new`).
pub const MAX_SEATS: usize = 8;

impl PlayerId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// An object (CR 109). An object that changes zones becomes a new object with a new id (CR 400.7); the old row stays
/// behind, frozen, as its last-known information.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ObjectId(pub u32);

impl ObjectId {
    /// No object: the source of mana a player's own mana ability adds (CR 605.1a: such an ability has no source object).
    pub const NONE: ObjectId = ObjectId(u32::MAX);

    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// A card in the immutable card table, built once per process.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct CardId(pub u16);

/// A cast's way number (`ActionOption::index`) names which of the card's own options it is - the face it casts and the
/// cost of its own it is cast for - and never anything another object gives: 0 is the card itself for its mana cost, n
/// the card's nth printed alternative way (`CardDef::ways`), and the constants below its other faces and casts. What
/// another object adds (a permission, an alternative cost) is the action's `Grant`.
///
/// How a spell cast as its Adventure is cast (CR 716.3), as a way number: after every alternative cost.
pub const WAY_ADVENTURE: u8 = 254;

/// How a spell cast as its Omen is cast (CR 721.3), as a way number: beside the Adventure, after every alternative cost.
pub const WAY_OMEN: u8 = 249;

/// How a modal double-faced card is cast as its back face (CR 712.2, 712.6a), as a way number: beside the front face's
/// casts, after every alternative cost.
pub const WAY_BACK_FACE: u8 = 253;

/// How a card with bestow is cast bestowed (CR 702.103a), as a way number: beside the other casts, after every alternative
/// cost.
pub const WAY_BESTOW: u8 = 251;

/// How a card with overload is cast overloaded (CR 702.96a), as a way number: for its overload cost, with "each" where it
/// says "target", so with no targets at all.
pub const WAY_OVERLOAD: u8 = 250;

/// How the halves of a split card are cast (CR 709.3), as way numbers: the left half and the right.
pub const WAY_SPLIT_LEFT: u8 = 239;
pub const WAY_SPLIT_RIGHT: u8 = 238;

/// How a split card with fuse is cast as both halves at once from its owner's hand (CR 702.102a), as a way number: the
/// fused split spell, which is the whole card on the stack.
pub const WAY_FUSED: u8 = 237;

/// The doors of a Room (CR 709.5, 709.5j), as the bits of `Marks::doors`: the left half and the right.
pub const DOOR_LEFT: u8 = 1;
pub const DOOR_RIGHT: u8 = 2;

/// How a card is cast transformed (CR 712.8a): a Siege's "cast it transformed", as a way number.
pub const WAY_TRANSFORMED: u8 = 252;

/// How a prototype card is cast prototyped (CR 702.160a, 719.3), as a way number: as its prototyped face, for that face's mana
/// cost or an alternative cost (the ruling: casting it prototyped is no alternative cost).
pub const WAY_PROTOTYPE: u8 = 248;

/// How a card is cast face down as a 2/2 creature spell by an effect, with no way of its own to be (CR 708.4, 708.2a):
/// Illusionary Mask's "cast that card face down as a 2/2 creature spell", as a way number.
pub const WAY_FACE_DOWN: u8 = 247;

/// What made an action possible beyond the rules every player has (CR 601.3, 305.1, 118.9, 113.6): the object, and
/// which of its abilities. A permanent's static ability (Lurrus of the Dream-Den's way from the graveyard, Bolas's Citadel's
/// and Mystic Forge's rules for the top of the library, Primal Prayers' alternative cost), the spell or ability whose effect
/// gave a permission (Snapcaster Mage's trigger, Yawgmoth's Will), or a card's own keyword that lets it be cast from where it
/// is (retrace). An object, not a card: two Lurruses are two permissions, and a permanent that changes zones is a new
/// object whose permission is a new one (CR 400.7). The static abilities a card lists apart from `abilities` are named by
/// the `AbilityRef` bands below (`AbilityRef::granted_way` and the rest).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Grant {
    pub object: ObjectId,
    pub ability: AbilityRef,
}

impl Grant {
    /// No grant, where a record keeps one in eight bytes rather than an `Option`'s twelve (`Cast::by`,
    /// `Event::LandPlayed`): the history is the engine's largest buffer, and its records are read on every question.
    pub const NONE: Grant = Grant { object: ObjectId::NONE, ability: AbilityRef { card: CardId(0), index: 0 } };

    /// The grant, or none where this is `Grant::NONE`.
    pub fn some(self) -> Option<Grant> {
        (self.object != ObjectId::NONE).then_some(self)
    }

    /// `Grant::NONE` for none.
    pub fn of(grant: Option<Grant>) -> Grant {
        grant.unwrap_or(Grant::NONE)
    }
}

/// What caused a triggered ability to trigger (CR 603.2): the kind of event, the number of its `EventMask` bit
/// (`EventMask::bit`), and whether that event was about the ability's own source (a creature that attacked, not another one).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TriggerCause {
    pub kind: u8,
    pub about_source: bool,
}

/// One ability of one card: the card's definition and the ability's index in it. A copy of a card has the copied
/// card's abilities, so a computed ability list is a list of these, never of the object's own card alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct AbilityRef {
    pub card: CardId,
    pub index: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Color {
    White = 0,
    Blue = 1,
    Black = 2,
    Red = 3,
    Green = 4,
}

impl Color {
    pub const ALL: [Color; 5] = [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green];

    pub fn name(self) -> &'static str {
        match self {
            Color::White => "White",
            Color::Blue => "Blue",
            Color::Black => "Black",
            Color::Red => "Red",
            Color::Green => "Green",
        }
    }

    pub fn symbol(self) -> char {
        match self {
            Color::White => 'W',
            Color::Blue => 'U',
            Color::Black => 'B',
            Color::Red => 'R',
            Color::Green => 'G',
        }
    }

    pub fn mana(self) -> Mana {
        match self {
            Color::White => Mana::W,
            Color::Blue => Mana::U,
            Color::Black => Mana::B,
            Color::Red => Mana::R,
            Color::Green => Mana::G,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ColorSet(pub u8);

impl ColorSet {
    pub const NONE: ColorSet = ColorSet(0);

    pub const fn of(color: Color) -> ColorSet {
        ColorSet(1 << color as u8)
    }

    pub fn has(self, color: Color) -> bool {
        self.0 & (1 << color as u8) != 0
    }

    pub fn with(self, color: Color) -> ColorSet {
        ColorSet(self.0 | (1 << color as u8))
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn intersects(self, other: ColorSet) -> bool {
        self.0 & other.0 != 0
    }

    /// "Monocolored" (CR 105.2a): exactly one color. A colorless object is not (CR 105.2c), nor is one of two or more (CR 105.2b).
    pub fn is_monocolored(self) -> bool {
        self.0.count_ones() == 1
    }

    pub fn iter(self) -> impl Iterator<Item = Color> {
        Color::ALL.into_iter().filter(move |c| self.has(*c))
    }
}

impl fmt::Debug for ColorSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

/// A kind of mana (CR 106): the five colors and colorless.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Mana {
    W = 0,
    U = 1,
    B = 2,
    R = 3,
    G = 4,
    C = 5,
}

impl Mana {
    pub const ALL: [Mana; 6] = [Mana::W, Mana::U, Mana::B, Mana::R, Mana::G, Mana::C];

    pub fn color(self) -> Option<Color> {
        match self {
            Mana::W => Some(Color::White),
            Mana::U => Some(Color::Blue),
            Mana::B => Some(Color::Black),
            Mana::R => Some(Color::Red),
            Mana::G => Some(Color::Green),
            Mana::C => None,
        }
    }

    pub fn symbol(self) -> char {
        match self {
            Mana::W => 'W',
            Mana::U => 'U',
            Mana::B => 'B',
            Mana::R => 'R',
            Mana::G => 'G',
            Mana::C => 'C',
        }
    }
}

/// Mana in a pool, by kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct ManaPool(pub [u32; 6]);

impl ManaPool {
    pub fn get(&self, mana: Mana) -> u32 {
        self.0[mana as usize]
    }

    pub fn total(&self) -> u32 {
        self.0.iter().sum()
    }

    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }
}

/// Mana of each kind, a 32-bit count each: what one payment spent from one source (`Event::ManaSpent`) and what one
/// activation produced (`Event::TappedForMana`). A single source makes any amount of mana at once (Gaea's Cradle under a
/// token army, Nykthos), so each kind counts exactly, with plain arithmetic, as a mana pool does (`ManaPool`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct ManaTally(pub [u32; 6]);

impl ManaTally {
    pub fn get(&self, mana: Mana) -> u32 {
        self.0[mana as usize]
    }

    pub fn total(&self) -> u32 {
        self.0.iter().sum()
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|&n| n == 0)
    }

    /// `n` more of `mana`.
    pub fn add(&mut self, mana: Mana, n: u32) {
        self.0[mana as usize] += n;
    }

    /// A pool's counts.
    pub fn of(pool: ManaPool) -> ManaTally {
        ManaTally(pool.0)
    }
}

/// What mana may be spent on a cost's X (CR 107.3, 601.2h): "Spend only black mana on X" (Drain Life, Consume Spirit,
/// Crypt Rats), "Spend only red mana on X" (Crimson Hellkite), "Spend only white mana on X" (Atalya, Samite Master),
/// "Spend only black and/or red mana on X" (Soul Burn), and "Spend only colored mana on X. No more than one mana of
/// each color may be spent this way." (Emblazoned Golem). X itself is generic mana (CR 107.3a): a generic reduction may
/// reduce it (Drain Life's ruling), and what pays generic mana without spending mana (convoke, delve, improvise) may pay
/// it. A cost increase is not X (Atalya's ruling), so it is not restricted.
///
/// "Black" and "red" in it are color words of the text (CR 612.1): a text-changing effect on the spell or on the ability's
/// text changes which mana may pay X (`through`). "Colored" and "colorless" are no color words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct XMana {
    /// The types of mana that may be spent on X: a bit for each `Mana`, W U B R G C.
    pub types: u8,
    /// No more than one mana of each type may be spent on X: once a type has paid for X, `types` loses it.
    pub one_each: bool,
    /// The colors of `types` are named by color words of the text ("Spend only black mana on X"), which a text change
    /// changes (`through`); not for "colored mana" (Emblazoned Golem) or no restriction.
    pub color_words: bool,
}

impl XMana {
    /// Any mana: no restriction.
    pub const ANY: XMana = XMana { types: 0b11_1111, one_each: false, color_words: false };
    /// "Spend only colored mana on X. No more than one mana of each color may be spent this way." (Emblazoned Golem)
    pub const COLORED_ONE_EACH: XMana = XMana { types: 0b1_1111, one_each: true, color_words: false };

    /// "Spend only [type] mana on X."
    pub const fn only(mana: Mana) -> XMana {
        XMana { types: 1 << mana as u8, one_each: false, color_words: !matches!(mana, Mana::C) }
    }

    /// "Spend only [type] and/or [type] mana on X."
    pub const fn either(a: Mana, b: Mana) -> XMana {
        XMana { types: 1 << a as u8 | 1 << b as u8, one_each: false, color_words: !matches!((a, b), (Mana::C, Mana::C)) }
    }

    /// The restriction as a text with `words` says it (CR 612.1, 612.2): each color it names by a color word is the color
    /// that word is now, so "Spend only black mana on X" with "black" changed to "green" lets only green mana pay X, and
    /// "black and/or red" with "black" changed to "red" says "red and/or red": red alone. Colorless mana is named by no
    /// color word ("colorless" is not one), so it stays; "colored mana" names no color and is unchanged.
    pub fn through(self, words: &Words) -> XMana {
        if !self.color_words || words.is_printed() {
            return self;
        }
        let colorless = self.types & 1 << Mana::C as u8;
        let types = Mana::ALL.into_iter().filter(|&m| self.may_pay(m)).filter_map(Mana::color).fold(colorless, |t, c| t | 1 << words.color(c).mana() as u8);
        XMana { types, ..self }
    }

    pub const fn is_any(self) -> bool {
        self.types == XMana::ANY.types && !self.one_each
    }

    /// Whether a unit of `mana` may be spent on X now.
    pub const fn may_pay(self, mana: Mana) -> bool {
        self.types & (1 << mana as u8) != 0
    }

    /// After a unit of `mana` was spent on X: one of each type takes that type away.
    pub const fn spent(self, mana: Mana) -> XMana {
        if self.one_each { XMana { types: self.types & !(1 << mana as u8), ..self } } else { self }
    }

    /// How many units of X it could still pay at most: one for each type where it takes one of each, unbounded otherwise.
    pub const fn most(self) -> u32 {
        if self.one_each { self.types.count_ones() } else { u32::MAX }
    }
}

impl Default for XMana {
    fn default() -> XMana {
        XMana::ANY
    }
}

/// The ten hybrid Phyrexian symbols (CR 107.4), by the pair of colors each is, in the order the rules list them: {W/U/P},
/// {W/B/P}, {U/B/P}, {U/R/P}, {B/R/P}, {B/G/P}, {R/G/P}, {R/W/P}, {G/W/P}, {G/U/P}. `ManaCost::hybrid_phyrexian` counts
/// each by its place here, and a symbol is written with its colors in this order.
pub const HYBRID_PHYREXIAN: [(Color, Color); 10] = [
    (Color::White, Color::Blue),
    (Color::White, Color::Black),
    (Color::Blue, Color::Black),
    (Color::Blue, Color::Red),
    (Color::Black, Color::Red),
    (Color::Black, Color::Green),
    (Color::Red, Color::Green),
    (Color::Red, Color::White),
    (Color::Green, Color::White),
    (Color::Green, Color::Blue),
];

/// The place in `HYBRID_PHYREXIAN` of the hybrid Phyrexian symbol of these two colors, in either order; none for one color
/// twice.
pub const fn hybrid_phyrexian_index(a: Color, b: Color) -> Option<usize> {
    let mut i = 0;
    while i < HYBRID_PHYREXIAN.len() {
        let (x, y) = HYBRID_PHYREXIAN[i];
        if (x as u8 == a as u8 && y as u8 == b as u8) || (x as u8 == b as u8 && y as u8 == a as u8) {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// The fifteen hybrid symbols each paid with one mana of either of two types (CR 107.4, 107.4e), by those types, in the
/// order the rules list them: the ten two-color symbols {W/U} {W/B} {U/B} {U/R} {B/R} {B/G} {R/G} {R/W} {G/W} {G/U}, then
/// the monocolored hybrid symbols with a colorless half {C/W} {C/U} {C/B} {C/R} {C/G}. A two-color symbol's place is that of
/// the hybrid Phyrexian symbol of its colors (`HYBRID_PHYREXIAN`).
pub const HYBRID: [(Mana, Mana); 15] = [
    (Mana::W, Mana::U),
    (Mana::W, Mana::B),
    (Mana::U, Mana::B),
    (Mana::U, Mana::R),
    (Mana::B, Mana::R),
    (Mana::B, Mana::G),
    (Mana::R, Mana::G),
    (Mana::R, Mana::W),
    (Mana::G, Mana::W),
    (Mana::G, Mana::U),
    (Mana::C, Mana::W),
    (Mana::C, Mana::U),
    (Mana::C, Mana::B),
    (Mana::C, Mana::R),
    (Mana::C, Mana::G),
];

/// The place in `HYBRID` of the hybrid symbol paid with either of these two types, in either order; none for one type twice.
pub const fn hybrid_index(a: Mana, b: Mana) -> Option<usize> {
    let mut i = 0;
    while i < HYBRID.len() {
        let (x, y) = HYBRID[i];
        if (x as u8 == a as u8 && y as u8 == b as u8) || (x as u8 == b as u8 && y as u8 == a as u8) {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// A cost's hybrid symbols each paid with one mana of either of two types (CR 107.4e, `HYBRID`): how many of each kind, in
/// the order the kinds first came - a printed cost's own order, Leyline of the Guildpact's {G/W}{G/U}{B/G}{R/G} - each with
/// its types as the rules write them. Exact at any count: a multikicker {W/U} kicked any number of times (CR 702.33c) is
/// that many symbols, each a 32-bit count. There are fifteen kinds, so fifteen places hold every cost. Equal where they have
/// as many of each kind in the same order.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Hybrids {
    /// The kinds it has, by their places in `HYBRID`, in the order they came: the first `kinds`, the rest 0.
    order: [u8; 15],
    kinds: u8,
    /// How many of each kind `order` lists, at the same place: never 0 below `kinds`, always 0 past it.
    counts: [u32; 15],
}

impl Hybrids {
    pub const NONE: Hybrids = Hybrids { order: [0; 15], kinds: 0, counts: [0; 15] };

    /// These symbols, in this order: `{G/W}{G/U}` is `of(&[(Mana::G, Mana::W), (Mana::G, Mana::U)])`. Each is a hybrid
    /// symbol of two types (`HYBRID`).
    pub const fn of(symbols: &[(Mana, Mana)]) -> Hybrids {
        let mut out = Hybrids::NONE;
        let mut i = 0;
        while i < symbols.len() {
            assert!(out.add(symbols[i], 1), "a hybrid symbol is paid with either of two types");
            i += 1;
        }
        out
    }

    /// `n` more symbols of the kind at `kind` in `HYBRID`: after those of its kind, which keeps its place, or last.
    const fn add_kind(&mut self, kind: usize, n: u32) {
        if n == 0 {
            return;
        }
        let mut i = 0;
        while i < self.kinds as usize {
            if self.order[i] as usize == kind {
                self.counts[i] += n;
                return;
            }
            i += 1;
        }
        // Fifteen places hold every kind: `i` is one.
        self.order[i] = kind as u8;
        self.counts[i] = n;
        self.kinds += 1;
    }

    /// `n` more of the symbol paid with either of `a` and `b`. False, adding nothing, where they are one type, which is no
    /// hybrid symbol (`ManaCost::add_hybrid` counts that as its type's).
    pub const fn add(&mut self, (a, b): (Mana, Mana), n: u32) -> bool {
        match hybrid_index(a, b) {
            Some(kind) => {
                self.add_kind(kind, n);
                true
            }
            None => false,
        }
    }

    /// These symbols and `other`'s: each kind of `other`'s with this one's, those it has not after its own.
    pub const fn plus(mut self, other: &Hybrids) -> Hybrids {
        let mut i = 0;
        while i < other.kinds as usize {
            self.add_kind(other.order[i] as usize, other.counts[i]);
            i += 1;
        }
        self
    }

    /// Each symbol `n` times over.
    pub const fn times(mut self, n: u32) -> Hybrids {
        if n == 0 {
            return Hybrids::NONE;
        }
        let mut i = 0;
        while i < self.kinds as usize {
            self.counts[i] *= n;
            i += 1;
        }
        self
    }

    /// How many symbols it has.
    pub const fn len(&self) -> u32 {
        let mut n = 0;
        let mut i = 0;
        while i < self.kinds as usize {
            n += self.counts[i];
            i += 1;
        }
        n
    }

    pub const fn is_empty(&self) -> bool {
        self.kinds == 0
    }

    /// Each kind it has, in its order, with how many: a kind as the two types that pay it, as `HYBRID` writes them.
    pub fn kinds(&self) -> impl Iterator<Item = ((Mana, Mana), u32)> + '_ {
        (0..self.kinds as usize).map(|i| (HYBRID[self.order[i] as usize], self.counts[i]))
    }

    /// Each symbol, in its order: the symbols of a kind together.
    pub fn iter(&self) -> impl Iterator<Item = (Mana, Mana)> + '_ {
        self.kinds().flat_map(|(pair, n)| std::iter::repeat_n(pair, n as usize))
    }

    /// The `i`th symbol, in its order (`iter`).
    pub fn get(&self, mut i: u32) -> Option<(Mana, Mana)> {
        for (pair, n) in self.kinds() {
            if i < n {
                return Some(pair);
            }
            i -= n;
        }
        None
    }

    /// Where the kind paid with either of `a` and `b` is in `order`, if it has one.
    fn place(&self, (a, b): (Mana, Mana)) -> Option<usize> {
        let kind = hybrid_index(a, b)?;
        (0..self.kinds as usize).find(|&i| usize::from(self.order[i]) == kind)
    }

    /// How many symbols paid with either of `a` and `b` it has.
    pub fn count(&self, pair: (Mana, Mana)) -> u32 {
        self.place(pair).map_or(0, |i| self.counts[i])
    }

    /// One symbol paid with either of `a` and `b` taken away; whether it had one.
    pub fn remove(&mut self, pair: (Mana, Mana)) -> bool {
        self.remove_n(pair, 1) == 1
    }

    /// Up to `n` symbols paid with either of `a` and `b` taken away: how many were. A kind with none left loses its place,
    /// the kinds after it keeping their order.
    pub fn remove_n(&mut self, pair: (Mana, Mana), n: u32) -> u32 {
        let Some(i) = self.place(pair) else { return 0 };
        let taken = n.min(self.counts[i]);
        self.counts[i] -= taken;
        if self.counts[i] == 0 {
            let k = usize::from(self.kinds);
            self.order.copy_within(i + 1..k, i);
            self.counts.copy_within(i + 1..k, i);
            self.order[k - 1] = 0;
            self.counts[k - 1] = 0;
            self.kinds -= 1;
        }
        taken
    }

    /// The first kind, in its order, `f` holds for, as the two types that pay it.
    pub fn find(&self, f: impl Fn((Mana, Mana)) -> bool) -> Option<(Mana, Mana)> {
        self.kinds().map(|(pair, _)| pair).find(|&pair| f(pair))
    }

    /// The types some symbol of it is paid with, a bit for each `Mana`.
    pub fn types(&self) -> u8 {
        self.kinds().fold(0u8, |t, ((a, b), _)| t | 1 << a as usize | 1 << b as usize)
    }
}

impl Default for Hybrids {
    fn default() -> Hybrids {
        Hybrids::NONE
    }
}

/// As a cost's six hybrid slots were written - `[Some((G, W)), Some((G, U)), None, None, None, None]` - where it has six
/// symbols or fewer, so every cost's words (a label's name the AI reads, a log) read as they always have; past six, every
/// symbol in its order.
impl fmt::Debug for Hybrids {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut slots: Vec<Option<(Mana, Mana)>> = self.iter().map(Some).collect();
        if slots.len() < 6 {
            slots.resize(6, None);
        }
        slots.fmt(f)
    }
}

/// What a payment may spend on a cost's symbols (CR 609.4b): only the mana each asks for, mana as though it were of any
/// color (Mycosynth Lattice: a colored or hybrid symbol; {C} is no color), or mana of any type (Cruelclaw's Heist,
/// Vizier of the Menagerie: {C} too). Ordered by what each lets be spent, so the widest of several rules wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AnyMana {
    No,
    Color,
    Type,
}

impl AnyMana {
    /// What a permission's terms let be spent (`PlayGrant`, `CastTerms`): any type, the wider, where it says both.
    pub fn of(any_type: bool, any_color: bool) -> AnyMana {
        match (any_type, any_color) {
            (true, _) => AnyMana::Type,
            (false, true) => AnyMana::Color,
            (false, false) => AnyMana::No,
        }
    }

    /// The mana a payer is asked for: `owed` with every symbol any mana may pay as generic. The cost itself is not changed
    /// (CR 609.4b): this is the payment's view of it.
    pub fn view(self, owed: &ManaCost) -> ManaCost {
        match self {
            AnyMana::No => *owed,
            AnyMana::Color => owed.paid_with_any_color(),
            AnyMana::Type => owed.paid_with_any_type(),
        }
    }
}

/// A mana cost (CR 202): generic, and a count of each colored symbol; hybrid, monocolored hybrid, Phyrexian, hybrid
/// Phyrexian and {X} symbols, and snow-source requirements ({S}, CR 107.4h), which are not mana types.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct ManaCost {
    pub generic: u32,
    /// {S} symbols: each requires one mana of any type produced by a snow source (CR 107.4h).
    pub snow: u32,
    /// W U B R G C, as `Mana` orders them.
    pub symbols: [u32; 6],
    /// Hybrid symbols (CR 107.4e): each paid with either of two types of mana. Two colors ({W/U}), or a color and
    /// colorless ({C/W}, a monocolored hybrid symbol whose other half is {C}). Counted by kind, any number of them.
    pub hybrid: Hybrids,
    /// Monocolored hybrid symbols with a generic half (CR 107.4e), {2/W} of each color, W U B R G: each paid with one mana
    /// of that color or two generic mana, chosen as the cost is announced (CR 601.2b, 118.13a); each counts 2 toward the
    /// mana value (CR 202.3f) and is its color (CR 202.2d).
    pub twobrid: [u32; 5],
    /// Phyrexian symbols (CR 107.4f) of each color, W U B R G: each paid with that color or 2 life.
    pub phyrexian: [u32; 5],
    /// How many {X} symbols it has (CR 107.3): {X}{X} is 2.
    pub x: u8,
    /// What mana may be spent on its X (`XMana`); `XMana::ANY` for most costs, where `not_x` means nothing and is 0.
    pub x_mana: XMana,
    /// Where `x_mana` restricts X: how much of `generic` is not X's, which any mana pays; the rest of `generic` is X's
    /// (`x_part`). X is added with `plus_x`, other generic mana with `add_generic` (a cost increase, CR 601.2f, is not X:
    /// Atalya's ruling). A reduction of generic mana (CR 118.7a) takes X's first, and so does what pays generic mana
    /// instead of mana (convoke, delve, improvise): each could pay either, and X's is the part fewer kinds of mana may pay,
    /// so that is never worse for the payer (Drain Life's ruling: "Cost reducers can be used to reduce the X part").
    pub not_x: u32,
    /// Hybrid Phyrexian symbols (CR 107.4f) of each pair of colors, by their place in `HYBRID_PHYREXIAN`: each paid with
    /// one mana of either color or 2 life, which is announced as the cost is (CR 601.2b, `announce_life`); one announced
    /// as mana becomes that two-color hybrid symbol (`hybrid`). Each counts 1 toward the mana value (CR 202.3g) and is
    /// both its colors (CR 107.4f, 202.2d). A byte each: a cost is copied on every judgement of a payment, and only a mana
    /// cost printed with one has them - one symbol on each such card, and nothing adds more (KI-181).
    pub hybrid_phyrexian: [u8; 10],
    /// Its {X} is one the text defines (CR 107.3c: "{X}, where X is ..."), not one announced: X is in `generic` already, and
    /// no one announces or chooses it (`defined_x`). Its `x` symbols are kept, so it is still a cost that contains {X} at any
    /// X, 0 included (CR 106.6; Rosheen Meanderer's ruling). It is paid as what it comes to (`comes_to`).
    pub x_defined: bool,
}

/// As the derived form would write it, with `hybrid_phyrexian` only where the cost has such a symbol and `x_defined` only
/// where its X is defined: a cost without them reads as it always has, wherever its words are kept (a label's name, a log).
impl fmt::Debug for ManaCost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut s = f.debug_struct("ManaCost");
        s.field("generic", &self.generic)
            .field("snow", &self.snow)
            .field("symbols", &self.symbols)
            .field("hybrid", &self.hybrid)
            .field("twobrid", &self.twobrid)
            .field("phyrexian", &self.phyrexian)
            .field("x", &self.x)
            .field("x_mana", &self.x_mana)
            .field("not_x", &self.not_x);
        if self.hybrid_phyrexian != [0; 10] {
            s.field("hybrid_phyrexian", &self.hybrid_phyrexian);
        }
        if self.x_defined {
            s.field("x_defined", &self.x_defined);
        }
        s.finish()
    }
}

/// As the derived form would hash it, with `x_defined` only where it is set: a cost whose X is not defined hashes as it
/// always has.
impl std::hash::Hash for ManaCost {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        let ManaCost { generic, snow, symbols, hybrid, twobrid, phyrexian, x, x_mana, not_x, hybrid_phyrexian, x_defined } = self;
        generic.hash(state);
        snow.hash(state);
        symbols.hash(state);
        hybrid.hash(state);
        twobrid.hash(state);
        phyrexian.hash(state);
        x.hash(state);
        x_mana.hash(state);
        not_x.hash(state);
        hybrid_phyrexian.hash(state);
        if *x_defined {
            x_defined.hash(state);
        }
    }
}

impl ManaCost {
    pub const ZERO: ManaCost =
        ManaCost { generic: 0, snow: 0, symbols: [0; 6], hybrid: Hybrids::NONE, twobrid: [0; 5], phyrexian: [0; 5], x: 0, x_mana: XMana::ANY, not_x: 0, hybrid_phyrexian: [0; 10], x_defined: false };

    /// How many Phyrexian symbols it has (CR 107.4f, 107.4g: any of the fifteen), each paid with mana or 2 life: of one
    /// color and hybrid ones alike.
    pub fn phyrexian_symbols(&self) -> u32 {
        self.phyrexian.iter().sum::<u32>() + self.hybrid_phyrexian.iter().map(|&n| u32::from(n)).sum::<u32>()
    }

    /// Whether it has a Phyrexian symbol of any kind still to be announced (CR 107.4f, 601.2b).
    pub fn has_phyrexian(&self) -> bool {
        self.phyrexian != [0; 5] || self.hybrid_phyrexian != [0; 10]
    }

    /// The two-color hybrid symbol a hybrid Phyrexian symbol is paid as once it is announced as mana (CR 107.4f, 601.2b):
    /// one mana of either of its colors, the place `i` in `HYBRID_PHYREXIAN`.
    pub fn hybrid_phyrexian_pair(i: usize) -> (Mana, Mana) {
        let (a, b) = HYBRID_PHYREXIAN[i];
        (a.mana(), b.mana())
    }

    /// One hybrid symbol paid with either of the two types added, after those it has (CR 107.4e): a symbol of a cost being
    /// read, or a hybrid Phyrexian symbol announced as mana. "Either" of one type twice is that type's symbol.
    pub const fn add_hybrid(&mut self, pair: (Mana, Mana)) {
        if !self.hybrid.add(pair, 1) {
            self.symbols[pair.0 as usize] += 1;
        }
    }

    /// The cost with its hybrid Phyrexian symbols paid with mana (CR 107.4f): each the two-color hybrid symbol of its
    /// colors.
    pub fn hybrid_phyrexian_as_mana(&mut self) {
        for (i, n) in std::mem::take(&mut self.hybrid_phyrexian).into_iter().enumerate() {
            self.hybrid.add(ManaCost::hybrid_phyrexian_pair(i), u32::from(n));
        }
    }

    /// The cost with `x_mana` restricting what pays its X, once announced (`plus_x`): what generic mana it has now is not X's.
    pub fn with_x_mana(mut self, x_mana: XMana) -> ManaCost {
        if !x_mana.is_any() && self.x_mana.is_any() {
            self.not_x = self.generic;
            self.x_mana = x_mana;
        }
        self
    }

    /// The generic mana only `x_mana` may pay: X's (CR 107.3).
    pub fn x_part(&self) -> u32 {
        if self.x_mana.is_any() { 0 } else { self.generic - self.not_x.min(self.generic) }
    }

    /// `amount` generic mana of X added (CR 107.3a: each {X} announced is that much generic mana), restricted to what
    /// `x_mana` allows.
    pub fn plus_x(self, amount: u32, x_mana: XMana) -> ManaCost {
        let mut out = if amount > 0 { self.with_x_mana(x_mana) } else { self };
        out.generic += amount;
        out
    }

    /// "{X}, where X is `n`" (CR 107.3c): an {X} the text defines, so no one announces or chooses it (`x_defined`) - one {X}
    /// symbol, its X already `n` generic mana, as `plus_x` adds an announced one. A cost that contains {X} at any `n`, 0
    /// included (Rosheen Meanderer's ruling), paid as the `n` generic mana it comes to (`comes_to`). The one shape of a
    /// defined {X} wherever it is paid: as a spell or ability resolves ("unless its controller pays {X}, where X is ...":
    /// Power Sink, Esper Sentinel), to attack (Sphere of Safety), and rather than a mana cost (`PlayGrant::instead_for`,
    /// Hama, the Bloodbender).
    pub const fn defined_x(n: u32) -> ManaCost {
        ManaCost { generic: n, x: 1, x_defined: true, ..ManaCost::ZERO }
    }

    /// What a cost whose {X} the text defines comes to (`x_defined`): its X is in its generic mana already, so it has no {X}
    /// left to show or pay. Whether it contained {X} is for the payment to keep beside it (`Paying`, `ManaPayment::contains_x`).
    /// A cost whose X is not defined is itself.
    pub const fn comes_to(self) -> ManaCost {
        if self.x_defined { ManaCost { x: 0, x_defined: false, ..self } } else { self }
    }

    /// `n` generic mana added that is not X's (a cost increase, CR 601.2f; another cost's generic mana).
    pub fn add_generic(&mut self, n: u32) {
        self.generic += n;
        if !self.x_mana.is_any() {
            self.not_x += n;
        }
    }

    /// The generic mana any mana may pay: all of it but X's.
    pub fn plain_generic(&self) -> u32 {
        self.generic - self.x_part()
    }

    /// One unit of `mana` spent on the generic mana (CR 601.2h): on X's where it may pay that and some is owed - the part
    /// fewer kinds of mana may pay, so never worse for the payer - and otherwise on the rest. Whether it paid any.
    pub fn spend_generic(&mut self, mana: Mana) -> bool {
        if self.x_part() > 0 && self.x_mana.may_pay(mana) {
            self.generic -= 1;
            self.x_mana = self.x_mana.spent(mana);
            true
        } else if self.plain_generic() > 0 {
            self.generic -= 1;
            if !self.x_mana.is_any() {
                self.not_x = self.not_x.min(self.generic + 1) - 1;
            }
            true
        } else {
            false
        }
    }

    /// Up to `n` of the generic mana that is not X's paid (what any mana pays).
    pub fn spend_plain(&mut self, n: u32) {
        let plain = self.plain_generic();
        let pay = n.min(plain);
        self.generic -= pay;
        if !self.x_mana.is_any() {
            self.not_x = plain - pay;
        }
    }

    /// One unit of mana spent as though it were any type that may pay X's part (CR 609.4b): `mana`'s own where it may, else
    /// the first that may. Whether X's part had any left to pay.
    pub fn spend_x_as_any(&mut self, mana: Mana) -> bool {
        if self.x_part() == 0 || self.x_mana.types == 0 {
            return false;
        }
        let as_type = if self.x_mana.may_pay(mana) { mana } else { Mana::ALL[self.x_mana.types.trailing_zeros() as usize] };
        self.spend_generic(as_type)
    }

    /// The shapes its X's part could be paid in (CR 601.2h), each the cost with that part made symbols of the types that pay
    /// it: one of each of a set of colors where it takes one of each (Emblazoned Golem: every set of as many colors as
    /// X's part), or each split of it among the types it allows (one type: that many symbols of it). The cost itself where
    /// it has no such part; none where it can't be paid at all (more of one each than there are types).
    pub fn x_shapes(&self) -> Vec<ManaCost> {
        let part = self.x_part();
        if part == 0 {
            return vec![*self];
        }
        let mut base = *self;
        base.generic -= part;
        base.x_mana = XMana::ANY;
        base.not_x = 0;
        let types: Vec<usize> = (0..6).filter(|&m| self.x_mana.types & (1 << m) != 0).collect();
        let mut out = Vec::new();
        if self.x_mana.one_each {
            if part as usize > types.len() {
                return out;
            }
            for mask in 0u32..1 << types.len() {
                if mask.count_ones() == part {
                    let mut shape = base;
                    for (i, &m) in types.iter().enumerate() {
                        if mask & (1 << i) != 0 {
                            shape.symbols[m] += 1;
                        }
                    }
                    out.push(shape);
                }
            }
            return out;
        }
        // Each split of `part` among `types`: how many of each.
        fn split(base: ManaCost, types: &[usize], left: u32, out: &mut Vec<ManaCost>) {
            let Some((&m, rest)) = types.split_first() else { return };
            if rest.is_empty() {
                let mut shape = base;
                shape.symbols[m] += left;
                out.push(shape);
                return;
            }
            for here in 0..=left {
                let mut shape = base;
                shape.symbols[m] += here;
                split(shape, rest, left - here, out);
            }
        }
        split(base, &types, part, &mut out);
        out
    }

    /// Its mana symbols of `color` (CR 107.4, 202.2): hybrid ({U/R}, {2/U}, {C/U}) and Phyrexian symbols of the color each
    /// count once, numeric and other colors' symbols not.
    pub fn symbols_of(&self, color: Color) -> u32 {
        self.symbols_among(ColorSet::of(color))
    }

    /// Its mana symbols that are any of `colors` (CR 107.4, 202.2), what "devotion to [color 1] and [color 2]" counts (CR
    /// 700.5: symbols that are "[color 1], [color 2], or both colors"): a hybrid symbol of two of them ({W/B}, {W/B/P})
    /// once, numeric symbols and other colors' not.
    pub fn symbols_among(&self, colors: ColorSet) -> u32 {
        let among = |mana: Mana| colors.iter().any(|c| c.mana() == mana);
        colors.iter().map(|c| c.mana() as usize).map(|i| self.symbols[i] + self.phyrexian[i] + self.twobrid[i]).sum::<u32>()
            + self.hybrid.kinds().filter(|&((a, b), _)| among(a) || among(b)).map(|(_, n)| n).sum::<u32>()
            + HYBRID_PHYREXIAN.iter().zip(self.hybrid_phyrexian).filter(|((a, b), _)| colors.has(*a) || colors.has(*b)).map(|(_, n)| u32::from(n)).sum::<u32>()
    }

    /// Each Phyrexian symbol counts 1, a hybrid Phyrexian one too (CR 202.3g).
    pub fn mana_value(&self) -> u32 {
        self.generic
            + self.snow
            + self.symbols.iter().sum::<u32>()
            + self.hybrid.len()
            + 2 * self.twobrid.iter().sum::<u32>()
            + self.phyrexian.iter().sum::<u32>()
            + self.hybrid_phyrexian.iter().map(|&n| u32::from(n)).sum::<u32>()
    }

    pub fn is_zero(&self) -> bool {
        self.mana_value() == 0
    }

    /// How many {2/W}-style symbols the cost has.
    pub fn twobrids(&self) -> u32 {
        self.twobrid.iter().sum()
    }

    /// The nonhybrid equivalent of its monocolored hybrid symbols (CR 601.2b): the symbols `generic` lists (by their order
    /// in `twobrid`, W first) paid with {2}, the others with their color.
    pub fn with_twobrids_paid(&self, generic: &[bool]) -> ManaCost {
        let mut out = *self;
        let mut at = 0;
        for (i, &n) in self.twobrid.iter().enumerate() {
            for _ in 0..n {
                if generic.get(at).copied().unwrap_or(false) {
                    out.add_generic(2);
                } else {
                    out.symbols[Color::ALL[i].mana() as usize] += 1;
                }
                at += 1;
            }
        }
        out.twobrid = [0; 5];
        out
    }

    /// The cost as a player who "may spend mana as though it were mana of any color" pays it (CR 609.4b): each colored
    /// symbol and each hybrid symbol may be paid with any mana, colorless included (Mycosynth Lattice's ruling), so it is
    /// paid as generic, a {2/W} as one mana; a {C} symbol still takes colorless mana, which no color stands for, and a
    /// Phyrexian symbol keeps its 2-life choice (announced before the mana is paid, which turns it into its color's
    /// symbol, and that then any mana pays). The cost itself, and its mana value, are not changed (CR 609.4b): this is the
    /// payment's view of it only.
    pub fn paid_with_any_color(&self) -> ManaCost {
        let mut paid = *self;
        let mut generic = self.generic;
        for i in 0..5 {
            generic += self.symbols[i];
            paid.symbols[i] = 0;
        }
        // A hybrid symbol has a colored half, which any mana may now pay.
        generic += paid.hybrid.len() + self.twobrids();
        paid.hybrid = Hybrids::NONE;
        paid.twobrid = [0; 5];
        paid.generic = generic;
        // Mana spent on X as though it were black is black mana spent on X (Celestial Dawn's ruling: white mana spent as
        // though it were another color pays what only that color may).
        if self.x_mana.types & 0b1_1111 != 0 {
            paid.lift_x(self);
        } else {
            paid.not_x = self.not_x + (generic - self.generic);
        }
        paid
    }

    /// The payment's view of X's part where any mana may stand for the types that may pay it (CR 609.4b): no restriction,
    /// unless it takes one of each and is more than there are types, which no mana can pay.
    fn lift_x(&mut self, of: &ManaCost) {
        if of.x_mana.is_any() || of.x_mana.one_each && of.x_part() > of.x_mana.most() {
            self.not_x = if of.x_mana.is_any() { 0 } else { of.not_x + (self.generic - of.generic) };
            return;
        }
        self.x_mana = XMana::ANY;
        self.not_x = 0;
    }

    /// The cost as it is paid when "mana of any type can be spent" for it (CR 609.4b: Cruelclaw's Heist, Null Summoner):
    /// every symbol a type of mana is asked for by - colored, {C} (colorless is a type, CR 106.1b) and either half of a
    /// hybrid one - is paid by one mana of any type, so it is paid as generic, a {2/W} as one mana (its colored half). The
    /// rest of its structure stays: the generic mana, the {X} symbols and a Phyrexian symbol's choice of 2 life, which is
    /// announced before the mana is paid (CR 601.2b) and turns the symbol into its color's, which any mana then pays. The
    /// cost itself, and its mana value, are not changed: this is the payment's view of it only, so what pays only generic
    /// mana (delve, improvise) is still held to the cost's own generic part.
    pub fn paid_with_any_type(&self) -> ManaCost {
        let mut paid = *self;
        let symbols: u32 = self.symbols.iter().sum();
        let hybrid = self.hybrid.len() + self.twobrids();
        paid.symbols = [0; 6];
        paid.hybrid = Hybrids::NONE;
        paid.twobrid = [0; 5];
        paid.generic = self.generic + symbols + hybrid;
        paid.lift_x(self);
        paid
    }

    /// The cost as it is paid when mana as though it were of any color (`any_type` false) or of any type may pay the symbols of
    /// `part` that it has, and only those (CR 609.4b: "to pay that spell's mana cost", `part` the mana cost's share of a total
    /// that has additional costs and cost increases beside it, which are still paid normally, CR 601.2f). Each of `part`'s
    /// symbols the cost still has that such mana pays - colored and hybrid ones, and {C} ones of any type - is paid as generic,
    /// a {2/W} as one mana, as `paid_with_any_color` and `paid_with_any_type` pay them all; the rest keeps its symbols. An X
    /// `part` has (its {X}) is its own, so what restricts X's mana is lifted as those lift it. The cost itself is not changed:
    /// this is the payment's view of it.
    pub fn paid_with_any_on(&self, part: &ManaCost, any_type: bool) -> ManaCost {
        let mut paid = *self;
        let mut moved = 0;
        for m in (0..6).filter(|&m| any_type || m != Mana::C as usize) {
            let n = part.symbols[m].min(self.symbols[m]);
            paid.symbols[m] -= n;
            moved += n;
        }
        for (pair, n) in part.hybrid.kinds() {
            moved += paid.hybrid.remove_n(pair, n);
        }
        for c in 0..5 {
            let n = part.twobrid[c].min(self.twobrid[c]);
            paid.twobrid[c] -= n;
            moved += n;
        }
        paid.generic = self.generic + moved;
        if part.x > 0 && (any_type || self.x_mana.types & 0b1_1111 != 0) {
            paid.lift_x(self);
        } else if !self.x_mana.is_any() {
            paid.not_x = self.not_x + moved;
        }
        paid
    }

    /// `plain_generic`, for a constant.
    const fn plain(&self) -> u32 {
        if !self.x_mana.is_any() && self.not_x < self.generic { self.not_x } else { self.generic }
    }

    /// The two costs added, every symbol of each (CR 601.2f: the total cost is the mana cost or alternative cost plus all
    /// additional costs and cost increases; CR 709.4b: a split card's mana cost is its halves' combined, a Room's that of
    /// its unlocked doors, CR 709.5). The one addition of costs - a kicker's, a splice's, an additional cost's, a mode's, an
    /// increase - so every field is named here: a field added later is added too, or this does not compile. Exact at every
    /// count a game reaches: 32-bit counts, plain arithmetic; the bytes (X symbols, hybrid Phyrexian ones) only printed mana
    /// costs and the {X} of a cost add to (KI-181).
    pub const fn plus(&self, other: &ManaCost) -> ManaCost {
        let ManaCost { generic, snow, symbols, hybrid, twobrid, phyrexian, x, x_mana, not_x: _, hybrid_phyrexian, x_defined } = *other;
        // An {X} the text defines is added only to others it defines (costs to attack, each with its own X): one beside an X
        // still to be announced would leave the sum's X neither.
        debug_assert!(self.x == 0 || x == 0 || self.x_defined == x_defined, "a defined X added to one announced");
        let mut sum = *self;
        sum.x_defined = self.x_defined || x_defined;
        sum.generic += generic;
        // X's part stays X's, whichever side has it; the rest of the generic mana is not X's.
        if !x_mana.is_any() && self.x_mana.is_any() {
            sum.x_mana = x_mana;
            sum.not_x = self.generic + other.plain();
        } else if !self.x_mana.is_any() {
            sum.not_x = self.plain() + other.plain();
        }
        sum.snow += snow;
        sum.x += x;
        let mut i = 0;
        while i < 6 {
            sum.symbols[i] += symbols[i];
            i += 1;
        }
        let mut i = 0;
        while i < 5 {
            sum.twobrid[i] += twobrid[i];
            sum.phyrexian[i] += phyrexian[i];
            i += 1;
        }
        let mut i = 0;
        while i < 10 {
            sum.hybrid_phyrexian[i] += hybrid_phyrexian[i];
            i += 1;
        }
        sum.hybrid = sum.hybrid.plus(&hybrid);
        sum
    }

    /// The cost paid `n` times over, each symbol `n` times (CR 603.12a: "you may pay {G} up to three times" is {G}{G} paid
    /// twice; a multikicker kicked `n` times, CR 702.33c; escalate's, replicate's). The one multiplication of a cost, every
    /// field named as in `plus`. `None` where a count kept in a byte would pass it - {X} symbols, or hybrid Phyrexian ones
    /// of one pair - which no printed cost paid over comes to (KI-181): never a smaller cost than `n` payments.
    pub fn times(&self, n: u32) -> Option<ManaCost> {
        let ManaCost { generic, snow, symbols, hybrid, twobrid, phyrexian, x, x_mana, not_x, hybrid_phyrexian, x_defined } = *self;
        let mut out = ManaCost {
            generic: generic * n,
            snow: snow * n,
            symbols: symbols.map(|s| s * n),
            hybrid: hybrid.times(n),
            twobrid: twobrid.map(|s| s * n),
            phyrexian: phyrexian.map(|s| s * n),
            x: u8::try_from(u32::from(x) * n).ok()?,
            x_mana,
            not_x: not_x * n,
            hybrid_phyrexian: [0; 10],
            x_defined,
        };
        for (out, &k) in out.hybrid_phyrexian.iter_mut().zip(&hybrid_phyrexian) {
            *out = u8::try_from(u32::from(k) * n).ok()?;
        }
        Some(out)
    }

    pub fn colors(&self) -> ColorSet {
        let mut set = ColorSet::NONE;
        for color in Color::ALL {
            if self.symbols[color.mana() as usize] > 0 {
                set = set.with(color);
            }
        }
        for ((a, b), _) in self.hybrid.kinds() {
            for m in [a, b] {
                if let Some(c) = m.color() {
                    set = set.with(c);
                }
            }
        }
        for i in 0..5 {
            if self.phyrexian[i] > 0 || self.twobrid[i] > 0 {
                set = set.with(Color::ALL[i]);
            }
        }
        // A hybrid Phyrexian symbol is both of its colors (CR 107.4f, 202.2d).
        for (&(a, b), &n) in HYBRID_PHYREXIAN.iter().zip(&self.hybrid_phyrexian) {
            if n > 0 {
                set = set.with(a).with(b);
            }
        }
        set
    }
}

impl fmt::Display for ManaCost {
    /// As the C# engine writes a cost: `{2}{R}`, and `{0}` for nothing.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // An {X} the text defines is written as the mana it comes to: there is no X for the reader to choose.
        if self.x_defined {
            return fmt::Display::fmt(&self.comes_to(), f);
        }
        for _ in 0..self.x {
            f.write_str("{X}")?;
        }
        if self.generic > 0 || self.mana_value() == 0 && self.x == 0 {
            write!(f, "{{{}}}", self.generic)?;
        }
        for (a, b) in self.hybrid.iter() {
            write!(f, "{{{}/{}}}", a.symbol(), b.symbol())?;
        }
        for (i, &n) in self.twobrid.iter().enumerate() {
            for _ in 0..n {
                write!(f, "{{2/{}}}", Color::ALL[i].symbol())?;
            }
        }
        for (i, &n) in self.phyrexian.iter().enumerate() {
            for _ in 0..n {
                write!(f, "{{{}/P}}", Color::ALL[i].symbol())?;
            }
        }
        for (&(a, b), &n) in HYBRID_PHYREXIAN.iter().zip(&self.hybrid_phyrexian) {
            for _ in 0..n {
                write!(f, "{{{}/{}/P}}", a.symbol(), b.symbol())?;
            }
        }
        for _ in 0..self.snow { f.write_str("{S}")?; }
        for mana in Mana::ALL {
            for _ in 0..self.symbols[mana as usize] {
                write!(f, "{{{}}}", mana.symbol())?;
            }
        }
        Ok(())
    }
}

/// Card types (CR 300), as a bitset.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TypeSet(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum CardType {
    Artifact = 0,
    Creature = 1,
    Enchantment = 2,
    Instant = 3,
    Land = 4,
    Planeswalker = 5,
    Sorcery = 6,
    Battle = 7,
    Kindred = 8,
    /// Seen only on a dungeon card (CR 309.1), which is never a permanent, a spell or in a deck (CR 309.2-309.2c): the source of
    /// its room abilities (CR 309.4c).
    Dungeon = 9,
}

impl CardType {
    /// The card types objects of a game here have.
    pub const ALL: [CardType; 10] = [
        CardType::Kindred,
        CardType::Artifact,
        CardType::Battle,
        CardType::Creature,
        CardType::Dungeon,
        CardType::Enchantment,
        CardType::Instant,
        CardType::Land,
        CardType::Planeswalker,
        CardType::Sorcery,
    ];

    /// The word of every card type there is (CR 205.2a), as "choose a card type" offers them: first those a card of a
    /// deck may have, then those only nontraditional cards have (CR 108.2a) and conspiracies, which may be chosen all the same
    /// (Serra's Emissary's ruling: "You may choose any card type"). Of these a dungeon alone is ever an object here (`ALL`): the
    /// other five are cards of drafts and variants this engine does not play. A card that prints the choice has them as its
    /// `labels` (`cantrip_mechanics::choose::option_as_enters`).
    pub const WORDS: &'static [&'static str] = &[
        "Artifact",
        "Battle",
        "Creature",
        "Enchantment",
        "Instant",
        "Kindred",
        "Land",
        "Planeswalker",
        "Sorcery",
        "Conspiracy",
        "Dungeon",
        "Phenomenon",
        "Plane",
        "Scheme",
        "Vanguard",
    ];

    /// The card type `word` names (`name`): none for a word that is no card type, and for a card type no object here has.
    pub fn named(word: &str) -> Option<CardType> {
        CardType::ALL.into_iter().find(|t| t.name() == word)
    }

    pub fn name(self) -> &'static str {
        match self {
            CardType::Artifact => "Artifact",
            CardType::Creature => "Creature",
            CardType::Enchantment => "Enchantment",
            CardType::Instant => "Instant",
            CardType::Land => "Land",
            CardType::Planeswalker => "Planeswalker",
            CardType::Sorcery => "Sorcery",
            CardType::Battle => "Battle",
            CardType::Kindred => "Kindred",
            CardType::Dungeon => "Dungeon",
        }
    }
}

impl TypeSet {
    pub const NONE: TypeSet = TypeSet(0);

    pub const fn of(types: &[CardType]) -> TypeSet {
        let mut bits = 0u16;
        let mut i = 0;
        while i < types.len() {
            bits |= 1 << types[i] as u8;
            i += 1;
        }
        TypeSet(bits)
    }

    pub fn has(self, t: CardType) -> bool {
        self.0 & (1 << t as u8) != 0
    }

    pub fn with(self, t: CardType) -> TypeSet {
        TypeSet(self.0 | (1 << t as u8))
    }

    pub fn iter(self) -> impl Iterator<Item = CardType> {
        CardType::ALL.into_iter().filter(move |t| self.has(*t))
    }
}

impl fmt::Debug for TypeSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

/// Which Auras an instance of protection doesn't remove (CR 702.16n): "This effect doesn't remove this Aura" (Black Ward,
/// Cho-Manno's Blessing, Tattoo Ward: the Aura whose effect it is) or "This effect doesn't remove Auras" (Spectra Ward).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Spares {
    /// This Aura, the source of the effect.
    Aura(ObjectId),
    /// Every Aura.
    Auras,
}

/// Protection from colors and card types whose instances don't remove some Auras (CR 702.16n): it does everything protection
/// does (CR 702.16b-e, `Chars::protected_from`), but an Aura it spares is not put into its owner's graveyard by it as a
/// state-based action (CR 704.5m); another instance of protection from the same quality, one that doesn't spare that Aura,
/// still removes it. It does not let an Aura be attached that the protection forbids (CR 702.16c; Spectra Ward's ruling: the
/// creature can't be the target of further Aura spells), nor spare Equipment (CR 702.16d), which is no Aura.
///
/// Per quality - the five colors (`Color` as the index), then the card types (5 + `CardType` as the index) - every instance
/// adds only bits, so what one adds never depends on what is there (the contract of a static ability's apply): `ids` ORs the
/// ids of the Auras whose instances spare only themselves, `not_ids` ORs their complements. One such Aura alone leaves
/// `ids == !not_ids`, its id; two different ones leave them apart, and each removes the other. A quality given with no Aura of
/// its own is spared to every Aura (Spectra Ward's) unless one such instance also gives it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct SparedProtection {
    colors: ColorSet,
    types: TypeSet,
    ids: [u32; Self::QUALITIES],
    not_ids: [u32; Self::QUALITIES],
}

impl SparedProtection {
    const QUALITIES: usize = 5 + CardType::ALL.len();
    pub const NONE: SparedProtection =
        SparedProtection { colors: ColorSet::NONE, types: TypeSet::NONE, ids: [0; Self::QUALITIES], not_ids: [0; Self::QUALITIES] };

    /// Protection from these colors and card types that doesn't remove `spares` (CR 702.16n).
    pub fn add(&mut self, colors: ColorSet, types: TypeSet, spares: Spares) {
        self.colors = ColorSet(self.colors.0 | colors.0);
        self.types = TypeSet(self.types.0 | types.0);
        if let Spares::Aura(aura) = spares {
            let at = colors.iter().map(|c| c as usize).chain(types.iter().map(|t| 5 + t as usize));
            for i in at {
                self.ids[i] |= aura.0;
                self.not_ids[i] |= !aura.0;
            }
        }
    }

    /// Every color it is protection from.
    pub fn colors(&self) -> ColorSet {
        self.colors
    }

    /// Every card type it is protection from.
    pub fn types(&self) -> TypeSet {
        self.types
    }

    pub fn is_empty(&self) -> bool {
        self.colors.is_empty() && self.types == TypeSet::NONE
    }

    /// The colors and card types from which an instance that doesn't spare `aura` gives protection: one of an Aura of its
    /// own that is another Aura, or two such Auras' (CR 702.16n).
    pub fn removing(&self, aura: ObjectId) -> (ColorSet, TypeSet) {
        let removes = |i: usize| (self.ids[i] | self.not_ids[i]) != 0 && !(self.ids[i] == aura.0 && self.not_ids[i] == !aura.0);
        let colors = self.colors.iter().filter(|&c| removes(c as usize)).fold(ColorSet::NONE, ColorSet::with);
        let types = self.types.iter().filter(|&t| removes(5 + t as usize)).fold(TypeSet::NONE, TypeSet::with);
        (colors, types)
    }

    /// Its bits, for a check that compares characteristics field by field.
    pub fn bits(&self) -> Vec<u64> {
        let mut bits = vec![u64::from(self.colors.0) | u64::from(self.types.0) << 8];
        bits.extend(self.ids.iter().zip(self.not_ids).map(|(&id, not)| u64::from(id) | u64::from(not) << 32));
        bits
    }
}

/// The qualities of "hexproof from [quality]" abilities (CR 702.11d): a permanent with one can't be the target of
/// [quality] spells its controller's opponents control, nor of abilities they control from [quality] sources. A bit
/// for each quality: the five colors (`ColorSet`'s bits), monocolored and multicolored (CR 105.2a-b), and card types
/// (`TypeSet`'s bits, from bit 8: "hexproof from artifacts", "from instants"). "Hexproof from [A] and from [B]" is two
/// of them (CR 702.11f), "hexproof from each color" one for each color (CR 702.11g), and the same one twice is
/// redundant (CR 702.11h).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct HexproofFrom(pub u32);

impl HexproofFrom {
    pub const NONE: HexproofFrom = HexproofFrom(0);
    /// "Hexproof from monocolored": sources that are exactly one color (CR 105.2a).
    pub const MONOCOLORED: HexproofFrom = HexproofFrom(1 << 5);
    /// "Hexproof from multicolored": sources that are two or more colors (CR 105.2b).
    pub const MULTICOLORED: HexproofFrom = HexproofFrom(1 << 6);
    /// "Hexproof from each color" (CR 702.11g).
    pub const EACH_COLOR: HexproofFrom = HexproofFrom(0x1f);
    const TYPES_SHIFT: u32 = 8;

    /// "Hexproof from [color]".
    pub const fn color(color: Color) -> HexproofFrom {
        HexproofFrom(1 << color as u8)
    }

    /// "Hexproof from [card type]s": sources of that card type.
    pub const fn card_type(t: CardType) -> HexproofFrom {
        HexproofFrom(1 << (t as u32 + Self::TYPES_SHIFT))
    }

    /// Both sets of qualities (CR 702.11f).
    pub const fn and(self, other: HexproofFrom) -> HexproofFrom {
        HexproofFrom(self.0 | other.0)
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The colors it names.
    pub fn colors(self) -> ColorSet {
        ColorSet((self.0 & 0x1f) as u8)
    }

    /// These qualities with the colors it names replaced by `colors`: a text-changing effect's new color word (CR 612.2).
    pub fn with_colors(self, colors: ColorSet) -> HexproofFrom {
        HexproofFrom((self.0 & !0x1f) | colors.0 as u32)
    }

    /// The card types it names.
    pub fn types(self) -> TypeSet {
        TypeSet((self.0 >> Self::TYPES_SHIFT) as u16)
    }

    pub fn has(self, quality: HexproofFrom) -> bool {
        self.0 & quality.0 == quality.0 && quality.0 != 0
    }

    /// Whether a source with these colors and card types has one of the qualities (CR 702.11d): one of the colors, one
    /// color only (monocolored) or two or more (multicolored), one of the card types. A colorless source is none of them.
    pub fn covers(self, colors: ColorSet, types: TypeSet) -> bool {
        let n = colors.0.count_ones();
        self.colors().intersects(colors)
            || (self.has(HexproofFrom::MONOCOLORED) && n == 1)
            || (self.has(HexproofFrom::MULTICOLORED) && n >= 2)
            || self.types().0 & types.0 != 0
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Supertypes {
    pub basic: bool,
    pub legendary: bool,
    pub snow: bool,
    /// World permanents obey the world state-based action (CR 205.4f, 704.5k).
    pub world: bool,
}

pub use crate::subtypes::{SUBTYPE_WORDS, Subtype};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct SubtypeSet(pub [u64; SUBTYPE_WORDS]);

impl SubtypeSet {
    pub const NONE: SubtypeSet = SubtypeSet([0; SUBTYPE_WORDS]);
    /// Every creature type (CR 205.3m): what Changeling makes an object (CR 702.73a), and what "all creature types"
    /// gives one (Mutavault).
    pub const CREATURE_TYPES: SubtypeSet = SubtypeSet::of(&Subtype::CREATURE_TYPES);
    /// Every land type (CR 205.3i): what an effect that sets a land's subtype replaces (CR 305.7).
    pub const LAND_TYPES: SubtypeSet = SubtypeSet::of(&[
        Subtype::Cave,
        Subtype::Desert,
        Subtype::Forest,
        Subtype::Gate,
        Subtype::Island,
        Subtype::Lair,
        Subtype::Locus,
        Subtype::Mine,
        Subtype::Mountain,
        Subtype::Plains,
        Subtype::Planet,
        Subtype::PowerPlant,
        Subtype::Sphere,
        Subtype::Swamp,
        Subtype::Tower,
        Subtype::Town,
        Subtype::Urzas,
    ]);

    pub const fn of(subtypes: &[Subtype]) -> SubtypeSet {
        let mut bits = [0u64; SUBTYPE_WORDS];
        let mut i = 0;
        while i < subtypes.len() {
            let n = subtypes[i] as usize;
            bits[n / 64] |= 1 << (n % 64);
            i += 1;
        }
        SubtypeSet(bits)
    }

    pub fn has(self, s: Subtype) -> bool {
        let n = s as usize;
        self.0[n / 64] & (1 << (n % 64)) != 0
    }

    pub fn with(self, s: Subtype) -> SubtypeSet {
        let mut bits = self.0;
        let n = s as usize;
        bits[n / 64] |= 1 << (n % 64);
        SubtypeSet(bits)
    }

    pub fn union(self, other: SubtypeSet) -> SubtypeSet {
        let mut bits = self.0;
        for (a, b) in bits.iter_mut().zip(other.0) {
            *a |= b;
        }
        SubtypeSet(bits)
    }

    pub fn is_empty(self) -> bool {
        self.0.iter().all(|&w| w == 0)
    }

    /// Whether the two sets share a subtype.
    pub fn intersects(self, other: SubtypeSet) -> bool {
        self.0.iter().zip(other.0).any(|(a, b)| a & b != 0)
    }

    /// These subtypes but none of `other`'s.
    pub fn minus(self, other: SubtypeSet) -> SubtypeSet {
        let mut bits = self.0;
        for (a, b) in bits.iter_mut().zip(other.0) {
            *a &= !b;
        }
        SubtypeSet(bits)
    }

    pub fn without(self, s: Subtype) -> SubtypeSet {
        let mut bits = self.0;
        let n = s as usize;
        bits[n / 64] &= !(1 << (n % 64));
        SubtypeSet(bits)
    }

    /// The subtypes in the set, in `Subtype` order: only the set bits are visited (`Subtype::ALL` is in that order).
    pub fn iter(self) -> SubtypeIter {
        SubtypeIter { bits: self.0, word: 0 }
    }
}

/// A kind of source a printed card asks of mana whether it came from (CR 106.3, 601.2h), or a cost symbol takes mana of
/// (CR 107.4h). Every kind the cards print has its place here, and a question about another can't be put until it has one:
/// `SourceKinds::of_source` is where what each means is settled.
///
/// Named by its noun alone ("mana from a Treasure", "mana produced by basic lands", "mana from creatures"), it is a
/// permanent: a description with a card type or subtype and without the word "source" means a permanent on the battlefield
/// (CR 109.2; Myr Superion's ruling: mana of a creature card not on the battlefield, Elvish Spirit Guide's, is not mana
/// produced by a creature). With the word "source" it is a source in any zone (CR 109.2c): "a snow source", "an artifact
/// source". "A legendary source" ({L}) is printed by a playtest card alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SourceKind {
    /// A snow source, in any zone: {S} (CR 107.4h), Boreal Outrider.
    Snow = 0,
    /// An artifact source, in any zone: Coin of Mastery.
    ArtifactSource = 1,
    /// An artifact: Shadow the Hedgehog.
    Artifact = 2,
    /// A creature: Inga and Esika, Myr Superion.
    Creature = 3,
    /// A basic land: Imperiosaur.
    BasicLand = 4,
    /// A Treasure: Smaug, Wicked Worm, Kalain, Reclusive Painter.
    Treasure = 5,
    /// A Cave: Bat Colony.
    Cave = 6,
    /// A Desert: Cataclysmic Prospecting.
    Desert = 7,
}

impl SourceKind {
    pub const ALL: [SourceKind; 8] = [
        SourceKind::Snow,
        SourceKind::ArtifactSource,
        SourceKind::Artifact,
        SourceKind::Creature,
        SourceKind::BasicLand,
        SourceKind::Treasure,
        SourceKind::Cave,
        SourceKind::Desert,
    ];

    /// As the cards word it.
    pub fn name(self) -> &'static str {
        match self {
            SourceKind::Snow => "snow",
            SourceKind::ArtifactSource => "artifact source",
            SourceKind::Artifact => "artifact",
            SourceKind::Creature => "creature",
            SourceKind::BasicLand => "basic land",
            SourceKind::Treasure => "Treasure",
            SourceKind::Cave => "Cave",
            SourceKind::Desert => "Desert",
        }
    }
}

/// What the source of some mana was as it produced it (CR 106.3), of every kind a printed card asks of (`SourceKind`), as a
/// set: kept with the mana in its pool (`ManaFrom::kinds`) and with the mana spent (`Event::ManaSpent`), since the source may
/// be something else, or gone, by the time it is asked. A byte: `Event` has no room for more without growing.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct SourceKinds(pub u8);

impl SourceKinds {
    pub const NONE: SourceKinds = SourceKinds(0);
    pub const ALL: SourceKinds = SourceKinds(u8::MAX);

    pub const fn of(kind: SourceKind) -> SourceKinds {
        SourceKinds(1 << kind as u8)
    }

    /// What a source with this type line is, a permanent on the battlefield (or one that last was there, CR 608.2h) or not:
    /// a spell, a card in a hand, an emblem.
    pub fn of_source(supertypes: Supertypes, types: TypeSet, subtypes: SubtypeSet, permanent: bool) -> SourceKinds {
        let mut kinds = SourceKinds::NONE;
        let mut put = |kind: SourceKind, is: bool| {
            if is {
                kinds.0 |= 1 << kind as u8;
            }
        };
        put(SourceKind::Snow, supertypes.snow);
        put(SourceKind::ArtifactSource, types.has(CardType::Artifact));
        if permanent {
            put(SourceKind::Artifact, types.has(CardType::Artifact));
            put(SourceKind::Creature, types.has(CardType::Creature));
            put(SourceKind::BasicLand, supertypes.basic && types.has(CardType::Land));
            put(SourceKind::Treasure, subtypes.has(Subtype::Treasure));
            put(SourceKind::Cave, subtypes.has(Subtype::Cave));
            put(SourceKind::Desert, subtypes.has(Subtype::Desert));
        }
        kinds
    }

    pub const fn has(self, kind: SourceKind) -> bool {
        self.0 & (1 << kind as u8) != 0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn and(self, other: SourceKinds) -> SourceKinds {
        SourceKinds(self.0 | other.0)
    }

    /// These kinds without `kind`.
    pub const fn but(self, kind: SourceKind) -> SourceKinds {
        SourceKinds(self.0 & !(1 << kind as u8))
    }

    /// Those of these kinds that are in `other`.
    pub const fn among(self, other: SourceKinds) -> SourceKinds {
        SourceKinds(self.0 & other.0)
    }

    pub fn iter(self) -> impl Iterator<Item = SourceKind> {
        SourceKind::ALL.into_iter().filter(move |&k| self.has(k))
    }
}

impl std::fmt::Debug for SourceKinds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

/// `SubtypeSet::iter`: the set bits, lowest first, word by word.
pub struct SubtypeIter {
    bits: [u64; SUBTYPE_WORDS],
    word: usize,
}

impl Iterator for SubtypeIter {
    type Item = Subtype;

    fn next(&mut self) -> Option<Subtype> {
        while self.word < SUBTYPE_WORDS {
            let bits = &mut self.bits[self.word];
            if *bits == 0 {
                self.word += 1;
                continue;
            }
            let n = self.word * 64 + bits.trailing_zeros() as usize;
            *bits &= *bits - 1;
            // Every set bit is a subtype's (the set is only built from subtypes), so `get` never misses.
            if let Some(&s) = Subtype::ALL.get(n) {
                return Some(s);
            }
        }
        None
    }
}

/// A word a text-changing effect can replace (CR 612.2): a color word, or a subtype used as a subtype - a basic land
/// type or a creature type. Mana symbols are not words, and a name is never changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Word {
    Color(Color),
    Subtype(Subtype),
}

/// The words a text has that a text-changing effect can replace (CR 612.2): its color words and its subtypes used as
/// subtypes - basic land types, creature types - in its type line and its rules text. What the dependency system judges
/// one text change against another on (CR 613.8a, `Words::ordered`): a change of "Elf" does something to a text only
/// while the text has "Elf".
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct WordSet {
    pub colors: ColorSet,
    pub subtypes: SubtypeSet,
}

impl WordSet {
    pub const NONE: WordSet = WordSet { colors: ColorSet::NONE, subtypes: SubtypeSet::NONE };

    pub fn has(self, word: Word) -> bool {
        match word {
            Word::Color(c) => self.colors.has(c),
            Word::Subtype(s) => self.subtypes.has(s),
        }
    }

    pub fn with(self, word: Word) -> WordSet {
        match word {
            Word::Color(c) => WordSet { colors: self.colors.with(c), ..self },
            Word::Subtype(s) => WordSet { subtypes: self.subtypes.with(s), ..self },
        }
    }

    pub fn without(self, word: Word) -> WordSet {
        match word {
            Word::Color(c) => WordSet { colors: ColorSet(self.colors.0 & !ColorSet::of(c).0), ..self },
            Word::Subtype(s) => WordSet { subtypes: self.subtypes.without(s), ..self },
        }
    }

    pub fn union(self, other: WordSet) -> WordSet {
        WordSet { colors: ColorSet(self.colors.0 | other.colors.0), subtypes: self.subtypes.union(other.subtypes) }
    }

    /// The words of the text once `words` changed it: each of these as `words` read it.
    pub fn read(self, words: &Words) -> WordSet {
        if words.is_printed() {
            return self;
        }
        WordSet { colors: words.colors(self.colors), subtypes: words.subtypes(self.subtypes) }
    }
}

/// The words an object's text has now, against the words printed on it (CR 612): the text-changing effects on it in the
/// order they apply to that text (CR 613.7, 613.8, `ordered`), each replacing every instance of one word with another,
/// so a word reads as the changes take it one after another (`word`). Card code names a word in its rules text through
/// these (`Query::words`), so "a blue spell" asks `words.color(Color::Blue)` and reads red once that word was changed to
/// red.
///
/// The order is the dependency system's for the whole text the changes apply to, never for one word alone: whether a
/// change waits for another depends on which words the text has (`ordered`), so the same changes read "Warrior" one way on
/// a text that also says "Elf" and another on a text that does not. Words that come with an ability or a token made by
/// a text (a stack item's, an effect's, a token's copiable values) are that text's, in its order.
///
/// Every change is kept, however many an object gets: what a word reads as depends on all of them and their order
/// (`word`), so none may be dropped or merged. The first `INLINE` are held in the value itself, as every real game's
/// are, so reading and changing them touches nothing shared; the rest, past that, are interned (`TextChanges`): `more`
/// names the list of the changes after the first `INLINE`, one entry per distinct such list ever made in the process, each
/// keyed by the list it extends and the change added, so that two equal lists are always one value and `==` is the
/// lists' equality. `Hash` hashes the changes themselves, never an entry's place, so a hash is the same in every process
/// and run.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Words {
    inline: [Option<(Word, Word)>; Words::INLINE],
    /// 0 while the changes fit `inline`; else the `TextChanges` entry (`more - 1`) of the changes after them.
    more: u32,
}

/// The interned lists of the text changes past a `Words`'s inline ones (entry `n - 1` for `more == n`): each the list it
/// extends and one change more, with the whole list kept for reading. Entries are only ever added, so a `Words` stays good
/// for the life of the process, through every undo and copy of a game.
struct TextChanges {
    lists: Vec<Box<[(Word, Word)]>>,
    by_extension: std::collections::HashMap<(u32, Word, Word), u32>,
}

fn text_changes() -> &'static std::sync::RwLock<TextChanges> {
    static TABLE: std::sync::OnceLock<std::sync::RwLock<TextChanges>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| std::sync::RwLock::new(TextChanges { lists: Vec::new(), by_extension: std::collections::HashMap::new() }))
}

/// The `TextChanges` entry of the list entry `more` names (the empty list for 0) with `(from, to)` after it, made the first
/// time it is asked for. An entry for each distinct list ever made: 2^32 of them would take hundreds of gigabytes first
/// (docs/known-issues.md, KI-150); past that, none.
fn interned(more: u32, from: Word, to: Word) -> Option<u32> {
    let key = (more, from, to);
    let table = text_changes();
    if let Some(&n) = table.read().unwrap_or_else(|e| e.into_inner()).by_extension.get(&key) {
        return Some(n);
    }
    let mut t = table.write().unwrap_or_else(|e| e.into_inner());
    if let Some(&n) = t.by_extension.get(&key) {
        return Some(n);
    }
    let n = u32::try_from(t.lists.len() + 1).ok()?;
    let mut list: Vec<(Word, Word)> = if more == 0 { Vec::new() } else { t.lists[more as usize - 1].to_vec() };
    list.push((from, to));
    t.lists.push(list.into_boxed_slice());
    t.by_extension.insert(key, n);
    Some(n)
}

/// A `Words` in four bytes, for a record kept for every choice that must stay small (`Event::Chose`'s option, in the words
/// it was offered in): the `TextChanges` entry of its whole list of changes, 0 for printed text. Equal words always have one
/// key, and a key gives back the words it was made from (`words`) for the life of the process, through every undo and copy
/// of a game, as a `Words`'s own interned changes do. Its value is the process's, never compared across processes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct WordsKey(u32);

impl WordsKey {
    /// Printed text: no change.
    pub const PRINTED: WordsKey = WordsKey(0);

    /// The words this key was made from (`Words::key`).
    pub fn words(self) -> Words {
        if self == WordsKey::PRINTED {
            return Words::NONE;
        }
        let t = text_changes().read().unwrap_or_else(|e| e.into_inner());
        let changes = t.lists.get(self.0 as usize - 1).map(|list| list.to_vec()).unwrap_or_default();
        drop(t);
        changes.into_iter().fold(Words::NONE, |words, (from, to)| words.changed(from, to))
    }
}

/// The sets `SubtypesKey` names (entry `n - 1` for key `n`), each once. Entries are only ever added, so a key stays good for
/// the life of the process, through every undo and copy of a game, as a `Words`'s interned changes do.
fn subtype_sets() -> &'static std::sync::RwLock<Vec<SubtypeSet>> {
    static TABLE: std::sync::OnceLock<std::sync::RwLock<Vec<SubtypeSet>>> = std::sync::OnceLock::new();
    TABLE.get_or_init(Default::default)
}

/// A `SubtypeSet` in four bytes, for a set almost no object has that every object would pay 72 bytes for
/// (`Copiable::one_face_subtypes`): 0 for the empty set, which never touches the shared table, else the set's entry there.
/// Equal sets always have one key, so `==` is the sets' equality; `Hash` hashes the set itself, never the entry's place, so a
/// hash is the same in every process. An entry is a distinct set of the subtypes cards' copy exceptions name, of which there
/// are a few dozen.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct SubtypesKey(u32);

impl SubtypesKey {
    pub const NONE: SubtypesKey = SubtypesKey(0);

    pub fn of(set: SubtypeSet) -> SubtypesKey {
        if set.is_empty() {
            return SubtypesKey::NONE;
        }
        let place = |sets: &[SubtypeSet]| sets.iter().position(|s| *s == set).map(|at| SubtypesKey(at as u32 + 1));
        if let Some(key) = place(&subtype_sets().read().unwrap_or_else(|e| e.into_inner())) {
            return key;
        }
        let mut sets = subtype_sets().write().unwrap_or_else(|e| e.into_inner());
        place(&sets).unwrap_or_else(|| {
            sets.push(set);
            SubtypesKey(sets.len() as u32)
        })
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self == SubtypesKey::NONE
    }

    pub fn set(self) -> SubtypeSet {
        if self.is_empty() {
            return SubtypeSet::NONE;
        }
        subtype_sets().read().unwrap_or_else(|e| e.into_inner())[self.0 as usize - 1]
    }
}

impl std::hash::Hash for SubtypesKey {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.set().hash(state);
    }
}

impl std::fmt::Debug for SubtypesKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.set().fmt(f)
    }
}

impl Words {
    /// The changes held in the value itself; the rest are interned.
    const INLINE: usize = 4;
    pub const NONE: Words = Words { inline: [None; Words::INLINE], more: 0 };

    /// Whether the text is as printed.
    pub fn is_printed(&self) -> bool {
        self.inline[0].is_none()
    }

    /// The text with every instance of `from` replaced by `to` (CR 612.1), after the changes made so far: a change that
    /// applies after them, as `ordered` puts the changes of an object in the order they apply. A word replaced
    /// with itself is no change: it reads as it did whatever comes before or after it (`word` takes it as one step from a
    /// word to the same word), so it is not kept, and text that only such a change touched is printed - amass's "Orcs" read
    /// through a source whose text says "Orcs" (`cantrip_mechanics::amass`) makes the printed Army token.
    pub fn changed(mut self, from: Word, to: Word) -> Words {
        if from == to {
            return self;
        }
        if self.more == 0
            && let Some(slot) = self.inline.iter().position(|c| c.is_none())
        {
            self.inline[slot] = Some((from, to));
            return self;
        }
        match interned(self.more, from, to) {
            Some(n) => Words { more: n, ..self },
            None => self,
        }
    }

    /// These words in four bytes (`WordsKey`), for a record that must stay small: printed words without touching the table.
    pub fn key(self) -> WordsKey {
        if self.is_printed() {
            return WordsKey::PRINTED;
        }
        let changes = self.with_changes(|changes| changes.to_vec());
        // Past 2^32 - 1 entries a further change is not kept, as in `changed` (KI-150).
        WordsKey(changes.into_iter().try_fold(0, |n, (from, to)| interned(n, from, to).ok_or(n)).unwrap_or_else(|n| n))
    }

    /// Every change of `other` after these.
    pub fn then(self, other: Words) -> Words {
        if other.more == 0 {
            return other.inline.into_iter().flatten().fold(self, |w, (from, to)| w.changed(from, to));
        }
        let changes = other.with_changes(|c| c.to_vec());
        changes.into_iter().fold(self, |w, (from, to)| w.changed(from, to))
    }

    /// The inline changes, in timestamp order.
    fn inline_changes(&self) -> impl Iterator<Item = (Word, Word)> + '_ {
        self.inline.iter().map_while(|c| *c)
    }

    /// `read` of every change, in timestamp order: collected, with the shared table read, only past the inline ones.
    fn with_changes<T>(&self, read: impl FnOnce(&[(Word, Word)]) -> T) -> T {
        let mut all: Vec<(Word, Word)> = self.inline_changes().collect();
        if self.more != 0 {
            let t = text_changes().read().unwrap_or_else(|e| e.into_inner());
            all.extend_from_slice(&t.lists[self.more as usize - 1]);
        }
        read(&all)
    }

    /// `changes`, text changes on one object in timestamp order (CR 613.7), after these words (the object's copiable
    /// values' - its printed text, CR 612.4, 707.2, which are no changes in the order), in the order they apply to its
    /// text, whose words, as these words leave them, are `text`. The dependency system for text-changing effects (CR
    /// 613.8), worked out on the whole text: a change "A -> B" depends on a change "C -> D" if applying that one would
    /// change what "A -> B" does to the text (613.8a(b)) - it would take away every A ("C" is "A") or make more of them ("D"
    /// is "A") - which it does only while the text has a C. A change waits for every change it depends on (613.8b); one
    /// that is in a dependency loop with each change it depends on applies in timestamp order among them, the loop broken
    /// and every other dependency kept (`docs/rules-exceptions.md`, RX-3, as the layers order every layer); after each, what
    /// depends on what is judged again on the text it left (613.8c). So "A -> B" then "B -> A" on a text with both words
    /// (each makes more of the other's word: a loop) leaves every such word A, and on a text with only B, "A -> B" waits
    /// for "B -> A", leaving it B.
    ///
    /// This is the one order of an object's text changes: the layers change its type line and printed keywords with it
    /// (`cantrip_api::text_changes`), and card code reads every word of its rules text through it (`word`).
    pub fn ordered(self, text: WordSet, changes: &[(Word, Word)]) -> Words {
        // Whether applying `b` to a text with `text`'s words changes what `a` does there (CR 613.8a(b)).
        let depends = |text: WordSet, a: (Word, Word), b: (Word, Word)| b.0 != b.1 && text.has(b.0) && (a.0 == b.0 || a.0 == b.1);
        let mut remaining: Vec<(Word, Word)> = changes.to_vec();
        let (mut text, mut words) = (text, self);
        while !remaining.is_empty() {
            let m = remaining.len();
            // The earliest change is ready if it depends on none of the others (CR 613.7).
            let next = if (1..m).all(|b| !depends(text, remaining[0], remaining[b])) {
                0
            } else {
                let direct: Vec<Vec<bool>> =
                    (0..m).map(|a| (0..m).map(|b| a != b && depends(text, remaining[a], remaining[b])).collect()).collect();
                // What each depends on through others: a loop is a set of changes that each depend on the others this way.
                let mut through = direct.clone();
                for k in 0..m {
                    let via = through[k].clone();
                    for row in through.iter_mut() {
                        if row[k] {
                            for (cell, &on) in row.iter_mut().zip(&via) {
                                *cell |= on;
                            }
                        }
                    }
                }
                // Some change always is: one with no dependency outside a loop it is in (a sink of the graph's loops).
                (0..m).find(|&a| (0..m).all(|b| !direct[a][b] || through[b][a])).unwrap_or(0)
            };
            let (from, to) = remaining.remove(next);
            if text.has(from) {
                text = text.without(from).with(to);
            }
            words = words.changed(from, to);
        }
        words
    }

    /// The word printed as `printed`, as the text has it now: taken through each change in turn, in the order they apply
    /// to the text (`ordered`), as the layers take the text itself (CR 613.1c, 612.1).
    pub fn word(&self, printed: Word) -> Word {
        let step = |word: Word, (from, to): (Word, Word)| if word == from { to } else { word };
        if self.more != 0 {
            return self.with_changes(|changes| changes.iter().copied().fold(printed, step));
        }
        self.inline_changes().fold(printed, step)
    }

    /// The color word printed as `printed`, as the text has it now: "destroy target blue permanent" says `color(Blue)`.
    pub fn color(&self, printed: Color) -> Color {
        match self.word(Word::Color(printed)) {
            Word::Color(c) => c,
            Word::Subtype(_) => printed,
        }
    }

    /// Each color word of `printed`, as the text has it now: "a 1/1 white and black Inkling" made under changed text.
    pub fn colors(&self, printed: ColorSet) -> ColorSet {
        if self.is_printed() {
            return printed;
        }
        printed.iter().fold(ColorSet::NONE, |set, c| set.with(self.color(c)))
    }

    /// The land or creature type printed as `printed`, as the text has it now: "other Goblins get +1/+1" says
    /// `subtype(Goblin)`.
    pub fn subtype(&self, printed: Subtype) -> Subtype {
        match self.word(Word::Subtype(printed)) {
            Word::Subtype(s) => s,
            Word::Color(_) => printed,
        }
    }

    /// Each subtype of `printed`, as the text has it now: a type line, or a token's types.
    pub fn subtypes(&self, printed: SubtypeSet) -> SubtypeSet {
        if self.is_printed() {
            return printed;
        }
        printed.iter().fold(SubtypeSet::NONE, |set, s| set.with(self.subtype(s)))
    }

    /// `printed` with each landwalk that names a land type (CR 702.14a), "islandwalk" or "snow islandwalk", the landwalk of
    /// the type the text says now (CR 612.2): a token's printed abilities, made by changed text (CR 612.4), an object's own
    /// under a text change on it, or an effect's "gains islandwalk" (`EffectKind::worded`). Each is read from `printed`,
    /// never from one already rewritten; every other keyword stays as printed.
    pub fn keywords(&self, printed: Keywords) -> Keywords {
        if self.is_printed() || !printed.has_landwalk() {
            return printed;
        }
        let (mut gone, mut new) = (0, 0);
        for &(walk, land) in &Keyword::LAND_TYPE_LANDWALKS {
            let snow = Keyword::snow_landwalk_of(land);
            if !printed.has(walk) && !snow.is_some_and(|s| printed.has(s)) {
                continue;
            }
            let now = self.subtype(land);
            if now == land {
                continue;
            }
            for (old, reworded) in [(Some(walk), Keyword::landwalk_of(now)), (snow, Keyword::snow_landwalk_of(now))] {
                if let (Some(old), Some(reworded)) = (old, reworded)
                    && printed.has(old)
                {
                    gone |= Keywords::of(&[old]).0;
                    new |= Keywords::of(&[reworded]).0;
                }
            }
        }
        Keywords(printed.0 & !gone | new)
    }
}

impl std::hash::Hash for Words {
    /// As the slice of every change hashes (its length, then each change), so that inline and interned changes hash alike.
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        if self.more != 0 {
            return self.with_changes(|changes| changes.hash(state));
        }
        state.write_usize(self.inline_changes().count());
        for change in self.inline_changes() {
            change.hash(state);
        }
    }
}

impl fmt::Debug for Words {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.with_changes(|changes| f.debug_tuple("Words").field(&changes).finish())
    }
}

impl fmt::Debug for SubtypeSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

/// Keyword abilities the core knows (CR 702), as a bitset. A keyword is here only when it changes a core procedure;
/// the rest are shared mechanics, built from the public API.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Keyword {
    Flying = 0,
    Haste = 1,
    Vigilance = 2,
    Trample = 3,
    FirstStrike = 4,
    DoubleStrike = 5,
    Deathtouch = 6,
    Lifelink = 7,
    Reach = 8,
    Defender = 9,
    Flash = 10,
    Hexproof = 11,
    Indestructible = 12,
    Menace = 13,
    Infect = 14,
    Shadow = 15,
    Shroud = 16,
    /// "This spell can't be countered" (CR 101.2, 701.6a): a characteristic of the card.
    CantBeCountered = 17,
    /// "This creature can't block" (CR 509.1b).
    CantBlock = 18,
    /// "This creature can block only creatures with flying" (CR 509.1b).
    CanBlockOnlyCreaturesWithFlying = 19,
    /// "This permanent doesn't untap during your untap step" (CR 502.3).
    DoesNotUntap = 20,
    /// "This creature crews Vehicles as though its power were 2 greater": tapped to pay a crew cost (CR 702.122a-b), it
    /// counts towards the total power as though its power were 2 greater. Its saddle twin is
    /// `SaddlesAsThoughPowerTwoGreater`; a Pilot that "saddles Mounts and crews Vehicles" has both.
    CrewsAsThoughPowerTwoGreater = 21,
    /// "This creature can't be blocked" (CR 509.1b): printed, or granted as an ability ("has" or "gains", CR 113.1a), so losing
    /// its abilities takes it. A resolved "it can't be blocked this turn" is `EffectKind::CantBeBlocked` instead, and another
    /// permanent's "equipped creature can't be blocked" is that permanent's `CardDef::block_rules`: neither is an ability of
    /// the creature, so neither is here.
    CantBeBlocked = 22,
    /// "You can't spend mana to cast this spell" (CR 601.2h, 106.4): only what else pays a cost (convoke's taps,
    /// delve's exiles) can pay for it.
    CantSpendManaToCast = 23,
    /// "You may cast this card from your graveyard" (CR 113.6b, 601.3): for its ordinary cost.
    CastFromYourGraveyard = 24,
    /// Retrace (CR 702.81a): "you may cast this card from your graveyard by discarding a land card in addition to
    /// paying its other costs". Printed, or granted to cards in a graveyard by a static ability.
    Retrace = 25,
    /// Daybound (CR 702.145): it turns over with the day/night designation, and enters transformed at night.
    Daybound = 26,
    /// Nightbound (CR 702.145): the back face of a daybound card.
    Nightbound = 27,
    /// Split second (CR 702.61a): while a spell with it is on the stack, players can't cast spells or activate abilities
    /// that aren't mana abilities.
    SplitSecond = 28,

    /// "This permanent can't be attacked" (CR 508.1c): a planeswalker or battle that no creature may be declared
    /// attacking.
    CantBeAttacked = 29,
    /// "This creature can't be blocked by creatures with power 2 or less" (CR 509.1b): a blocker with no power can't
    /// block it either.
    CantBeBlockedByPowerTwoOrLess = 30,
    /// "This creature can't be blocked except by three or more creatures" (CR 509.1b).
    CantBeBlockedExceptByThreeOrMore = 31,
    /// Changeling (CR 702.73a): "This object is every creature type", a characteristic-defining ability that works in
    /// every zone (CR 604.3). The layers add the creature types (`cantrip-rules` `layers.rs`), so card code asks
    /// `has_subtype` as for any creature type. Printed on Firdoch Core.
    Changeling = 32,
    /// Decayed (CR 702.147a): "This creature can't block" and "When this creature attacks, sacrifice it at end of combat".
    /// A core keyword because a keyword counter gives it (CR 122.1b) in layer 6: the blocking rule reads it, and the
    /// layers give an object that has it once layer 6 is done the rules' triggered ability (`intrinsic::DECAYED`).
    Decayed = 33,
    /// "This creature can't be blocked by more than one creature" (CR 509.1b): an evasion ability, a restriction on the
    /// declaration of blockers. Printed (Stalking Tiger, Charging Rhino, Ironhoof Ox) or given (Meltstrider's Resolve,
    /// Familiar Ground, Challenger Troll, Vorrac Battlehorns).
    CantBeBlockedByMoreThanOne = 34,
    /// Islandwalk (CR 702.14): landwalk naming the land type Island, an evasion ability - "this creature can't be blocked as
    /// long as defending player controls an Island" (CR 702.14c). Printed or given (Lord of Atlantis's "other Merfolk ...
    /// have islandwalk"). Each basic landwalk is a keyword of its own that the blocking rule reads with its land type
    /// (`Keyword::LANDWALKS`), so a text change of the land type gives the landwalk it now names.
    Islandwalk = 35,
    /// Plainswalk (CR 702.14), as Islandwalk.
    Plainswalk = 36,
    /// Swampwalk (CR 702.14), as Islandwalk.
    Swampwalk = 37,
    /// Mountainwalk (CR 702.14), as Islandwalk.
    Mountainwalk = 38,
    /// Forestwalk (CR 702.14), as Islandwalk.
    Forestwalk = 39,
    /// Banding (CR 702.22): it may attack in a band with other attackers (CR 702.22c), and its controller divides the combat
    /// damage of the creatures blocking it or blocked by it (CR 702.22j-k). A static ability that modifies the rules for
    /// combat, which the core plays: Benalish Hero, Mesa Pegasus.
    Banding = 40,
    /// "This creature saddles Mounts as though its power were 2 greater": tapped to pay a saddle cost (CR 702.171a,c), it
    /// counts towards the total power as though its power were 2 greater. Printed only beside crew's, "saddles Mounts and
    /// crews Vehicles as though its power were 2 greater" (Defend the Rider's Pilot, Deathless Pilot): both keywords.
    SaddlesAsThoughPowerTwoGreater = 41,
    /// "This permanent can't be sacrificed" (CR 101.2, 701.21a): no spell, ability or rule can have its controller sacrifice
    /// it - an instruction to sacrifice it does nothing, a choice of what to sacrifice can't take it, and it pays no cost
    /// that sacrifices (CR 118.3). Printed (Hithlain Rope, Alexios, Deimos of Kosmos) or granted, an ability that "loses all
    /// abilities" takes (Jon Irenicus's "it gains 'This creature can't be sacrificed'"). Where it is no ability of the
    /// permanent - "equipped creature can't be sacrificed", "it can't be sacrificed this turn" - it is
    /// `CardDef::sacrifice_bans` or `EffectKind::CantBeSacrificed`; the core reads all three (`Game::can_sacrifice`).
    CantBeSacrificed = 42,
    /// Morph (CR 702.37a), megamorph's included (CR 702.37b): a static ability that functions in every zone. A card has it by
    /// the morph or megamorph way it prints (`WayKind::Morph`, `Megamorph`), which also holds its cost; as a keyword it goes
    /// through the layers as any ability does, so "loses all abilities" takes it, and a face-down permanent whose
    /// characteristics would not have it if it were face up can't be turned face up for its morph cost (CR 702.37e, 708.8).
    Morph = 43,
    /// Disguise (CR 702.168a), as morph: a card has it by its disguise way, and a face-down permanent that would not have it
    /// face up can't be turned face up for its disguise cost (CR 702.168d).
    Disguise = 44,
    /// Horsemanship (CR 702.31): an evasion ability - it can't be blocked by creatures without horsemanship (CR 702.31b).
    Horsemanship = 45,
    /// Fear (CR 702.36): an evasion ability - it can't be blocked except by artifact creatures and/or black creatures
    /// (CR 702.36b).
    Fear = 46,
    /// Intimidate (CR 702.13): an evasion ability - it can't be blocked except by artifact creatures and/or creatures that
    /// share a color with it (CR 702.13b).
    Intimidate = 47,
    /// Skulk (CR 702.118): an evasion ability - it can't be blocked by creatures with greater power (CR 702.118b).
    Skulk = 48,
    /// Nonbasic landwalk (CR 702.14): it can't be blocked as long as the defending player controls a land without the
    /// supertype basic (CR 702.14c). Dryad Sophisticate.
    NonbasicLandwalk = 49,
    /// Legendary landwalk (CR 702.14): it can't be blocked as long as the defending player controls a legendary land
    /// (CR 702.14c). Ayumi, the Last Visitor.
    LegendaryLandwalk = 50,
    /// Wither (CR 702.80): damage it deals to a creature isn't marked on that creature but is dealt as that many -1/-1
    /// counters (CR 702.80a, 120.3d), whatever zone it deals the damage from (CR 702.80c).
    Wither = 51,
    /// Phasing (CR 702.26): a static ability that modifies the untap step - during its controller's untap step it phases out
    /// if it is phased in, and the permanents that phased out under that player's control phase in (CR 702.26a). The core
    /// plays it (`phasing::untap_step`). Breezekeeper, Merfolk Raiders, Sandbar Crocodile, Teferi's Drake, Tolarian Drake.
    Phasing = 56,
    /// "This spell can't be copied" (CR 101.2, 707.10): a characteristic of the spell, so no effect copies it. Printed on Choreographed Sparks.
    CantBeCopied = 57,
    /// Mutate (CR 702.140a): a static ability that functions while the spell with it is on the stack. A card has it by its
    /// mutate way (`WayKind::Mutate`), which holds its cost, so "if it has mutate" (Pollywog Symbiote) reads it.
    Mutate = 58,
    /// Read ahead (CR 702.155): a Saga with it chooses, as it enters, a number from one to its final chapter number and
    /// enters with that many lore counters instead of one (CR 702.155b, 715.3b), and its chapter abilities can't trigger the
    /// turn it entered unless it has exactly the number of lore counters of the chapter (CR 702.155a). Both change core
    /// procedures - how a permanent enters and when a chapter ability triggers - so the core plays it (`ops::prepare_entry`,
    /// `settle`). Printed (Founding the Third Path, The Cruelty of Gix, Urza Assembles the Titans) or granted (Barbara
    /// Wright's "Sagas you control have read ahead"); instances are redundant (CR 702.155c).
    ReadAhead = 59,
    /// "This creature assigns combat damage equal to its toughness rather than its power" (CR 510.1a): printed, or granted as
    /// an ability ("has" or "gains", CR 113.1a), so the layers decide whether it has it (CR 613.1f, 613.7): "loses all
    /// abilities" takes it from a creature, and one granted later is kept. It changes the damage assigned and nothing else:
    /// everything that reads power, a fight included, reads its real power (Streetwise Negotiator's ruling). Where it is no
    /// ability of the creature - "each creature you control assigns", "equipped creature assigns" - it is that permanent's
    /// `CardDef::damage_by_toughness`, or a player's `EffectKind::CreaturesAssignDamageByToughness`; `static_rules::combat_damage_of`
    /// reads all three.
    AssignsDamageByToughness = 60,
    /// Suspend (CR 702.62a): a card has it by the suspend it prints (`CardDef::suspend`, which holds its number and cost, for
    /// the static ability that exiles it from the hand), or gains it - Delay's "if it doesn't have suspend, it gains suspend",
    /// Epochrasite's "it gains suspend" - so "suspended" (CR 702.62b) reads the object's characteristics, not its card. The
    /// layers give an object that has it once layer 6 is done suspend's two triggered abilities, which function in exile
    /// (`intrinsic::SUSPEND_UPKEEP`, `SUSPEND_CAST`).
    Suspend = 61,
    /// Snow landwalk variants (CR 702.14a,c). Rime Dryad and Legions of Lim-Dûl print snow forestwalk and snow
    /// swampwalk; all five land types are needed when an effect changes a basic land type word (CR 612.2).
    SnowPlainswalk = 62,
    SnowIslandwalk = 63,
    SnowSwampwalk = 64,
    SnowMountainwalk = 65,
    SnowForestwalk = 66,
    /// Snow landwalk (CR 702.14c): any snow land, as printed on Zombie Musher.
    SnowLandwalk = 67,
    /// Desertwalk (CR 702.14c): a land with the Desert subtype, as printed on Desert Nomads.
    Desertwalk = 68,
    /// Snow landwalk of each land type that is not a basic land type (CR 702.14a,c, 205.3i): "can't be blocked as long as
    /// defending player controls a snow land of that type". An effect that lets a player choose any land type gives one of
    /// these (Barbarian Guides' "snow landwalk of the chosen type"), and a snow land can have any land type (Glittering
    /// Frost's "enchanted land is snow" on a Gate).
    SnowCavewalk = 69,
    SnowDesertwalk = 70,
    SnowGatewalk = 71,
    SnowLairwalk = 72,
    SnowLocuswalk = 73,
    SnowMinewalk = 74,
    SnowPlanetwalk = 75,
    SnowPowerPlantwalk = 76,
    SnowSpherewalk = 77,
    SnowTowerwalk = 78,
    SnowTownwalk = 79,
    SnowUrzaswalk = 80,
    /// Landwalk of each land type that is neither a basic land type nor Desert (CR 702.14a,c, 205.3i): "can't be blocked
    /// as long as defending player controls a land of that type". An effect that lets a player choose any land type gives
    /// one of these (Illusionary Presence's "landwalk of the chosen type"; its 2005-11-01 ruling: any land subtype that
    /// exists).
    Cavewalk = 81,
    Gatewalk = 82,
    Lairwalk = 83,
    Locuswalk = 84,
    Minewalk = 85,
    Planetwalk = 86,
    PowerPlantwalk = 87,
    Spherewalk = 88,
    Towerwalk = 89,
    Townwalk = 90,
    Urzaswalk = 91,
    /// "This creature can't attack" (CR 508.1c): an ability, granted with "has" or "gains" (CR 113.1a), so the layers decide
    /// whether the creature has it (CR 613.1f) and "loses all abilities" takes it. Johan's "Johan gains 'Johan can't attack'
    /// until end of combat". Where it is no ability of the creature - "it can't attack this turn", "creatures without flying
    /// can't attack" - it is `EffectKind::CantAttack`, a `LastingRuleKind::CantAttack` or another permanent's
    /// `CardDef::attack_rules`, which hold whatever abilities it loses.
    CantAttack = 92,
    /// Rebound (CR 702.88a): a spell has it by the rebound it prints (`CardDef::rebound`, which `CardDef::printed_keywords` turns into
    /// this) or gains it - Ojer Pakpatiq's "it gains rebound" - so whether the resolving spell is exiled instead of put into its
    /// owner's graveyard reads its characteristics, not its card (`resolve::leave_stack`). Instances are redundant (CR 702.88c).
    Rebound = 93,
}

impl Keyword {
    /// Every supported landwalk variant (CR 702.14a), for effects referring to landwalk without a qualifier.
    pub const ALL_LANDWALKS: [Keyword; 37] = [
        Self::Plainswalk, Self::Islandwalk, Self::Swampwalk, Self::Mountainwalk, Self::Forestwalk,
        Self::NonbasicLandwalk, Self::LegendaryLandwalk, Self::SnowPlainswalk, Self::SnowIslandwalk,
        Self::SnowSwampwalk, Self::SnowMountainwalk, Self::SnowForestwalk, Self::SnowLandwalk, Self::Desertwalk,
        Self::SnowCavewalk, Self::SnowDesertwalk, Self::SnowGatewalk, Self::SnowLairwalk, Self::SnowLocuswalk,
        Self::SnowMinewalk, Self::SnowPlanetwalk, Self::SnowPowerPlantwalk, Self::SnowSpherewalk, Self::SnowTowerwalk,
        Self::SnowTownwalk, Self::SnowUrzaswalk,
        Self::Cavewalk, Self::Gatewalk, Self::Lairwalk, Self::Locuswalk, Self::Minewalk, Self::Planetwalk,
        Self::PowerPlantwalk, Self::Spherewalk, Self::Towerwalk, Self::Townwalk, Self::Urzaswalk,
    ];

    /// Each landwalk naming a land type alone, and that land type (CR 702.14c, 205.3i): one for every land type
    /// (`SubtypeSet::LAND_TYPES`), the basic ones first (`Keyword::LANDWALKS`). The blocking rule reads this table.
    pub const LAND_TYPE_LANDWALKS: [(Keyword, Subtype); 17] = [
        (Self::Plainswalk, Subtype::Plains), (Self::Islandwalk, Subtype::Island), (Self::Swampwalk, Subtype::Swamp),
        (Self::Mountainwalk, Subtype::Mountain), (Self::Forestwalk, Subtype::Forest),
        (Self::Cavewalk, Subtype::Cave), (Self::Desertwalk, Subtype::Desert), (Self::Gatewalk, Subtype::Gate),
        (Self::Lairwalk, Subtype::Lair), (Self::Locuswalk, Subtype::Locus), (Self::Minewalk, Subtype::Mine),
        (Self::Planetwalk, Subtype::Planet), (Self::PowerPlantwalk, Subtype::PowerPlant),
        (Self::Spherewalk, Subtype::Sphere), (Self::Towerwalk, Subtype::Tower), (Self::Townwalk, Subtype::Town),
        (Self::Urzaswalk, Subtype::Urzas),
    ];

    /// The landwalk naming `land_type` (CR 702.14c): "landwalk of the chosen type" for a land type chosen from all of them
    /// (CR 205.3i). None for a subtype that is no land type. `Keyword::landwalk` is the basic land types' alone.
    pub fn landwalk_of(land_type: Subtype) -> Option<Keyword> {
        Keyword::LAND_TYPE_LANDWALKS.iter().find(|&&(_, t)| t == land_type).map(|&(k, _)| k)
    }

    /// Each snow landwalk naming a land type, and that land type (CR 702.14c, 205.3i): one for every land type
    /// (`SubtypeSet::LAND_TYPES`), the basic ones first. Snow remains a separate restriction after a text change.
    pub const SNOW_LANDWALKS: [(Keyword, Subtype); 17] = [
        (Self::SnowPlainswalk, Subtype::Plains), (Self::SnowIslandwalk, Subtype::Island),
        (Self::SnowSwampwalk, Subtype::Swamp), (Self::SnowMountainwalk, Subtype::Mountain),
        (Self::SnowForestwalk, Subtype::Forest),
        (Self::SnowCavewalk, Subtype::Cave), (Self::SnowDesertwalk, Subtype::Desert), (Self::SnowGatewalk, Subtype::Gate),
        (Self::SnowLairwalk, Subtype::Lair), (Self::SnowLocuswalk, Subtype::Locus), (Self::SnowMinewalk, Subtype::Mine),
        (Self::SnowPlanetwalk, Subtype::Planet), (Self::SnowPowerPlantwalk, Subtype::PowerPlant),
        (Self::SnowSpherewalk, Subtype::Sphere), (Self::SnowTowerwalk, Subtype::Tower), (Self::SnowTownwalk, Subtype::Town),
        (Self::SnowUrzaswalk, Subtype::Urzas),
    ];

    /// The snow landwalk naming `land_type` (CR 702.14c): "snow landwalk of the chosen type" for a land type chosen from
    /// all of them (CR 205.3i). None for a subtype that is no land type.
    pub fn snow_landwalk_of(land_type: Subtype) -> Option<Keyword> {
        Keyword::SNOW_LANDWALKS.iter().find(|&&(_, t)| t == land_type).map(|&(k, _)| k)
    }

    /// The snow counterpart of an ordinary basic-landwalk. A reference to islandwalk includes snow islandwalk
    /// (Merfolk Assassin's official 2006-10-15 ruling); granting islandwalk still grants only islandwalk.
    pub const fn snow_landwalk(self) -> Option<Keyword> {
        match self {
            Self::Plainswalk => Some(Self::SnowPlainswalk), Self::Islandwalk => Some(Self::SnowIslandwalk),
            Self::Swampwalk => Some(Self::SnowSwampwalk), Self::Mountainwalk => Some(Self::SnowMountainwalk),
            Self::Forestwalk => Some(Self::SnowForestwalk), _ => None,
        }
    }

    /// Each basic landwalk keyword (CR 702.14a) and the basic land type it names.
    pub const LANDWALKS: [(Keyword, Subtype); 5] = [
        (Keyword::Plainswalk, Subtype::Plains),
        (Keyword::Islandwalk, Subtype::Island),
        (Keyword::Swampwalk, Subtype::Swamp),
        (Keyword::Mountainwalk, Subtype::Mountain),
        (Keyword::Forestwalk, Subtype::Forest),
    ];

    /// The landwalk naming `land_type` (CR 702.14a), if it is a basic land type: what "islandwalk" is once a text-changing
    /// effect has replaced Island with another basic land type (CR 612.2).
    pub fn landwalk(land_type: Subtype) -> Option<Keyword> {
        Keyword::LANDWALKS.iter().find(|&&(_, t)| t == land_type).map(|&(k, _)| k)
    }
}

/// Day and night (CR 732.1): the designation the game itself has, belonging to no player. A game starts with neither
/// and, once it has become day or night, has exactly one of them from then on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum DayNight {
    #[default]
    Neither = 0,
    Day = 1,
    Night = 2,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Keywords(pub u128);

impl Keywords {
    pub const NONE: Keywords = Keywords(0);
    /// All landwalk variants, for an unqualified reference such as "creatures with landwalk" or "lose landwalk".
    pub const LANDWALKS: Keywords = Keywords::of(&Keyword::ALL_LANDWALKS);

    /// Whether an effect's reference to an ability matches this set (CR 702.1d). Unlike exact `has`, a reference to a
    /// basic-landwalk also includes its snow counterpart (Merfolk Assassin's official 2006-10-15 ruling).
    pub fn matches(self, keyword: Keyword) -> bool {
        self.has(keyword) || keyword.snow_landwalk().is_some_and(|snow| self.has(snow))
    }

    /// Expand named ability references for effects that check or remove them. Grants must use the original exact set:
    /// granting forestwalk does not grant snow forestwalk. An unqualified landwalk reference uses `LANDWALKS`.
    pub fn for_effect(self) -> Keywords {
        let mut result = self;
        for (ordinary, _) in Keyword::LANDWALKS {
            if self.has(ordinary) {
                result = result.with(ordinary.snow_landwalk().unwrap());
            }
        }
        result
    }

    /// Whether this set has any landwalk variant (CR 702.14a).
    pub fn has_landwalk(self) -> bool {
        self.0 & Self::LANDWALKS.0 != 0
    }

    pub const fn of(keywords: &[Keyword]) -> Keywords {
        let mut bits = 0u128;
        let mut i = 0;
        while i < keywords.len() {
            bits |= 1u128 << keywords[i] as u8;
            i += 1;
        }
        Keywords(bits)
    }

    pub fn has(self, k: Keyword) -> bool {
        self.0 & (1u128 << k as u8) != 0
    }

    pub fn with(self, k: Keyword) -> Keywords {
        Keywords(self.0 | (1u128 << k as u8))
    }
}

impl fmt::Debug for Keywords {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Keywords({:#x})", self.0)
    }
}

/// Counters an object can have (CR 122), by kind: one line each - the kind, its index in an object's dense counter array,
/// its name as Oracle text writes it (CR 122.1), and the token the scenario dump names it by (`Counters.PlusOnePlusOne`).
/// A power/toughness counter also names its signed deltas (CR 122.1a), applied in layer 7c. Armor Thrull's +1/+2 and
/// Clockwork Avian's +1/+0 use the same rule. A kind a new card prints is one more line at the end: the host's view and events, proliferate, "remove all counters"
/// and the client's pills all walk `CounterKind::ALL` and name the kind, so nothing else changes.
macro_rules! counter_kinds {
    ($($kind:ident = $n:literal, $name:literal, $token:literal $(, ($power:literal, $toughness:literal))?;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        #[repr(u8)]
        pub enum CounterKind {
            $($kind = $n,)*
        }

        impl CounterKind {
            pub const ALL: [CounterKind; [$($n),*].len()] = [$(CounterKind::$kind),*];
            pub const COUNT: usize = Self::ALL.len();

            /// Every power/toughness counter and the signed change one counter makes (CR 122.1a, 613.4c).
            /// Other named counters have no intrinsic power/toughness effect.
            pub const POWER_TOUGHNESS: &[(CounterKind, i16, i16)] = &[
                $($( (CounterKind::$kind, $power, $toughness), )?)*
            ];

            /// The counter's name as Oracle text writes it (CR 122.1).
            pub fn name(self) -> &'static str {
                match self {
                    $(CounterKind::$kind => $name,)*
                }
            }

            /// As the scenario dump names it: `Counters.PlusOnePlusOne`.
            pub fn token(self) -> &'static str {
                match self {
                    $(CounterKind::$kind => $token,)*
                }
            }
        }
    };
}

counter_kinds! {
    PlusOne = 0, "+1/+1", "PlusOnePlusOne", (1, 1);
    MinusOne = 1, "-1/-1", "MinusOneMinusOne", (-1, -1);
    Loyalty = 2, "loyalty", "Loyalty";
    Time = 3, "time", "Time";
    Lore = 4, "lore", "Lore";
    Stun = 5, "stun", "Stun";
    Charge = 6, "charge", "Charge";
    Defense = 7, "defense", "Defense";
    Finality = 8, "finality", "Finality";
    Flying = 9, "flying", "Flying";
    Lifelink = 10, "lifelink", "Lifelink";
    Indestructible = 11, "indestructible", "Indestructible";
    Hexproof = 12, "hexproof", "Hexproof";
    Corpse = 13, "corpse", "Corpse";
    Fade = 14, "fade", "Fade";
    Level = 15, "level", "Level";
    Story = 16, "story", "Story";
    Wish = 17, "wish", "Wish";
    Rev = 18, "rev", "Rev";
    Mining = 19, "mining", "Mining";
    Influence = 20, "influence", "Influence";
    Oil = 21, "oil", "Oil";
    Shield = 22, "shield", "Shield";
    Fellowship = 23, "fellowship", "Fellowship";
    Hope = 24, "hope", "Hope";
    Void = 25, "void", "Void";
    Luck = 26, "luck", "Luck";
    Silver = 27, "silver", "Silver";
    Chorus = 28, "chorus", "Chorus";
    Burden = 29, "burden", "Burden";
    Incubation = 30, "incubation", "Incubation";
    Plan = 31, "plan", "Plan";
    // CR 122.1j: each one on an Equipment gives the creature it is attached to +1/+0 (the layers, 613.4c).
    Hone = 32, "hone", "Hone";
    Quest = 33, "quest", "Quest";
    // The rest of the keyword counters of CR 122.1b (flying, lifelink, indestructible and hexproof are above).
    FirstStrike = 34, "first strike", "FirstStrike";
    DoubleStrike = 35, "double strike", "DoubleStrike";
    Deathtouch = 36, "deathtouch", "Deathtouch";
    Decayed = 37, "decayed", "Decayed";
    Haste = 38, "haste", "Haste";
    Menace = 39, "menace", "Menace";
    Reach = 40, "reach", "Reach";
    Shadow = 41, "shadow", "Shadow";
    Trample = 42, "trample", "Trample";
    Vigilance = 43, "vigilance", "Vigilance";
    Page = 44, "page", "Page";
    Flood = 45, "flood", "Flood";
    Ingenuity = 46, "ingenuity", "Ingenuity";
    Net = 47, "net", "Net";
    Blight = 48, "blight", "Blight";
    Ice = 49, "ice", "Ice";
    Soul = 50, "soul", "Soul";
    Invitation = 51, "invitation", "Invitation";
    // CR 702.24a: cumulative upkeep puts one on its permanent each upkeep and charges its cost once for each.
    Age = 52, "age", "Age";
    Growth = 53, "growth", "Growth";
    Invasion = 54, "invasion", "Invasion";
    Dream = 55, "dream", "Dream";
    Promotion = 56, "promotion", "Promotion";
    Bounty = 57, "bounty", "Bounty";
    Pupa = 58, "pupa", "Pupa";
    Matrix = 59, "matrix", "Matrix";
    Scream = 60, "scream", "Scream";
    Vitality = 61, "vitality", "Vitality";
    Fire = 62, "fire", "Fire";
    Conqueror = 63, "conqueror", "Conqueror";

    Film = 64, "film", "Film";
    Peace = 65, "peace", "Peace";
    Mire = 66, "mire", "Mire";

    // Private foundation additions follow the published counter prefix (CR 122.1).
    Wind = 67, "wind", "Wind";
    Hatchling = 68, "hatchling", "Hatchling";
    Sleep = 69, "sleep", "Sleep";
    Plus1Plus0 = 70, "+1/+0", "Plus1Plus0", (1, 0);
    Plus0Plus1 = 71, "+0/+1", "Plus0Plus1", (0, 1);
    Plus2Plus2 = 72, "+2/+2", "Plus2Plus2", (2, 2);
    Minus2Minus2 = 73, "-2/-2", "Minus2Minus2", (-2, -2);
    Plus0Minus1 = 74, "-0/-1", "Plus0Minus1", (0, -1);
    Plus0Minus2 = 75, "-0/-2", "Plus0Minus2", (0, -2);
    Plus1Plus2 = 76, "+1/+2", "Plus1Plus2", (1, 2);
    Minus2Minus1 = 77, "-2/-1", "Minus2Minus1", (-2, -1);
    Plus2Plus0 = 78, "+2/+0", "Plus2Plus0", (2, 0);
    Plus0Plus2 = 79, "+0/+2", "Plus0Plus2", (0, 2);
    Minus1Plus0 = 80, "-1/-0", "Minus1Plus0", (-1, 0);
    Carrion = 81, "carrion", "Carrion";
    Credit = 82, "credit", "Credit";
    Depletion = 83, "depletion", "Depletion";
    Healing = 84, "healing", "Healing";
    Javelin = 85, "javelin", "Javelin";
    Paralyzation = 86, "paralyzation", "Paralyzation";
    Spore = 87, "spore", "Spore";
    Storage = 88, "storage", "Storage";
    Tide = 89, "tide", "Tide";
    Music = 90, "music", "Music";
    Vow = 91, "vow", "Vow";
    Doom = 92, "doom", "Doom";
    Intervention = 93, "intervention", "Intervention";
    Hunger = 94, "hunger", "Hunger";
    Revival = 95, "revival", "Revival";
    Stash = 96, "stash", "Stash";
    Divinity = 97, "divinity", "Divinity";
    Sleight = 98, "sleight", "Sleight";
    Cube = 99, "cube", "Cube";
    Glyph = 100, "glyph", "Glyph";
    Possession = 101, "possession", "Possession";
    Pin = 102, "pin", "Pin";
    Nest = 103, "nest", "Nest";
    Bloodstain = 104, "bloodstain", "Bloodstain";
    Bore = 105, "bore", "Bore";
    Coin = 106, "coin", "Coin";
    Dread = 107, "dread", "Dread";
    Impostor = 108, "impostor", "Impostor";
    Landmark = 109, "landmark", "Landmark";
    Loot = 110, "loot", "Loot";
    Point = 111, "point", "Point";
    Skewer = 112, "skewer", "Skewer";
    Supply = 113, "supply", "Supply";
    Unlock = 114, "unlock", "Unlock";
    Bait = 115, "bait", "Bait";
    Gold = 116, "gold", "Gold";
    Bloodline = 117, "bloodline", "Bloodline";
}

impl CounterKind {
    /// The keyword counters (CR 122.1b): "flying, first strike, double strike, deathtouch, decayed, exalted, haste, hexproof,
    /// indestructible, lifelink, menace, reach, shadow, trample, and vigilance". Exalted is not here: it is a triggered
    /// ability the core does not give (`triggers::EXALTED` is printed on the cards that have it), and no card in content puts
    /// an exalted counter.
    pub const KEYWORDS: [CounterKind; 14] = [
        CounterKind::Flying,
        CounterKind::FirstStrike,
        CounterKind::DoubleStrike,
        CounterKind::Deathtouch,
        CounterKind::Decayed,
        CounterKind::Haste,
        CounterKind::Hexproof,
        CounterKind::Indestructible,
        CounterKind::Lifelink,
        CounterKind::Menace,
        CounterKind::Reach,
        CounterKind::Shadow,
        CounterKind::Trample,
        CounterKind::Vigilance,
    ];

    /// The keyword a keyword counter grants (CR 122.1b).
    pub fn keyword(self) -> Option<Keyword> {
        match self {
            CounterKind::Flying => Some(Keyword::Flying),
            CounterKind::FirstStrike => Some(Keyword::FirstStrike),
            CounterKind::DoubleStrike => Some(Keyword::DoubleStrike),
            CounterKind::Deathtouch => Some(Keyword::Deathtouch),
            CounterKind::Decayed => Some(Keyword::Decayed),
            CounterKind::Haste => Some(Keyword::Haste),
            CounterKind::Hexproof => Some(Keyword::Hexproof),
            CounterKind::Indestructible => Some(Keyword::Indestructible),
            CounterKind::Lifelink => Some(Keyword::Lifelink),
            CounterKind::Menace => Some(Keyword::Menace),
            CounterKind::Reach => Some(Keyword::Reach),
            CounterKind::Shadow => Some(Keyword::Shadow),
            CounterKind::Trample => Some(Keyword::Trample),
            CounterKind::Vigilance => Some(Keyword::Vigilance),
            _ => None,
        }
    }
}

/// A phase of a turn (CR 500.1). Main phases are classified when they begin (CR 505.1a).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase { Beginning, Main, Combat, Ending }

/// A whole phase (CR 500.8), or a phase containing just the named step (CR 500.10).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PhaseSpec { Whole(Phase), Only(Step) }

impl PhaseSpec {
    pub fn phase(self) -> Phase {
        match self { Self::Whole(phase) => phase, Self::Only(step) => step.phase() }
    }
}

/// The phase after which an effect inserts phases. Main ordinals count this turn only (CR 505.1b).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PhaseAnchor { Current, Main(u32), Id(u32) }

/// The steps of a turn (CR 500), in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Step {
    Untap = 0,
    Upkeep,
    Draw,
    PrecombatMain,
    BeginCombat,
    DeclareAttackers,
    DeclareBlockers,
    CombatDamage,
    EndOfCombat,
    PostcombatMain,
    End,
    Cleanup,
}

impl Step {
    pub fn phase(self) -> Phase {
        match self {
            Self::Untap | Self::Upkeep | Self::Draw => Phase::Beginning,
            Self::PrecombatMain | Self::PostcombatMain => Phase::Main,
            Self::End | Self::Cleanup => Phase::Ending,
            _ => Phase::Combat,
        }
    }

    pub fn next(self) -> Option<Step> {
        use Step::*;
        Some(match self {
            Untap => Upkeep,
            Upkeep => Draw,
            Draw => PrecombatMain,
            PrecombatMain => BeginCombat,
            BeginCombat => DeclareAttackers,
            DeclareAttackers => DeclareBlockers,
            DeclareBlockers => CombatDamage,
            CombatDamage => EndOfCombat,
            EndOfCombat => PostcombatMain,
            PostcombatMain => End,
            End => Cleanup,
            Cleanup => return None,
        })
    }

    pub fn is_main(self) -> bool {
        matches!(self, Step::PrecombatMain | Step::PostcombatMain)
    }

    /// The C# engine's name for the step, which scenario waits and dumps use.
    pub fn name(self) -> &'static str {
        use Step::*;
        match self {
            Untap => "Untap",
            Upkeep => "Upkeep",
            Draw => "Draw",
            PrecombatMain => "PrecombatMain",
            BeginCombat => "BeginCombat",
            DeclareAttackers => "DeclareAttackers",
            DeclareBlockers => "DeclareBlockers",
            CombatDamage => "CombatDamage",
            EndOfCombat => "EndOfCombat",
            PostcombatMain => "PostcombatMain",
            End => "End",
            Cleanup => "Cleanup",
        }
    }
}

/// The kinds of zone (CR 400). Hand, library and graveyard are each player's own; the battlefield, the stack and
/// exile are shared, though exile is kept by owner for reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum ZoneKind {
    Library = 0,
    Hand = 1,
    Graveyard = 2,
    Exile = 3,
    Battlefield = 4,
    Stack = 5,
    /// Not a zone: a token that has left the battlefield has ceased to exist (CR 111.7), and an object that has
    /// changed zones is a new object; the old row is kept here as last-known information.
    Gone = 6,
    /// The command zone (CR 114, 408): where emblems are, and nothing leaves it.
    Command = 7,
    /// Not a zone: the cards a player owns outside the game (CR 400.11), which in a match are their sideboard (CR 100.4,
    /// 400.11a, 108.3b). Nothing affects them but what brings them into the game (CR 400.11c), and only their owner may
    /// look at them.
    Sideboard = 8,
    /// Not a zone: the battlefield's phased-out permanents (CR 110.5, 702.26b), kept apart from the battlefield's list because
    /// a phased-out permanent is treated as though it does not exist. Phasing moves no object between zones (CR 702.26d): a
    /// permanent here is the same object it was, with its counters, status and attachments, and a token here goes on
    /// existing.
    PhasedOut = 9,
}

impl ZoneKind {
    pub fn is_hidden(self) -> bool {
        matches!(self, ZoneKind::Library | ZoneKind::Hand | ZoneKind::Sideboard)
    }

    pub fn name(self) -> &'static str {
        match self {
            ZoneKind::Library => "Library",
            ZoneKind::Hand => "Hand",
            ZoneKind::Graveyard => "Graveyard",
            ZoneKind::Exile => "Exile",
            ZoneKind::Battlefield => "Battlefield",
            ZoneKind::Stack => "Stack",
            ZoneKind::Gone => "Gone",
            ZoneKind::Command => "Command",
            ZoneKind::Sideboard => "Sideboard",
            ZoneKind::PhasedOut => "PhasedOut",
        }
    }
}

/// A set of zone kinds (CR 400.1): the zones a rule names, as "can't cast spells from graveyards or libraries" (CR 101.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct ZoneKinds(pub u16);

impl ZoneKinds {
    pub const NONE: ZoneKinds = ZoneKinds(0);
    /// Every zone: "can't cast spells" wherever they are.
    pub const ALL: ZoneKinds = ZoneKinds(u16::MAX);
    /// The zones a spell can be cast from (CR 601.2a): every zone but the battlefield and the stack.
    pub const CAST_FROM: [ZoneKind; 5] = [ZoneKind::Hand, ZoneKind::Graveyard, ZoneKind::Exile, ZoneKind::Library, ZoneKind::Command];

    pub const fn of(kinds: &[ZoneKind]) -> ZoneKinds {
        let mut bits = 0u16;
        let mut i = 0;
        while i < kinds.len() {
            bits |= 1 << kinds[i] as u16;
            i += 1;
        }
        ZoneKinds(bits)
    }

    pub const fn contains(self, kind: ZoneKind) -> bool {
        self.0 & (1 << kind as u16) != 0
    }

    pub const fn union(self, other: ZoneKinds) -> ZoneKinds {
        ZoneKinds(self.0 | other.0)
    }

    pub const fn with(self, kind: ZoneKind) -> ZoneKinds {
        ZoneKinds(self.0 | (1 << kind as u16))
    }
}

/// The zones a restriction on one player's casting names (CR 101.2, 601.3), told apart by whose they are: "players can't
/// cast spells from graveyards" names every graveyard, whoever's; "can't cast spells from anywhere other than their hands"
/// every zone but the player's own hand (`Zone::is_own`), another player's hand among them - a card in a hand is in its
/// owner's (CR 109.5, 400.3), so a spell cast from another player's hand (Sen Triplets) is not cast from the caster's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct CastZones {
    /// The kinds of zone named, anyone's.
    pub kinds: ZoneKinds,
    /// The kinds of zone left out when they are the player's own: a hand for "anywhere other than their hands".
    pub but_their_own: ZoneKinds,
}

impl CastZones {
    /// Every zone: "can't cast spells".
    pub const ALL: CastZones = CastZones { kinds: ZoneKinds::ALL, but_their_own: ZoneKinds::NONE };

    /// Every zone but the player's own of these kinds: "from anywhere other than their hands".
    pub const fn all_but_their(kinds: &[ZoneKind]) -> CastZones {
        CastZones { kinds: ZoneKinds::ALL, but_their_own: ZoneKinds::of(kinds) }
    }

    /// Whether the restriction on `player` names `zone`.
    pub fn contains(self, player: PlayerId, zone: Zone) -> bool {
        self.kinds.contains(zone.kind()) && !(self.but_their_own.contains(zone.kind()) && zone.is_own(player))
    }
}

/// A zone: its kind and, for the zones a player has, whose. The battlefield and the stack belong to nobody; their
/// `player` is zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Zone {
    pub kind_raw: u8,
    pub player: PlayerId,
}

impl Zone {
    pub const fn new(kind: ZoneKind, player: PlayerId) -> Zone {
        Zone { kind_raw: kind as u8, player }
    }

    pub const BATTLEFIELD: Zone = Zone::new(ZoneKind::Battlefield, PlayerId(0));
    pub const STACK: Zone = Zone::new(ZoneKind::Stack, PlayerId(0));
    pub const GONE: Zone = Zone::new(ZoneKind::Gone, PlayerId(0));
    /// The command zone, shared: an emblem in it is its owner's by its `owner`.
    pub const COMMAND: Zone = Zone::new(ZoneKind::Command, PlayerId(0));
    /// The phased-out permanents, shared as the battlefield is (CR 702.26b): each is its controller's by its `controller`.
    pub const PHASED_OUT: Zone = Zone::new(ZoneKind::PhasedOut, PlayerId(0));

    pub fn library(p: PlayerId) -> Zone {
        Zone::new(ZoneKind::Library, p)
    }
    pub fn hand(p: PlayerId) -> Zone {
        Zone::new(ZoneKind::Hand, p)
    }
    pub fn graveyard(p: PlayerId) -> Zone {
        Zone::new(ZoneKind::Graveyard, p)
    }
    pub fn exile(p: PlayerId) -> Zone {
        Zone::new(ZoneKind::Exile, p)
    }
    /// The cards `p` owns outside the game (CR 400.11a): not a zone of the game, though the state keeps them as one.
    pub fn sideboard(p: PlayerId) -> Zone {
        Zone::new(ZoneKind::Sideboard, p)
    }

    pub fn kind(self) -> ZoneKind {
        match self.kind_raw {
            0 => ZoneKind::Library,
            1 => ZoneKind::Hand,
            2 => ZoneKind::Graveyard,
            3 => ZoneKind::Exile,
            4 => ZoneKind::Battlefield,
            5 => ZoneKind::Stack,
            7 => ZoneKind::Command,
            8 => ZoneKind::Sideboard,
            9 => ZoneKind::PhasedOut,
            _ => ZoneKind::Gone,
        }
    }

    pub fn is(self, kind: ZoneKind) -> bool {
        self.kind_raw == kind as u8
    }

    /// Whether this is one of `p`'s own zones (CR 400.1: "each player has their own library, hand, and graveyard"; the
    /// others are shared), or the cards `p` owns outside the game. A card in such a zone is in its owner's (CR 400.3), so
    /// "your hand" is the hand of the player "you" is and no other: a card another player casts from `p`'s hand is cast from
    /// `p`'s hand, not from the caster's. Exile is shared, though the state keeps it by owner.
    pub fn is_own(self, p: PlayerId) -> bool {
        self.player == p && matches!(self.kind(), ZoneKind::Library | ZoneKind::Hand | ZoneKind::Graveyard | ZoneKind::Sideboard)
    }

    /// The zone's slot in the state's zone lists.
    pub fn slot(self, players: usize) -> usize {
        match self.kind() {
            ZoneKind::Battlefield => 4 * players,
            ZoneKind::Stack => 4 * players + 1,
            ZoneKind::Gone => 4 * players + 2,
            ZoneKind::Command => 4 * players + 3,
            ZoneKind::Sideboard => 4 * players + 4 + self.player.index(),
            ZoneKind::PhasedOut => 5 * players + 4,
            k => (k as usize) * players + self.player.index(),
        }
    }

    pub fn slots(players: usize) -> usize {
        5 * players + 5
    }
}

/// Why an object moved between zones, which triggers and replacements read (CR 700.4 "dies", 701.9 discard...).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ZoneReason {
    Other,
    Draw,
    Discard,
    Mill,
    Sacrifice,
    Destroy,
    /// Destruction that "can't be regenerated" (CR 701.19c): regeneration shields do not replace it.
    DestroyNoRegen,
    PlayLand,
    Cast,
    Resolve,
    Counter,
    StateBased,
    Exile,
    Created,
    Search,
}

impl AbilityRef {
    /// Delayed abilities are numbered after a card's printed ones, up to the band of its rules (`RULE`); the indexes past
    /// that band are read as delayed ones too, as they always were (a spell's stack item names `u8::MAX`).
    pub const DELAYED: u8 = 128;
    /// The band a card's rules beside its abilities are named in, each a static ability of the card (or, for a list of
    /// what a resolved spell or ability of it does for a duration, that effect's rule) with no place in an ability list:
    /// the kth of them, counted through the kinds of `cantrip_api::RuleList` in order and each kind's list in order
    /// (`CardTable::rule`) - its place in the text, as an `Asker` names what is asking (`Asking::Ability`). The kinds with a
    /// band of their own above (`GRANTED_WAY` and the rest) are named there and not counted here.
    pub const RULE: u8 = 160;
    /// How many rules one card can have named in `RULE`'s band (`CardTable::new` checks every card's). The index just past
    /// them names no rule (`no_rule`), and the last (`u8::MAX`) a spell's stack item.
    pub const RULES: u8 = 94;
    /// Madness's linked triggered ability (CR 702.35a): the core's own, not an entry of any card's list.
    pub const MADNESS: u8 = 127;
    /// Rebound's delayed triggered ability (CR 702.88a): the core's own.
    pub const REBOUND: u8 = 126;
    /// Miracle's linked triggered ability (CR 702.94a): the core's own.
    pub const MIRACLE: u8 = 125;
    /// A card's retrace (CR 702.81a), printed or given, as the ability a cast from the graveyard by it is made by (`Grant`).
    pub const RETRACE: u8 = 124;
    /// The bands a `Grant` names a card's listed static abilities by: the kth of its `granted_ways`, `exile_casts`,
    /// `spell_alternatives`, and the kth play rule its `play_rules` hold (counted through every `PlayRule::While`), each
    /// past any ability a card prints.
    pub const GRANTED_WAY: u8 = 64;
    pub const EXILE_CAST: u8 = 72;
    pub const SPELL_ALTERNATIVE: u8 = 80;
    pub const PLAY_RULE: u8 = 88;
    /// The kth of a card's `lasting_ways`: a way of casting cards a resolved spell or ability of it gave a player for a duration
    /// (`EffectKind::LastingWay`, CR 611.2a, 601.3).
    pub const LASTING_WAY: u8 = 96;
    /// The kth of a card's `ability_alternatives`: a cost it lets a player pay rather than an activated ability's (CR 118.9).
    pub const ABILITY_ALTERNATIVE: u8 = 104;
    /// The kth of a card's `lasting_spell_alternatives`: an alternative cost a resolved spell or ability of it gave the spells a
    /// player casts for a duration (`EffectKind::SpellAlternative`, CR 118.9).
    pub const LASTING_SPELL_ALTERNATIVE: u8 = 112;
    const BAND: u8 = 8;
    const PLAY_RULES: u8 = 8;
    /// The history's marker of extra loyalty activations allowed this turn (`activate::EXTRA_LOYALTY_ALLOWED`).
    pub const EXTRA_LOYALTY_ALLOWED: u8 = 123;
    /// A spell itself, in the history's record that it resolved (`Event::Resolved`, CR 608.2): no ability of the card.
    pub const SPELL: u8 = 122;
    /// An enchant ability (CR 702.5a) an object has, as one of its abilities (CR 613.1f): the card's printed `enchant`.
    pub const ENCHANT: u8 = 121;
    /// An enchant ability an effect gave an object (`EffectKind::Enchant`): the `becomes_aura_enchant` of the card whose
    /// effect it is, never its printed `enchant`.
    pub const ENCHANT_GIVEN: u8 = 120;

    pub fn granted_way(card: CardId, k: usize) -> AbilityRef {
        debug_assert!(k < Self::BAND as usize);
        AbilityRef { card, index: Self::GRANTED_WAY + k as u8 }
    }

    pub fn exile_cast(card: CardId, k: usize) -> AbilityRef {
        debug_assert!(k < Self::BAND as usize);
        AbilityRef { card, index: Self::EXILE_CAST + k as u8 }
    }

    pub fn spell_alternative(card: CardId, k: usize) -> AbilityRef {
        debug_assert!(k < Self::BAND as usize);
        AbilityRef { card, index: Self::SPELL_ALTERNATIVE + k as u8 }
    }

    pub fn ability_alternative(card: CardId, k: usize) -> AbilityRef {
        debug_assert!(k < Self::BAND as usize);
        AbilityRef { card, index: Self::ABILITY_ALTERNATIVE + k as u8 }
    }

    pub fn lasting_spell_alternative(card: CardId, k: usize) -> AbilityRef {
        debug_assert!(k < Self::BAND as usize);
        AbilityRef { card, index: Self::LASTING_SPELL_ALTERNATIVE + k as u8 }
    }

    pub fn lasting_way(card: CardId, k: usize) -> AbilityRef {
        debug_assert!(k < Self::BAND as usize);
        AbilityRef { card, index: Self::LASTING_WAY + k as u8 }
    }

    pub fn as_lasting_way(self) -> Option<usize> {
        self.band(Self::LASTING_WAY, Self::BAND)
    }

    pub fn as_lasting_spell_alternative(self) -> Option<usize> {
        self.band(Self::LASTING_SPELL_ALTERNATIVE, Self::BAND)
    }

    pub fn as_ability_alternative(self) -> Option<usize> {
        self.band(Self::ABILITY_ALTERNATIVE, Self::BAND)
    }

    pub fn play_rule(card: CardId, k: usize) -> AbilityRef {
        debug_assert!(k < Self::PLAY_RULES as usize);
        AbilityRef { card, index: Self::PLAY_RULE + k as u8 }
    }

    pub fn retrace(card: CardId) -> AbilityRef {
        AbilityRef { card, index: Self::RETRACE }
    }

    fn band(self, start: u8, len: u8) -> Option<usize> {
        self.index.checked_sub(start).filter(|&k| k < len).map(usize::from)
    }

    /// Which of its card's `granted_ways` this names, if it names one.
    pub fn as_granted_way(self) -> Option<usize> {
        self.band(Self::GRANTED_WAY, Self::BAND)
    }

    pub fn as_exile_cast(self) -> Option<usize> {
        self.band(Self::EXILE_CAST, Self::BAND)
    }

    pub fn as_spell_alternative(self) -> Option<usize> {
        self.band(Self::SPELL_ALTERNATIVE, Self::BAND)
    }

    pub fn as_play_rule(self) -> Option<usize> {
        self.band(Self::PLAY_RULE, Self::PLAY_RULES)
    }

    pub fn is_retrace(self) -> bool {
        self.index == Self::RETRACE
    }

    pub fn spell(card: CardId) -> AbilityRef {
        AbilityRef { card, index: AbilityRef::SPELL }
    }

    pub fn is_spell(self) -> bool {
        self.index == AbilityRef::SPELL
    }

    /// The enchant ability `card` prints (`ENCHANT`).
    pub fn enchant(card: CardId) -> AbilityRef {
        AbilityRef { card, index: AbilityRef::ENCHANT }
    }

    /// The enchant ability `card`'s effects give (`ENCHANT_GIVEN`).
    pub fn enchant_given(card: CardId) -> AbilityRef {
        AbilityRef { card, index: AbilityRef::ENCHANT_GIVEN }
    }

    /// An enchant ability, printed or given.
    pub fn is_enchant(self) -> bool {
        self.index == AbilityRef::ENCHANT || self.index == AbilityRef::ENCHANT_GIVEN
    }

    pub fn miracle(card: CardId) -> AbilityRef {
        AbilityRef { card, index: AbilityRef::MIRACLE }
    }

    pub fn is_miracle(self) -> bool {
        self.index == AbilityRef::MIRACLE
    }

    pub fn madness(card: CardId) -> AbilityRef {
        AbilityRef { card, index: AbilityRef::MADNESS }
    }

    pub fn rebound(card: CardId) -> AbilityRef {
        AbilityRef { card, index: AbilityRef::REBOUND }
    }

    pub fn is_rebound(self) -> bool {
        self.index == AbilityRef::REBOUND
    }

    pub fn is_madness(self) -> bool {
        self.index == AbilityRef::MADNESS
    }

    pub fn delayed(card: CardId, index: u8) -> AbilityRef {
        AbilityRef { card, index: AbilityRef::DELAYED + index }
    }

    pub fn is_delayed(self) -> bool {
        self.index >= AbilityRef::DELAYED && self.as_rule().is_none()
    }

    /// The `place`th of `card`'s rules beside its abilities (`RULE`).
    pub fn rule(card: CardId, place: usize) -> AbilityRef {
        debug_assert!(place < Self::RULES as usize);
        AbilityRef { card, index: Self::RULE + place as u8 }
    }

    /// No rule of `card`: what `cantrip_api::CardTable::rule` names a rule the card doesn't list by, rather than another's
    /// place. Past `RULE`'s band and below a spell's `u8::MAX`, it is no ability (`CardTable::ability` answers it with one
    /// that does nothing).
    pub fn no_rule(card: CardId) -> AbilityRef {
        AbilityRef { card, index: Self::RULE + Self::RULES }
    }

    /// Which of its card's rules beside its abilities this names (`RULE`), if it names one.
    pub fn as_rule(self) -> Option<usize> {
        self.band(Self::RULE, Self::RULES)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The mana one payment spent from one source, or one activation made, counts each kind in 32 bits (CR 106.3): Gaea's
    /// Cradle over three hundred creatures makes 300 green at once, and that is what is recorded, not 255.
    #[test]
    fn a_mana_tally_counts_each_kind_past_a_byte() {
        let mut tally = ManaTally::default();
        tally.add(Mana::G, 200);
        tally.add(Mana::G, 100);
        tally.add(Mana::C, 70_000);
        assert_eq!((tally.get(Mana::G), tally.get(Mana::C), tally.total()), (300, 70_000, 70_300));
        let mut pool = ManaPool::default();
        pool.0[Mana::R as usize] = 1_000_000;
        assert_eq!(ManaTally::of(pool).get(Mana::R), 1_000_000);
        assert!(!ManaTally::of(pool).is_empty());
    }

    /// A cost with one of every kind of symbol and part: {X}{2}{S}{W}{U}{B}{R}{G}{C}{W/U}{C/G}{2/W}{2/G}{W/P}{G/P}{G/U/P},
    /// every field of `ManaCost` not zero but X's restriction.
    fn every_kind() -> ManaCost {
        let mut c = ManaCost { generic: 2, snow: 1, symbols: [1; 6], twobrid: [1, 0, 0, 0, 1], phyrexian: [1, 0, 0, 0, 1], x: 1, ..ManaCost::ZERO };
        c.hybrid = Hybrids::of(&[(Mana::W, Mana::U), (Mana::C, Mana::G)]);
        c.hybrid_phyrexian[9] = 1;
        c
    }

    /// CR 601.2f: a total is every symbol of each cost added - colored, generic, snow, {X}, hybrid, monocolored hybrid,
    /// Phyrexian and hybrid Phyrexian alike - whatever the cost; `plus` and `times` name every field, so this covers each.
    #[test]
    fn a_cost_added_or_paid_over_keeps_every_kind_of_symbol() {
        let one = every_kind();
        let two = one.plus(&one);
        assert_eq!(
            (two.generic, two.snow, two.symbols, two.twobrid, two.phyrexian, two.x, two.hybrid_phyrexian[9]),
            (4, 2, [2; 6], [2, 0, 0, 0, 2], [2, 0, 0, 0, 2], 2, 2)
        );
        assert_eq!((two.hybrid.count((Mana::W, Mana::U)), two.hybrid.count((Mana::C, Mana::G)), two.hybrid.len()), (2, 2, 4));
        assert_eq!(two.mana_value(), 2 * one.mana_value());
        assert_eq!(one.times(2), Some(two), "paid twice is added to itself");
        assert_eq!(one.times(1), Some(one));
        assert_eq!(one.times(0).map(|c| c.mana_value()), Some(0));
        assert_eq!(ManaCost::ZERO.plus(&one), one);
        assert_eq!(one.plus(&ManaCost::ZERO), one);
        // Each part alone, added to nothing, is itself: no field is dropped.
        let parts = [
            ManaCost { generic: 1, ..ManaCost::ZERO },
            ManaCost { snow: 1, ..ManaCost::ZERO },
            ManaCost { symbols: [0, 0, 0, 0, 0, 1], ..ManaCost::ZERO },
            ManaCost { hybrid: Hybrids::of(&[(Mana::B, Mana::R)]), ..ManaCost::ZERO },
            ManaCost { twobrid: [0, 1, 0, 0, 0], ..ManaCost::ZERO },
            ManaCost { phyrexian: [0, 0, 1, 0, 0], ..ManaCost::ZERO },
            ManaCost { x: 1, ..ManaCost::ZERO },
            ManaCost { hybrid_phyrexian: [0, 0, 0, 1, 0, 0, 0, 0, 0, 0], ..ManaCost::ZERO },
        ];
        for part in parts {
            assert_eq!(ManaCost::ZERO.plus(&part), part, "{part:?}");
            assert_eq!(part.plus(&part), part.times(2).expect("fits"), "{part:?}");
        }
        // X's part restricted stays X's, the other cost's generic mana not (CR 107.3, 601.2f).
        let black_x = ManaCost::ZERO.plus_x(3, XMana::only(Mana::B));
        let total = black_x.plus(&ManaCost { generic: 2, ..ManaCost::ZERO });
        assert_eq!((total.generic, total.x_part(), total.plain_generic()), (5, 3, 2));
        let total = ManaCost { generic: 2, ..ManaCost::ZERO }.plus(&black_x);
        assert_eq!((total.generic, total.x_part(), total.plain_generic()), (5, 3, 2));
    }

    /// CR 107.3c: "{X}, where X is 3" is one {X} symbol at 3, which no one announces - a cost that contains {X} - paid as the
    /// {3} it comes to and written so; costs to attack add up with their X defined. A cost whose X is not defined reads and
    /// hashes as it did before the bit was kept.
    #[test]
    fn an_x_the_text_defines_is_one_symbol_at_that_x() {
        let three = ManaCost::defined_x(3);
        assert_eq!((three.generic, three.x, three.x_defined, three.mana_value()), (3, 1, true, 3));
        assert_eq!(three.comes_to(), ManaCost { generic: 3, ..ManaCost::ZERO });
        assert_eq!(ManaCost::defined_x(0).comes_to(), ManaCost::ZERO, "X 0 is still a cost with {{X}} until it is paid");
        assert_eq!(three.to_string(), "{3}");
        assert_eq!(ManaCost { generic: 3, x: 1, ..ManaCost::ZERO }.to_string(), "{X}{3}");
        let two = three.plus(&ManaCost::defined_x(2));
        assert_eq!((two.generic, two.x, two.x_defined), (5, 2, true));
        assert_eq!(three.times(2), Some(ManaCost::defined_x(3).plus(&three)));
        // Its words and its hash name the bit only where it is set.
        let undefined = ManaCost { generic: 3, x: 1, ..ManaCost::ZERO };
        assert!(!format!("{undefined:?}").contains("x_defined") && format!("{three:?}").contains("x_defined: true"));
        let hash = |c: &ManaCost| {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            c.hash(&mut h);
            h.finish()
        };
        let derived = {
            use std::hash::{Hash, Hasher};
            let ManaCost { generic, snow, symbols, hybrid, twobrid, phyrexian, x, x_mana, not_x, hybrid_phyrexian, x_defined: _ } = undefined;
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (generic, snow, symbols, hybrid, twobrid, phyrexian, x, x_mana, not_x, hybrid_phyrexian).hash(&mut h);
            h.finish()
        };
        assert_eq!(hash(&undefined), derived, "as the derived hash had it");
        assert_ne!(hash(&undefined), hash(&ManaCost { x_defined: true, ..undefined }));
    }

    /// CR 702.33c: a multikicker {W/U} kicked any number of times is that many hybrid symbols, each payable with either color -
    /// seven, past the six a cost once held, and three hundred, past a byte. Only a count kept in a byte past 255 is refused,
    /// never cut down.
    #[test]
    fn a_hybrid_symbol_paid_over_is_counted_whatever_the_number() {
        let kicker = ManaCost { hybrid: Hybrids::of(&[(Mana::W, Mana::U)]), ..ManaCost::ZERO };
        let base = ManaCost { generic: 1, symbols: [1, 1, 0, 0, 0, 0], ..ManaCost::ZERO };
        for n in [0, 1, 2, 6, 7, 300] {
            let total = base.plus(&kicker.times(n).expect("fits"));
            assert_eq!(total.hybrid.len(), n, "kicked {n} times");
            assert_eq!(total.mana_value(), 3 + n);
            assert_eq!(total.symbols_of(Color::White), 1 + n, "each is white and blue (CR 107.4e)");
            assert_eq!((0..n).fold(base, |t, _| t.plus(&kicker)), total, "added one by one");
        }
        let seven = kicker.times(7).expect("fits");
        assert_eq!(seven.to_string(), "{W/U}{W/U}{W/U}{W/U}{W/U}{W/U}{W/U}");
        assert_eq!(format!("{:?}", seven.hybrid), format!("{:?}", vec![Some((Mana::W, Mana::U)); 7]));
        let g = ManaCost { symbols: [0, 0, 0, 0, 1, 0], ..ManaCost::ZERO };
        assert_eq!(g.times(300).map(|c| c.symbols[Mana::G as usize]), Some(300), "past a byte");
        assert!(ManaCost { x: 2, ..ManaCost::ZERO }.times(128).is_none(), "256 {{X}} symbols don't fit their byte");
        assert!(ManaCost { hybrid_phyrexian: [1, 0, 0, 0, 0, 0, 0, 0, 0, 0], ..ManaCost::ZERO }.times(256).is_none());
    }

    /// The hybrid symbols keep the order their kinds came in (a printed cost's: Leyline of the Guildpact's
    /// {G/W}{G/U}{B/G}{R/G}), and a cost of six or fewer is written as its six slots always were.
    #[test]
    fn hybrid_symbols_keep_their_order_and_their_words() {
        let leyline = Hybrids::of(&[(Mana::G, Mana::W), (Mana::G, Mana::U), (Mana::B, Mana::G), (Mana::R, Mana::G)]);
        assert_eq!(leyline.iter().collect::<Vec<_>>(), [(Mana::G, Mana::W), (Mana::G, Mana::U), (Mana::B, Mana::G), (Mana::R, Mana::G)]);
        assert_eq!(
            format!("{leyline:?}"),
            format!("{:?}", [Some((Mana::G, Mana::W)), Some((Mana::G, Mana::U)), Some((Mana::B, Mana::G)), Some((Mana::R, Mana::G)), None, None])
        );
        assert_eq!(format!("{:?}", Hybrids::NONE), format!("{:?}", [None::<(Mana, Mana)>; 6]));
        // Either order of a pair is the one kind, written as the rules write it.
        assert_eq!(Hybrids::of(&[(Mana::U, Mana::W)]), Hybrids::of(&[(Mana::W, Mana::U)]));
        let mut h = leyline;
        assert!(h.remove((Mana::B, Mana::G)));
        assert!(!h.remove((Mana::B, Mana::G)));
        assert_eq!(h.iter().collect::<Vec<_>>(), [(Mana::G, Mana::W), (Mana::G, Mana::U), (Mana::R, Mana::G)]);
        assert_eq!(h.get(2), Some((Mana::R, Mana::G)));
        assert_eq!(h.get(3), None);
        // A cost of every kind holds them all.
        let all = Hybrids::of(&HYBRID);
        assert_eq!((all.len(), all.plus(&all).len()), (15, 30));
        assert!(HYBRID.iter().all(|&pair| all.plus(&all).count(pair) == 2));
        let mut cost = ManaCost::ZERO;
        cost.add_hybrid((Mana::G, Mana::G));
        assert_eq!((cost.symbols[Mana::G as usize], cost.hybrid.len()), (1, 0), "either of one type is that type's");
    }

    /// The words of a whole cost with hybrid symbols - what a label holding one (`Label::ReductionOrder`) carries to the
    /// AI by its name - written out as the six slots wrote them before #3718, so the trained model reads the same words.
    #[test]
    fn a_hybrid_cost_is_written_in_the_words_its_six_slots_had() {
        let finks = ManaCost { generic: 1, hybrid: Hybrids::of(&[(Mana::G, Mana::W), (Mana::G, Mana::W)]), ..ManaCost::ZERO };
        assert!(format!("{finks:?}").contains("symbols: [0, 0, 0, 0, 0, 0], hybrid: [Some((G, W)), Some((G, W)), None, None, None, None], twobrid: [0, 0, 0, 0, 0],"), "{finks:?}");
        let leyline = ManaCost { hybrid: Hybrids::of(&[(Mana::G, Mana::W), (Mana::G, Mana::U), (Mana::B, Mana::G), (Mana::R, Mana::G)]), ..ManaCost::ZERO };
        assert!(format!("{leyline:?}").contains("hybrid: [Some((G, W)), Some((G, U)), Some((B, G)), Some((R, G)), None, None],"), "{leyline:?}");
    }

    /// What a text with `text`'s words reads each of them as under `changes`, made in that timestamp order (`ordered`).
    fn read_under(text: &[Word], changes: &[(Word, Word)]) -> Vec<Word> {
        let set = text.iter().fold(WordSet::NONE, |s, &w| s.with(w));
        let words = Words::NONE.ordered(set, changes);
        text.iter().map(|&w| words.word(w)).collect()
    }

    /// CR 613.7, 613.8a(b): text changes chain whichever order they came in; a loop of two changes of one word applies the
    /// earlier.
    #[test]
    fn text_changes_of_a_word_apply_by_dependency() {
        let (elf, goblin, dragon) = (Word::Subtype(Subtype::Elf), Word::Subtype(Subtype::Goblin), Word::Subtype(Subtype::Dragon));
        assert_eq!(read_under(&[elf], &[(elf, goblin), (goblin, dragon)]), [dragon]);
        assert_eq!(read_under(&[elf], &[(goblin, dragon), (elf, goblin)]), [dragon]);
        assert_eq!(read_under(&[elf], &[(elf, goblin), (elf, dragon)]), [goblin]);
        assert_eq!(read_under(&[elf], &[(elf, goblin), (goblin, elf)]), [elf]);
    }

    /// CR 613.7, 613.8a-c: every chain of two and three changes over the words A, B and C, in every timestamp order, on a text
    /// with A, with B, and with both - what the dependency system makes of each, worked out from the rules: "X -> Y"
    /// depends on "U -> V" when the text has U (so that one does something) and X is U (it would take every X away) or V (it
    /// would make more X); a loop applies in timestamp order, the rest after what they depend on, judged again after each.
    #[test]
    fn every_chain_of_text_changes_reads_as_the_dependency_system_orders_it() {
        let (a, b, c) = (Word::Subtype(Subtype::Elf), Word::Subtype(Subtype::Warrior), Word::Subtype(Subtype::Dragon));
        let (ab, ba, bc, ac) = ((a, b), (b, a), (b, c), (a, c));
        // (changes in timestamp order, the text's words, what each reads as)
        let table: &[(&[(Word, Word)], &[Word], &[Word])] = &[
            // A -> B and B -> A: on a text with one of them, that word goes there and back; with both, each makes more of the
            // other's word, a loop applied in timestamp order, and every word is what the later one makes. No order leaves
            // both words.
            (&[ab, ba], &[a], &[a]),
            (&[ab, ba], &[b], &[b]),
            (&[ab, ba], &[a, b], &[a, a]),
            (&[ba, ab], &[a], &[a]),
            (&[ba, ab], &[b], &[b]),
            (&[ba, ab], &[a, b], &[b, b]),
            // A -> B and B -> C: B -> C waits for A -> B, which makes Bs for it; A -> B never waits. Every word is C.
            (&[ab, bc], &[a], &[c]),
            (&[ab, bc], &[b], &[c]),
            (&[ab, bc], &[a, b], &[c, c]),
            (&[bc, ab], &[a], &[c]),
            (&[bc, ab], &[b], &[c]),
            (&[bc, ab], &[a, b], &[c, c]),
            // A -> B and A -> C: each takes the other's As away, a loop: the earlier changes A.
            (&[ab, ac], &[a], &[b]),
            (&[ab, ac], &[b], &[b]),
            (&[ab, ac], &[a, b], &[b, b]),
            (&[ac, ab], &[a], &[c]),
            (&[ac, ab], &[b], &[b]),
            (&[ac, ab], &[a, b], &[c, b]),
            // A -> B, B -> A and B -> C (Elf -> Warrior, Warrior -> Elf, Warrior -> Dragon), in all six orders. On a text with
            // both words the three are one loop (the first two each make the other's word; the last two each take the other's
            // Bs away) and the earliest applies; what is left is judged again on the text it leaves.
            (&[ab, ba, bc], &[a, b], &[a, a]),
            (&[ab, bc, ba], &[a, b], &[c, c]),
            (&[ba, ab, bc], &[a, b], &[c, c]),
            (&[ba, bc, ab], &[a, b], &[c, c]),
            // B -> C first leaves "A C"; then B -> A waits for A -> B, which makes Bs for it: "B C", then "A C".
            (&[bc, ab, ba], &[a, b], &[a, c]),
            (&[bc, ba, ab], &[a, b], &[a, c]),
            // With A alone, A -> B goes first (the others wait for the Bs it makes), and then B -> A and B -> C, a loop,
            // in timestamp order.
            (&[ab, ba, bc], &[a], &[a]),
            (&[ab, bc, ba], &[a], &[c]),
            (&[ba, ab, bc], &[a], &[a]),
            (&[ba, bc, ab], &[a], &[a]),
            (&[bc, ab, ba], &[a], &[c]),
            (&[bc, ba, ab], &[a], &[c]),
            // With B alone, A -> B waits for B -> A, which is in a loop with B -> C: B ends as C whatever the order.
            (&[ab, ba, bc], &[b], &[c]),
            (&[ab, bc, ba], &[b], &[c]),
            (&[ba, ab, bc], &[b], &[c]),
            (&[ba, bc, ab], &[b], &[c]),
            (&[bc, ab, ba], &[b], &[c]),
            (&[bc, ba, ab], &[b], &[c]),
        ];
        for &(changes, text, expected) in table {
            assert_eq!(read_under(text, changes), expected, "{changes:?} on a text with {text:?}");
        }
        // A cycle A -> B, B -> C, C -> A on a text with A alone. In that order each comes as the one before made its word, and
        // A comes back. A dependency is judged on the text as it stands (CR 613.8a, 613.8c), never on what a chain of
        // changes would make of it later: with C -> A earlier than B -> C, while the text has no B nothing C -> A depends on
        // could give it a C, so it applies first, changing nothing, and A ends as C.
        let ca = (c, a);
        assert_eq!(read_under(&[a], &[ab, bc, ca]), [a]);
        assert_eq!(read_under(&[a], &[ca, bc, ab]), [c]);
        assert_eq!(read_under(&[a], &[bc, ca, ab]), [c]);
        // Changes of words that are no other change's commute: timestamp order, nothing waits.
        let (blue, red) = (Word::Color(Color::Blue), Word::Color(Color::Red));
        assert_eq!(read_under(&[a, blue], &[(blue, red), ab]), [b, red]);
    }

    /// CR 612.1, 613.1c: a color-word chain and a land-type chain order as a creature-type chain does, and the text's words
    /// after them are the words read one by one (`WordSet::read`), as the layers change the type line with them.
    #[test]
    fn color_and_land_type_chains_order_on_the_whole_text() {
        let (black, red) = (Word::Color(Color::Black), Word::Color(Color::Red));
        let text = WordSet::NONE.with(black).with(red);
        // Sleight of Mind black -> red, then red -> black, on "protection from black and from red": both black.
        let words = Words::NONE.ordered(text, &[(black, red), (red, black)]);
        assert_eq!((words.word(black), words.word(red)), (black, black));
        assert_eq!(text.read(&words), WordSet::NONE.with(black));
        let (forest, plains) = (Word::Subtype(Subtype::Forest), Word::Subtype(Subtype::Plains));
        let text = WordSet::NONE.with(forest).with(plains);
        // Magical Hack Plains -> Forest, then Forest -> Plains, on "Sacrifice a Forest or Plains": both Plains.
        let words = Words::NONE.ordered(text, &[(plains, forest), (forest, plains)]);
        assert_eq!((words.word(forest), words.word(plains)), (plains, plains));
        assert_eq!(text.read(&words).subtypes, SubtypeSet::of(&[Subtype::Plains]));
        // Ordered after a token's copiable words, which are its printed text: "Elf" made "Goblin" by the text that made it,
        // then on the token Warrior -> Elf: it is a Goblin Elf, and the copiable change does not apply again to the Elf
        // the later change made.
        let (elf, goblin, warrior) = (Word::Subtype(Subtype::Elf), Word::Subtype(Subtype::Goblin), Word::Subtype(Subtype::Warrior));
        let base = Words::NONE.changed(elf, goblin);
        let printed = WordSet::NONE.with(elf).with(warrior);
        let words = base.ordered(printed.read(&base), &[(warrior, elf)]);
        assert_eq!((words.word(elf), words.word(warrior)), (goblin, elf));
    }

    /// CR 612.1: a change of a word to itself changes nothing - the text is as it was, printed if it was - and around other
    /// changes every word reads as it would without it. A change and its reverse take the first word back to itself
    /// (CR 613.8a-b); a change and one of the word it makes take both words to the last.
    #[test]
    fn a_change_of_a_word_to_itself_is_no_change() {
        let (elf, goblin, dragon) = (Word::Subtype(Subtype::Elf), Word::Subtype(Subtype::Goblin), Word::Subtype(Subtype::Dragon));
        let (blue, red) = (Word::Color(Color::Blue), Word::Color(Color::Red));
        assert_eq!(Words::NONE.changed(elf, elf), Words::NONE);
        assert!(Words::NONE.changed(blue, blue).is_printed());
        let one = Words::NONE.changed(elf, goblin);
        assert_eq!(one.changed(goblin, goblin), one);
        assert_eq!(one.changed(elf, elf), one);
        assert_eq!(Words::NONE.changed(goblin, goblin).changed(elf, goblin), one);
        assert_eq!(Words::NONE.then(Words::NONE.changed(dragon, dragon)), Words::NONE);
        // Past the inline changes, a change to itself is not interned either.
        let chain = [Subtype::Elf, Subtype::Goblin, Subtype::Dragon, Subtype::Merfolk, Subtype::Zombie, Subtype::Vampire].map(Word::Subtype);
        let five = chain.windows(2).fold(Words::NONE, |w, pair| w.changed(pair[0], pair[1]));
        assert_eq!(five.changed(red, red), five);
        assert_eq!(five.word(elf), chain[5]);
        // A -> B then B -> A, in that order on the text: A and B both read A, and C is untouched. It is the order on a text
        // that says both (a dependency loop, CR 613.8b, `ordered`); on a text with B alone they apply the other way round.
        let there_and_back = Words::NONE.changed(elf, goblin).changed(goblin, elf);
        assert_eq!((there_and_back.word(elf), there_and_back.word(goblin), there_and_back.word(dragon)), (elf, elf, dragon));
        let both = WordSet::NONE.with(elf).with(goblin);
        assert_eq!(Words::NONE.ordered(both, &[(elf, goblin), (goblin, elf)]), there_and_back);
        let goblin_alone = Words::NONE.ordered(WordSet::NONE.with(goblin), &[(elf, goblin), (goblin, elf)]);
        assert_eq!(goblin_alone.word(goblin), goblin);
        assert_eq!(goblin_alone, Words::NONE.changed(goblin, elf).changed(elf, goblin));
        // A -> B then B -> C: A and B both read C.
        let chained = Words::NONE.changed(elf, goblin).changed(goblin, dragon);
        assert_eq!((chained.word(elf), chained.word(goblin), chained.word(dragon)), (dragon, dragon, dragon));
        assert_eq!(chained.changed(dragon, dragon), chained);
    }

    /// #3853: words in four bytes (`WordsKey`) give back the words they were made from, every change of them, inline or
    /// interned: printed words are `PRINTED`, equal words one key, other words another.
    #[test]
    fn a_words_key_gives_back_its_words() {
        assert_eq!(std::mem::size_of::<WordsKey>(), 4);
        assert_eq!(Words::NONE.key(), WordsKey::PRINTED);
        assert_eq!(WordsKey::PRINTED.words(), Words::NONE);
        let chain = [Subtype::Elf, Subtype::Goblin, Subtype::Dragon, Subtype::Merfolk, Subtype::Zombie, Subtype::Vampire, Subtype::Wizard].map(Word::Subtype);
        let changed = |n: usize| chain.windows(2).take(n).fold(Words::NONE, |w, pair| w.changed(pair[0], pair[1]));
        for n in 1..=6 {
            let words = changed(n);
            assert_eq!(words.key().words(), words, "{n} changes");
            assert_eq!(words.key(), changed(n).key(), "the same changes, one key");
            assert_ne!(words.key(), changed(n - 1).key());
        }
        let color = Words::NONE.changed(Word::Color(Color::Green), Word::Color(Color::Blue));
        assert_eq!(color.key().words().color(Color::Green), Color::Blue);
    }

    /// CR 612.1, 613.7: every text change an object gets is kept, however many: six changes chained one after another
    /// take "Elf" through all six, and the same changes made again are the same words.
    #[test]
    fn every_text_change_is_kept() {
        let chain = [Subtype::Elf, Subtype::Goblin, Subtype::Dragon, Subtype::Merfolk, Subtype::Zombie, Subtype::Vampire, Subtype::Wizard].map(Word::Subtype);
        let changed = |n: usize| chain.windows(2).take(n).fold(Words::NONE, |w, pair| w.changed(pair[0], pair[1]));
        let six = changed(6);
        assert_eq!(six.word(chain[0]), chain[6], "the sixth change applies");
        assert_eq!(six.word(chain[5]), chain[6]);
        assert_eq!(changed(5).word(chain[0]), chain[5]);
        assert_eq!(six, changed(6), "the same changes are the same words");
        assert_ne!(six, changed(5));
        let hash = |w: Words| {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            w.hash(&mut h);
            h.finish()
        };
        assert_eq!(hash(six), hash(changed(6)));
        // The hash is the changes', never the place of their list in the process's table, which depends on what was
        // interned first: the same in every process and run.
        let pairs: Vec<(Word, Word)> = chain.windows(2).map(|pair| (pair[0], pair[1])).collect();
        let slice_hash = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            pairs.as_slice().hash(&mut h);
            h.finish()
        };
        assert_eq!(hash(six), slice_hash, "a list of changes hashes as the changes");
        let three_hash = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            pairs[..3].hash(&mut h);
            h.finish()
        };
        assert_eq!(hash(changed(3)), three_hash, "changes held inline hash as the changes too");
        assert_eq!(Words::NONE.then(six), six);
        // Four changes fill the inline ones and a fifth is the first interned: the two lists are told apart, and each hashes as
        // its changes. The same list reached another way (two changes, then the other four after them) is the same words.
        assert_ne!(changed(4), changed(5));
        let slice = |n: usize| {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            pairs[..n].hash(&mut h);
            h.finish()
        };
        assert_eq!((hash(changed(4)), hash(changed(5))), (slice(4), slice(5)));
        let rest = pairs[2..].iter().fold(Words::NONE, |w, &(from, to)| w.changed(from, to));
        assert_eq!(changed(2).then(rest), six, "the same list by another route");
        assert_eq!(hash(changed(2).then(rest)), hash(six));
        assert!(!six.is_printed() && Words::NONE.is_printed());
    }

    /// CR 609.4b: paid as though mana were of any color, {1}{R}{R/G}{C}{X} is paid as {3}{C}{X} - the colored and hybrid
    /// symbols by any mana, the {C} by colorless only - and its mana value is unchanged.
    #[test]
    fn a_cost_paid_with_any_color_keeps_its_colorless_symbol() {
        let mut cost = ManaCost { generic: 1, x: 1, ..ManaCost::ZERO };
        cost.symbols[Mana::R as usize] = 1;
        cost.symbols[Mana::C as usize] = 1;
        cost.hybrid = Hybrids::of(&[(Mana::R, Mana::G)]);
        let paid = cost.paid_with_any_color();
        assert_eq!(paid.generic, 3);
        assert_eq!(paid.symbols, [0, 0, 0, 0, 0, 1]);
        assert!(paid.hybrid.is_empty());
        assert_eq!(paid.x, 1);
        assert_eq!(paid.mana_value(), cost.mana_value());
    }

    /// CR 609.4b: paid with mana of any type, {1}{R}{R/G}{C}{X}{B/P} is paid as {4}{X}{B/P} - the colored, hybrid and {C}
    /// symbols by any mana - keeping the {X} and the Phyrexian symbol's 2-life choice, and its mana value unchanged.
    #[test]
    fn a_cost_paid_with_any_type_keeps_its_x_and_phyrexian_symbols() {
        let mut cost = ManaCost { generic: 1, x: 1, ..ManaCost::ZERO };
        cost.symbols[Mana::R as usize] = 1;
        cost.symbols[Mana::C as usize] = 1;
        cost.hybrid = Hybrids::of(&[(Mana::R, Mana::G)]);
        cost.phyrexian[Color::Black as usize] = 1;
        let paid = cost.paid_with_any_type();
        assert_eq!(paid.generic, 4);
        assert_eq!(paid.symbols, [0; 6]);
        assert!(paid.hybrid.is_empty());
        assert_eq!((paid.x, paid.phyrexian), (1, cost.phyrexian));
        assert_eq!(paid.mana_value(), cost.mana_value());
    }

    /// CR 107.4e, 202.3f, 202.2d: {2/W}{2/B}{2/G} (Kin-Tree Severance) has mana value 6 and is white, black and green; {C/W}
    /// is a hybrid symbol of colorless and white, mana value 1. Announced (CR 601.2b) with the {2/B} paid as {2}, it is
    /// {2}{W}{G}; paid with mana of any type, each {2/W} is one mana.
    #[test]
    fn a_monocolored_hybrid_symbol_counts_two_and_is_its_color() {
        let mut cost = ManaCost::ZERO;
        cost.twobrid[Color::White as usize] = 1;
        cost.twobrid[Color::Black as usize] = 1;
        cost.twobrid[Color::Green as usize] = 1;
        assert_eq!(cost.mana_value(), 6);
        assert_eq!(cost.colors(), ColorSet::NONE.with(Color::White).with(Color::Black).with(Color::Green));
        assert_eq!(cost.to_string(), "{2/W}{2/B}{2/G}");
        let mut paid = ManaCost { generic: 2, ..ManaCost::ZERO };
        paid.symbols[Mana::W as usize] = 1;
        paid.symbols[Mana::G as usize] = 1;
        assert_eq!(cost.with_twobrids_paid(&[false, true, false]), paid);
        assert_eq!(cost.paid_with_any_type(), ManaCost { generic: 3, ..ManaCost::ZERO });
        assert_eq!(cost.paid_with_any_color(), ManaCost { generic: 3, ..ManaCost::ZERO });
        let colorless_white = ManaCost { hybrid: Hybrids::of(&[(Mana::C, Mana::W)]), ..ManaCost::ZERO };
        assert_eq!((colorless_white.mana_value(), colorless_white.colors()), (1, ColorSet::NONE.with(Color::White)));
        assert_eq!(colorless_white.to_string(), "{C/W}");
    }

    /// CR 122.1: every kind of counter is named once, as Oracle text writes it, and the scenario dump's token for it is its
    /// own: a kind added at the end (Cyclopean Tomb's mire counter) takes the next index and clashes with none before it.
    #[test]
    fn every_counter_kind_has_its_own_name_and_token() {
        for (i, kind) in CounterKind::ALL.into_iter().enumerate() {
            assert_eq!(kind as usize, i, "{kind:?} sits at its index");
            for other in &CounterKind::ALL[..i] {
                assert_ne!(kind.name(), other.name());
                assert_ne!(kind.token(), other.token());
            }
        }
        assert_eq!((CounterKind::Mire.name(), CounterKind::Mire.token()), ("mire", "Mire"));
    }
}

/// A length as a `u32` count: exactly, or past `u32::MAX` that many and no more. A count of things that happen - objects
/// (every one made by an event or dealt), targets and candidates (each a different object or player, CR 115.3), cards
/// chosen, entries of the game's lists - is bounded between frames by the most events a game records before it is a draw
/// (`MAX_GAME_EVENTS`, 2^21; `docs/rules-exceptions.md`, RX-1), which is checked between frames; within one frame, only by
/// memory. The saturation is there so that no length is ever wrapped into a different, wrong count.
pub fn count_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod count_tests {
    #[test]
    fn a_count_past_u32_stops_at_its_bound() {
        assert_eq!(super::count_u32(300), 300);
        assert_eq!(super::count_u32(u32::MAX as usize), u32::MAX);
        assert_eq!(super::count_u32(usize::MAX), u32::MAX);
    }
}


#[cfg(test)]
mod carrion_counter_tests {
    use super::*;
    #[test]
    fn published_counter_ids_survive_foundation_composition() {
        // Published IDs are a raw observation contract, independent of private prototype order.
        for (kind, id) in [
            (CounterKind::Pupa, 58), (CounterKind::Matrix, 59), (CounterKind::Scream, 60),
            (CounterKind::Vitality, 61), (CounterKind::Fire, 62), (CounterKind::Conqueror, 63),
            (CounterKind::Film, 64), (CounterKind::Peace, 65), (CounterKind::Mire, 66),
        ] {
            assert_eq!(kind as usize, id);
        }
        for (index, kind) in CounterKind::ALL.iter().enumerate() {
            assert_eq!(*kind as usize, index);
        }
    }

    #[test]
    fn carrion_is_a_distinct_named_counter_with_an_appended_dense_id() {
        let carrion = CounterKind::ALL.iter().copied().find(|kind| kind.name() == "carrion").expect("Osai Vultures uses carrion counters");
        assert_eq!(carrion as usize, 81);
        assert_eq!(carrion.token(), "Carrion");
        assert_ne!(carrion, CounterKind::Corpse);
        assert_eq!(CounterKind::ALL[carrion as usize], carrion);
        assert_eq!(CounterKind::Music as usize, 90);
        assert_eq!(CounterKind::Film as usize, 64);
        assert_eq!(CounterKind::Peace as usize, 65);
        assert_eq!(CounterKind::Vow as usize, 91);
        assert_eq!(CounterKind::Revival as usize, 95);
        assert_eq!(CounterKind::Stash as usize, 96);
        assert_eq!(CounterKind::Divinity as usize, 97);
        assert_eq!(CounterKind::Sleight as usize, 98);
        assert_eq!(CounterKind::Cube as usize, 99);
        assert_eq!(CounterKind::Glyph as usize, 100);
        assert_eq!(CounterKind::Possession as usize, 101);
        assert_eq!(CounterKind::Pin as usize, 102);
        assert_eq!(CounterKind::Nest as usize, 103);
        assert_eq!(CounterKind::Bloodstain as usize, 104);
        assert_eq!(CounterKind::Bore as usize, 105);
        assert_eq!(CounterKind::Coin as usize, 106);
        assert_eq!(CounterKind::Dread as usize, 107);
        assert_eq!(CounterKind::Impostor as usize, 108);
        assert_eq!(CounterKind::Landmark as usize, 109);
        assert_eq!(CounterKind::Loot as usize, 110);
        assert_eq!(CounterKind::Point as usize, 111);
        assert_eq!(CounterKind::Skewer as usize, 112);
        assert_eq!(CounterKind::Supply as usize, 113);
        assert_eq!(CounterKind::Unlock as usize, 114);
        assert_eq!(CounterKind::Bait as usize, 115);
        assert_eq!(CounterKind::Gold as usize, 116);
        assert_eq!(CounterKind::Bloodline as usize, 117);
        assert_eq!(CounterKind::COUNT, 118);
        assert!(!CounterKind::POWER_TOUGHNESS.iter().any(|(kind, _, _)| *kind == carrion));
    }
    #[test]
    fn the_doom_counter_name_appends_without_changing_existing_ids() {
        assert_eq!(CounterKind::Music as u8, 90);
        for (kind, id, name, token) in [(CounterKind::Doom, 92, "doom", "Doom"), (CounterKind::Intervention, 93, "intervention", "Intervention"), (CounterKind::Hunger, 94, "hunger", "Hunger"), (CounterKind::Sleight, 98, "sleight", "Sleight"), (CounterKind::Cube, 99, "cube", "Cube"), (CounterKind::Glyph, 100, "glyph", "Glyph"), (CounterKind::Pin, 102, "pin", "Pin")] {
            assert_eq!(kind as usize, id);
            assert_eq!(CounterKind::ALL[id], kind);
            assert_eq!(kind.name(), name);assert_eq!(kind.token(), token);
            assert!(!CounterKind::POWER_TOUGHNESS.iter().any(|(k, _, _)| *k == kind));
        }
    }

}

#[cfg(test)]
mod landwalk_keyword_tests {
    use super::*;

    #[test]
    fn published_keyword_id_and_appended_landwalk_ids_are_distinct() {
        assert_eq!(Keyword::AssignsDamageByToughness as u8, 60);
        for (offset, keyword) in [Keyword::SnowPlainswalk, Keyword::SnowIslandwalk, Keyword::SnowSwampwalk,
            Keyword::SnowMountainwalk, Keyword::SnowForestwalk, Keyword::SnowLandwalk, Keyword::Desertwalk].into_iter().enumerate() {
            assert_eq!(keyword as usize, 62 + offset);
        }
    }

    #[test]
    fn effect_references_include_the_corresponding_snow_variant_without_changing_raw_membership() {
        let cases = [
            (Keyword::Plainswalk, Keyword::SnowPlainswalk, Subtype::Plains),
            (Keyword::Islandwalk, Keyword::SnowIslandwalk, Subtype::Island),
            (Keyword::Swampwalk, Keyword::SnowSwampwalk, Subtype::Swamp),
            (Keyword::Mountainwalk, Keyword::SnowMountainwalk, Subtype::Mountain),
            (Keyword::Forestwalk, Keyword::SnowForestwalk, Subtype::Forest),
        ];
        for (ordinary, snow, ty) in cases {
            assert_eq!(ordinary.snow_landwalk(), Some(snow));
            let set = Keywords::of(&[snow]);
            assert!(set.matches(ordinary));
            assert!(set.has(snow));
            assert!(!set.has(ordinary));
            assert!(!Keywords::of(&[ordinary]).has(snow));
            for (other, _, other_ty) in cases {
                assert_eq!(set.matches(other), ty == other_ty);
            }
            assert!(!set.matches(Keyword::SnowLandwalk), "snow landwalk is a distinct ability");
        }
        assert!(!Keywords::NONE.has_landwalk());
        assert!(!Keywords::of(&[Keyword::Flying]).has_landwalk());
        for walk in Keyword::ALL_LANDWALKS {
            assert!(Keywords::of(&[walk]).has_landwalk());
            assert!(Keywords::LANDWALKS.has(walk));
        }
        assert_eq!(Keywords::LANDWALKS.0.count_ones(), 37);
        assert_eq!(Keywords::of(&[Keyword::Flying]).for_effect(), Keywords::of(&[Keyword::Flying]));
    }

    /// CR 702.14c, 205.3i: every land type has its snow landwalk, a distinct ability that is a landwalk.
    #[test]
    fn every_land_type_has_one_snow_landwalk() {
        let mut seen = Keywords::NONE;
        for land_type in SubtypeSet::LAND_TYPES.iter() {
            let walk = Keyword::snow_landwalk_of(land_type).expect("a snow landwalk for each land type");
            assert!(!seen.has(walk), "{land_type:?} shares its snow landwalk");
            assert!(Keywords::LANDWALKS.has(walk));
            seen = seen.with(walk);
        }
        assert_eq!(seen.0.count_ones(), 17);
        assert_eq!(Keyword::snow_landwalk_of(Subtype::Island), Some(Keyword::SnowIslandwalk));
        assert_eq!(Keyword::snow_landwalk_of(Subtype::Elf), None);
    }

    /// CR 702.14c, 205.3i: every land type has its landwalk, a distinct ability that is a landwalk and no snow landwalk.
    #[test]
    fn every_land_type_has_one_landwalk() {
        let mut seen = Keywords::NONE;
        for land_type in SubtypeSet::LAND_TYPES.iter() {
            let walk = Keyword::landwalk_of(land_type).expect("a landwalk for each land type");
            assert!(!seen.has(walk), "{land_type:?} shares its landwalk");
            assert!(Keywords::LANDWALKS.has(walk));
            assert_ne!(Some(walk), Keyword::snow_landwalk_of(land_type));
            seen = seen.with(walk);
        }
        assert_eq!(seen.0.count_ones(), 17);
        for (walk, land_type) in Keyword::LANDWALKS {
            assert_eq!(Keyword::landwalk_of(land_type), Some(walk), "the basic landwalks are the same keywords");
        }
        assert_eq!(Keyword::landwalk_of(Subtype::Desert), Some(Keyword::Desertwalk));
        assert_eq!(Keyword::landwalk_of(Subtype::Elf), None);
    }
}
