//! What a question read of the position (docs/payment-design.md, "The offer"). A condition, a static ability or any other
//! function of a card's is asked under `noting`, and what it was shown comes back as a `Note`: if an act writes none of that,
//! the act can't change the answer.
//!
//! Card code reads the position through `Seen`, which is the state with the names it may be read by. **A name placed here
//! notes what it gives out; every other goes through `Deref` and notes everything**, so a read nobody placed is taken to be
//! of the whole position, never of nothing. The one unsafe mistake is a name placed here that notes less than it gives out:
//! each has its test in `seen_tests.rs`.
//!
//! None of it is game state: it is kept by thread while a question is asked, and nothing of it is journalled, hashed, saved
//! or sent. Nothing is noted unless something asks (`noting`), and then a read costs one look at a counter.

use std::cell::{Cell, RefCell, UnsafeCell};
use std::mem::{MaybeUninit, offset_of};
use std::panic::Location;

use crate::*;

/// Parts of the position as a whole, apart from its objects: a set of them, a bit each.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Facets(u128);

impl Facets {
    pub const NONE: Facets = Facets(0);
    /// Anything at all: what a read that isn't placed notes.
    pub const EVERYTHING: Facets = Facets(1);
    /// The turn, its step, and who is still in the game. Noted by nothing and part of every `Note` (`Note::changed_by`): they are
    /// read without a call that could note it (`Seen::turn`), so an act that writes them must be taken to change every answer.
    pub const TURN: Facets = Facets(1 << 1);
    /// The events of the game so far (`Query::history`).
    pub const HISTORY: Facets = Facets(1 << 2);
    /// Which continuous effects there are, which objects' static abilities function, and the timestamps both apply in order
    /// of: the rules an object's characteristics are worked out by (`GameState::effects`, `GameState::static_sources`). An act
    /// writes it where it makes or ends an effect, moves an object that has a static ability to or from where that functions,
    /// gives one a new timestamp, or puts a hone counter on something or takes it off (CR 122.1j).
    pub const RULES: Facets = Facets(1 << 3);
    /// The stack and everything about the items on it and those that have left it.
    pub const STACK: Facets = Facets(1 << 4);
    /// The attacking and blocking creatures and who blocks whom (CR 506.3, 509.1). An act writes it where it takes one of them
    /// off the battlefield or out of combat.
    pub const COMBAT: Facets = Facets(1 << 6);
    /// Which creatures are paired (CR 702.95b).
    pub const PAIRS: Facets = Facets(1 << 5);

    /// Which objects are in `zone`, and in what order.
    pub fn zone(zone: Zone) -> Facets {
        let own = |first: u32| Facets(1 << (first + zone.player.index() as u32));
        match zone.kind() {
            ZoneKind::Battlefield => Facets(1 << 8),
            ZoneKind::Command => Facets(1 << 9),
            ZoneKind::PhasedOut => Facets(1 << 10),
            ZoneKind::Stack => Facets::STACK,
            ZoneKind::Library => own(16),
            ZoneKind::Hand => own(24),
            ZoneKind::Graveyard => own(32),
            ZoneKind::Exile => own(40),
            ZoneKind::Sideboard => own(48),
            // Nothing asks which objects are nowhere.
            ZoneKind::Gone => Facets::EVERYTHING,
        }
    }

    /// A player's life total.
    pub fn life(p: PlayerId) -> Facets {
        Facets(1 << (56 + p.index()))
    }

    /// Everything else about a player: their mana, counters and designations.
    pub fn player(p: PlayerId) -> Facets {
        Facets(1 << (64 + p.index()))
    }

    pub const fn and(self, more: Facets) -> Facets {
        Facets(self.0 | more.0)
    }

    pub const fn meets(self, other: Facets) -> bool {
        self.0 & other.0 != 0
    }
}

impl std::fmt::Debug for Facets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut names = f.debug_set();
        for bit in (0..128).filter(|&b| self.0 & (1 << b) != 0) {
            let seat = bit % 8;
            let name = match bit {
                0 => "everything".to_string(),
                1 => "turn".into(),
                2 => "history".into(),
                3 => "rules".into(),
                4 => "stack".into(),
                5 => "pairs".into(),
                6 => "combat".into(),
                8 => "battlefield".into(),
                9 => "command".into(),
                10 => "phased out".into(),
                16..24 => format!("library {seat}"),
                24..32 => format!("hand {seat}"),
                32..40 => format!("graveyard {seat}"),
                40..48 => format!("exile {seat}"),
                48..56 => format!("sideboard {seat}"),
                56..64 => format!("life {seat}"),
                _ => format!("player {seat}"),
            };
            names.entry(&format_args!("{name}"));
        }
        names.finish()
    }
}

/// Parts of one object's row (`Obj`): a set of them, a bit each.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Aspects(u8);

impl Aspects {
    /// Where it is, what it became and what it last was: what a move writes (`zone`, `became`, `last_known`), and whether it is
    /// in the list of the zone its row names - which a move writes apart from the row, so that the two may differ for a moment
    /// within it, and the layers find the permanents in the battlefield's list.
    pub const PLACE: Aspects = Aspects(1);
    /// What it is and whose: `card`, `token`, `owner`, `controller`.
    pub const HELD: Aspects = Aspects(2);
    /// Whether it is tapped.
    pub const TAPPED: Aspects = Aspects(4);
    /// The counters on it.
    pub const COUNTERS: Aspects = Aspects(8);
    /// Everything else its row holds: its copy values, what it is attached to, its marks, how it was cast.
    pub const REST: Aspects = Aspects(16);
    /// All its characteristics are worked out from but its counters: every part but its being tapped and those.
    pub const VALUES: Aspects = Aspects(1 | 2 | 16);
    pub const ROW: Aspects = Aspects(31);

    pub const fn and(self, more: Aspects) -> Aspects {
        Aspects(self.0 | more.0)
    }

    pub const fn meets(self, other: Aspects) -> bool {
        self.0 & other.0 != 0
    }

    /// Whether `self` has every part `other` has.
    pub const fn holds(self, other: Aspects) -> bool {
        self.0 & other.0 == other.0
    }
}

/// A set of parts of the position: what a question read, or what an act writes.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Note {
    facets: Facets,
    /// By object, each once.
    objects: Vec<(ObjectId, Aspects)>,
}

impl Note {
    pub const NOTHING: Note = Note { facets: Facets::NONE, objects: Vec::new() };

    pub fn everything() -> Note {
        Note { facets: Facets::EVERYTHING, objects: Vec::new() }
    }

    pub fn is_everything(&self) -> bool {
        self.facets.meets(Facets::EVERYTHING)
    }

    pub fn facets(&self) -> Facets {
        self.facets
    }

    pub fn objects(&self) -> &[(ObjectId, Aspects)] {
        &self.objects
    }

    /// What of `id`'s row it has.
    pub fn of(&self, id: ObjectId) -> Aspects {
        self.objects.binary_search_by_key(&id, |&(o, _)| o).map_or(Aspects::default(), |at| self.objects[at].1)
    }

    /// Adds `facets`. One that has everything holds nothing beside it, so that two notes of the same parts are equal.
    pub fn add(&mut self, facets: Facets) {
        if facets.meets(Facets::EVERYTHING) {
            *self = Note::everything();
        } else if !self.is_everything() {
            self.facets = self.facets.and(facets);
        }
    }

    pub fn add_object(&mut self, id: ObjectId, aspects: Aspects) {
        if self.is_everything() {
            return;
        }
        match self.objects.binary_search_by_key(&id, |&(o, _)| o) {
            Ok(at) => self.objects[at].1 = self.objects[at].1.and(aspects),
            Err(at) => self.objects.insert(at, (id, aspects)),
        }
    }

    pub fn add_all(&mut self, other: &Note) {
        self.add(other.facets);
        if self.is_everything() || other.objects.is_empty() {
            return;
        }
        if self.objects.is_empty() {
            self.objects.extend_from_slice(&other.objects);
            return;
        }
        for &(id, aspects) in &other.objects {
            self.add_object(id, aspects);
        }
    }

    /// Whether `other` already has every part this has.
    pub fn adds_nothing_to(&self, other: &Note) -> bool {
        other.is_everything()
            || (self.facets.0 & !other.facets.0 == 0 && self.objects.iter().all(|&(id, aspects)| other.of(id).holds(aspects)))
    }

    /// Whether an act that writes `written` could change the answer to a question that read this: whether the two have a part
    /// in common. Who reads says nothing of the turn (`Facets::TURN`), so an act that writes that can change every answer, one
    /// that notes nothing included; an act that writes nothing changes none.
    pub fn changed_by(&self, written: &Note) -> bool {
        if written.facets.meets(Facets::EVERYTHING.and(Facets::TURN)) {
            return true;
        }
        if self.is_everything() {
            return *written != Note::NOTHING;
        }
        self.facets.meets(written.facets) || self.objects.iter().any(|&(id, aspects)| aspects.meets(written.of(id)))
    }
}

impl Note {
    /// What the parts it has are in `state`, as one number: the same number twice means that nothing it has changed between.
    /// `rules` adds what decides the rules of the position (`Facets::RULES`), which the core knows. None for everything, and
    /// where it has the history, which is another at every event. For the engine's checks of itself.
    pub fn print(&self, state: &GameState, rules: impl FnOnce(&mut std::collections::hash_map::DefaultHasher)) -> Option<u64> {
        use std::hash::{Hash, Hasher};
        if self.facets.meets(Facets::EVERYTHING.and(Facets::HISTORY)) {
            return None;
        }
        let has = |facets: Facets| self.facets.meets(facets);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.hash_parts(&mut h);
        state.turn.hash(&mut h);
        for p in state.seats() {
            let player = state.player(p);
            player.lost.hash(&mut h);
            if has(Facets::life(p)) {
                player.life.hash(&mut h);
            }
            if has(Facets::player(p)) {
                let mut rest = *player;
                rest.life = 0;
                rest.hash(&mut h);
                state.restricted_of(p).for_each(|mana| mana.hash(&mut h));
                state.mana_from_of(p).for_each(|mana| mana.hash(&mut h));
            }
            for kind in [ZoneKind::Library, ZoneKind::Hand, ZoneKind::Graveyard, ZoneKind::Exile, ZoneKind::Sideboard] {
                if has(Facets::zone(Zone::new(kind, p))) {
                    state.zone(Zone::new(kind, p)).hash(&mut h);
                }
            }
        }
        for zone in [Zone::BATTLEFIELD, Zone::COMMAND, Zone::PHASED_OUT] {
            if has(Facets::zone(zone)) {
                state.zone(zone).hash(&mut h);
            }
        }
        if has(Facets::STACK) {
            (state.zone(Zone::STACK), &state.stack, &state.left_stack, &state.members).hash(&mut h);
            (&state.spill_targets, &state.spill_specs, &state.share_arena).hash(&mut h);
        }
        if has(Facets::COMBAT) {
            (&state.attackers, &state.blockers, &state.blocks).hash(&mut h);
        }
        if has(Facets::PAIRS) {
            state.pairs.hash(&mut h);
        }
        if has(Facets::RULES) {
            rules(&mut h);
        }
        for &(id, aspects) in &self.objects {
            let mut row = *state.objects.get(id.index())?;
            if aspects.meets(Aspects::PLACE) {
                (row.zone, row.became, state.last_known(id), state.zone(row.zone).contains(&id)).hash(&mut h);
            }
            if aspects.meets(Aspects::HELD) {
                (row.card, row.token, row.owner, row.controller).hash(&mut h);
            }
            if aspects.meets(Aspects::TAPPED) {
                row.tapped.hash(&mut h);
            }
            if aspects.meets(Aspects::COUNTERS) {
                row.counter_array().hash(&mut h);
                state.counter_stamps.iter().filter(|s| s.object == id).for_each(|s| s.hash(&mut h));
            }
            if aspects.meets(Aspects::REST) {
                (row.card, row.token, row.owner, row.controller) = (CardId(0), false, PlayerId(0), PlayerId(0));
                (row.zone, row.became, row.last_known, row.tapped) = (Zone::GONE, None, None, false);
                row.clear_counters();
                (row, state.merge_of(id), state.phased_last_known(id)).hash(&mut h);
            }
        }
        Some(h.finish())
    }

    fn hash_parts(&self, h: &mut std::collections::hash_map::DefaultHasher) {
        use std::hash::Hash;
        (self.facets, self.objects.len()).hash(h);
        self.objects.iter().for_each(|part| part.hash(h));
    }
}

// --- Noting ---------------------------------------------------------------------------------------------------------------

/// How many threads are noting now: looked at first, so that while none is - nearly always - a read costs one relaxed load.
static NOTING: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static NOW: RefCell<Note> = const { RefCell::new(Note::NOTHING) };
}

/// Whether what is read now is being noted.
#[inline]
pub fn on() -> bool {
    NOTING.load(std::sync::atomic::Ordering::Relaxed) != 0 && ON.with(|on| on.get())
}

/// What was being noted before a question inside it, put back as the question ends - by a panic too.
struct Outer {
    on: bool,
    note: Note,
    /// Whether the thread began to note with this question (`NOTING`).
    began: bool,
}

impl Outer {
    fn begin(on: bool) -> Outer {
        let was = ON.with(|o| o.replace(on));
        let began = on && !was;
        if began {
            NOTING.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        Outer { on: was, note: NOW.with(|n| n.take()), began }
    }
}

impl Drop for Outer {
    fn drop(&mut self) {
        ON.with(|o| o.set(self.on));
        NOW.with(|n| n.replace(std::mem::take(&mut self.note)));
        if self.began {
            NOTING.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// Runs `question`, noting what it reads. Asked within another question it is part of what that one read.
pub fn noting<T>(question: impl FnOnce() -> T) -> (T, Note) {
    let outer = Outer::begin(true);
    let answer = question();
    let note = NOW.with(|n| n.take());
    drop(outer);
    again(&note);
    (answer, note)
}

/// Runs `f`, noting nothing. For the engine's checks of itself, and where what `f` reads is noted by its caller in other words: it
/// must say what.
pub fn unnoted<T>(f: impl FnOnce() -> T) -> T {
    let _outer = Outer::begin(false);
    f()
}

/// Notes what a question whose answer was kept read when it was asked: using the answer again reads it again.
#[inline]
pub fn again(note: &Note) {
    if on() {
        NOW.with(|n| n.borrow_mut().add_all(note));
    }
}

/// Notes the read of a kind of thing the layers work an object's characteristics out from (CR 613.1): its own row but for its
/// being tapped, and the rules there are.
#[inline]
pub fn read_values(id: ObjectId, aspects: Aspects) {
    if on() {
        NOW.with(|n| {
            let mut now = n.borrow_mut();
            now.add(Facets::RULES);
            now.add_object(id, aspects);
        });
    }
}

#[inline]
pub fn read(facets: Facets) {
    if on() {
        NOW.with(|n| n.borrow_mut().add(facets));
    }
}

#[inline]
pub fn read_object(id: ObjectId, aspects: Aspects) {
    if on() {
        NOW.with(|n| n.borrow_mut().add_object(id, aspects));
    }
}

/// A read that isn't placed: it notes everything. `report` says who makes them.
#[inline]
#[track_caller]
pub fn everything() {
    if on() {
        unplaced(Location::caller());
    }
}

#[cold]
fn unplaced(at: &'static Location<'static>) {
    read(Facets::EVERYTHING);
    if COUNTING.load(std::sync::atomic::Ordering::Relaxed) {
        COUNTS.with(|c| *c.borrow_mut().0.readers.entry((at.file(), at.line())).or_default() += 1);
    }
}

// --- Who reads everything ---------------------------------------------------------------------------------------------------

static THROUGHOUT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static COUNTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static TOTALS: std::sync::Mutex<Counts> = std::sync::Mutex::new(Counts::new());

/// What was counted: the places that read everything, and the questions asked by kind, with how many read everything.
struct Counts {
    readers: std::collections::BTreeMap<(&'static str, u32), u64>,
    questions: std::collections::BTreeMap<&'static str, (u64, u64)>,
}

impl Counts {
    const fn new() -> Counts {
        Counts { readers: std::collections::BTreeMap::new(), questions: std::collections::BTreeMap::new() }
    }

    /// Adds a thread's counts to the totals.
    fn hand_in(&mut self) {
        let mine = std::mem::replace(self, Counts::new());
        if mine.readers.is_empty() && mine.questions.is_empty() {
            return;
        }
        let mut totals = TOTALS.lock().unwrap_or_else(|e| e.into_inner());
        for (at, n) in mine.readers {
            *totals.readers.entry(at).or_default() += n;
        }
        for (kind, (asked, everything)) in mine.questions {
            let total = totals.questions.entry(kind).or_default();
            *total = (total.0 + asked, total.1 + everything);
        }
    }
}

/// A thread's own counts, handed in as it ends.
struct Mine(Counts);

impl Drop for Mine {
    fn drop(&mut self) {
        self.0.hand_in();
    }
}

thread_local! {
    static COUNTS: RefCell<Mine> = const { RefCell::new(Mine(Counts::new())) };
}

/// Has everything a priority offer reads noted from here on, on every thread, though nobody asks for the notes: what noting
/// costs, and with `count` who reads everything - each place in the code that does - and of which questions it made the whole.
/// For the benchmark and the corpus runner (`--notes`, `--readers`).
pub fn note_throughout(count: bool) {
    THROUGHOUT.store(true, std::sync::atomic::Ordering::Relaxed);
    COUNTING.store(count, std::sync::atomic::Ordering::Relaxed);
}

/// Whether priority offers are to be noted (`note_throughout`).
pub fn throughout() -> bool {
    THROUGHOUT.load(std::sync::atomic::Ordering::Relaxed)
}

/// Asks `question`, one of `kind`: counted while what is read is, by whether it read everything.
#[inline]
pub fn counted<T>(kind: &'static str, question: impl FnOnce() -> T) -> T {
    if !on() || !COUNTING.load(std::sync::atomic::Ordering::Relaxed) {
        return question();
    }
    let (answer, note) = noting(question);
    COUNTS.with(|c| {
        let mut counts = c.borrow_mut();
        let total = counts.0.questions.entry(kind).or_default();
        *total = (total.0 + 1, total.1 + u64::from(note.is_everything()));
    });
    answer
}

/// What `note_throughout(true)` has counted, by this thread and those that have ended: a line for each kind of question, and then
/// one for each place that read everything, the most often first.
pub fn report() -> String {
    use std::fmt::Write;
    COUNTS.with(|c| c.borrow_mut().0.hand_in());
    let totals = TOTALS.lock().unwrap_or_else(|e| e.into_inner());
    let mut out = String::new();
    for (kind, (asked, everything)) in &totals.questions {
        let _ = writeln!(out, "{kind}: {asked} asked, {everything} read everything");
    }
    let mut readers: Vec<_> = totals.readers.iter().collect();
    readers.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    for ((file, line), n) in readers {
        let _ = writeln!(out, "{n:>10}  {}:{line}", file.replace('\\', "/"));
    }
    out
}

// --- The position as card code reads it ---------------------------------------------------------------------------------------

const BEFORE: usize = offset_of!(GameState, turn);
const AFTER: usize = size_of::<GameState>() - BEFORE - size_of::<Turn>();

/// The state as card code may read it (`Query::state`, `LayerQuery::state`): a name given here notes what it gives out, and
/// every other - a field, a method of `GameState`, the whole handed to a function - goes through `Deref` and notes everything.
///
/// It is a `GameState` seen through a window: the same bytes, of which only `turn` is named.
#[repr(C)]
pub struct Seen {
    _aligned: [u64; 0],
    // In cells, because the state has cells of its own: without them the compiler could take what is behind a `&Seen` never to
    // change.
    _before: UnsafeCell<[MaybeUninit<u8>; BEFORE]>,
    /// Where the turn is. A field, so reading it notes nothing: every note is taken to have it (`Facets::TURN`).
    pub turn: Turn,
    _after: UnsafeCell<[MaybeUninit<u8>; AFTER]>,
}

const _: () = {
    assert!(size_of::<Seen>() == size_of::<GameState>());
    assert!(align_of::<Seen>() == align_of::<GameState>());
    assert!(offset_of!(Seen, turn) == offset_of!(GameState, turn));
};

impl std::ops::Deref for Seen {
    type Target = GameState;

    #[inline]
    #[track_caller]
    fn deref(&self) -> &GameState {
        everything();
        self.whole()
    }
}

impl Seen {
    #[inline]
    pub fn of(state: &GameState) -> &Seen {
        // SAFETY: a `Seen` has the size, the alignment and, at the same place, the one field a `GameState` has (asserted
        // above); its other bytes may be anything. Only a shared reference is ever made.
        unsafe { &*std::ptr::from_ref(state).cast::<Seen>() }
    }

    #[inline]
    fn whole(&self) -> &GameState {
        // SAFETY: `of` is the only way to a `Seen`, and made it from a `&GameState` that lives as long.
        unsafe { &*std::ptr::from_ref(self).cast::<GameState>() }
    }

    #[inline]
    pub fn obj(&self, id: ObjectId) -> SeenObj<'_> {
        SeenObj::of(id, self.whole().obj(id))
    }

    #[inline]
    pub fn player(&self, p: PlayerId) -> SeenPlayer<'_> {
        read(Facets::life(p));
        let whole = self.whole().player(p);
        SeenPlayer { life: whole.life, seat: p, whole }
    }

    #[inline]
    pub fn zone(&self, zone: Zone) -> &[ObjectId] {
        read(Facets::zone(zone));
        self.whole().zone(zone)
    }

    #[inline]
    pub fn battlefield(&self) -> &[ObjectId] {
        self.zone(Zone::BATTLEFIELD)
    }

    /// `GameState::library_cards`.
    pub fn library_cards(&self, player: PlayerId) -> impl Iterator<Item = ObjectId> + '_ {
        self.zone(Zone::library(player)).iter().copied().filter(move |&id| !self.obj(id).token)
    }

    /// `GameState::library_top`.
    pub fn library_top(&self, player: PlayerId) -> Option<ObjectId> {
        self.library_cards(player).next()
    }

    pub fn last_known(&self, id: ObjectId) -> Option<&LastKnown> {
        read_object(id, Aspects::PLACE);
        self.whole().last_known(id)
    }

    pub fn phased_last_known(&self, id: ObjectId) -> Option<&LastKnown> {
        read_object(id, Aspects::PLACE.and(Aspects::REST));
        self.whole().phased_last_known(id)
    }

    /// The continuous effects there are, all of them. (The field notes everything.)
    pub fn effects(&self) -> &[ContinuousEffect] {
        read(Facets::RULES);
        &self.whole().effects
    }

    /// The items on the stack, all of them. (The field notes everything.)
    pub fn stack(&self) -> &[StackItem] {
        read(Facets::STACK);
        &self.whole().stack
    }

    /// The attacking creatures, all of them. (The field notes everything; so for `blockers` and `blocks`.)
    pub fn attackers(&self) -> &[Attacker] {
        read(Facets::COMBAT);
        &self.whole().attackers
    }

    pub fn blockers(&self) -> &[ObjectId] {
        read(Facets::COMBAT);
        &self.whole().blockers
    }

    /// `GameState::targets`.
    pub fn targets<'a>(&'a self, item: &'a StackItem) -> &'a [Target] {
        read(Facets::STACK);
        self.whole().targets(item)
    }

    pub fn blocks(&self) -> &[Block] {
        read(Facets::COMBAT);
        &self.whole().blocks
    }

    /// Whether `id` is an object of the game at all. One is for good once it is, so this notes nothing.
    pub fn has_object(&self, id: ObjectId) -> bool {
        id.index() < self.whole().objects.len()
    }

    /// `GameState::player_controller`: an effect's doing, of players still in the game.
    pub fn player_controller(&self, player: PlayerId) -> PlayerId {
        read(Facets::RULES);
        self.whole().player_controller(player)
    }

    pub fn paired_with(&self, id: ObjectId) -> Option<ObjectId> {
        read(Facets::PAIRS);
        self.whole().paired_with(id)
    }
}

/// Names that give out what another object's choices say (`Marks::choices`), part of the row of the object asked about.
macro_rules! choices {
    ($($name:ident -> $given:ty;)*) => {
        impl Seen {
            $(pub fn $name(&self, by: Linked) -> $given {
                read_object(by.object, Aspects::REST);
                self.whole().$name(by)
            })*
        }
    };
}

choices! {
    chosen_color -> Option<Color>;
    chosen_subtype -> Option<Subtype>;
    chosen_subtype_pair -> Option<[Subtype; 2]>;
    secret_subtype -> Option<(Subtype, PlayerId)>;
    chosen_player -> Option<PlayerId>;
    chosen_card -> Option<CardId>;
    chosen_option -> Option<ChosenOption>;
    chosen_number -> Option<u32>;
    chosen_object -> Option<ObjectId>;
    chosen_object_since -> Option<(ObjectId, u32)>;
}

impl Seen {
    pub fn made_by(&self, id: ObjectId) -> Option<Linked> {
        read_object(id, Aspects::REST);
        self.whole().made_by(id)
    }
}

/// Names that give out something of the stack, or of an item that is or was on it.
macro_rules! stack {
    ($($name:ident($($arg:ident: $of:ty),*) -> $given:ty;)*) => {
        impl Seen {
            $(pub fn $name(&self, $($arg: $of),*) -> $given {
                read(Facets::STACK);
                self.whole().$name($($arg),*)
            })*
        }
    };
}

stack! {
    target(item: &StackItem, slot: usize) -> Target;
    spec(item: &StackItem, slot: usize) -> u8;
    share(item: &StackItem, slot: usize) -> u32;
    spec_targets(item: &StackItem, spec: usize) -> std::ops::Range<usize>;
    left_stack(spell: ObjectId) -> Option<&StackItem>;
    left_ability(serial: u32) -> Option<&StackItem>;
    members(span: Span) -> &[ObjectId];
}

/// Names that give out only who is in the game and whose turn it is, which every note is taken to have (`Facets::TURN`).
macro_rules! seats {
    ($($name:ident($($arg:ident: $of:ty),*) -> $given:ty;)*) => {
        impl Seen {
            $(#[inline] pub fn $name(&self, $($arg: $of),*) -> $given { self.whole().$name($($arg),*) })*
        }
    };
}

seats! {
    seats() -> impl Iterator<Item = PlayerId> + use<>;
    in_game(p: PlayerId) -> bool;
    apnap() -> impl Iterator<Item = PlayerId> + use<>;
    turn_order_from(first: PlayerId) -> impl Iterator<Item = PlayerId> + use<>;
    next_player(p: PlayerId) -> PlayerId;
    opponents(p: PlayerId) -> impl Iterator<Item = PlayerId> + use<>;
    opponents_ever(p: PlayerId) -> impl Iterator<Item = PlayerId> + use<>;
}

/// An object's row as card code may read it (`Seen::obj`, `Query::obj`): what it is, whose and where are noted as it is asked
/// for, and its counters as they are. Everything else goes through `Deref`, which notes the whole row.
#[derive(Clone, Copy)]
pub struct SeenObj<'a> {
    pub card: CardId,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub token: bool,
    pub zone: Zone,
    pub became: Option<ObjectId>,
    id: ObjectId,
    row: &'a Obj,
}

impl<'a> SeenObj<'a> {
    /// `row` as `id`'s. A view that answers for an object as it isn't yet (a spell about to be cast) gives the row it would
    /// have: what its own says decides that row, so it is the same part of the position.
    #[inline]
    pub fn of(id: ObjectId, row: &'a Obj) -> SeenObj<'a> {
        read_object(id, Aspects::PLACE.and(Aspects::HELD));
        SeenObj { card: row.card, owner: row.owner, controller: row.controller, token: row.token, zone: row.zone, became: row.became, id, row }
    }

    /// The row, for one who reads of it only what `aspects` names. The core's alone: card code has the names this type gives.
    #[inline]
    pub fn row_for(self, aspects: Aspects) -> &'a Obj {
        read_object(self.id, aspects);
        self.row
    }

    /// The whole row.
    pub fn whole(self) -> &'a Obj {
        read_object(self.id, Aspects::ROW);
        self.row
    }

    pub fn counters(&self, kind: CounterKind) -> i32 {
        read_object(self.id, Aspects::COUNTERS);
        self.row.counters(kind)
    }

    pub fn has_counters(&self) -> bool {
        read_object(self.id, Aspects::COUNTERS);
        self.row.has_counters()
    }
}

impl std::ops::Deref for SeenObj<'_> {
    type Target = Obj;

    #[inline]
    fn deref(&self) -> &Obj {
        read_object(self.id, Aspects::ROW);
        self.row
    }
}

/// A player as card code may read them (`Seen::player`): their life total is noted as they are asked for, and everything else
/// goes through `Deref`, which notes all there is about them.
#[derive(Clone, Copy)]
pub struct SeenPlayer<'a> {
    pub life: i32,
    seat: PlayerId,
    whole: &'a Player,
}

impl std::ops::Deref for SeenPlayer<'_> {
    type Target = Player;

    #[inline]
    fn deref(&self) -> &Player {
        read(Facets::life(self.seat).and(Facets::player(self.seat)));
        self.whole
    }
}
