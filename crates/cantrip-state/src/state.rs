//! The game state and its one write API. Every write records how to undo it, so that a game can be moved back
//! through what happened: make and unmake for search, and the rollback a re-run card effect needs.

use crate::cost_receipt::*;
use crate::decision::*;
use crate::object::*;
use crate::vocab::*;

mod carry;
mod given;

pub use given::GivenAbility;

/// Everything a game is. Plain data: cloning it is a handful of buffer copies, and nothing in it points anywhere.
///
/// Read freely; write only through the methods below. A field written directly is a write the journal does not
/// know about, and a rollback across it leaves the game wrong; debug builds check that every rollback restores the
/// state exactly.
#[derive(Clone, Debug)]
pub struct GameState {
    /// Commander format rules apply to this game (CR 903).
    pub commander: bool,
    pub players: Vec<Player>,
    /// Restricted mana in the players' pools (CR 106.6), in the order each player's restrictions first came; an entry
    /// whose mana is all spent is gone. Empty in nearly every position.
    pub restricted_mana: Vec<RestrictedMana>,
    /// The mana in the players' pools by the source that produced it (CR 106.3), restricted or not: what "mana produced by
    /// [this]" and "mana from a [source]" ask of the mana spent (`Event::ManaSpent`). The entries of a player add up to
    /// their pool and their restricted mana exactly.
    pub mana_from: Vec<ManaFrom>,
    /// The timestamp of each kind of keyword counter on a permanent that has had one put on it since it entered (CR 613.7c):
    /// that of the latest counter of the kind, which every counter of the kind shares. A kind with no entry is as old as the
    /// permanent (it entered with them). Empty in nearly every game; rows of objects that have left are dropped as it is written.
    pub counter_stamps: Vec<CounterStamp>,
    /// The abilities effects have given objects that something of the game remembers, each with whether its object has it and
    /// since when it has been another than the effect's first (CR 607.5, `GivenAbility`). Kept by `cantrip_rules::given`; empty in
    /// a game where no given ability has been used. Read by `named`.
    pub given: Vec<GivenAbility>,
    pub objects: Vec<Obj>,
    /// Ordered object lists, one per zone slot (`Zone::slot`). Libraries are top first; the others in the order
    /// objects arrived.
    pub zones: Vec<Vec<ObjectId>>,
    /// Top last.
    pub stack: Vec<StackItem>,
    pub turn: Turn,
    pub effects: Vec<ContinuousEffect>,
    /// Permissions to play cards from where they are, oldest first.
    pub permissions: Vec<PlayPermission>,
    pub triggers: Vec<PendingTrigger>,
    pub delayed: Vec<Delayed>,
    pub last_known: Vec<LastKnown>,
    /// The stack items of spells and activated abilities that have left the stack (countered, resolved, exiled), as they
    /// last were on it: what a rule reads of one that is no longer there (CR 608.2h, 707.10; Rings of Brighthearth's copy of
    /// an ability countered in response). Of triggered abilities only those that left it with their controller, who left the game
    /// (CR 800.4a): the one resolving goes on resolving (CR 608.2m). Append-only.
    pub left_stack: Vec<StackItem>,
    /// What happened this turn (CR 603.2h, 608.2m, 601.2i), for the rules that ask about it.
    /// The objects of the batches "one or more" abilities triggered by (`Span` names a run of it). Append-only.
    pub members: Vec<ObjectId>,
    /// Immutable receipt details referenced by history events; append-only and journalled.
    pub cost_receipts: Vec<CostReceiptDetails>,
    /// The targets of stack items with more than `INLINE_TARGETS` of them, each with the spec it was chosen for
    /// (`StackItem::spill` names a run of it). Append-only, journaled.
    pub spill_targets: Vec<Target>,
    /// Parallel to `spill_targets`: the spec each was chosen for.
    pub spill_specs: Vec<u8>,
    /// What represents each merged permanent besides its own card (CR 731.2), every version of it (`merged_objects` names the
    /// one an object has now). Append-only, journaled; empty in a game where nothing has merged.
    pub merges: Vec<Merge>,
    /// Each merged permanent (CR 731.2), and one more than the index in `merges` of what represents it now besides its own
    /// card: kept apart from the object rows, which pay nothing for it, and empty in a game where nothing has merged. An
    /// object that has left keeps its entry, as its row keeps what it last was.
    pub merged_objects: Vec<(ObjectId, u32)>,
    /// The values whose abilities a merged permanent's copiable values also have (CR 702.140e, `Copiable::merged` names a
    /// run of it). Append-only, journaled; empty in a game where nothing has merged.
    pub merged_sources: Vec<Vec<Copiable>>,
    /// The shares of a divided total of stack items that divide one (CR 601.2d; `StackItem::shares` names a run of it, one for
    /// each target). Append-only, journaled.
    pub share_arena: Vec<u32>,
    pub attackers: Vec<Attacker>,
    /// The creatures paired with each other (CR 702.95b), two to a pair, each creature in one pair at most (CR 702.95d):
    /// made by a soulbond ability as it resolves (`cantrip_rules::pairing::pair`), and broken by the core the moment either
    /// changes controller, stops being a creature or leaves the battlefield (CR 702.95e). Kept apart from the object rows,
    /// which pay nothing for it, and empty in a game where nothing is paired. Read with `paired_with`.
    pub pairs: Vec<[ObjectId; 2]>,
    /// Creatures still blocking (CR 509.1g), independently of whether any attacker they blocked remains in combat.
    pub blockers: Vec<ObjectId>,
    pub blocks: Vec<Block>,
    /// Extra turns waiting to be taken (CR 500.7): the most recently created last, and taken first.
    pub extra_turns: Vec<ExtraTurn>,
    /// Current and future phases, allocated only when an effect changes this turn (CR 500.8).
    pub phase_schedule: Vec<ScheduledPhase>,
    /// What the rules watch to find a loop of passes (`docs/rules-exceptions.md`, RX-4): see `LoopWatch`.
    pub loop_watch: LoopWatch,
    /// The positions seen at priority in the present run of passes, each with the rounds the loop has come round it (see
    /// `LoopWatch`): apart from the watch, and changed an entry at a time, so a priority journals one entry, not all of them.
    pub loop_keys: Vec<LoopKey>,
    /// Where each of `loop_keys` is, by its key: derived from them, no part of the position, kept as they change.
    pub loop_index: LoopIndex,
    /// The basic land cards a Limited event supplies (Magic Tournament Rules: a Limited sideboard holds any number of basic
    /// lands), of which each player always has one more outside the game (`Zone::sideboard`): one brought into the game is
    /// replaced there. Empty for a constructed game. Fixed at the deal, so no part of the journal.
    pub outside_supply: Vec<CardId>,
    /// The minimum deck size of the game's format (CR 100.2a: sixty cards in Constructed; 100.2b: forty in Limited), which a
    /// companion's condition may name (Yorion, Sky Nomad). Fixed at the deal.
    pub minimum_deck_size: u32,
    /// Whether an object whose card has static abilities has ever been made in this game, or a hone counter put on a
    /// permanent (CR 122.1j): until one has, the layers skip looking for static sources, and hone counters, at all. Only
    /// ever set, so it can be stale only towards looking.
    pub statics_seen: bool,
    /// Whether a text-changing effect (`EffectKind::ChangeText`, CR 612) has ever been made in this game. Every word a text
    /// reads other than its printed one comes from one - an object's text now, the words a spell or ability on the stack, a
    /// pending trigger, an effect or a copy keeps, last-known information - so until one has, every text reads as printed
    /// and the core captures no words for a question (`Request::words`) without looking any up. Only ever set, and
    /// journalled, so undoing and `Game::goto` to before the first change clear it.
    pub text_changed: bool,
    /// Hands whose current continuous public interval has already been announced to history. One bit per seat.
    pub shown_hands: u8,
    pub agenda: Vec<Frame>,
    pub rng: Rng,
    pub next_timestamp: u32,
    /// Request ids are never reused, not even across a rollback, so this only ever counts up and is no part of the
    /// position.
    pub next_request: u32,
    pub outcome: Outcome,
    /// Set by any write that could change what a state-based action or trigger sees; cleared by the check.
    pub unsettled: bool,
    pub journal: Journal,
    /// Counts every write and every undo, never going back but to a position reverted to (`restore_derived`): two reads of
    /// a state at one `epoch` see the same position.
    /// Derived data below is valid for the epoch it was made at, so it is journal-safe by construction. No part of the
    /// position.
    pub epoch: u64,
    /// Counts every write and undo that could change what the layers work out (`Undo::layered`): two reads of a state at one
    /// `chars_epoch` see the same characteristics, whatever else moved. No part of the position.
    pub chars_epoch: u64,
    /// The permanents whose static abilities could apply to anything, found by the layers (a function of the position).
    pub static_sources: std::cell::RefCell<StaticSources>,
    /// The face-down card outside the battlefield and the stack that is being judged as the card it is, while a player who may
    /// play it is asked whether they could (CR 406.3a-b, 601.3): the resulting spell or land play has the card's
    /// characteristics, though the card in exile has none. Set only for the length of that judgment
    /// (`cantrip_rules::layers::judged_face_up`), `None` at any other time; no part of the position.
    pub judged_face_up: std::cell::Cell<Option<ObjectId>>,
    /// The card outside the stack that is being judged as the face it would be cast as, where it is (CR 709.3, 716.3, 712.6,
    /// 721.3): the face's characteristics with the effects that apply to the card there, as a spell. Set only for the length
    /// of that judgment (`cantrip_rules::layers::chars_as_face`), `None` at any other time; no part of the position.
    pub judged_as: std::cell::Cell<Option<(ObjectId, CardId)>>,
    /// The permanent being judged as it would exist on the battlefield as it enters (CR 614.12;
    /// `cantrip_rules::ops::as_it_would_exist`): put there only for the question, it is not yet one of the permanents its
    /// controller controls for what counts them in that judgment - devotion leaves its own mana cost out (CR 700.5; the
    /// Theros Gods' ruling of 2020-01-24: "Because replacement effects are considered before the God is on the
    /// battlefield, the mana symbols in its mana cost won't be counted"). Set only for the length of that judgment, `None`
    /// at any other time; no part of the position.
    pub judged_entering: std::cell::Cell<Option<ObjectId>>,
    /// The objects of the move whose entering permanents are being worked out: the one entering, and any that move with it
    /// (CR 101.4: Goblin Welder's sacrifice and return). A permanent judged as it would exist there does not see those leaving the battlefield
    /// (CR 614.12), and an effect that modifies how one of them enters can't move any of them (CR 614.13a). Set only for the
    /// length of that work, empty at any other time; no part of the position.
    pub moving_together: std::cell::RefCell<Vec<ObjectId>>,
    /// How many instructions that change several things at once are under way (an exchange of control, CR 701.12a): while
    /// any is, what continuous effects say of control and "for as long as" durations is not settled between their parts,
    /// only once the outermost has finished (`cantrip_rules::ops::settle_at_once`). No part of the position.
    pub settle_held: std::cell::Cell<u32>,
    /// Whether the one-shot effects that return what was exiled or phased out "until [a permanent] leaves the battlefield"
    /// are being carried out (CR 610.3, 610.4; `cantrip_rules::ops::return_until_left`): the moves they make look for no
    /// more returns of their own until they are done. No part of the position.
    pub returning: std::cell::Cell<bool>,
    /// The layers' work for one position and history (`cantrip_rules::layers`): each layer's application order (CR 613.8) and
    /// the characteristics worked out with it. Derived, shared by a clone until either moves on; no part of the position.
    pub layer_pass: LayerCache,
    /// Conservative live-source interest in continuous hand visibility, derived for one position epoch.
    pub hand_visibility_interest: std::cell::Cell<Option<(u64, bool)>>,
    /// The position (`chars_epoch`), and the length of the history where the layers asked it, at which `given` was last found to
    /// say which abilities their objects have (`cantrip_rules::given::sync`). Derived; none once a write of `given` is undone or redone.
    pub given_checked: std::cell::Cell<Option<(u64, Option<usize>)>>,
}

/// The layers' cache (`GameState::layer_pass`): passes the rules crate made, each for its own position and history.
#[derive(Default)]
pub struct LayerCache(pub std::cell::RefCell<Vec<std::rc::Rc<dyn std::any::Any>>>);

impl Clone for LayerCache {
    /// A copy starts with no pass: a pass is derived work for one position and history, and sharing it would share
    /// `Rc`s between games that may end up on different threads (a recorded game is walked on a worker).
    fn clone(&self) -> LayerCache {
        LayerCache::default()
    }
}

// SAFETY: every pass is owned by this cache alone (a clone shares none), so moving the cache to another thread moves
// the only references to its `Rc`s. The rules never take a pass out of a game that is then moved while they hold it.
unsafe impl Send for LayerCache {}

impl std::fmt::Debug for LayerCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "LayerCache({})", self.0.borrow().len())
    }
}

/// What the rules watch to find a loop of passes (`docs/rules-exceptions.md`, RX-4; `cantrip_rules::loops`): every priority
/// with something on the stack given since a player last chose anything, but the run's first `skipped`, is fingerprinted
/// into `GameState::loop_keys`; any choice, or a question asked of the history, clears them. `last` is the position last
/// fingerprinted, so that a priority asked again (a run redone) is not counted twice.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct LoopWatch {
    pub skipped: u8,
    pub last: Option<u64>,
}

/// A position seen at priority in the present run of passes, by `cantrip_rules::loops`'s fingerprint of it (`key`). The
/// first time the game comes round to it again, the position's canonical words are kept (`words`: everything the
/// fingerprint is made of, written out in full); each time after, a round is counted (`rounds`) only if the words are the
/// same, so that no draw rests on a hash alone.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct LoopKey {
    pub key: u64,
    pub rounds: u32,
    pub words: Option<Vec<u64>>,
}

/// The hasher of `GameState::loop_index`, whose keys are already fingerprints: the key is its own hash.
#[derive(Clone, Copy, Debug, Default)]
pub struct KeyHasher(u64);

impl std::hash::Hasher for KeyHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(b);
        }
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = n;
    }
}

/// `GameState::loop_index`'s map: a fingerprint to the entry it names.
pub type LoopIndex = std::collections::HashMap<u64, u32, std::hash::BuildHasherDefault<KeyHasher>>;

/// When the keyword counters of one kind on a permanent were put on it (CR 613.7c), for layer 6's timestamp order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CounterStamp {
    pub object: ObjectId,
    pub kind: CounterKind,
    pub timestamp: u32,
}

/// The layers' list of static-ability sources, made for one epoch of the state it sits in.
#[derive(Clone, Debug)]
pub struct StaticSources {
    pub epoch: u64,
    /// Each source, the zone it functions from, and whether a resolved effect took all its abilities away (CR 613.1f):
    /// such a source's static abilities of layers 1 to 5 still apply, as they did before layer 6 took them (CR 613.6),
    /// and those of layer 6 on do not.
    pub list: Vec<(ObjectId, ZoneKind, bool)>,
    /// Those of `list` with a static ability that makes objects lose all abilities (`StaticDef::loses_all`), which no
    /// resolved effect has taken away, in timestamp order.
    pub strippers: Vec<(ObjectId, ZoneKind)>,
    /// Those of `list` with a static ability that sets the land subtypes of what it affects (`StaticDef::sets_land_subtypes`,
    /// CR 305.7), whatever abilities they have lost in layer 6 (CR 613.6), in timestamp order.
    pub setters: Vec<(ObjectId, ZoneKind)>,
    /// Those of `list` on the battlefield with a control-changing static ability (CR 613.1b, layer 2), whatever abilities
    /// they have lost in layer 6 (CR 613.1), in timestamp order.
    pub controllers: Vec<ObjectId>,
    /// The permanents with hone counters on them (CR 122.1j), in battlefield order: what each gives the creature it is
    /// attached to is no ability of it, so it is found apart from `list`, whatever abilities the permanent has lost.
    pub honed: Vec<ObjectId>,
    /// The permanents an effect has given a static ability that affects other objects (CR 613.1f: The Irencrag's
    /// "Equipped creature gets +3/+3"), whatever abilities they have lost before it: the layers ask each whether it still
    /// has the ability.
    pub granted: Vec<ObjectId>,
    /// The permanents on the battlefield whose card has targeting rules (`CardDef::targeting_rules`, CR 115.4, 609.4), in
    /// battlefield order, whatever abilities they have lost: what `can_target` asks, and nothing when there are none.
    pub targeting: Vec<ObjectId>,
    /// The permanents on the battlefield whose texts list rules beside their abilities (`cantrip_api::RuleList`), each with
    /// the kinds they list as a bit set (`CardTable::rule_lists` over every text it has), in battlefield order, whatever
    /// abilities they have lost - which a question still asks of each as it is asked (CR 613.1f): every object a walk of
    /// the battlefield for those rules would find them on, and no other.
    pub rules: Vec<(ObjectId, u64)>,
    /// `rules` for the emblems in the command zone (CR 113.6p, 114.4), in that zone's order.
    pub emblem_rules: Vec<(ObjectId, u64)>,
    /// Whether a source of `list` has a static ability that continues an effect begun in an earlier layer
    /// (`StaticDef::continues`, CR 613.6): only then do the layers note which effects began to apply to an object.
    pub continuing: bool,
    /// A live static source has an effect that may continue after departure.
    pub lingering: bool,
    /// The layers retained static effects (`EffectKind::RetainedStatic`) apply in, as bits of the layer order.
    pub retained_layers: u16,
    /// A retained static effect takes all abilities (CR 613.1f).
    pub retained_loses_all: bool,
}

impl StaticSources {
    /// None found yet: found again at the next question.
    pub fn none() -> StaticSources {
        StaticSources { epoch: u64::MAX, list: Vec::new(), strippers: Vec::new(), setters: Vec::new(), controllers: Vec::new(), honed: Vec::new(), granted: Vec::new(), targeting: Vec::new(), rules: Vec::new(), emblem_rules: Vec::new(), continuing: false, lingering: false, retained_layers: 0, retained_loses_all: false }
    }
}

/// What the layers derived from a position (`GameState::static_sources`, `GameState::layer_pass`), with the counters it is
/// valid for, set aside while a question changes the position for the moment and reverts it (`GameState::set_derived_aside`).
pub struct DerivedAside {
    epoch: u64,
    chars_epoch: u64,
    static_sources: StaticSources,
    layer_pass: Vec<std::rc::Rc<dyn std::any::Any>>,
    hand_visibility_interest: Option<(u64, bool)>,
}

impl GameState {
    /// Sets aside what the layers derived from the position as it is now, for a question that changes it for the moment and
    /// reverts it to `mark()` taken now (a spell judged on the stack before it is cast, `cantrip_rules::ops::as_cast`): put back
    /// with `restore_derived`, what was worked out for the position before the question is used after it again, rather than
    /// worked out anew because the counters moved on.
    pub fn set_derived_aside(&self) -> DerivedAside {
        DerivedAside {
            epoch: self.epoch,
            chars_epoch: self.chars_epoch,
            static_sources: self.static_sources.replace(StaticSources::none()),
            layer_pass: std::mem::take(&mut *self.layer_pass.0.borrow_mut()),
            hand_visibility_interest: self.hand_visibility_interest.replace(None),
        }
    }

    /// Puts back what `set_derived_aside` set aside, once the position is again the one it was derived for (`revert` to the
    /// mark taken with it). The counters go back with it, and nothing derived in between is kept, so no derived data is
    /// held for a count the position will next reach with something else.
    pub fn restore_derived(&mut self, aside: DerivedAside) {
        self.epoch = aside.epoch;
        self.chars_epoch = aside.chars_epoch;
        *self.static_sources.borrow_mut() = aside.static_sources;
        *self.layer_pass.0.borrow_mut() = aside.layer_pass;
        self.hand_visibility_interest.set(aside.hand_visibility_interest);
    }

    fn position(
        &self,
    ) -> (
        (&Vec<Player>, &Vec<RestrictedMana>, &Vec<CounterStamp>, &Vec<GivenAbility>, &Vec<ManaFrom>),
        &Vec<Obj>,
        &Vec<Vec<ObjectId>>,
        &Vec<StackItem>,
        &Turn,
        &Vec<ContinuousEffect>,
        (&Vec<PendingTrigger>, &Vec<Delayed>, &Vec<PlayPermission>),
        (&Vec<Attacker>, &Vec<ObjectId>, &Vec<Block>, &Vec<ExtraTurn>, &Vec<ScheduledPhase>, (&LoopWatch, &Vec<LoopKey>), &Vec<[ObjectId; 2]>),
        &Vec<Frame>,
        (&Rng, u32, &Outcome, (bool, u8), &Vec<ObjectId>, &Vec<StackItem>, (&Vec<Target>, &Vec<u8>, &Vec<u32>), (&Vec<Merge>, &Vec<Vec<Copiable>>, &Vec<(ObjectId, u32)>)),
    ) {
        (
            (&self.players, &self.restricted_mana, &self.counter_stamps, &self.given, &self.mana_from),
            &self.objects,
            &self.zones,
            &self.stack,
            &self.turn,
            &self.effects,
            (&self.triggers, &self.delayed, &self.permissions),
            (&self.attackers, &self.blockers, &self.blocks, &self.extra_turns, &self.phase_schedule, (&self.loop_watch, &self.loop_keys), &self.pairs),
            &self.agenda,
            (
                &self.rng,
                self.next_timestamp,
                &self.outcome,
                (self.unsettled, self.shown_hands),
                &self.members,
                &self.left_stack,
                (&self.spill_targets, &self.spill_specs, &self.share_arena),
                (&self.merges, &self.merged_sources, &self.merged_objects),
            ),
        )
    }
}

/// Two states are the same position whatever their journals and request counters hold.
impl PartialEq for GameState {
    fn eq(&self, other: &GameState) -> bool {
        // Last-known rows are named by the objects that left (`Obj::last_known`), which the position hashes, by the
        // stack items of the spells cast (`StackItem::cast_known`), and by the history's declarations of attackers
        // (`Event::Attacks::known`); the rows themselves are compared, not hashed, since every move, every cast and every
        // attacker declared adds one.
        self.position() == other.position() && self.last_known == other.last_known && self.cost_receipts == other.cost_receipts
    }
}

impl Eq for GameState {}

impl std::hash::Hash for GameState {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.position().hash(state);
    }
}

/// The undo log. Not part of the position: two states that are the same game compare equal whatever their
/// journals hold.
/// A copy of a position (`clone`) starts with an empty journal at the same mark: the journal is the path's history,
/// which the game-log tree keeps, not part of a position, and copying it would make a copy cost what the game has
/// done so far. `GameState::clone_with_journal` copies it too.
#[derive(Debug, Default)]
pub struct Journal {
    pub entries: Vec<Undo>,
    /// How many entries have been forgotten from the front: a mark is absolute, so forgetting moves no mark.
    pub base: u32,
    /// Outstanding checkpoints. While there are none, the engine may drop entries no frame still needs.
    pub holds: u32,
}

impl Clone for Journal {
    fn clone(&self) -> Journal {
        Journal { entries: Vec::new(), base: self.base + self.entries.len() as u32, holds: self.holds }
    }
}

impl Journal {
    /// A copy with every entry.
    pub fn deep_clone(&self) -> Journal {
        Journal { entries: self.entries.clone(), base: self.base, holds: self.holds }
    }
}

impl PartialEq for Journal {
    fn eq(&self, _: &Journal) -> bool {
        true
    }
}

impl Eq for Journal {}

impl std::hash::Hash for Journal {
    fn hash<H: std::hash::Hasher>(&self, _: &mut H) {}
}

/// How to undo one write. An entry is 32 bytes: a search's game-log tree holds millions of them, most no more than a
/// length or a place, so a value bigger than a list is boxed (a frame, a player, the turn), as an object's row is; a
/// whole frame held in the entry made every entry 464 bytes. A position in a list is a `u32`: every list is of objects
/// or entries the game's events made, which the event cap bounds between frames (`docs/rules-exceptions.md`, RX-1) far
/// inside it; within one frame, memory bounds them first (2^32 entries are tens of gigabytes).
#[derive(Clone, Debug)]
pub enum Undo {
    Object(ObjectId, Box<Obj>),
    ObjectPushed,
    ObjectPopped(Box<Obj>),
    Player(PlayerId, Box<Player>),
    RestrictedManaSet(Vec<RestrictedMana>),
    ManaFromPushed,
    ManaFromSet(u32, Box<ManaFrom>),
    ManaFromRemoved(u32, Box<ManaFrom>),
    ManaFromInserted(u32),
    ManaFromAll(Vec<ManaFrom>),
    CounterStampsSet(Vec<CounterStamp>),
    GivenSet(Vec<GivenAbility>),
    Turn(Box<Turn>),
    ZoneInserted { slot: u32, at: u32 },
    ZoneRemoved { slot: u32, at: u32, id: ObjectId },
    StackPushed,
    StackPopped(Box<StackItem>),
    StackSet(u32, Box<StackItem>),
    EffectPushed,
    EffectRemoved(u32, Box<ContinuousEffect>),
    EffectInserted(u32),
    EffectSet(u32, Box<ContinuousEffect>),
    PermissionPushed,
    PermissionRemoved(u32, Box<PlayPermission>),
    PermissionInserted(u32),
    TriggerPushed,
    TriggerRemoved(u32, Box<PendingTrigger>),
    TriggerInserted(u32),
    DelayedPushed,
    DelayedRemoved(u32, Box<Delayed>),
    DelayedInserted(u32),
    LastKnownPushed,
    LastKnownPopped(Box<LastKnown>),
    LeftStackPushed,
    LeftStackPopped(Box<StackItem>),
    /// Members appended since the list was this long.
    CostReceiptPushed,
    CostReceiptPopped(Box<CostReceiptDetails>),
    MembersPushed(u32),
    MembersPopped(Vec<ObjectId>),
    /// Spilled targets appended since the arena was this long.
    TargetsSpilled(usize),
    TargetsUnspilled(Box<(Vec<Target>, Vec<u8>)>),
    /// Shares appended since the arena was this long.
    SharesPushed(usize),
    SharesPopped(Vec<u32>),
    /// Merge versions appended since the arena was this long.
    MergesPushed(u32),
    MergesPopped(Vec<Merge>),
    /// Merged sources appended since the arena was this long.
    SourcesPushed(u32),
    SourcesPopped(Vec<Vec<Copiable>>),
    MergedObjectsSet(Vec<(ObjectId, u32)>),
    AttackersSet(Vec<Attacker>),
    PairsSet(Vec<[ObjectId; 2]>),
    BlockersSet(Vec<ObjectId>),
    BlocksSet(Vec<Block>),
    ExtraTurnsSet(Vec<ExtraTurn>),
    PhaseScheduleSet(Vec<ScheduledPhase>),
    LoopWatchSet(LoopWatch),
    LoopKeyPushed,
    LoopKeyPopped(Box<LoopKey>),
    LoopKeyRounds(u32, u32),
    /// The canonical words an entry had (none): see `LoopKey`.
    LoopKeyWords(u32, Option<Vec<u64>>),
    LoopKeysSet(Vec<LoopKey>),
    StaticsSeen(bool),
    TextChanged(bool),
    ShownHands(u8),
    FramePushed,
    FramePopped(Box<Frame>),
    FrameRemoved(u32, Box<Frame>),
    FrameInserted(u32),
    FrameSet(u32, Box<Frame>),
    Rng(Box<Rng>),
    Timestamp(u32),
    Outcome(Outcome),
    Unsettled(bool),
}

impl Undo {
    /// Whether the write could change what the layers work out (`GameState::chars_epoch`): anything of the objects, zones,
    /// stack, effects, players, turn, combat or last-known information, which a static ability's reach or condition may read.
    /// Not the rules' own bookkeeping - frames, the loop watch, pending and delayed triggers, the stack's arenas, mana's
    /// sources, play permissions, the random generator and the timestamp counter - which no characteristic depends on.
    pub fn layered(&self) -> bool {
        !matches!(
            self,
            Undo::TriggerPushed
                | Undo::TriggerRemoved(..)
                | Undo::TriggerInserted(_)
                | Undo::DelayedPushed
                | Undo::DelayedRemoved(..)
                | Undo::DelayedInserted(_)
                | Undo::LeftStackPushed
                | Undo::LeftStackPopped(_)
                | Undo::CostReceiptPushed
                | Undo::CostReceiptPopped(_)
                | Undo::MembersPushed(_)
                | Undo::MembersPopped(_)
                | Undo::TargetsSpilled(_)
                | Undo::TargetsUnspilled(..)
                | Undo::SharesPushed(_)
                | Undo::SharesPopped(_)
                | Undo::MergesPushed(_)
                | Undo::MergesPopped(_)
                | Undo::SourcesPushed(_)
                | Undo::SourcesPopped(_)
                | Undo::LoopWatchSet(_)
                | Undo::LoopKeyPushed
                | Undo::LoopKeyPopped(_)
                | Undo::LoopKeyRounds(..)
                | Undo::LoopKeyWords(..)
                | Undo::LoopKeysSet(_)
                | Undo::FramePushed
                | Undo::FramePopped(_)
                | Undo::FrameRemoved(..)
                | Undo::FrameInserted(_)
                | Undo::FrameSet(..)
                | Undo::Rng(_)
                | Undo::Timestamp(_)
                | Undo::Unsettled(_)
                | Undo::ShownHands(_)
                | Undo::TextChanged(_)
                // Which ability an object has changes only as it loses one, which is a write of its own: never of one it has.
                | Undo::GivenSet(_)
                | Undo::ManaFromPushed
                | Undo::ManaFromSet(..)
                | Undo::ManaFromRemoved(..)
                | Undo::ManaFromInserted(_)
                | Undo::ManaFromAll(_)
                | Undo::PermissionPushed
                | Undo::PermissionRemoved(..)
                | Undo::PermissionInserted(_)
        )
    }
}

/// A point in the journal to come back to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Mark(pub u32);

impl GameState {
    /// A game of `players` seats: at most `MAX_SEATS`, which every way a game is dealt refuses past (the host's
    /// `Session::new`), since a set of seats is a bit each in eight bits.
    pub fn new(players: usize, seed: u64) -> GameState {
        debug_assert!(players <= MAX_SEATS, "a game of {players} seats: at most {MAX_SEATS} are dealt");
        GameState {
            commander: false,
            players: vec![Player::starting(20); players],
            restricted_mana: Vec::new(),
            mana_from: Vec::new(),
            counter_stamps: Vec::new(),
            given: Vec::new(),
            objects: Vec::with_capacity(128),
            zones: vec![Vec::new(); Zone::slots(players)],
            stack: Vec::new(),
            turn: Turn::default(),
            effects: Vec::new(),
            permissions: Vec::new(),
            triggers: Vec::new(),
            delayed: Vec::new(),
            last_known: Vec::new(),
            left_stack: Vec::new(),
            members: Vec::new(),
            cost_receipts: Vec::new(),
            spill_targets: Vec::new(),
            spill_specs: Vec::new(),
            share_arena: Vec::new(),
            merges: Vec::new(),
            merged_sources: Vec::new(),
            merged_objects: Vec::new(),
            attackers: Vec::new(),
            pairs: Vec::new(),
            blockers: Vec::new(),
            blocks: Vec::new(),
            extra_turns: Vec::new(),
            phase_schedule: Vec::new(),
            loop_watch: LoopWatch::default(),
            loop_keys: Vec::new(),
            loop_index: LoopIndex::default(),
            outside_supply: Vec::new(),
            minimum_deck_size: 0,
            statics_seen: false,
            text_changed: false,
            shown_hands: 0,
            agenda: Vec::new(),
            rng: Rng::new(seed),
            next_timestamp: 1,
            next_request: 1,
            outcome: Outcome::InProgress,
            unsettled: true,
            journal: Journal::default(),
            epoch: 0,
            chars_epoch: 0,
            static_sources: std::cell::RefCell::new(StaticSources::none()),
            judged_face_up: std::cell::Cell::new(None),
            judged_as: std::cell::Cell::new(None),
            judged_entering: std::cell::Cell::new(None),
            moving_together: std::cell::RefCell::new(Vec::new()),
            settle_held: std::cell::Cell::new(0),
            returning: std::cell::Cell::new(false),
            layer_pass: LayerCache::default(),
            hand_visibility_interest: std::cell::Cell::new(None),
            given_checked: std::cell::Cell::new(None),
        }
    }

    // --- Reading ----------------------------------------------------------------------------------------------

    pub fn obj(&self, id: ObjectId) -> &Obj {
        &self.objects[id.index()]
    }

    pub fn player(&self, p: PlayerId) -> &Player {
        &self.players[p.index()]
    }

    pub fn zone(&self, zone: Zone) -> &[ObjectId] {
        &self.zones[zone.slot(self.players.len())]
    }

    pub fn battlefield(&self) -> &[ObjectId] {
        self.zone(Zone::BATTLEFIELD)
    }

    /// The cards in `player`'s library, top first: every object there but a token, which is no card (CR 108.2b) - one put
    /// there stays until the state-based actions end it (CR 111.7, 111.8). "The top card" of a library is the first of
    /// these and "the top N cards" the first N; a library with none of them has no cards in it (CR 121.4). What a draw, a
    /// mill, a look at or a reveal from the top reads, never the zone's own list.
    pub fn library_cards(&self, player: PlayerId) -> impl Iterator<Item = ObjectId> + '_ {
        self.zone(Zone::library(player)).iter().copied().filter(move |&id| !self.obj(id).token)
    }

    /// The top card of `player`'s library (`library_cards`), if it has any card in it.
    pub fn library_top(&self, player: PlayerId) -> Option<ObjectId> {
        self.library_cards(player).next()
    }

    /// Whether a resolved spell or ability's effect has taken all of `id`'s abilities (CR 611.2, 613.1f). Only half of
    /// the answer: a static ability may take them too, which only the layers know, so every rule asks
    /// `Query::lost_all_abilities` (`layers::lost_all_abilities`), never this. Free while no effect is lasting.
    pub fn lost_all_abilities_to_an_effect(&self, id: ObjectId) -> bool {
        !self.effects.is_empty() && self.effects.iter().any(|e| e.affected == id && e.kind == EffectKind::LoseAllAbilities)
    }

    /// Every seat at the table, in seat order, a player who has left the game included: for walking the zones by owner, and for
    /// what "a player" did before they left (CR 800.4i), asked of the history. "Each player" is `apnap`, never this.
    pub fn seats(&self) -> impl Iterator<Item = PlayerId> + use<> {
        (0..self.players.len() as u8).map(PlayerId)
    }

    /// Whether `p` is still in the game: a player who has lost has left it (CR 800.4a).
    pub fn in_game(&self, p: PlayerId) -> bool {
        !self.players[p.index()].lost
    }

    /// The player who makes `player`'s choices and decisions now (CR 724.5): the one controlling them, by the last effect
    /// created that gives control of them (CR 724.1a), or `player` themselves (724.8, 724.9). Only the routing of
    /// questions and what a seat sees follow it: every request is still asked of `player`, who keeps their objects and
    /// stays the active player (724.3).
    pub fn player_controller(&self, player: PlayerId) -> PlayerId {
        self.player_controller_counting(player, &[])
    }

    /// Who controlled `player` before `leavers` left the game together (CR 800.4a): `player_controller` with them still
    /// counted, while the effects that gave them control have not yet ended.
    pub fn player_controller_before_leaving(&self, player: PlayerId, leavers: &[PlayerId]) -> PlayerId {
        self.player_controller_counting(player, leavers)
    }

    fn player_controller_counting(&self, player: PlayerId, leavers: &[PlayerId]) -> PlayerId {
        let mut by = player;
        let mut latest = None;
        for e in &self.effects {
            if e.kind == EffectKind::ControlsPlayer(player)
                && latest.is_none_or(|t| e.timestamp > t)
                && (self.in_game(e.controller) || leavers.contains(&e.controller))
            {
                latest = Some(e.timestamp);
                by = e.controller;
            }
        }
        by
    }

    /// Whether `viewer` sees what `player` sees of the game now (CR 724.4): `player` themselves, or the player controlling
    /// them.
    pub fn sees_as(&self, viewer: PlayerId, player: PlayerId) -> bool {
        viewer == player || self.player_controller(player) == viewer
    }

    /// The players still in the game in turn order starting from the active one (APNAP, CR 101.4, 800.4a).
    pub fn apnap(&self) -> impl Iterator<Item = PlayerId> + use<> {
        self.turn_order_from(self.turn.active)
    }

    /// The players still in the game in turn order starting from `first` (CR 101.4, 800.4a): "starting with you, each
    /// player". A `first` who has left is passed over.
    pub fn turn_order_from(&self, first: PlayerId) -> impl Iterator<Item = PlayerId> + use<> {
        let n = self.players.len() as u8;
        let left = self.left_mask();
        (0..n).map(move |i| (first.0 + i) % n).filter(move |&i| left & (1 << i) == 0).map(PlayerId)
    }

    fn left_mask(&self) -> u32 {
        self.players.iter().enumerate().fold(0, |mask, (i, pl)| mask | (pl.lost as u32) << i)
    }

    pub fn next_player(&self, p: PlayerId) -> PlayerId {
        PlayerId((p.0 + 1) % self.players.len() as u8)
    }

    /// Every opponent `p` has had in this game, the ones who have left it included: for what opponents did, or had happen to
    /// them, asked of the history, which finds the actions of a player who has left (CR 800.4i). What opponents have, do or
    /// are dealt now is `opponents`.
    pub fn opponents_ever(&self, p: PlayerId) -> impl Iterator<Item = PlayerId> + use<> {
        self.seats().filter(move |&o| o != p)
    }

    /// The opponents of `p` still in the game: a player who has lost has left it (CR 800.4a) and is no one's opponent.
    pub fn opponents(&self, p: PlayerId) -> impl Iterator<Item = PlayerId> + use<> {
        let n = self.players.len() as u8;
        let left = self.left_mask();
        (0..n).filter(move |&i| i != p.0 && left & (1 << i) == 0).map(PlayerId)
    }

    pub fn is_over(&self) -> bool {
        self.outcome != Outcome::InProgress
    }

    pub fn mark(&self) -> Mark {
        Mark(self.journal.base + self.journal.entries.len() as u32)
    }

    // --- Writing ----------------------------------------------------------------------------------------------

    fn log(&mut self, undo: Undo) {
        self.epoch += 1;
        if undo.layered() {
            self.chars_epoch += 1;
        }
        self.journal.entries.push(undo);
    }

    /// Changes one object's row.
    pub fn update_obj(&mut self, id: ObjectId, f: impl FnOnce(&mut Obj)) {
        let old = self.objects[id.index()];
        f(&mut self.objects[id.index()]);
        if self.objects[id.index()] != old {
            self.log(Undo::Object(id, Box::new(old)));
            self.set_unsettled();
        }
    }

    /// A new object, in no zone's list yet.
    pub fn push_obj(&mut self, obj: Obj) -> ObjectId {
        // A new object has no counters (CR 400.7): those it arrives with are put on it by the put path once it is here
        // (`cantrip_rules::counters`). `Obj` is `Copy`, so a copy of an object that has some would bring them in past it.
        debug_assert!(!obj.has_counters(), "a new object carries counters past the put path");
        let id = ObjectId(self.objects.len() as u32);
        self.objects.push(obj);
        self.log(Undo::ObjectPushed);
        id
    }

    /// An object in no zone that keeps `id` as it is now - its row, the counters on it included, which nobody puts there - and
    /// `known`, its characteristics (CR 608.2h), while `id` itself goes on as it was: what a player who leaves the game had of
    /// another's (`Had`).
    pub fn push_as_it_was(&mut self, id: ObjectId, known: LastKnown) -> ObjectId {
        let it = ObjectId(self.objects.len() as u32);
        let known = self.last_known_push(LastKnown { id: it, ..known });
        let mut o = *self.obj(id);
        o.zone = Zone::GONE;
        o.last_known = Some(known);
        o.commander_id = o.commander_id.or(o.commander.then_some(id));
        o.commander_return_pending = false;
        self.objects.push(o);
        self.log(Undo::ObjectPushed);
        it
    }

    /// Takes back `id`, the last object pushed, before anything has come to refer to it: an object made only to be asked
    /// about, which turned out not to be needed.
    pub fn pop_obj(&mut self, id: ObjectId) {
        assert_eq!(id.index() + 1, self.objects.len(), "only the last object pushed is taken back");
        let obj = self.objects.pop().expect("an object");
        self.log(Undo::ObjectPopped(Box::new(obj)));
    }

    pub fn update_player(&mut self, p: PlayerId, f: impl FnOnce(&mut Player)) {
        let old = self.players[p.index()];
        f(&mut self.players[p.index()]);
        if self.players[p.index()] != old {
            self.log(Undo::Player(p, Box::new(old)));
            self.set_unsettled();
        }
    }

    /// The restricted mana in `player`'s pool, each restriction with its mana (CR 106.6).
    pub fn restricted_of(&self, player: PlayerId) -> impl Iterator<Item = (ManaRestriction, ManaPool)> + '_ {
        self.restricted_mana.iter().filter(move |r| r.player == player).map(|r| (r.restriction, r.pool))
    }

    /// Whether `player`'s pool holds any restricted mana.
    pub fn has_restricted_mana(&self, player: PlayerId) -> bool {
        self.restricted_mana.iter().any(|r| r.player == player)
    }

    /// The mana in `player`'s pool by the source that produced it (CR 106.3), restricted or not.
    pub fn mana_from_of(&self, player: PlayerId) -> impl Iterator<Item = &ManaFrom> + '_ {
        self.mana_from.iter().filter(move |m| m.player == player)
    }

    /// Adds `n` mana of one kind that `source` produced (CR 106.3) to `player`'s pool (CR 106.4): mana `restriction` limits,
    /// if it has one (CR 106.6), kept apart; mana that lasts as `lasts` says (CR 106.4, 500.5), restricted or not - Klauth,
    /// Unrivaled Ancient's mana is both spent only to cast spells and not lost as steps and phases end until end of turn.
    /// How long each of it lasts is its entry's in `mana_from`, which the pools' emptying reads (`empty_mana_keeping`). Its
    /// source is a snow source or nothing a card asks about: a test's mana; the rules say what it was (`add_mana_riding`).
    pub fn add_mana(&mut self, player: PlayerId, mana: Mana, n: u32, source: ObjectId, restriction: Option<ManaRestriction>, lasts: ManaLasts, snow: bool) {
        let kinds = if snow { SourceKinds::of(SourceKind::Snow) } else { SourceKinds::NONE };
        self.add_mana_riding(player, mana, n, source, restriction, lasts, kinds, 0);
    }

    /// `add_mana`, of a source that was `kinds` as it produced it (`ManaFrom::kinds`), and that a delayed triggered ability
    /// rides (`ManaFrom::rider`; 0 for none).
    #[allow(clippy::too_many_arguments)]
    pub fn add_mana_riding(&mut self, player: PlayerId, mana: Mana, n: u32, source: ObjectId, restriction: Option<ManaRestriction>, lasts: ManaLasts, kinds: SourceKinds, rider: u32) {
        let m = mana as usize;
        // A pool has no limit (CR 106.4); its counts are `u32`, past any number of rounds a loop is let run, and saturate
        // rather than wrap so that the sources' entries still add up to them.
        let held = match restriction {
            Some(r) => self.restricted_mana.iter().find(|e| e.player == player && e.restriction == r).map_or(0, |e| e.pool.0[m]),
            None => self.player(player).pool.0[m],
        };
        let n = n.min(u32::MAX - held);
        if n == 0 {
            return;
        }
        match restriction {
            Some(r) => self.add_restricted_mana(player, r, mana, n),
            None => self.update_player(player, |p| {
                if lasts != ManaLasts::Step {
                    p.lasting.0[m] = p.lasting_mana().0[m] + n;
                }
                p.pool.0[m] += n;
            }),
        }
        match self.mana_from.iter().position(|e| e.player == player && e.restriction == restriction && e.source == source && e.lasts == lasts && e.kinds == kinds && e.rider == rider) {
            Some(at) => {
                let old = self.mana_from[at];
                self.mana_from[at].pool.0[m] += n;
                self.log(Undo::ManaFromSet(at as u32, Box::new(old)));
            }
            None => {
                let mut pool = ManaPool::default();
                pool.0[m] = n;
                self.mana_from.push(ManaFrom { player, restriction, source, kinds, lasts, rider, pool });
                self.log(Undo::ManaFromPushed);
            }
        }
    }

    /// Spends up to `n` mana of one kind from `player`'s pool: of `restriction`, or ordinary mana for none, and of the
    /// sources `pick` allows - the mana that does not last before the mana that does, then in the order it came. How much
    /// there was to spend; each source's share is pushed onto `taken` (CR 106.3), with what that source was as it produced it
    /// and the delayed ability that mana carries (`ManaFrom::rider`).
    pub fn spend_mana(
        &mut self,
        player: PlayerId,
        restriction: Option<ManaRestriction>,
        mana: Mana,
        n: u32,
        pick: ManaPick,
        taken: &mut Vec<ManaTaken>,
    ) -> u32 {
        let m = mana as usize;
        let mut left = n;
        for lasts in [ManaLasts::Step, ManaLasts::Combat, ManaLasts::Turn] {
            let mut at = 0;
            while left > 0 && at < self.mana_from.len() {
                let e = self.mana_from[at];
                if e.player == player && e.restriction == restriction && e.lasts == lasts && e.pool.0[m] > 0 && pick.takes(&e) {
                    let take = e.pool.0[m].min(left);
                    left -= take;
                    taken.push(ManaTaken { source: e.source, mana, n: take, kinds: e.kinds, rider: e.rider, restriction: e.restriction, lasts: e.lasts });
                    let mut after = e;
                    after.pool.0[m] -= take;
                    if after.pool.is_empty() {
                        self.mana_from.remove(at);
                        self.log(Undo::ManaFromRemoved(at as u32, Box::new(e)));
                        continue;
                    }
                    self.mana_from[at] = after;
                    self.log(Undo::ManaFromSet(at as u32, Box::new(e)));
                }
                at += 1;
            }
        }
        let spent = n - left;
        if spent == 0 {
            return 0;
        }
        match restriction {
            Some(r) => {
                self.spend_restricted_mana(player, r, mana, spent);
            }
            None => {
                let lasting: u32 =
                    self.mana_from.iter().filter(|e| e.player == player && e.restriction.is_none() && e.lasts != ManaLasts::Step).map(|e| e.pool.0[m]).sum();
                self.update_player(player, |p| {
                    p.pool.0[m] -= spent;
                    p.lasting.0[m] = lasting;
                });
            }
        }
        spent
    }

    /// Empties `player`'s pool as `ending` ends (CR 106.4, 500.5): a step, the combat phase or the turn - all of it but the
    /// mana that lasts past that (`ManaLasts`, CR 500.5a).
    pub fn empty_mana(&mut self, player: PlayerId, ending: ManaLasts) {
        self.empty_mana_keeping(player, ending, [false; 6], None);
    }

    /// The mana of `restriction` in `player`'s pool - ordinary mana for none - that lasts past `ending` (CR 106.4, 500.5): what
    /// emptying the pool as it ends leaves of it.
    pub fn mana_lasting_past(&self, player: PlayerId, restriction: Option<ManaRestriction>, ending: ManaLasts) -> ManaPool {
        let mut lasting = ManaPool::default();
        for e in self.mana_from.iter().filter(|e| e.player == player && e.restriction == restriction && e.lasts > ending) {
            for (k, n) in lasting.0.iter_mut().zip(e.pool.0) {
                *k += n;
            }
        }
        lasting
    }

    /// Whether `player` would lose some unspent mana as `ending` ends, but for the types `kept` names: what
    /// `empty_mana_keeping` empties or turns into other mana. An effect that would turn the mana lost into other mana
    /// (CR 614.1a) has nothing to replace, and no one is asked which applies (CR 616.1), when this is false.
    pub fn would_lose_mana(&self, player: PlayerId, ending: ManaLasts, kept: [bool; 6]) -> bool {
        let pool = &self.players[player.index()].pool;
        let lasting = if pool.is_empty() { ManaPool::default() } else { self.mana_lasting_past(player, None, ending) };
        let ordinary = (0..6).any(|m| !kept[m] && pool.0[m] > lasting.0[m]);
        ordinary
            || self.restricted_mana.iter().filter(|r| r.player == player).any(|r| {
                let lasting = self.mana_lasting_past(player, Some(r.restriction), ending);
                (0..6).any(|m| !kept[m] && r.pool.0[m] > lasting.0[m])
            })
    }

    /// `empty_mana`, except for the types of mana `kept` names (indexed by `Mana`). A static ability says the player doesn't
    /// lose that unspent mana as steps and phases end (CR 500.5: Electro, Assaulting Battery, Upwelling). That mana stays,
    /// restricted or not (CR 106.6). Kept mana whose own duration ran out with `ending` stays as ordinary mana. It is lost at
    /// the first ending after this that nothing keeps it through.
    ///
    /// With `becomes`, mana that would be lost is not: it becomes mana of that type instead and stays (CR 614.1a; Ozai, the
    /// Phoenix King's "that mana becomes red instead"), with its source, restriction and rider, as ordinary mana from now on.
    /// Mana already of that type becomes what it was, so it simply stays.
    pub fn empty_mana_keeping(&mut self, player: PlayerId, ending: ManaLasts, kept: [bool; 6], becomes: Option<Mana>) {
        if !self.players[player.index()].pool.is_empty() || !self.players[player.index()].lasting.is_empty() {
            let lasting = self.mana_lasting_past(player, None, ending);
            self.update_player(player, |pl| {
                for (m, &keep) in kept.iter().enumerate() {
                    if !keep {
                        let lost = pl.pool.0[m].saturating_sub(lasting.0[m]);
                        pl.pool.0[m] -= lost;
                        if let Some(into) = becomes {
                            pl.pool.0[into as usize] += lost;
                        }
                    }
                }
                pl.lasting = lasting;
            });
        }
        self.empty_restricted_mana(player, ending, kept, becomes);
        if self.mana_from.iter().any(|e| e.player == player && e.lasts <= ending) {
            let old = self.mana_from.clone();
            let mut after: Vec<ManaFrom> = Vec::with_capacity(old.len());
            for e in &old {
                if e.player != player || e.lasts > ending {
                    after.push(*e);
                    continue;
                }
                let mut pool = ManaPool::default();
                for (m, &keep) in kept.iter().enumerate() {
                    if keep {
                        pool.0[m] += e.pool.0[m];
                    } else if let Some(into) = becomes {
                        pool.0[into as usize] += e.pool.0[m];
                    }
                }
                if pool.is_empty() {
                    continue;
                }
                // What is kept is ordinary mana from now on: one entry per source, what it was and restriction, as `add_mana`
                // keeps it. The parts add up to no more than the pool holds, so this cannot overflow.
                match after.iter_mut().find(|a| a.player == player && a.source == e.source && a.kinds == e.kinds && a.restriction == e.restriction && a.rider == e.rider && a.lasts == ManaLasts::Step) {
                    Some(a) => {
                        for (k, n) in a.pool.0.iter_mut().zip(pool.0) {
                            *k += n;
                        }
                    }
                    None => after.push(ManaFrom { pool, lasts: ManaLasts::Step, ..*e }),
                }
            }
            self.mana_from = after;
            self.log(Undo::ManaFromAll(old));
        }
    }

    /// Adds `n` mana of one kind under `restriction` to `player`'s pool: the pool alone, without its source (`add_mana`).
    fn add_restricted_mana(&mut self, player: PlayerId, restriction: ManaRestriction, mana: Mana, n: u32) {
        if n == 0 {
            return;
        }
        let old = self.restricted_mana.clone();
        match self.restricted_mana.iter_mut().find(|r| r.player == player && r.restriction == restriction) {
            Some(r) => r.pool.0[mana as usize] += n,
            None => {
                let mut pool = ManaPool::default();
                pool.0[mana as usize] = n;
                self.restricted_mana.push(RestrictedMana { player, restriction, pool });
            }
        }
        self.log(Undo::RestrictedManaSet(old));
        self.set_unsettled();
    }

    /// Spends up to `n` mana of one kind under `restriction` from `player`'s pool: the pool alone (`spend_mana`).
    fn spend_restricted_mana(&mut self, player: PlayerId, restriction: ManaRestriction, mana: Mana, n: u32) -> u32 {
        let Some(at) = self.restricted_mana.iter().position(|r| r.player == player && r.restriction == restriction) else {
            return 0;
        };
        let take = self.restricted_mana[at].pool.get(mana).min(n);
        if take == 0 {
            return 0;
        }
        let old = self.restricted_mana.clone();
        self.restricted_mana[at].pool.0[mana as usize] -= take;
        if self.restricted_mana[at].pool.is_empty() {
            self.restricted_mana.remove(at);
        }
        self.log(Undo::RestrictedManaSet(old));
        self.set_unsettled();
        take
    }

    /// Empties `player`'s restricted mana as `ending` ends (CR 106.4, 500.5) but for what lasts past it (`ManaLasts`, read from
    /// `mana_from` before `empty_mana_keeping` rewrites it) and the types `kept` names, the rest becoming `becomes` where it is
    /// given: the pool alone (`empty_mana_keeping`).
    fn empty_restricted_mana(&mut self, player: PlayerId, ending: ManaLasts, kept: [bool; 6], becomes: Option<Mana>) {
        if !self.has_restricted_mana(player) {
            return;
        }
        let old = self.restricted_mana.clone();
        let lasting: Vec<ManaPool> =
            old.iter().map(|r| if r.player == player { self.mana_lasting_past(player, Some(r.restriction), ending) } else { ManaPool::default() }).collect();
        for (r, lasting) in self.restricted_mana.iter_mut().zip(lasting).filter(|(r, _)| r.player == player) {
            let mut lost = 0;
            for ((n, &keep), stays) in r.pool.0.iter_mut().zip(kept.iter()).zip(lasting.0) {
                if !keep {
                    let gone = n.saturating_sub(stays);
                    *n -= gone;
                    lost += gone;
                }
            }
            if let Some(into) = becomes {
                r.pool.0[into as usize] += lost;
            }
        }
        self.restricted_mana.retain(|r| r.player != player || !r.pool.is_empty());
        if self.restricted_mana != old {
            self.log(Undo::RestrictedManaSet(old));
            self.set_unsettled();
        }
    }

    pub fn update_turn(&mut self, f: impl FnOnce(&mut Turn)) {
        let old = self.turn;
        f(&mut self.turn);
        if self.turn != old {
            self.log(Undo::Turn(Box::new(old)));
        }
    }

    pub fn zone_insert(&mut self, zone: Zone, at: usize, id: ObjectId) {
        let slot = zone.slot(self.players.len());
        self.zones[slot].insert(at, id);
        self.log(Undo::ZoneInserted { slot: slot as u32, at: at as u32 });
        self.set_unsettled();
    }

    pub fn zone_push(&mut self, zone: Zone, id: ObjectId) {
        let at = self.zone(zone).len();
        self.zone_insert(zone, at, id);
    }

    pub fn zone_remove(&mut self, zone: Zone, id: ObjectId) -> bool {
        let slot = zone.slot(self.players.len());
        let Some(at) = self.zones[slot].iter().position(|&o| o == id) else {
            return false;
        };
        self.zones[slot].remove(at);
        self.log(Undo::ZoneRemoved { slot: slot as u32, at: at as u32, id });
        self.set_unsettled();
        true
    }

    pub fn stack_push(&mut self, mut item: StackItem) {
        // A new item is named by a timestamp (CR 115.1: abilities on the stack can be targeted); one put back after
        // others were taken off it keeps its name.
        if item.serial == 0 {
            item.serial = self.timestamp();
        }
        self.stack.push(item);
        self.log(Undo::StackPushed);
        self.set_unsettled();
    }

    pub fn stack_pop(&mut self) -> Option<StackItem> {
        let item = self.stack.pop()?;
        self.log(Undo::StackPopped(Box::new(item)));
        self.set_unsettled();
        Some(item)
    }

    pub fn stack_set(&mut self, at: usize, item: StackItem) {
        let old = self.stack[at];
        self.stack[at] = item;
        self.log(Undo::StackSet(at as u32, Box::new(old)));
    }

    /// Removes the item at `at`, keeping the order of the rest (a countered spell below the top).
    pub fn stack_remove(&mut self, at: usize) -> StackItem {
        // Popping down to it and pushing the rest back keeps the journal to its two kinds of stack entry.
        let mut above = Vec::new();
        while self.stack.len() > at + 1 {
            above.push(self.stack_pop().expect("above"));
        }
        let item = self.stack_pop().expect("the item");
        if item.kind != StackKind::Triggered || self.player(item.controller).lost {
            self.left_stack.push(item);
            self.log(Undo::LeftStackPushed);
        }
        while let Some(back) = above.pop() {
            self.stack_push(back);
        }
        item
    }

    pub fn effect_push(&mut self, effect: ContinuousEffect) {
        if matches!(effect.kind, EffectKind::ChangeText { .. }) {
            self.see_text_change();
        }
        self.effects.push(effect);
        self.log(Undo::EffectPushed);
        self.set_unsettled();
    }

    /// Replaces the effect at `at` with `effect`, in its place: a prevention shield reduced (CR 615.7).
    pub fn effect_set(&mut self, at: usize, effect: ContinuousEffect) {
        if matches!(effect.kind, EffectKind::ChangeText { .. }) {
            self.see_text_change();
        }
        let old = std::mem::replace(&mut self.effects[at], effect);
        self.log(Undo::EffectSet(at as u32, Box::new(old)));
        self.set_unsettled();
    }

    /// Keeps the effects at the indices `keep` marks true (one flag per effect, in order); the rest go. A copy effect
    /// that goes is undone (`effect_remove`).
    pub fn effects_keep(&mut self, keep: &[bool]) {
        debug_assert_eq!(keep.len(), self.effects.len(), "one flag per effect");
        for i in (0..self.effects.len()).rev() {
            if !keep[i] {
                self.effect_remove(i);
            }
        }
    }

    /// Removes every effect `keep` refuses, keeping the order of the rest. A copy effect that goes is undone
    /// (`effect_remove`).
    pub fn effects_retain(&mut self, mut keep: impl FnMut(&ContinuousEffect) -> bool) {
        let mut i = self.effects.len();
        while i > 0 {
            i -= 1;
            if !keep(&self.effects[i]) {
                self.effect_remove(i);
            }
        }
    }

    /// Removes the effect at `at`. Every way an effect ends comes here, so a copy effect (CR 707.2, layer 1) is undone
    /// whatever ended it - the turn's end, a "for as long as" condition (CR 611.2b), its source leaving: the permanent's
    /// copiable values are what the copy effects left on it make them, applied in timestamp order (CR 613.2a, 613.7).
    /// Each copy effect holds the values it was applied over (`EffectKind::RestoreCopy`), so the copy effects on one
    /// permanent are a chain from its own values up to `Obj::copy`: the next later one is handed the ended one's values
    /// to apply over, and with none later the permanent itself is - if it is still that permanent, on the battlefield or
    /// phased out (CR 400.7: an object that has left keeps what it last was).
    fn effect_remove(&mut self, at: usize) {
        let effect = self.effects.remove(at);
        self.log(Undo::EffectRemoved(at as u32, Box::new(effect)));
        self.set_unsettled();
        let EffectKind::RestoreCopy(prior) = effect.kind else { return };
        // A merge just above it in timestamp order (CR 731.2a: a copiable effect) is handed the values it applied over, and
        // the merged permanent's values are worked out again from there (`rechain_merged`).
        if let Some(merge) = self.merge_of(effect.affected) {
            let above_copy = self
                .effects
                .iter()
                .filter(|l| l.affected == effect.affected && l.timestamp > effect.timestamp && matches!(l.kind, EffectKind::RestoreCopy(_)))
                .map(|l| l.timestamp)
                .min()
                .unwrap_or(u32::MAX);
            if let Some(at) = merge.parts.iter().position(|p| p.timestamp > effect.timestamp && p.timestamp < above_copy) {
                let mut merge = merge.clone();
                merge.parts[at].prior = prior;
                let obj = self.obj(effect.affected);
                if obj.became.is_none() && (obj.zone.is(ZoneKind::Battlefield) || obj.zone.is(ZoneKind::PhasedOut)) {
                    self.set_merge(effect.affected, merge);
                }
                return;
            }
        }
        let above = self
            .effects
            .iter()
            .enumerate()
            .filter(|(_, l)| {
                l.affected == effect.affected && l.timestamp > effect.timestamp && matches!(l.kind, EffectKind::RestoreCopy(_))
            })
            .min_by_key(|(_, l)| l.timestamp)
            .map(|(i, _)| i);
        match above {
            Some(i) => {
                let later = self.effects[i];
                self.effect_set(i, ContinuousEffect { kind: EffectKind::RestoreCopy(prior), ..later });
            }
            None => {
                // On the battlefield or phased out, the same object either way (CR 702.26d).
                let obj = self.obj(effect.affected);
                if obj.became.is_none() && (obj.zone.is(ZoneKind::Battlefield) || obj.zone.is(ZoneKind::PhasedOut)) {
                    self.update_obj(effect.affected, |o| o.copy = prior);
                }
            }
        }
    }

    /// The values beneath the copiable values `id` holds at `level` of its copy chain (`effect_remove`): those the copy
    /// effect latest in timestamp order before `level` was applied over, with that effect's timestamp, or `None` where no
    /// copy effect is before it - the values are the ones it entered with, over its own. `level` is a copy effect's
    /// timestamp for the values it was applied over, and `u32::MAX` for the object's own (`Obj::copy`). A merge between
    /// keeps the values under it as its own (CR 731.2a), so the copy effect below it is the one that made them. What a copy
    /// effect that doesn't copy a characteristic leaves it as (CR 707.9c, 613.2a: `Copiable::uncopied_color`).
    pub fn copy_beneath(&self, id: ObjectId, level: u32) -> Option<(Option<Copiable>, u32)> {
        self.effects
            .iter()
            .filter(|e| e.affected == id && e.timestamp < level)
            .filter_map(|e| match e.kind {
                EffectKind::RestoreCopy(prior) => Some((prior, e.timestamp)),
                _ => None,
            })
            .max_by_key(|&(_, t)| t)
    }

    /// The color chosen for `by`'s object (CR 607.2d), to `by`, one of its abilities: only if `by` is linked to the ability
    /// that chose it. A resolving ability asks with `Query::linked`; a static, mana or triggered ability of the object's text
    /// with `Query::linked_to`.
    pub fn chosen_color(&self, by: Linked) -> Option<Color> {
        self.obj(by.object).marks.choices.color(by)
    }

    /// The creature or land type chosen for `by`'s object, to `by` (`chosen_color`).
    pub fn chosen_subtype(&self, by: Linked) -> Option<Subtype> {
        self.obj(by.object).marks.choices.subtype(by)
    }

    /// Two ordered subtypes chosen for this object by its linked text (CR 607.2d).
    pub fn chosen_subtype_pair(&self, by: Linked) -> Option<[Subtype; 2]> {
        self.obj(by.object).marks.choices.subtype_pair(by)
    }

    /// The creature type chosen in secret for `by`'s object, to `by`, and who chose it: the only player who may reveal it.
    pub fn secret_subtype(&self, by: Linked) -> Option<(Subtype, PlayerId)> {
        self.obj(by.object).marks.choices.secret_subtype(by)
    }

    /// The player chosen for `by`'s object, to `by` (`chosen_color`).
    pub fn chosen_player(&self, by: Linked) -> Option<PlayerId> {
        self.obj(by.object).marks.choices.player(by)
    }

    /// The card name chosen for `by`'s object, to `by` (`chosen_color`).
    pub fn chosen_card(&self, by: Linked) -> Option<CardId> {
        self.obj(by.object).marks.choices.card(by)
    }

    /// The word chosen for `by`'s object (CR 607.2f), to `by` (`chosen_color`).
    pub fn chosen_option(&self, by: Linked) -> Option<ChosenOption> {
        self.obj(by.object).marks.choices.option(by)
    }

    /// The number chosen as this permanent entered (CR 614.12a, 607.2d), to the linked ability.
    pub fn chosen_number(&self, by: Linked) -> Option<u32> {
        self.obj(by.object).marks.choices.number(by)
    }

    /// The object chosen for `by`'s object, to `by` (`chosen_color`), wherever it is now.
    pub fn chosen_object(&self, by: Linked) -> Option<ObjectId> {
        self.obj(by.object).marks.choices.object(by)
    }

    /// The ability that made the emblem `id` (`Choices::maker`), for one whose text names that object (`Query::made_by`).
    pub fn made_by(&self, id: ObjectId) -> Option<Linked> {
        self.obj(id).marks.choices.maker()
    }

    pub fn permission_push(&mut self, permission: PlayPermission) {
        self.permissions.push(permission);
        self.log(Undo::PermissionPushed);
    }

    /// Whether `p` lets `card` be played from where it is now, as far as what it covers goes (`Playable`): the card it was
    /// given for, or a card in exile linked to the object it names (CR 607.2a, 611.2c).
    pub fn permission_covers(&self, p: &PlayPermission, card: ObjectId) -> bool {
        match p.what {
            Playable::Card(c) => c == card,
            Playable::ExiledWith { by, .. } => {
                let obj = self.obj(card);
                obj.zone.is(ZoneKind::Exile) && !obj.card_copy && obj.exiled.is_some_and(|l| l.is_by(by))
            }
        }
    }

    /// Whether a permission's "for as long as you control" duration still holds (`Expiry::WhileControls`, CR 611.2b): its
    /// holder controls that object, still the object it was (CR 400.7), on the battlefield (phased out is not, CR
    /// 702.26f). Any other expiry holds as far as this goes.
    pub fn permission_lasts(&self, p: &PlayPermission) -> bool {
        p.grant.expiry.controlled().is_none_or(|source| {
            let obj = self.obj(source);
            obj.became.is_none() && obj.zone.is(ZoneKind::Battlefield) && obj.controller == p.player
        })
    }

    /// Ends each "for as long as you control" permission whose duration no longer holds (`permission_lasts`): for good,
    /// whatever happens later (CR 611.2b). Free while there is none.
    pub fn end_lapsed_permissions(&mut self) {
        if self.permissions.iter().any(|p| !self.permission_lasts(p)) {
            let keep: Vec<bool> = self.permissions.iter().map(|p| self.permission_lasts(p)).collect();
            let mut at = keep.len();
            self.permissions_retain(|_| {
                at -= 1;
                keep[at]
            });
        }
    }

    /// Removes every permission `keep` says not to keep, keeping the order of the rest.
    pub fn permissions_retain(&mut self, mut keep: impl FnMut(&PlayPermission) -> bool) {
        let mut i = self.permissions.len();
        while i > 0 {
            i -= 1;
            if !keep(&self.permissions[i]) {
                let p = self.permissions.remove(i);
                self.log(Undo::PermissionRemoved(i as u32, Box::new(p)));
            }
        }
    }

    pub fn trigger_push(&mut self, trigger: PendingTrigger) {
        self.triggers.push(trigger);
        self.log(Undo::TriggerPushed);
    }

    pub fn trigger_remove(&mut self, at: usize) -> PendingTrigger {
        let trigger = self.triggers.remove(at);
        self.log(Undo::TriggerRemoved(at as u32, Box::new(trigger)));
        trigger
    }

    pub fn delayed_push(&mut self, delayed: Delayed) {
        self.delayed.push(delayed);
        self.log(Undo::DelayedPushed);
    }

    pub fn delayed_remove(&mut self, at: usize) -> Delayed {
        let d = self.delayed.remove(at);
        self.log(Undo::DelayedRemoved(at as u32, Box::new(d)));
        d
    }

    /// A number for the delayed ability that will ride mana about to be produced (`DelayedWhen::ThatMana`): one no
    /// waiting delayed ability or mana in a pool has, so that no other mana is told for that mana.
    pub fn new_mana_rider(&self) -> u32 {
        let mut n = self.delayed.iter().filter_map(|d| match d.when { DelayedWhen::ThatMana(n) => Some(n), _ => None }).max().unwrap_or(0).wrapping_add(1);
        while n == 0 || self.mana_rider_used(n) {
            n = n.wrapping_add(1);
        }
        n
    }

    /// Whether some waiting delayed ability or mana in a pool has this rider number (`DelayedWhen::ThatMana`).
    pub fn mana_rider_used(&self, n: u32) -> bool {
        self.mana_from.iter().any(|e| e.rider == n) || self.delayed.iter().any(|d| d.when == DelayedWhen::ThatMana(n))
    }

    /// Removes each "when that mana is spent" delayed ability none of whose mana is left in a pool (`DelayedWhen::ThatMana`):
    /// spent on something it didn't trigger on, or lost as a step ended (CR 500.5). It can't trigger again.
    pub fn drop_spent_mana_riders(&mut self) {
        let mut at = 0;
        while at < self.delayed.len() {
            if let DelayedWhen::ThatMana(n) = self.delayed[at].when
                && !self.mana_from.iter().any(|e| e.rider == n)
            {
                self.delayed_remove(at);
                continue;
            }
            at += 1;
        }
    }

    /// Keeps last-known information (CR 608.2h): an object's as it ceases to be that object, or a spell's as it becomes
    /// cast (`StackItem::cast_known`); or an object as an event saw it, for the history (an attacker as it was declared,
    /// `Event::Attacks::known`; a permanent as it entered, `Event::Entered::known`). The row it is kept in.
    pub fn last_known_push(&mut self, row: LastKnown) -> u32 {
        self.last_known.push(row);
        self.log(Undo::LastKnownPushed);
        self.last_known.len() as u32 - 1
    }

    /// Records a fact of this turn.


    /// Add immutable receipt provenance and journal its allocation.
    pub fn cost_receipt_push(&mut self, receipt: CostReceiptDetails) -> u32 {
        let id = self.cost_receipts.len() as u32;
        self.cost_receipts.push(receipt);
        self.log(Undo::CostReceiptPushed);
        id
    }

    /// Keeps immutable object identities for a triggered batch or a source's last-known combat relationships.
    pub fn members_push(&mut self, objects: &[ObjectId]) -> Span {
        let start = self.members.len();
        if objects.is_empty() {
            return Span::default();
        }
        self.members.extend_from_slice(objects);
        self.log(Undo::MembersPushed(start as u32));
        Span { start: start as u32, len: objects.len() as u32 }
    }

    /// Keeps what a player had as they left the game (`Had`, CR 800.4i).
    pub fn had_push(&mut self, permanents: &[ObjectId], hand: &[ObjectId], graveyard: &[ObjectId]) -> Had {
        let span = self.members_push(&[permanents, hand, graveyard].concat());
        Had::new(span.start, permanents.len(), hand.len(), graveyard.len())
    }

    /// The objects a span names.
    pub fn members(&self, span: Span) -> &[ObjectId] {
        &self.members[span.start as usize..span.start as usize + span.len as usize]
    }

    // --- Merged permanents (CR 731) -------------------------------------------------------------------------------

    /// What represents `id` besides its own card, if it is a merged permanent (CR 731.2; `merged_objects`).
    pub fn merge_of(&self, id: ObjectId) -> Option<&Merge> {
        self.merged_objects.iter().find(|&&(o, _)| o == id).map(|&(_, n)| &self.merges[n as usize - 1])
    }

    /// The values whose abilities a merged permanent's copiable values also have (`Copiable::merged`): its other components'
    /// (CR 702.140e). Empty for any other values.
    pub fn merged_sources(&self, values: &Copiable) -> &[Copiable] {
        match values.merged {
            0 => &[],
            n => &self.merged_sources[n as usize - 1],
        }
    }

    /// Keeps the values a merged permanent's values give the abilities of (`Copiable::merged`), none of them merged itself:
    /// one more than the index of their run in `merged_sources`, zero for none.
    pub fn merged_sources_push(&mut self, sources: &[Copiable]) -> u32 {
        if sources.is_empty() {
            return 0;
        }
        let at = self.merged_sources.len();
        self.merged_sources.push(sources.iter().map(|s| s.unmerged()).collect());
        self.log(Undo::SourcesPushed(at as u32));
        at as u32 + 1
    }

    /// Points the merged permanent `id` at the version `version` of `merges` (`merged_objects`).
    fn point_merge(&mut self, id: ObjectId, version: u32) {
        let old = self.merged_objects.clone();
        match self.merged_objects.iter_mut().find(|(o, _)| *o == id) {
            Some(entry) => entry.1 = version,
            None => self.merged_objects.push((id, version)),
        }
        self.log(Undo::MergedObjectsSet(old));
        self.set_unsettled();
    }

    /// Makes `merge` what represents `id` besides its own card (CR 731.2), a new version of it, and works out the copiable
    /// values it leaves the permanent (`rechain_merged`).
    pub fn set_merge(&mut self, id: ObjectId, merge: Merge) {
        let at = self.merges.len();
        self.merges.push(merge);
        self.log(Undo::MergesPushed(at as u32));
        self.point_merge(id, at as u32 + 1);
        self.rechain_merged(id);
    }

    /// Works out a merged permanent's copiable values again (CR 613.2a, 613.7, 731.2a): its copy effects and merges, each a
    /// copiable effect, in timestamp order. Each merge applies over the values the one just below it in that order leaves -
    /// the permanent's own face's at the bottom - and a copy effect replaces them all: a merge that put a card on top has that
    /// card's values and every ability of what it merged with (CR 702.140e), one under the permanent the values it merged
    /// with and every ability of the card (the release notes: "if a creature that's a copy of another creature mutates, the
    /// characteristics it gains from mutating apply after applying the copy effect"). The result is written where the copy
    /// chain keeps it: the next copy effect's prior values, or the object's own (`Obj::copy`) at the top. Called whenever a
    /// merge is made, a component's face turns, or a copy effect below a merge ends (`effect_remove`).
    pub fn rechain_merged(&mut self, id: ObjectId) {
        let Some(merge) = self.merge_of(id).cloned() else { return };
        let mut links: Vec<(usize, u32)> = self
            .effects
            .iter()
            .enumerate()
            .filter(|(_, e)| e.affected == id && matches!(e.kind, EffectKind::RestoreCopy(_)))
            .map(|(i, e)| (i, e.timestamp))
            .collect();
        links.sort_by_key(|&(_, t)| t);
        let mut parts = merge.parts.clone();
        let mut below: Option<Option<Copiable>> = None;
        // Whether the values below are the permanent's own component's, unmerged and unchanged by a copy effect: a face-down
        // one gives no abilities (CR 731.2e, 708.2).
        let mut own_below = true;
        let mut previous = 0u32;
        let mut result = None;
        for i in 0..parts.len() {
            let stamp = parts[i].timestamp;
            let copied_between = links.iter().any(|&(_, t)| t < stamp && (i == 0 || t > previous));
            if copied_between {
                own_below = false;
            }
            // The values just below: a merge's result, or - where a copy effect, or nothing, is just below - those the chain
            // gave this merge (`Part::prior`), which only a copy effect below it ending changes.
            let prior = match below {
                Some(values) if !copied_between => values,
                _ => parts[i].prior,
            };
            parts[i].prior = prior;
            let base = match prior {
                // A double-faced token's own faces (`Copiable::is_own_faces`): the one of them that is up, under its exceptions.
                Some(own) if own.is_own_faces() => Copiable { card: merge.own_face, ..own }.from_faces(None, false),
                Some(values) => values,
                None => Copiable::of(merge.own_face),
            };
            let base_gives = !(own_below && merge.own_face_down.is_some());
            let part = parts[i];
            let values = part.copy.unwrap_or(Copiable::of(part.face));
            let mut sources: Vec<Copiable> = self.merged_sources(&base).iter().map(|s| s.exclude_cdas(base.merged_excluded_cdas())).collect();
            // A melded permanent is its combined face alone (CR 713.5c): its counterpart gives it nothing.
            let top = if part.melded {
                base.unmerged()
            } else if part.on_top {
                if base_gives {
                    sources.insert(0, base.unmerged());
                }
                own_below = false;
                values.unmerged()
            } else {
                sources.push(values.unmerged());
                base.unmerged()
            };
            let span = self.merged_sources_push(&sources);
            let made = Copiable { merged: span, ..top };
            result = Some(made);
            below = Some(Some(made));
            // A copy effect just above takes these as the values it was applied over.
            let next = parts.get(i + 1).map_or(u32::MAX, |p| p.timestamp);
            if let Some(&(at, _)) = links.iter().find(|&&(_, t)| t > stamp && t < next) {
                let effect = self.effects[at];
                self.effect_set(at, ContinuousEffect { kind: EffectKind::RestoreCopy(Some(made)), ..effect });
            }
            previous = stamp;
        }
        if parts != merge.parts {
            let at = self.merges.len();
            self.merges.push(Merge { parts, ..merge });
            self.log(Undo::MergesPushed(at as u32));
            self.point_merge(id, at as u32 + 1);
        }
        // The merge latest in timestamp order is the top of the chain, unless a copy effect came after it.
        let latest_copy = links.last().map_or(0, |&(_, t)| t);
        if let Some(made) = result
            && previous > latest_copy
        {
            self.update_obj(id, |o| o.copy = Some(made));
        }
    }

    /// The run of the target arena a stack item with more than `INLINE_TARGETS` targets names.
    fn spilled(item: &StackItem) -> std::ops::Range<usize> {
        item.spill..item.spill + item.target_count as usize
    }

    /// A stack item's targets, in the order chosen (CR 601.2c): those it holds, or all of them from the arena.
    pub fn targets<'a>(&'a self, item: &'a StackItem) -> &'a [Target] {
        if item.holds_its_targets() { &item.inline_targets[..item.target_count as usize] } else { &self.spill_targets[Self::spilled(item)] }
    }

    /// For each of a stack item's targets, the spec it was chosen for, parallel to `targets`.
    pub fn spec_of<'a>(&'a self, item: &'a StackItem) -> &'a [u8] {
        if item.holds_its_targets() { &item.inline_spec_of[..item.target_count as usize] } else { &self.spill_specs[Self::spilled(item)] }
    }

    /// Each of a stack item's targets' share of a divided total, parallel to `targets`; empty for an item with none above 0.
    pub fn shares<'a>(&'a self, item: &'a StackItem) -> &'a [u32] {
        if item.shares == StackItem::NO_SHARES {
            return &[];
        }
        let start = item.shares as usize;
        &self.share_arena[start..start + item.target_count as usize]
    }

    /// A stack item's target `slot`, or `Target::None` past the targets announced.
    pub fn target(&self, item: &StackItem, slot: usize) -> Target {
        self.targets(item).get(slot).copied().unwrap_or(Target::None)
    }

    /// The spec a stack item's target `slot` was chosen for, or 0 past the targets announced.
    pub fn spec(&self, item: &StackItem, slot: usize) -> u8 {
        self.spec_of(item).get(slot).copied().unwrap_or(0)
    }

    /// What a stack item's target `slot` was announced to receive of a divided total (CR 601.2d).
    pub fn share(&self, item: &StackItem, slot: usize) -> u32 {
        self.shares(item).get(slot).copied().unwrap_or(0)
    }

    /// Where in a stack item's targets the targets chosen for the spec at `spec` are (CR 601.2c): one run, in the order chosen.
    /// Empty when that slot chose none, or it is past the targets announced (an unchosen "up to one" at the end of the list).
    pub fn spec_targets(&self, item: &StackItem, spec: usize) -> std::ops::Range<usize> {
        let of = self.spec_of(item);
        let start = of.iter().position(|&s| s as usize >= spec).unwrap_or(of.len());
        let end = start + of[start..].iter().take_while(|&&s| s as usize == spec).count();
        start..end
    }

    /// Sets a stack item's targets, the spec each was chosen for and each one's share of a divided total, all parallel: missing
    /// specs and shares are 0. Past `INLINE_TARGETS` targets the lists are put in the target arena, journaled, and the item
    /// names them (the first ones are in the item too).
    pub fn set_item_targets(&mut self, item: &mut StackItem, targets: &[Target], spec_of: &[u8], shares: &[u32]) {
        // Counted in a u32: every target is a different object or player (CR 115.3), which the event cap bounds (RX-1).
        item.target_count = crate::count_u32(targets.len());
        let n = item.target_count as usize;
        item.inline_targets = [Target::None; INLINE_TARGETS];
        item.inline_spec_of = [0; INLINE_TARGETS];
        let inline = n.min(INLINE_TARGETS);
        item.inline_targets[..inline].copy_from_slice(&targets[..inline]);
        for i in 0..inline {
            item.inline_spec_of[i] = spec_of.get(i).copied().unwrap_or(0);
        }
        item.spill = 0;
        if n > INLINE_TARGETS {
            let start = self.spill_targets.len();
            self.spill_targets.extend_from_slice(&targets[..n]);
            self.spill_specs.extend((0..n).map(|i| spec_of.get(i).copied().unwrap_or(0)));
            self.log(Undo::TargetsSpilled(start));
            item.spill = start;
        }
        // The shares, when any is above 0, in their own arena, named by a u32: as many as each divided item's targets, every
        // one chosen by hand in a game the event cap bounds (RX-1), far inside it. Past it none would be kept.
        item.shares = StackItem::NO_SHARES;
        if shares.iter().take(n).any(|&s| s > 0) {
            let start = self.share_arena.len();
            if let Some(at) = u32::try_from(start).ok().filter(|&at| at != StackItem::NO_SHARES) {
                self.share_arena.extend((0..n).map(|i| shares.get(i).copied().unwrap_or(0)));
                self.log(Undo::SharesPushed(start));
                item.shares = at;
            }
        }
    }

    /// Changes a stack item's target `slot` to `to`, keeping the rest.
    pub fn set_item_target(&mut self, item: &mut StackItem, slot: usize, to: Target) {
        if slot >= item.target_count as usize {
            return;
        }
        if item.holds_its_targets() {
            item.inline_targets[slot] = to;
            return;
        }
        let mut targets = self.targets(item).to_vec();
        targets[slot] = to;
        let (of, shares) = (self.spec_of(item).to_vec(), self.shares(item).to_vec());
        self.set_item_targets(item, &targets, &of, &shares);
    }

    /// Sets the spec each of a stack item's targets was chosen for, keeping the targets and shares.
    pub fn set_item_spec_of(&mut self, item: &mut StackItem, spec_of: &[u8]) {
        let (targets, shares) = (self.targets(item).to_vec(), self.shares(item).to_vec());
        self.set_item_targets(item, &targets, spec_of, &shares);
    }

    /// Sets each of a stack item's targets' share of a divided total, keeping the targets and specs.
    pub fn set_item_shares(&mut self, item: &mut StackItem, shares: &[u32]) {
        let (targets, of) = (self.targets(item).to_vec(), self.spec_of(item).to_vec());
        self.set_item_targets(item, &targets, &of, shares);
    }

    /// The stack item a spell last had on the stack, if it has left it (CR 608.2h).
    pub fn left_stack(&self, spell: ObjectId) -> Option<&StackItem> {
        self.left_stack.iter().rev().find(|i| i.kind == StackKind::Spell && i.object == spell)
    }

    /// The stack item an activated ability last had on the stack, named by its serial (`Target::Ability`), if it has left
    /// it (CR 608.2h, 707.10).
    pub fn left_ability(&self, serial: u32) -> Option<&StackItem> {
        self.left_stack.iter().rev().find(|i| i.kind == StackKind::Activated && i.serial == serial)
    }

    /// The characteristics an object last had where it was, once it has ceased to be that object - left any zone, or
    /// ceased to exist (CR 400.7, 608.2h, 113.7a).
    pub fn last_known(&self, id: ObjectId) -> Option<&LastKnown> {
        self.objects[id.index()].last_known.map(|row| &self.last_known[row as usize])
    }

    /// Expected-zone information for a source currently phased out (CR 608.2h, 702.26b). Its projected current
    /// characteristics are computed separately; phase-in clears this link and a later phase-out captures a new one.
    pub fn phased_last_known(&self, id: ObjectId) -> Option<&LastKnown> {
        let obj = self.obj(id);
        if obj.became.is_some() || !obj.zone.is(ZoneKind::PhasedOut) { return None; }
        obj.marks.phased.map(|p| &self.last_known[p.last_known as usize])
    }

    pub fn set_attackers(&mut self, attackers: Vec<Attacker>) {
        let old = std::mem::replace(&mut self.attackers, attackers);
        self.log(Undo::AttackersSet(old));
    }

    /// The creature `id` is paired with (CR 702.95b), if it is paired: `pairs` as the core keeps it, broken the moment the
    /// rules break it (CR 702.95e), so an object that has left the battlefield or phased out is paired with nothing.
    pub fn paired_with(&self, id: ObjectId) -> Option<ObjectId> {
        self.pairs.iter().find_map(|&[a, b]| if a == id { Some(b) } else if b == id { Some(a) } else { None })
    }

    /// Replaces the pairs (CR 702.95b): the core's alone (`cantrip_rules::pairing`), which applies the rules of making and
    /// breaking them.
    pub fn set_pairs(&mut self, pairs: Vec<[ObjectId; 2]>) {
        let old = std::mem::replace(&mut self.pairs, pairs);
        self.log(Undo::PairsSet(old));
        self.set_unsettled();
    }

    /// Replaces attacker relationships; a newly assigned blocker begins blocking. Removing a relationship does not
    /// remove its blocker from combat (CR 509.1g); the core changes that independent status with `set_blockers`.
    pub fn set_blocks(&mut self, blocks: Vec<Block>) {
        let mut added = Vec::new();
        for b in &blocks {
            if !self.blockers.contains(&b.blocker) && !added.contains(&b.blocker) { added.push(b.blocker); }
        }
        if !added.is_empty() {
            let mut blockers = self.blockers.clone(); blockers.extend(added);
            self.set_blockers(blockers);
        }
        let old = std::mem::replace(&mut self.blocks, blocks);
        self.log(Undo::BlocksSet(old));
    }

    pub fn set_blockers(&mut self, blockers: Vec<ObjectId>) {
        let old = std::mem::replace(&mut self.blockers, blockers);
        self.log(Undo::BlockersSet(old));
    }

    /// The timestamp keyword counters of `kind` on `object` have (CR 613.7c): that of the latest one put on it, or the
    /// object's own for those it entered with.
    pub fn counter_stamp(&self, object: ObjectId, kind: CounterKind) -> u32 {
        self.counter_stamps
            .iter()
            .find(|s| s.object == object && s.kind == kind)
            .map_or(self.obj(object).timestamp, |s| s.timestamp)
    }

    /// Gives the keyword counters of `kind` on `object` a new timestamp, as one more is put on it (CR 613.7c). The rows of
    /// objects that have since left their zone (CR 400.7) go as it is written.
    pub fn stamp_counters(&mut self, object: ObjectId, kind: CounterKind) {
        let timestamp = self.timestamp();
        let old = self.counter_stamps.clone();
        let objects = &self.objects;
        self.counter_stamps.retain(|s| objects[s.object.index()].became.is_none() && !(s.object == object && s.kind == kind));
        self.counter_stamps.push(CounterStamp { object, kind, timestamp });
        self.log(Undo::CounterStampsSet(old));
    }

    /// Gives a permanent already on the battlefield a new timestamp, as the rules give one to an Aura, Equipment or
    /// Fortification that becomes attached (CR 613.7e), a permanent that turns face up or face down (CR 613.7f) and a
    /// double-faced permanent that transforms or converts (CR 613.7g). The continuous effects of its static abilities read
    /// it, the later of it and their givers' where they were given (CR 613.7a, the layers' `collect_entries`); one such an
    /// ability put on a spell or a land, kept with the timestamp the permanent had (`permissions::way_timestamp`, CR 611.3d: what
    /// Serra Paragon gives), gets the new one too. No other effect has a permanent's timestamp. Its counters
    /// keep theirs (CR 613.7c): keyword counters it entered with, which read the permanent's own timestamp
    /// (`counter_stamp`), are given that one as their own first. Journalled, and a layer input.
    ///
    /// It orders effects and no more: the permanent is the same object, and the abilities its static abilities give are those
    /// they gave before (CR 607.5, 113.2c, `Acquired::stamp`).
    pub fn give_new_timestamp(&mut self, id: ObjectId) {
        let obj = self.objects[id.index()];
        let entered_with = |kind: CounterKind| obj.counters(kind) > 0 && !self.counter_stamps.iter().any(|s| s.object == id && s.kind == kind);
        if CounterKind::KEYWORDS.into_iter().any(entered_with) {
            let kept: Vec<CounterStamp> =
                CounterKind::KEYWORDS.into_iter().filter(|&kind| entered_with(kind)).map(|kind| CounterStamp { object: id, kind, timestamp: obj.timestamp }).collect();
            let old = self.counter_stamps.clone();
            self.counter_stamps.extend(kept);
            self.log(Undo::CounterStampsSet(old));
        }
        let timestamp = self.timestamp();
        for at in 0..self.effects.len() {
            let e = self.effects[at];
            if e.source == id && e.timestamp == obj.timestamp {
                self.effect_set(at, ContinuousEffect { timestamp, ..e });
            }
        }
        self.update_obj(id, |o| o.timestamp = timestamp);
    }

    /// Notes that a text-changing effect has been made (`text_changed`).
    fn see_text_change(&mut self) {
        if !self.text_changed {
            self.text_changed = true;
            self.log(Undo::TextChanged(false));
        }
    }

    pub fn see_statics(&mut self) {
        if !self.statics_seen {
            self.statics_seen = true;
            self.log(Undo::StaticsSeen(false));
        }
    }

    pub fn set_loop_watch(&mut self, watch: LoopWatch) {
        if self.loop_watch != watch {
            let old = std::mem::replace(&mut self.loop_watch, watch);
            self.log(Undo::LoopWatchSet(old));
        }
    }

    /// The entry of the position `key` in the run of passes, made if there is none: its index. How many positions a run
    /// sees is bounded by the events the game records (`docs/rules-exceptions.md`, RX-1), far inside the `u32` that names
    /// an entry.
    pub fn loop_key_entry(&mut self, key: u64) -> usize {
        if let Some(&at) = self.loop_index.get(&key) {
            return at as usize;
        }
        self.loop_keys.push(LoopKey { key, rounds: 0, words: None });
        let at = self.loop_keys.len() - 1;
        self.loop_index.insert(key, crate::count_u32(at));
        self.log(Undo::LoopKeyPushed);
        at
    }

    /// Sets the rounds the loop has come round the position at `at`, journalling that alone.
    pub fn set_loop_rounds(&mut self, at: usize, rounds: u32) {
        let old = std::mem::replace(&mut self.loop_keys[at].rounds, rounds);
        if old != rounds {
            self.log(Undo::LoopKeyRounds(at as u32, old));
        }
    }

    /// Keeps the canonical words of the position at `at` (see `LoopKey`), journalling that alone.
    pub fn set_loop_words(&mut self, at: usize, words: Vec<u64>) {
        let old = self.loop_keys[at].words.replace(words);
        self.log(Undo::LoopKeyWords(at as u32, old));
    }

    /// Forgets every position of the run of passes.
    pub fn loop_keys_clear(&mut self) {
        if !self.loop_keys.is_empty() {
            let old = std::mem::take(&mut self.loop_keys);
            self.loop_index.clear();
            self.log(Undo::LoopKeysSet(old));
        }
    }

    pub fn set_phase_schedule(&mut self, phases: Vec<ScheduledPhase>) {
        let old = std::mem::replace(&mut self.phase_schedule, phases);
        self.log(Undo::PhaseScheduleSet(old));
    }

    pub fn set_extra_turns(&mut self, turns: Vec<ExtraTurn>) {
        let old = std::mem::replace(&mut self.extra_turns, turns);
        self.log(Undo::ExtraTurnsSet(old));
    }

    pub fn frame_push(&mut self, frame: Frame) {
        self.agenda.push(frame);
        self.log(Undo::FramePushed);
    }

    pub fn frame_pop(&mut self) -> Frame {
        let frame = self.agenda.pop().expect("a frame");
        self.log(Undo::FramePopped(Box::new(frame.clone())));
        frame
    }

    /// Removes the frame at `at`, below any its run pushed.
    pub fn frame_remove(&mut self, at: usize) -> Frame {
        let frame = self.agenda.remove(at);
        self.log(Undo::FrameRemoved(at as u32, Box::new(frame.clone())));
        frame
    }

    /// Changes the frame at `at`.
    pub fn update_frame(&mut self, at: usize, f: impl FnOnce(&mut Frame)) {
        let old = self.agenda[at].clone();
        f(&mut self.agenda[at]);
        if self.agenda[at] != old {
            self.log(Undo::FrameSet(at as u32, Box::new(old)));
        }
    }

    /// Whether the generator was drawn on since `mark` (journal entries the journal still holds): for a search's fork,
    /// whose generator is another, to know whether re-running a run begun at `mark` would draw otherwise than the game
    /// did (`cantrip_ai::search`). Reads only.
    pub fn random_since(&self, mark: Mark) -> bool {
        let from = mark.0.saturating_sub(self.journal.base) as usize;
        self.journal.entries.get(from..).is_some_and(|tail| tail.iter().any(|u| matches!(u, Undo::Rng(_))))
    }

    /// A random number below `bound`, from the state's own generator.
    pub fn random(&mut self, bound: u32) -> u32 {
        let old = self.rng;
        let r = self.rng.below(bound);
        self.log(Undo::Rng(Box::new(old)));
        r
    }

    /// Rolls a die with this many sides (CR 706.2), from the state's own generator so that a game replays exactly.
    pub fn roll_die(&mut self, sides: u32) -> u32 {
        let old = self.rng;
        let r = self.rng.roll(sides);
        self.log(Undo::Rng(Box::new(old)));
        r
    }

    /// Fixes the faces the next dice show (1 to 20, at most ten), for a scenario that must say what a die rolls.
    pub fn force_rolls(&mut self, faces: &[u8]) {
        let mut packed = 0u64;
        for (i, &face) in faces.iter().take(10).enumerate() {
            packed |= (face as u64 & 0b11111) << (5 * i);
        }
        self.rng.forced = packed;
        self.rng.forced_len = faces.len().min(10) as u8;
    }

    /// Fixes the next shuffles, in order, to do what `shuffles` says instead of drawing a random order
    /// (`Rng::fixed_shuffles`, at most `FixedShuffle::MAX`), for a scenario that must say a shuffle came after a move or
    /// where a card shuffled in ends.
    pub fn fix_shuffles(&mut self, shuffles: &[FixedShuffle]) {
        let mut bits = 0u32;
        for (i, &s) in shuffles.iter().take(FixedShuffle::MAX).enumerate() {
            bits |= u32::from(s == FixedShuffle::Keep) << i;
        }
        self.rng.fixed_shuffles = bits;
        self.rng.fixed_shuffles_len = shuffles.len().min(FixedShuffle::MAX) as u8;
    }

    /// The shuffle about to be made, if a script fixed it, using it up.
    pub fn take_fixed_shuffle(&mut self) -> Option<FixedShuffle> {
        if self.rng.fixed_shuffles_len == 0 {
            return None;
        }
        let old = self.rng;
        let keep = self.rng.fixed_shuffles & 1 != 0;
        self.rng.fixed_shuffles >>= 1;
        self.rng.fixed_shuffles_len -= 1;
        self.log(Undo::Rng(Box::new(old)));
        Some(if keep { FixedShuffle::Keep } else { FixedShuffle::Reverse })
    }

    pub fn timestamp(&mut self) -> u32 {
        self.log(Undo::Timestamp(self.next_timestamp));
        self.next_timestamp += 1;
        self.next_timestamp - 1
    }

    /// A request id: never journalled, so never handed out twice.
    pub fn request_id(&mut self) -> u32 {
        self.next_request += 1;
        self.next_request - 1
    }

    pub fn set_outcome(&mut self, outcome: Outcome) {
        let old = self.outcome;
        self.outcome = outcome;
        self.log(Undo::Outcome(old));
    }

    pub fn set_shown_hands(&mut self, mask: u8) {
        if self.shown_hands != mask {
            let old = self.shown_hands;
            self.shown_hands = mask;
            self.log(Undo::ShownHands(old));
        }
    }

    pub fn set_unsettled(&mut self) {
        if !self.unsettled {
            self.unsettled = true;
            self.log(Undo::Unsettled(false));
        }
    }

    pub fn clear_unsettled(&mut self) {
        if self.unsettled {
            self.unsettled = false;
            self.log(Undo::Unsettled(true));
        }
    }

    // --- Moving through the journal ---------------------------------------------------------------------------

    /// A copy of the state and its whole journal, for one that must still be able to roll back.
    pub fn clone_with_journal(&self) -> GameState {
        let mut copy = self.clone();
        copy.journal = self.journal.deep_clone();
        copy
    }

    /// A copy of the state and the journal from `mark` on: one that can roll back as far as `mark`, and no further.
    pub fn clone_with_journal_from(&self, mark: Mark) -> GameState {
        assert!(mark.0 >= self.journal.base && mark.0 <= self.mark().0, "copying a journal from a mark it does not hold");
        let mut copy = self.clone();
        let from = (mark.0 - self.journal.base) as usize;
        copy.journal = Journal { entries: self.journal.entries[from..].to_vec(), base: mark.0, holds: self.journal.holds };
        copy
    }

    /// Replaces the generator with one from `seed`, keeping any die rolls a script has fixed, for a copy that must not
    /// draw what the game it was copied from will (a search's fork). The journal's generator entries are rewritten too,
    /// so that rolling back past a draw does not bring back the old generator.
    pub fn reseed(&mut self, seed: u64) {
        let rng = Rng {
            forced: self.rng.forced,
            forced_len: self.rng.forced_len,
            fixed_shuffles: self.rng.fixed_shuffles,
            fixed_shuffles_len: self.rng.fixed_shuffles_len,
            ..Rng::new(seed)
        };
        self.rng = rng;
        for entry in &mut self.journal.entries {
            if let Undo::Rng(old) = entry {
                **old = rng;
            }
        }
    }

    /// Gives the hidden objects of `chain` (one object and the rows it became from while it stayed hidden) another card,
    /// for a search's world (`cantrip_ai::determinize`): never on a real game. Not journalled, so that a rollback inside
    /// the fork keeps the world: the journal's stored copies of those rows are rewritten too, as `reseed` rewrites the
    /// generator's. `abilities` maps the cards their abilities name (the card, and its back face) to the new ones, for
    /// the stack items, triggers and delayed triggers of those objects (a face-down spell's). `statics` says whether
    /// the new card has static abilities, which the layers' guard must then not skip. The caches are made stale.
    pub fn rebind_hidden(&mut self, chain: &[ObjectId], new: CardId, abilities: &[(CardId, CardId)], statics: bool) {
        let patch = |ability: &mut AbilityRef| {
            if let Some(&(_, to)) = abilities.iter().find(|(from, _)| *from == ability.card) {
                ability.card = to;
            }
        };
        let old = self.objects[chain[0].index()].card;
        for &id in chain {
            debug_assert_eq!(self.objects[id.index()].card, old, "a chain of rows of one card");
            self.objects[id.index()].card = new;
        }
        let rebound = |id: ObjectId| chain.contains(&id);
        for item in self.stack.iter_mut().chain(self.left_stack.iter_mut()) {
            if rebound(item.object) {
                patch(&mut item.ability);
            }
        }
        for trigger in &mut self.triggers {
            if rebound(trigger.source) {
                patch(&mut trigger.ability);
            }
        }
        for delayed in &mut self.delayed {
            if rebound(delayed.source) {
                patch(&mut delayed.ability);
            }
        }
        // The stored copies, walking back from the present: an object pushed later is not there earlier, and a popped
        // one stood at the end.
        let mut len = self.objects.len();
        for entry in self.journal.entries.iter_mut().rev() {
            match entry {
                Undo::ObjectPushed => len -= 1,
                Undo::ObjectPopped(obj) => {
                    if rebound(ObjectId(len as u32)) && obj.card == old {
                        obj.card = new;
                    }
                    len += 1;
                }
                Undo::Object(id, obj) if rebound(*id) && obj.card == old => obj.card = new,
                Undo::StackPopped(item) | Undo::StackSet(_, item) | Undo::LeftStackPopped(item) if rebound(item.object) => {
                    patch(&mut item.ability)
                }
                Undo::TriggerRemoved(_, trigger) if rebound(trigger.source) => patch(&mut trigger.ability),
                Undo::DelayedRemoved(_, delayed) if rebound(delayed.source) => patch(&mut delayed.ability),
                Undo::StaticsSeen(seen) if statics => *seen = true,
                _ => {}
            }
        }
        if statics {
            self.statics_seen = true;
        }
        self.epoch += 1;
        self.chars_epoch += 1;
    }

    /// Rewrite a hidden card's saved casting-way number in the live frames and their rollback copies.
    /// Casting-way numbers are positions in the card's own `ways`, not a public identity.
    pub fn remap_hidden_cast_ways(&mut self, chain: &[ObjectId], ways: &[(u8, u8)]) {
        if ways.is_empty() { return; }
        let remap = |index: &mut u8| {
            if let Some((_, new)) = ways.iter().find(|(old, _)| old == index) { *index = *new; }
        };
        let patch = |frame: &mut Frame| {
            for (_, answer) in &mut frame.answers {
                if let Answer::Act(action) = answer
                    && action.kind == ActionKind::CastSpell
                    && action.source.is_some_and(|source| chain.contains(&source))
                { remap(&mut action.index); }
            }
        };
        for &id in chain { remap(&mut self.objects[id.index()].cast_way); }
        for item in self.stack.iter_mut().chain(self.left_stack.iter_mut()) {
            if chain.contains(&item.object) { remap(&mut item.way); }
        }
        for frame in &mut self.agenda { patch(frame); }
        let mut len = self.objects.len();
        for entry in self.journal.entries.iter_mut().rev() {
            match entry {
                Undo::ObjectPushed => len -= 1,
                Undo::ObjectPopped(obj) => {
                    if chain.contains(&ObjectId(len as u32)) { remap(&mut obj.cast_way); }
                    len += 1;
                }
                Undo::FramePopped(frame) | Undo::FrameRemoved(_, frame) | Undo::FrameSet(_, frame) => patch(frame),
                Undo::Object(id, obj) if chain.contains(id) => remap(&mut obj.cast_way),
                Undo::StackPopped(item) | Undo::StackSet(_, item) | Undo::LeftStackPopped(item)
                    if chain.contains(&item.object) => remap(&mut item.way),
                _ => {}
            }
        }
    }

    /// The last-known rows, kept and in the journal, of the objects of `chain` (hidden ones `rebind_hidden` deals anew) for
    /// which `shows` holds: those that show the card they were dealt from.
    fn hidden_rows_mut<'a>(&'a mut self, chain: &'a [ObjectId]) -> impl Iterator<Item = &'a mut LastKnown> + 'a {
        let popped = self.journal.entries.iter_mut().filter_map(|e| match e {
            Undo::LastKnownPopped(last) => Some(&mut **last),
            _ => None,
        });
        self.last_known.iter_mut().chain(popped).filter(move |l| chain.contains(&l.id))
    }

    /// The objects of `chain` with a last-known row, kept or in the journal, that `shows` says shows the card they are
    /// dealt anew from: what `rebind_hidden_rows` needs a row of the new card for.
    pub fn hidden_rows_showing(&self, chain: &[ObjectId], shows: impl Fn(&LastKnown) -> bool) -> Vec<ObjectId> {
        let popped = self.journal.entries.iter().filter_map(|e| match e {
            Undo::LastKnownPopped(last) => Some(&**last),
            _ => None,
        });
        let mut ids: Vec<ObjectId> = Vec::new();
        for l in self.last_known.iter().chain(popped) {
            if chain.contains(&l.id) && shows(l) && !ids.contains(&l.id) {
                ids.push(l.id);
            }
        }
        ids
    }

    /// The last-known rows of the hidden objects of `chain` once `rebind_hidden` has given them another card, for a
    /// search's world: never on a real game, and not journalled, the journal's stored copies rewritten too. A row that
    /// showed the old card (`shows`: one an object left as it moved while hidden, a library card drawn or a hand card
    /// cast, CR 400.7) becomes its object's row in `rows`, as the new card. One that showed nothing of it - a face-down
    /// object's (a face-down spell as it was cast, a face-down creature as it attacked, `Event::Attacks::known`, or as it entered, `Event::Entered::known`, a card
    /// cloaked from the library as it left) - holds the world's values as much as the game's, and stays.
    pub fn rebind_hidden_rows(&mut self, chain: &[ObjectId], rows: &[(ObjectId, LastKnown)], shows: impl Fn(&LastKnown) -> bool) {
        for row in self.hidden_rows_mut(chain) {
            if shows(row) {
                match rows.iter().find(|(id, _)| *id == row.id) {
                    // A search world changes hidden card characteristics, not the public combat relationship
                    // an earlier incarnation had. Preserve the same immutable history spans in journal copies too.
                    Some((_, l)) => *row = LastKnown { blocked_creatures: row.blocked_creatures, blocking_creatures: row.blocking_creatures, banded_creatures: row.banded_creatures, attacked: row.attacked, ..*l },
                    None => debug_assert!(false, "a row that shows a hidden card has a row of the card it is dealt"),
                }
            }
        }
        self.chars_epoch += 1;
    }

    /// Forgets the companion `player` chose at deck building and will reveal once the starting player is known
    /// (`Player::companion_to_reveal`), for a search's world dealt to another seat: never on a real game. Until it is
    /// revealed (CR 103.2b) nobody else knows it, so a world neither reveals it nor keeps it. Not journalled, as
    /// `restamp_hidden` is not, and the journal's stored copies of the player are rewritten too.
    pub fn forget_companion_to_reveal(&mut self, player: PlayerId) {
        self.players[player.index()].companion_to_reveal = None;
        for entry in self.journal.entries.iter_mut() {
            if let Undo::Player(p, stored) = entry
                && *p == player
            {
                stored.companion_to_reveal = None;
            }
        }
        self.epoch += 1;
    }

    /// Gives a hidden object another timestamp, for a search's world: never on a real game. Not journalled, as
    /// `rebind_hidden` is not, and the journal's stored copies of the row are rewritten too. A hidden object's timestamp
    /// is when it went where it is; one whose arrival no event records (a card of an opening hand) would otherwise tell
    /// a world in what order its zone was dealt.
    pub fn restamp_hidden(&mut self, id: ObjectId, timestamp: u32) {
        let old = self.objects[id.index()].timestamp;
        self.objects[id.index()].timestamp = timestamp;
        let mut len = self.objects.len();
        for entry in self.journal.entries.iter_mut().rev() {
            match entry {
                Undo::ObjectPushed => len -= 1,
                Undo::ObjectPopped(obj) => {
                    if len == id.index() && obj.timestamp == old {
                        obj.timestamp = timestamp;
                    }
                    len += 1;
                }
                Undo::Object(at, obj) if *at == id && obj.timestamp == old => obj.timestamp = timestamp,
                _ => {}
            }
        }
        self.epoch += 1;
        self.chars_epoch += 1;
    }

    /// Puts a library's objects in another order, for a search's world: never on a real game. Not journalled, as
    /// `rebind_hidden` is not. The journal's tail keeps up: a removal it records names the object it puts back, and that
    /// name is changed as the object's place is, so that a rollback inside the fork lays the library out in the new order
    /// at every point. An object made in the tail (`zone_order_fixed`) keeps its place: a rollback takes away by place.
    pub fn reorder_library(&mut self, slot: usize, order: Vec<ObjectId>) {
        let fixed = self.zone_order_fixed(slot);
        debug_assert!({
            let mut a = order.clone();
            let mut b = self.zones[slot].clone();
            a.sort();
            b.sort();
            a == b && self.zones[slot].iter().zip(&order).all(|(was, now)| was == now || !(fixed.contains(was) || fixed.contains(now)))
        });
        // The object now at each place stands, through the tail, for the one that was there.
        let moved: Vec<(ObjectId, ObjectId)> = self.zones[slot].iter().zip(&order).filter(|(was, now)| was != now).map(|(&was, &now)| (was, now)).collect();
        if !moved.is_empty() {
            for entry in &mut self.journal.entries {
                if let Undo::ZoneRemoved { slot: s, id, .. } = entry
                    && *s as usize == slot
                    && let Some(&(_, now)) = moved.iter().find(|(was, _)| was == id)
                {
                    *id = now;
                }
            }
        }
        self.zones[slot] = order;
        self.epoch += 1;
        self.chars_epoch += 1;
    }

    /// The objects of a zone slot that the journal's tail made: a rollback inside the tail takes them away by their place,
    /// so a reorder keeps them where they are (`reorder_library`).
    pub fn zone_order_fixed(&self, slot: usize) -> Vec<ObjectId> {
        let mut len = self.objects.len();
        for entry in self.journal.entries.iter().rev() {
            match entry {
                Undo::ObjectPushed => len -= 1,
                Undo::ObjectPopped(_) => len += 1,
                _ => {}
            }
        }
        self.zones[slot].iter().copied().filter(|id| id.index() >= len).collect()
    }

    /// Moves the state back to `mark` for the game-log tree (docs/engine-design.md, "The game log is the search
    /// tree"): pops and undoes every entry after it, and hands back, in the order the entries were written, the
    /// entries that redo them (`turn_back`). The entries undone are not kept: `step_forward` makes them again.
    pub fn step_back(&mut self, mark: Mark) -> Vec<Undo> {
        assert!(mark.0 >= self.journal.base, "stepping back past what the journal still holds");
        let keep = (mark.0 - self.journal.base) as usize;
        let mut redos = Vec::with_capacity(self.journal.entries.len().saturating_sub(keep));
        while self.journal.entries.len() > keep {
            let undo = self.journal.entries.pop().expect("entry");
            redos.push(self.turn_back(undo));
        }
        redos.reverse();
        redos
    }

    /// The reverse of `step_back`: reapplies the redo entries in order and journals for each the entry that undoes it
    /// again, its inverse where it is applied (as `revert` journals the inverse of a write it undoes), so the state is
    /// as it was before stepping back and its journal undoes to the same states, entry by entry. The entry made again
    /// is the one the write journalled, but for a value pushed onto a list whose inverse is a removal by place (mana
    /// produced, an effect, a permission, a pending or delayed trigger): that one comes back as an insertion at the
    /// last place, which undoes and inverts as the push did and counts alike for the layers (`Undo::layered`).
    pub fn step_forward(&mut self, redos: Vec<Undo>) {
        self.journal.entries.reserve(redos.len());
        for redo in redos {
            let undo = self.turn_back(redo);
            self.journal.entries.push(undo);
        }
    }

    /// Applies `entry` and gives back the entry that undoes that: `inverse` then `undo`, in one step that copies
    /// nothing. A value set trades places with the one in the entry, and a value taken off a list moves into it,
    /// where `inverse` cloned each (a whole frame, an object's row) before `undo` put the other in its place. It is
    /// what moving through the game-log tree is made of (`step_back`, `step_forward`), which a search does for every
    /// simulation. `revert` and `rollback` keep `inverse` and `undo`: one must leave the entries it undoes in the
    /// journal, the other makes no entry.
    fn turn_back(&mut self, entry: Undo) -> Undo {
        self.epoch += 1;
        if entry.layered() {
            self.chars_epoch += 1;
        }
        use std::mem::swap;
        let back = match entry {
            Undo::Object(id, mut old) => {
                swap(&mut self.objects[id.index()], &mut *old);
                Undo::Object(id, old)
            }
            Undo::ObjectPushed => Undo::ObjectPopped(Box::new(self.objects.pop().expect("an object"))),
            Undo::ObjectPopped(obj) => {
                self.objects.push(*obj);
                Undo::ObjectPushed
            }
            Undo::Player(p, mut old) => {
                swap(&mut self.players[p.index()], &mut *old);
                Undo::Player(p, old)
            }
            Undo::Turn(mut old) => {
                swap(&mut self.turn, &mut *old);
                Undo::Turn(old)
            }
            Undo::RestrictedManaSet(mut old) => {
                swap(&mut self.restricted_mana, &mut old);
                Undo::RestrictedManaSet(old)
            }
            Undo::ManaFromPushed => {
                let mana = self.mana_from.pop().expect("mana");
                Undo::ManaFromRemoved(self.mana_from.len() as u32, Box::new(mana))
            }
            Undo::ManaFromSet(at, mut old) => {
                swap(&mut self.mana_from[at as usize], &mut *old);
                Undo::ManaFromSet(at, old)
            }
            Undo::ManaFromRemoved(at, old) => {
                self.mana_from.insert(at as usize, *old);
                Undo::ManaFromInserted(at)
            }
            Undo::ManaFromInserted(at) => Undo::ManaFromRemoved(at, Box::new(self.mana_from.remove(at as usize))),
            Undo::ManaFromAll(mut old) => {
                swap(&mut self.mana_from, &mut old);
                Undo::ManaFromAll(old)
            }
            Undo::CounterStampsSet(mut old) => {
                swap(&mut self.counter_stamps, &mut old);
                Undo::CounterStampsSet(old)
            }
            Undo::GivenSet(mut old) => {
                swap(&mut self.given, &mut old);
                self.given_checked.set(None);
                Undo::GivenSet(old)
            }
            Undo::ZoneInserted { slot, at } => {
                let id = self.zones[slot as usize].remove(at as usize);
                Undo::ZoneRemoved { slot, at, id }
            }
            Undo::ZoneRemoved { slot, at, id } => {
                self.zones[slot as usize].insert(at as usize, id);
                Undo::ZoneInserted { slot, at }
            }
            Undo::StackPushed => Undo::StackPopped(Box::new(self.stack.pop().expect("an item"))),
            Undo::StackPopped(item) => {
                self.stack.push(*item);
                Undo::StackPushed
            }
            Undo::StackSet(at, mut old) => {
                swap(&mut self.stack[at as usize], &mut *old);
                Undo::StackSet(at, old)
            }
            Undo::EffectPushed => {
                let effect = self.effects.pop().expect("an effect");
                Undo::EffectRemoved(self.effects.len() as u32, Box::new(effect))
            }
            Undo::EffectRemoved(at, effect) => {
                self.effects.insert(at as usize, *effect);
                Undo::EffectInserted(at)
            }
            Undo::EffectInserted(at) => Undo::EffectRemoved(at, Box::new(self.effects.remove(at as usize))),
            Undo::EffectSet(at, mut old) => {
                swap(&mut self.effects[at as usize], &mut *old);
                Undo::EffectSet(at, old)
            }
            Undo::PermissionPushed => {
                let permission = self.permissions.pop().expect("a permission");
                Undo::PermissionRemoved(self.permissions.len() as u32, Box::new(permission))
            }
            Undo::PermissionRemoved(at, p) => {
                self.permissions.insert(at as usize, *p);
                Undo::PermissionInserted(at)
            }
            Undo::PermissionInserted(at) => Undo::PermissionRemoved(at, Box::new(self.permissions.remove(at as usize))),
            Undo::TriggerPushed => {
                let trigger = self.triggers.pop().expect("a trigger");
                Undo::TriggerRemoved(self.triggers.len() as u32, Box::new(trigger))
            }
            Undo::TriggerRemoved(at, trigger) => {
                self.triggers.insert(at as usize, *trigger);
                Undo::TriggerInserted(at)
            }
            Undo::TriggerInserted(at) => Undo::TriggerRemoved(at, Box::new(self.triggers.remove(at as usize))),
            Undo::DelayedPushed => {
                let delayed = self.delayed.pop().expect("delayed");
                Undo::DelayedRemoved(self.delayed.len() as u32, Box::new(delayed))
            }
            Undo::DelayedRemoved(at, d) => {
                self.delayed.insert(at as usize, *d);
                Undo::DelayedInserted(at)
            }
            Undo::DelayedInserted(at) => Undo::DelayedRemoved(at, Box::new(self.delayed.remove(at as usize))),
            Undo::LastKnownPushed => Undo::LastKnownPopped(Box::new(self.last_known.pop().expect("a row"))),
            Undo::LastKnownPopped(row) => {
                self.last_known.push(*row);
                Undo::LastKnownPushed
            }
            Undo::LeftStackPushed => Undo::LeftStackPopped(Box::new(self.left_stack.pop().expect("an item"))),
            Undo::LeftStackPopped(item) => {
                self.left_stack.push(*item);
                Undo::LeftStackPushed
            }
            Undo::CostReceiptPushed => Undo::CostReceiptPopped(Box::new(self.cost_receipts.pop().expect("receipt"))),
            Undo::CostReceiptPopped(receipt) => {
                self.cost_receipts.push(*receipt);
                Undo::CostReceiptPushed
            }
            Undo::MembersPushed(len) => Undo::MembersPopped(self.members.split_off(len as usize)),
            Undo::MembersPopped(objects) => {
                let len = self.members.len() as u32;
                self.members.extend(objects);
                Undo::MembersPushed(len)
            }
            Undo::TargetsSpilled(len) => {
                Undo::TargetsUnspilled(Box::new((self.spill_targets.split_off(len), self.spill_specs.split_off(len))))
            }
            Undo::TargetsUnspilled(spilled) => {
                let len = self.spill_targets.len();
                let (targets, specs) = *spilled;
                self.spill_targets.extend(targets);
                self.spill_specs.extend(specs);
                Undo::TargetsSpilled(len)
            }
            Undo::SharesPushed(len) => Undo::SharesPopped(self.share_arena.split_off(len)),
            Undo::SharesPopped(shares) => {
                let len = self.share_arena.len();
                self.share_arena.extend(shares);
                Undo::SharesPushed(len)
            }
            Undo::MergesPushed(len) => Undo::MergesPopped(self.merges.split_off(len as usize)),
            Undo::MergesPopped(merges) => {
                let len = self.merges.len() as u32;
                self.merges.extend(merges);
                Undo::MergesPushed(len)
            }
            Undo::SourcesPushed(len) => Undo::SourcesPopped(self.merged_sources.split_off(len as usize)),
            Undo::SourcesPopped(sources) => {
                let len = self.merged_sources.len() as u32;
                self.merged_sources.extend(sources);
                Undo::SourcesPushed(len)
            }
            Undo::MergedObjectsSet(mut old) => {
                swap(&mut self.merged_objects, &mut old);
                Undo::MergedObjectsSet(old)
            }
            Undo::AttackersSet(mut old) => {
                swap(&mut self.attackers, &mut old);
                Undo::AttackersSet(old)
            }
            Undo::PairsSet(mut old) => {
                swap(&mut self.pairs, &mut old);
                Undo::PairsSet(old)
            }
            Undo::BlockersSet(mut old) => {
                swap(&mut self.blockers, &mut old);
                Undo::BlockersSet(old)
            }
            Undo::BlocksSet(mut old) => {
                swap(&mut self.blocks, &mut old);
                Undo::BlocksSet(old)
            }
            Undo::ExtraTurnsSet(mut old) => {
                swap(&mut self.extra_turns, &mut old);
                Undo::ExtraTurnsSet(old)
            }
            Undo::PhaseScheduleSet(mut old) => {
                swap(&mut self.phase_schedule, &mut old);
                Undo::PhaseScheduleSet(old)
            }
            Undo::LoopWatchSet(mut old) => {
                swap(&mut self.loop_watch, &mut old);
                Undo::LoopWatchSet(old)
            }
            Undo::LoopKeyPushed => {
                let key = self.loop_keys.pop().expect("a key");
                self.loop_index.remove(&key.key);
                Undo::LoopKeyPopped(Box::new(key))
            }
            Undo::LoopKeyPopped(key) => {
                self.loop_index.insert(key.key, self.loop_keys.len() as u32);
                self.loop_keys.push(*key);
                Undo::LoopKeyPushed
            }
            Undo::LoopKeyRounds(at, mut old) => {
                swap(&mut self.loop_keys[at as usize].rounds, &mut old);
                Undo::LoopKeyRounds(at, old)
            }
            Undo::LoopKeyWords(at, mut old) => {
                swap(&mut self.loop_keys[at as usize].words, &mut old);
                Undo::LoopKeyWords(at, old)
            }
            Undo::LoopKeysSet(mut old) => {
                swap(&mut self.loop_keys, &mut old);
                self.loop_index = self.loop_keys.iter().enumerate().map(|(at, k)| (k.key, at as u32)).collect();
                Undo::LoopKeysSet(old)
            }
            Undo::StaticsSeen(mut old) => {
                swap(&mut self.statics_seen, &mut old);
                Undo::StaticsSeen(old)
            }
            Undo::TextChanged(mut old) => {
                swap(&mut self.text_changed, &mut old);
                Undo::TextChanged(old)
            }
            Undo::ShownHands(mut old) => {
                swap(&mut self.shown_hands, &mut old);
                Undo::ShownHands(old)
            }
            Undo::FramePushed => Undo::FramePopped(Box::new(self.agenda.pop().expect("a frame"))),
            Undo::FramePopped(frame) => {
                self.agenda.push(*frame);
                Undo::FramePushed
            }
            Undo::FrameRemoved(at, frame) => {
                self.agenda.insert(at as usize, *frame);
                Undo::FrameInserted(at)
            }
            Undo::FrameInserted(at) => Undo::FrameRemoved(at, Box::new(self.agenda.remove(at as usize))),
            Undo::FrameSet(at, mut old) => {
                swap(&mut self.agenda[at as usize], &mut *old);
                Undo::FrameSet(at, old)
            }
            Undo::Rng(mut old) => {
                swap(&mut self.rng, &mut *old);
                Undo::Rng(old)
            }
            Undo::Timestamp(mut old) => {
                swap(&mut self.next_timestamp, &mut old);
                Undo::Timestamp(old)
            }
            Undo::Outcome(mut old) => {
                swap(&mut self.outcome, &mut old);
                Undo::Outcome(old)
            }
            Undo::Unsettled(mut old) => {
                swap(&mut self.unsettled, &mut old);
                Undo::Unsettled(old)
            }
        };
        back
    }

    /// Undoes every write since `mark`.
    pub fn rollback(&mut self, mark: Mark) {
        assert!(mark.0 >= self.journal.base, "rolling back past what the journal still holds");
        while self.journal.base + self.journal.entries.len() as u32 > mark.0 {
            let undo = self.journal.entries.pop().expect("entry");
            self.undo(undo);
        }
    }

    fn undo(&mut self, undo: Undo) {
        self.epoch += 1;
        if undo.layered() {
            self.chars_epoch += 1;
        }
        match undo {
            Undo::Object(id, old) => self.objects[id.index()] = *old,
            Undo::ObjectPushed => {
                self.objects.pop();
            }
            Undo::ObjectPopped(obj) => self.objects.push(*obj),
            Undo::Player(p, old) => self.players[p.index()] = *old,
            Undo::Turn(old) => self.turn = *old,
            Undo::RestrictedManaSet(old) => self.restricted_mana = old,
            Undo::ManaFromPushed => {
                self.mana_from.pop();
            }
            Undo::ManaFromSet(at, old) => self.mana_from[at as usize] = *old,
            Undo::ManaFromRemoved(at, old) => self.mana_from.insert(at as usize, *old),
            Undo::ManaFromInserted(at) => {
                self.mana_from.remove(at as usize);
            }
            Undo::ManaFromAll(old) => self.mana_from = old,
            Undo::CounterStampsSet(old) => self.counter_stamps = old,
            Undo::GivenSet(old) => {
                self.given = old;
                self.given_checked.set(None);
            }
            Undo::ZoneInserted { slot, at } => {
                self.zones[slot as usize].remove(at as usize);
            }
            Undo::ZoneRemoved { slot, at, id } => self.zones[slot as usize].insert(at as usize, id),
            Undo::StackPushed => {
                self.stack.pop();
            }
            Undo::StackPopped(item) => self.stack.push(*item),
            Undo::StackSet(at, old) => self.stack[at as usize] = *old,
            Undo::EffectPushed => {
                self.effects.pop();
            }
            Undo::EffectRemoved(at, effect) => self.effects.insert(at as usize, *effect),
            Undo::EffectInserted(at) => {
                self.effects.remove(at as usize);
            }
            Undo::EffectSet(at, old) => self.effects[at as usize] = *old,
            Undo::PermissionPushed => {
                self.permissions.pop();
            }
            Undo::PermissionRemoved(at, p) => self.permissions.insert(at as usize, *p),
            Undo::PermissionInserted(at) => {
                self.permissions.remove(at as usize);
            }
            Undo::TriggerPushed => {
                self.triggers.pop();
            }
            Undo::TriggerRemoved(at, trigger) => self.triggers.insert(at as usize, *trigger),
            Undo::TriggerInserted(at) => {
                self.triggers.remove(at as usize);
            }
            Undo::DelayedPushed => {
                self.delayed.pop();
            }
            Undo::DelayedRemoved(at, d) => self.delayed.insert(at as usize, *d),
            Undo::DelayedInserted(at) => {
                self.delayed.remove(at as usize);
            }
            Undo::LastKnownPushed => {
                self.last_known.pop();
            }
            Undo::LastKnownPopped(row) => self.last_known.push(*row),
            Undo::LeftStackPushed => {
                self.left_stack.pop();
            }
            Undo::LeftStackPopped(item) => self.left_stack.push(*item),
            Undo::CostReceiptPushed => { self.cost_receipts.pop(); }
            Undo::CostReceiptPopped(receipt) => self.cost_receipts.push(*receipt),
            Undo::MembersPushed(len) => self.members.truncate(len as usize),
            Undo::MembersPopped(objects) => self.members.extend(objects),
            Undo::TargetsSpilled(len) => {
                self.spill_targets.truncate(len);
                self.spill_specs.truncate(len);
            }
            Undo::SharesPushed(len) => self.share_arena.truncate(len),
            Undo::SharesPopped(shares) => self.share_arena.extend(shares),
            Undo::MergesPushed(len) => self.merges.truncate(len as usize),
            Undo::MergesPopped(merges) => self.merges.extend(merges),
            Undo::SourcesPushed(len) => self.merged_sources.truncate(len as usize),
            Undo::SourcesPopped(sources) => self.merged_sources.extend(sources),
            Undo::MergedObjectsSet(old) => self.merged_objects = old,
            Undo::TargetsUnspilled(spilled) => {
                let (targets, specs) = *spilled;
                self.spill_targets.extend(targets);
                self.spill_specs.extend(specs);
            }
            Undo::AttackersSet(old) => self.attackers = old,
            Undo::PairsSet(old) => self.pairs = old,
            Undo::BlockersSet(old) => self.blockers = old,
            Undo::BlocksSet(old) => self.blocks = old,
            Undo::ExtraTurnsSet(old) => self.extra_turns = old,
            Undo::PhaseScheduleSet(old) => self.phase_schedule = old,
            Undo::LoopWatchSet(old) => self.loop_watch = old,
            Undo::LoopKeyPushed => {
                if let Some(key) = self.loop_keys.pop() {
                    self.loop_index.remove(&key.key);
                }
            }
            Undo::LoopKeyPopped(key) => {
                let key = *key;
                self.loop_index.insert(key.key, self.loop_keys.len() as u32);
                self.loop_keys.push(key);
            }
            Undo::LoopKeyRounds(at, old) => self.loop_keys[at as usize].rounds = old,
            Undo::LoopKeyWords(at, old) => self.loop_keys[at as usize].words = old,
            Undo::LoopKeysSet(old) => {
                self.loop_index = old.iter().enumerate().map(|(at, k)| (k.key, at as u32)).collect();
                self.loop_keys = old;
            }
            Undo::StaticsSeen(old) => self.statics_seen = old,
            Undo::TextChanged(old) => self.text_changed = old,
            Undo::ShownHands(old) => self.shown_hands = old,
            Undo::FramePushed => {
                self.agenda.pop();
            }
            Undo::FramePopped(frame) => self.agenda.push(*frame),
            Undo::FrameRemoved(at, frame) => self.agenda.insert(at as usize, *frame),
            Undo::FrameInserted(at) => {
                self.agenda.remove(at as usize);
            }
            Undo::FrameSet(at, old) => self.agenda[at as usize] = *old,
            Undo::Rng(old) => self.rng = *old,
            Undo::Timestamp(old) => self.next_timestamp = old,
            Undo::Outcome(old) => self.outcome = old,
            Undo::Unsettled(old) => self.unsettled = old,
        }
    }

    /// Undoes every write since `mark` as new writes, each journalled with its own inverse, so that the history before
    /// is kept: a later rollback to a point before `mark` puts back what this undid. This is what re-running a frame
    /// uses, since a search may hold a checkpoint inside the run being undone.
    pub fn revert(&mut self, mark: Mark) {
        assert!(mark.0 >= self.journal.base, "reverting past what the journal still holds");
        let mut at = (mark.0 - self.journal.base) as usize;
        let end = self.journal.entries.len();
        let undos: Vec<Undo> = self.journal.entries[at..end].iter().rev().cloned().collect();
        for undo in undos {
            let inverse = self.inverse(&undo);
            self.undo(undo);
            self.journal.entries.push(inverse);
            at += 1;
        }
        let _ = at;
    }

    /// The entry that undoes applying `undo` to the state as it is now.
    fn inverse(&self, undo: &Undo) -> Undo {
        match undo {
            Undo::Object(id, _) => Undo::Object(*id, Box::new(self.objects[id.index()])),
            Undo::ObjectPushed => Undo::ObjectPopped(Box::new(*self.objects.last().expect("an object"))),
            Undo::ObjectPopped(_) => Undo::ObjectPushed,
            Undo::Player(p, _) => Undo::Player(*p, Box::new(self.players[p.index()])),
            Undo::Turn(_) => Undo::Turn(Box::new(self.turn)),
            Undo::RestrictedManaSet(_) => Undo::RestrictedManaSet(self.restricted_mana.clone()),
            Undo::ManaFromPushed => {
                Undo::ManaFromRemoved(self.mana_from.len() as u32 - 1, Box::new(*self.mana_from.last().expect("mana")))
            }
            Undo::ManaFromSet(at, _) => Undo::ManaFromSet(*at, Box::new(self.mana_from[*at as usize])),
            Undo::ManaFromRemoved(at, _) => Undo::ManaFromInserted(*at),
            Undo::ManaFromInserted(at) => Undo::ManaFromRemoved(*at, Box::new(self.mana_from[*at as usize])),
            Undo::ManaFromAll(_) => Undo::ManaFromAll(self.mana_from.clone()),
            Undo::CounterStampsSet(_) => Undo::CounterStampsSet(self.counter_stamps.clone()),
            Undo::GivenSet(_) => Undo::GivenSet(self.given.clone()),
            Undo::ZoneInserted { slot, at } => {
                Undo::ZoneRemoved { slot: *slot, at: *at, id: self.zones[*slot as usize][*at as usize] }
            }
            Undo::ZoneRemoved { slot, at, .. } => Undo::ZoneInserted { slot: *slot, at: *at },
            Undo::StackPushed => Undo::StackPopped(Box::new(*self.stack.last().expect("an item"))),
            Undo::StackPopped(_) => Undo::StackPushed,
            Undo::StackSet(at, _) => Undo::StackSet(*at, Box::new(self.stack[*at as usize])),
            Undo::EffectPushed => Undo::EffectRemoved(self.effects.len() as u32 - 1, Box::new(*self.effects.last().expect("an effect"))),
            Undo::EffectRemoved(at, _) => Undo::EffectInserted(*at),
            Undo::EffectInserted(at) => Undo::EffectRemoved(*at, Box::new(self.effects[*at as usize])),
            Undo::EffectSet(at, _) => Undo::EffectSet(*at, Box::new(self.effects[*at as usize])),
            Undo::PermissionPushed => {
                Undo::PermissionRemoved(self.permissions.len() as u32 - 1, Box::new(*self.permissions.last().expect("a permission")))
            }
            Undo::PermissionRemoved(at, _) => Undo::PermissionInserted(*at),
            Undo::PermissionInserted(at) => Undo::PermissionRemoved(*at, Box::new(self.permissions[*at as usize])),
            Undo::TriggerPushed => Undo::TriggerRemoved(self.triggers.len() as u32 - 1, Box::new(*self.triggers.last().expect("a trigger"))),
            Undo::TriggerRemoved(at, _) => Undo::TriggerInserted(*at),
            Undo::TriggerInserted(at) => Undo::TriggerRemoved(*at, Box::new(self.triggers[*at as usize])),
            Undo::DelayedPushed => Undo::DelayedRemoved(self.delayed.len() as u32 - 1, Box::new(*self.delayed.last().expect("delayed"))),
            Undo::DelayedRemoved(at, _) => Undo::DelayedInserted(*at),
            Undo::DelayedInserted(at) => Undo::DelayedRemoved(*at, Box::new(self.delayed[*at as usize])),
            Undo::LastKnownPushed => Undo::LastKnownPopped(Box::new(*self.last_known.last().expect("a row"))),
            Undo::LastKnownPopped(_) => Undo::LastKnownPushed,
            Undo::LeftStackPushed => Undo::LeftStackPopped(Box::new(*self.left_stack.last().expect("an item"))),
            Undo::LeftStackPopped(_) => Undo::LeftStackPushed,
            Undo::CostReceiptPushed => Undo::CostReceiptPopped(Box::new(*self.cost_receipts.last().expect("receipt"))),
            Undo::CostReceiptPopped(_) => Undo::CostReceiptPushed,
            Undo::MembersPushed(len) => Undo::MembersPopped(self.members[*len as usize..].to_vec()),
            Undo::MembersPopped(_) => Undo::MembersPushed(self.members.len() as u32),
            Undo::TargetsSpilled(len) => Undo::TargetsUnspilled(Box::new((
                self.spill_targets[*len..].to_vec(),
                self.spill_specs[*len..].to_vec(),
            ))),
            Undo::SharesPushed(len) => Undo::SharesPopped(self.share_arena[*len..].to_vec()),
            Undo::SharesPopped(_) => Undo::SharesPushed(self.share_arena.len()),
            Undo::MergesPushed(len) => Undo::MergesPopped(self.merges[*len as usize..].to_vec()),
            Undo::MergesPopped(_) => Undo::MergesPushed(self.merges.len() as u32),
            Undo::SourcesPushed(len) => Undo::SourcesPopped(self.merged_sources[*len as usize..].to_vec()),
            Undo::SourcesPopped(_) => Undo::SourcesPushed(self.merged_sources.len() as u32),
            Undo::MergedObjectsSet(_) => Undo::MergedObjectsSet(self.merged_objects.clone()),
            Undo::TargetsUnspilled(..) => Undo::TargetsSpilled(self.spill_targets.len()),
            Undo::AttackersSet(_) => Undo::AttackersSet(self.attackers.clone()),
            Undo::PairsSet(_) => Undo::PairsSet(self.pairs.clone()),
            Undo::BlockersSet(_) => Undo::BlockersSet(self.blockers.clone()),
            Undo::BlocksSet(_) => Undo::BlocksSet(self.blocks.clone()),
            Undo::ExtraTurnsSet(_) => Undo::ExtraTurnsSet(self.extra_turns.clone()),
            Undo::PhaseScheduleSet(_) => Undo::PhaseScheduleSet(self.phase_schedule.clone()),
            Undo::LoopWatchSet(_) => Undo::LoopWatchSet(self.loop_watch.clone()),
            Undo::LoopKeyPushed => Undo::LoopKeyPopped(Box::new(self.loop_keys.last().expect("a key").clone())),
            Undo::LoopKeyPopped(_) => Undo::LoopKeyPushed,
            Undo::LoopKeyRounds(at, _) => Undo::LoopKeyRounds(*at, self.loop_keys[*at as usize].rounds),
            Undo::LoopKeyWords(at, _) => Undo::LoopKeyWords(*at, self.loop_keys[*at as usize].words.clone()),
            Undo::LoopKeysSet(_) => Undo::LoopKeysSet(self.loop_keys.clone()),
            Undo::StaticsSeen(_) => Undo::StaticsSeen(self.statics_seen),
            Undo::TextChanged(_) => Undo::TextChanged(self.text_changed),
            Undo::ShownHands(_) => Undo::ShownHands(self.shown_hands),
            Undo::FramePushed => Undo::FramePopped(Box::new(self.agenda.last().expect("a frame").clone())),
            Undo::FramePopped(_) => Undo::FramePushed,
            Undo::FrameRemoved(at, _) => Undo::FrameInserted(*at),
            Undo::FrameInserted(at) => Undo::FrameRemoved(*at, Box::new(self.agenda[*at as usize].clone())),
            Undo::FrameSet(at, _) => Undo::FrameSet(*at, Box::new(self.agenda[*at as usize].clone())),
            Undo::Rng(_) => Undo::Rng(Box::new(self.rng)),
            Undo::Timestamp(_) => Undo::Timestamp(self.next_timestamp),
            Undo::Outcome(_) => Undo::Outcome(self.outcome),
            Undo::Unsettled(_) => Undo::Unsettled(self.unsettled),
        }
    }

    /// Forgets the journal before `mark`, when nothing can roll back past it.
    pub fn forget_before(&mut self, mark: Mark) {
        let drop = mark.0.saturating_sub(self.journal.base).min(self.journal.entries.len() as u32);
        self.journal.entries.drain(..drop as usize);
        self.journal.base += drop;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item() -> StackItem {
        StackItem { chosen: None, event_amount: None,
            kind: StackKind::Spell,
            object: ObjectId(1),
            ability: AbilityRef { card: CardId(0), index: 0 },
            controller: PlayerId(0),
            inline_targets: [Target::None; INLINE_TARGETS],
            target_count: 0,
            inline_spec_of: [0; INLINE_TARGETS],
            x: 0,
            kicked: 0,
            counted: 0,
            paid: 0,
            way: 0,
            modes: 0,
            choice: 0,
            subject: Target::None,
            data: [0; 2],
            members: Span::default(),
            serial: 0,
            gift: None,
            shares: StackItem::NO_SHARES,
            opponent_choosing: None,
            spill: 0,
            exile_instead: ExileInsteads::NONE,
            flashback: false,
            attacking: false,
            since: 0,
            tapped_since: 0,
            copied: false,
            cast_known: u32::MAX,
            acquired: Acquired::OWN,
            instance: AbilityAcquisition::OWN,
            words: Words::NONE,
        }
    }

    /// A library reordered for a search's world, after the journal's tail took cards from it and put them back: rolling the
    /// tail back lays the library out in the new order, every object once, and an object the tail made keeps its place.
    /// An entry stays small: the journal and every node of a search's game-log tree are vectors of them.
    #[test]
    fn an_undo_entry_is_no_bigger_than_a_list_and_its_place() {
        assert!(std::mem::size_of::<Undo>() <= 32, "an undo entry is {} bytes: box what grew", std::mem::size_of::<Undo>());
    }

    /// Turning an entry back is its inverse then its undo, both ways through a journal of many kinds of write: the
    /// same entry (as it prints) and the same state at every step.
    #[test]
    fn turning_an_entry_back_is_its_inverse_then_its_undo() {
        let mut s = GameState::new(2, 1);
        let mark = s.mark();
        let a = s.push_obj(Obj::new(CardId(4), PlayerId(0), Zone::BATTLEFIELD));
        let b = s.push_obj(Obj::new(CardId(5), PlayerId(1), Zone::BATTLEFIELD));
        s.zone_push(Zone::BATTLEFIELD, a);
        s.zone_push(Zone::BATTLEFIELD, b);
        s.zone_remove(Zone::BATTLEFIELD, a);
        s.zone_insert(Zone::BATTLEFIELD, 0, a);
        s.update_obj(a, |o| o.timestamp = 9);
        s.update_obj(a, |o| o.timestamp = 11);
        s.update_player(PlayerId(1), |p| p.life -= 3);
        s.update_turn(|t| t.number += 1);
        s.stack_push(item());
        s.stack_set(0, StackItem { x: 2, ..item() });
        s.stack_push(item());
        s.stack_pop();
        s.frame_push(Frame::new(FrameKind::Opening));
        s.frame_push(Frame::new(FrameKind::Opening));
        s.update_frame(0, |f| f.stage = 3);
        s.update_frame(1, |f| f.answers.push((None, Answer::Pass)));
        s.frame_remove(0);
        s.frame_pop();
        s.random(100);
        s.timestamp();
        s.members_push(&[a, b]);
        s.cost_receipt_push(CostReceiptDetails { origin: None, component: 1, part: CostPart::Discard(2) });
        s.set_blockers(vec![b]);
        s.set_shown_hands(1);
        s.see_statics();
        s.clear_unsettled();
        s.set_unsettled();
        let at = s.loop_key_entry(77);
        s.set_loop_rounds(at, 2);
        s.set_loop_words(at, vec![1, 2, 3]);
        s.loop_keys_clear();
        let b2 = s.push_obj(Obj::new(CardId(6), PlayerId(1), Zone::BATTLEFIELD));
        s.pop_obj(b2);
        assert!(s.mark().0 - mark.0 > 30, "a journal of many writes");

        let mut copied = s.clone_with_journal();
        let mut turned = s.clone_with_journal();
        let mut redos = Vec::new();
        while turned.mark() != mark {
            let entry = copied.journal.entries.pop().expect("an entry");
            let inverse = copied.inverse(&entry);
            copied.undo(entry);
            let entry = turned.journal.entries.pop().expect("an entry");
            let back = turned.turn_back(entry);
            assert_eq!(format!("{back:?}"), format!("{inverse:?}"));
            assert!(copied == turned, "undone alike");
            redos.push(back);
        }
        assert!(turned == GameState::new(2, 1), "back at the start");
        for redo in redos.into_iter().rev() {
            let inverse = copied.inverse(&redo);
            copied.undo(redo.clone());
            let back = turned.turn_back(redo);
            assert_eq!(format!("{back:?}"), format!("{inverse:?}"));
            assert!(copied == turned, "redone alike");
        }
        assert!(turned == s, "and forward again to where it was");
    }

    #[test]
    fn a_reordered_library_rolls_back_in_its_new_order() {
        let mut s = GameState::new(2, 1);
        let library = Zone::library(PlayerId(0));
        let ids: Vec<ObjectId> = (0..6).map(|_| s.push_obj(Obj::new(CardId(0), PlayerId(0), library))).collect();
        for &id in &ids {
            s.zone_push(library, id);
        }
        let start = s.mark();
        // The tail: the top two taken out and put back (a run that stopped to ask), one taken out for good, and a new
        // object put on the bottom.
        s.zone_remove(library, ids[0]);
        s.zone_remove(library, ids[1]);
        s.zone_insert(library, 0, ids[1]);
        s.zone_insert(library, 0, ids[0]);
        s.zone_remove(library, ids[5]);
        let made = s.push_obj(Obj::new(CardId(0), PlayerId(0), library));
        s.zone_push(library, made);
        // A fork's journal begins where the tail does.
        let mut fork = s.clone_with_journal_from(start);
        let slot = library.slot(2);
        assert_eq!(fork.zone_order_fixed(slot), vec![made]);
        // Now: 0 1 2 3 4 made. Reordered: 3 0 4 1 2 made.
        let order = vec![ids[3], ids[0], ids[4], ids[1], ids[2], made];
        fork.reorder_library(slot, order);
        fork.rollback(start);
        // At the start the real order was 0 1 2 3 4 5; each object stands where the one it replaced stood.
        assert_eq!(fork.zone(library), &[ids[3], ids[0], ids[4], ids[1], ids[2], ids[5]][..]);
    }

    #[test]
    fn ordered_subtype_choices_survive_clone_undo_and_redo() {
        let mut state = GameState::new(2, 1);
        let text = CardId(4);
        let id = state.push_obj(Obj::new(text, PlayerId(0), Zone::BATTLEFIELD));
        let by = Linked { object: id, text, acquired: Acquired::OWN };
        let mark = state.mark();
        state.update_obj(id, |obj| obj.marks.choices = Choices::entered(text, Entered {
            subtype_pair: Some([Subtype::Forest, Subtype::Island]), ..Default::default()
        }));
        let clone = state.clone_with_journal();
        assert_eq!(clone.chosen_subtype_pair(by), Some([Subtype::Forest, Subtype::Island]));
        let redos = state.step_back(mark);
        assert_eq!(state.chosen_subtype_pair(by), None);
        state.step_forward(redos);
        assert_eq!(state.chosen_subtype_pair(by), Some([Subtype::Forest, Subtype::Island]));
    }

    #[test]
    fn receipt_details_survive_clone_rollback_and_redo_without_index_narrowing() {
        let mut state = GameState::new(2, 1);
        let mark = state.mark();
        let receipt = CostReceiptDetails { origin: Some(CostOrigin::AdditionalChoice(700)), component: 900, part: CostPart::Discard(1000) };
        let id = state.cost_receipt_push(receipt) as usize;
        assert_eq!(state.cost_receipts[id], receipt);
        let mut copy = state.clone_with_journal();
        let redos = state.step_back(mark);
        assert!(state.cost_receipts.is_empty());
        state.step_forward(redos);
        assert_eq!(state.cost_receipts[id], receipt);
        copy.rollback(mark);
        assert!(copy.cost_receipts.is_empty());
        assert_eq!(state.cost_receipts[id], receipt);
    }

    /// Past `INLINE_TARGETS` a stack item's targets and specs are in the game's arena, and its shares in theirs, read back whole; changing one
    /// keeps the rest; a short list again holds nothing past it; and rolling the journal back frees what was spilled.
    #[test]
    fn a_stack_item_holds_more_targets_than_it_holds_in_itself_in_the_games_arena() {
        let mut s = GameState::new(2, 1);
        let before = s.mark();
        let n = INLINE_TARGETS + 4;
        let targets: Vec<Target> = (0..n as u32).map(|i| Target::Object(ObjectId(i + 10))).collect();
        let of: Vec<u8> = (0..n).map(|i| (i / 10) as u8).collect();
        let shares: Vec<u32> = (0..n).map(|i| 300 + i as u32).collect();
        let mut a = item();
        s.set_item_targets(&mut a, &targets, &of, &shares);
        assert_eq!(s.targets(&a), &targets[..]);
        assert_eq!(s.spec_of(&a), &of[..]);
        assert_eq!(s.share(&a, n - 1), 300 + (n - 1) as u32);
        assert_eq!(s.spec_targets(&a, 1), 10..n);
        assert_eq!(a.target(0), targets[0], "the first targets are in the item too");
        s.set_item_target(&mut a, n - 1, Target::Player(PlayerId(1)));
        assert_eq!(s.target(&a, n - 1), Target::Player(PlayerId(1)));
        assert_eq!(s.target(&a, 0), targets[0]);
        assert_eq!(s.spec(&a, n - 1), of[n - 1]);
        let mut b = item();
        s.set_item_targets(&mut b, &targets[..2], &[0, 0], &[]);
        assert!(b.holds_its_targets());
        assert_eq!(s.targets(&b), &targets[..2]);
        assert_eq!(s.target(&b, 5), Target::None);
        assert!(!s.spill_targets.is_empty());
        s.rollback(before);
        assert!(s.spill_targets.is_empty() && s.spill_specs.is_empty() && s.share_arena.is_empty(), "the arena outlived its journal");
    }

    /// Copy counts and per-acquisition exclusions belong to the journalled row, not a parallel store. Repeated Stage
    /// self-copies beyond 255 (CR 707.9a, 113.2c), followed by a replacing exception and a fresh CDA, undo and redo whole.
    #[test]
    fn copy_instances_and_cda_exclusions_undo_and_redo_whole() {
        let mut s = GameState::new(2, 1);
        let ability = AbilityRef { card: CardId(7), index: 0 };
        let text = CardId(9);
        let id = s.push_obj(Obj::new(CardId(1), PlayerId(0), Zone::BATTLEFIELD));
        let before = s.clone_with_journal();
        let mark = s.mark();
        for _ in 0..512 {
            s.update_obj(id, |o| o.copy = Some(o.copy.unwrap_or(Copiable::of(o.card)).with_ability(ability).with_text(text)));
        }
        s.update_obj(id, |o| o.copy = Some(o.copy.unwrap().sized(7, 7).with_text(text)));
        let values = s.obj(id).copy.unwrap();
        assert_eq!(values.extra_instances().collect::<Vec<_>>(), vec![ability; 512]);
        assert_eq!(values.extra_texts_with_exclusions().filter(|&(_, e)| e == CdaExclusions::PT).count(), 512);
        assert_eq!(values.extra_texts_with_exclusions().last(), Some((text, CdaExclusions::NONE)));
        let after = s.clone_with_journal();
        let redos = s.step_back(mark);
        assert!(s == before && s.obj(id).copy.is_none());
        s.step_forward(redos);
        assert!(s == after);
        assert_eq!(s.obj(id).copy, Some(values));
        s.rollback(mark);
        assert!(s == before);
    }

    /// Lists longer than 2^16 - a zone of 70,000 tokens, a batch of 70,000 objects - are reachable under the event cap
    /// (RX-1): a batch keeps its whole length, and a write at a position past 65,535 is rolled back at that position.
    #[test]
    fn a_list_past_65535_entries_keeps_its_length_and_rolls_back_exactly() {
        const N: u32 = 70_000;
        let mut s = GameState::new(2, 1);
        let ids: Vec<ObjectId> = (0..N).map(ObjectId).collect();
        let span = s.members_push(&ids);
        assert_eq!(s.members(span).len(), N as usize);
        let field = Zone::BATTLEFIELD;
        for &id in &ids {
            s.zone_push(field, id);
        }
        let before = s.clone_with_journal();
        let mark = s.mark();
        assert!(s.zone_remove(field, ObjectId(N - 2)));
        s.zone_insert(field, 66_000, ObjectId(N - 2));
        assert_eq!(s.zone(field)[66_000], ObjectId(N - 2));
        s.rollback(mark);
        assert!(s == before, "a write past 65,535 was not undone where it was made");
    }

    /// A pool has no limit (CR 106.4): 300 black mana added one at a time, from 300 sources and from one, is all there,
    /// the sources' shares adding up to it, and what is spent comes out of both.
    #[test]
    fn a_pool_holds_more_than_255_of_a_kind() {
        let mut s = GameState::new(2, 1);
        let p = PlayerId(0);
        for i in 0..300u32 {
            s.add_mana(p, Mana::B, 1, ObjectId(i), None, ManaLasts::Step, false);
        }
        for _ in 0..300u32 {
            s.add_mana(p, Mana::B, 1, ObjectId(1000), None, ManaLasts::Step, false);
        }
        assert_eq!(s.player(p).pool.get(Mana::B), 600);
        let shares: u32 = s.mana_from_of(p).map(|e| e.pool.get(Mana::B)).sum();
        assert_eq!(shares, 600);
        let mut taken = Vec::new();
        assert_eq!(s.spend_mana(p, None, Mana::B, 200, ManaPick::Any, &mut taken), 200);
        assert_eq!(s.player(p).pool.get(Mana::B), 400);
        assert_eq!(s.mana_from_of(p).map(|e| e.pool.get(Mana::B)).sum::<u32>(), 400);
    }

    /// Mana that lasts (CR 500.5a) stays through the endings it outlasts and no further: step mana empties at any ending, combat
    /// mana at the end of combat and of the turn, turn mana only at the end of the turn; and mana is spent step first, then
    /// combat, then turn, so the longest-lasting mana is the last used.
    #[test]
    fn mana_that_lasts_empties_at_the_ending_it_does_not_outlast_and_is_spent_last() {
        let mut s = GameState::new(2, 1);
        let p = PlayerId(0);
        let src = ObjectId(1);
        let pool = |s: &GameState| (s.player(p).pool.get(Mana::R), s.player(p).pool.get(Mana::G), s.player(p).pool.get(Mana::B));
        let add = |s: &mut GameState| {
            s.add_mana(p, Mana::R, 1, src, None, ManaLasts::Step, false);
            s.add_mana(p, Mana::G, 2, src, None, ManaLasts::Combat, false);
            s.add_mana(p, Mana::B, 3, src, None, ManaLasts::Turn, false);
        };
        add(&mut s);
        assert_eq!(pool(&s), (1, 2, 3));
        s.empty_mana(p, ManaLasts::Step);
        assert_eq!(pool(&s), (0, 2, 3));
        s.empty_mana(p, ManaLasts::Combat);
        assert_eq!(pool(&s), (0, 0, 3));
        s.empty_mana(p, ManaLasts::Turn);
        assert_eq!(pool(&s), (0, 0, 0));
        assert_eq!(s.mana_from_of(p).count(), 0);

        // One kind of mana of each duration: spending two takes the step's, then the combat's, leaving the turn's.
        s.add_mana(p, Mana::R, 1, src, None, ManaLasts::Turn, false);
        s.add_mana(p, Mana::R, 1, src, None, ManaLasts::Combat, false);
        s.add_mana(p, Mana::R, 1, src, None, ManaLasts::Step, false);
        let mut taken = Vec::new();
        assert_eq!(s.spend_mana(p, None, Mana::R, 2, ManaPick::Any, &mut taken), 2);
        s.empty_mana(p, ManaLasts::Combat);
        assert_eq!(s.player(p).pool.get(Mana::R), 1);
        s.empty_mana(p, ManaLasts::Turn);
        assert_eq!(s.player(p).pool.get(Mana::R), 0);
    }

    /// CR 500.5, Electro, Assaulting Battery: the types a static ability keeps stay as an ending empties the pool, restricted
    /// mana too (the rulings: Arena of Glory's rider stays on it), and other types go. Kept mana whose own duration ran out
    /// stays as ordinary mana, in one entry per source and restriction, so it is lost at the next ending nothing keeps.
    #[test]
    fn kept_mana_stays_through_an_ending_and_becomes_ordinary_mana() {
        let mut s = GameState::new(2, 1);
        let p = PlayerId(0);
        let src = ObjectId(1);
        let mut red = [false; 6];
        red[Mana::R as usize] = true;
        s.add_mana(p, Mana::R, 1, src, None, ManaLasts::Step, false);
        s.add_mana(p, Mana::R, 2, ObjectId(2), None, ManaLasts::Turn, false);
        s.add_mana(p, Mana::R, 1, ObjectId(2), None, ManaLasts::Step, false);
        s.add_mana(p, Mana::G, 1, src, None, ManaLasts::Step, false);
        s.add_mana(p, Mana::R, 1, src, Some(ManaRestriction::GainsHaste), ManaLasts::Step, false);
        s.add_mana(p, Mana::G, 1, src, Some(ManaRestriction::GainsHaste), ManaLasts::Step, false);

        s.empty_mana_keeping(p, ManaLasts::Step, red, None);
        assert_eq!((s.player(p).pool.get(Mana::R), s.player(p).pool.get(Mana::G)), (4, 0));
        assert_eq!(s.player(p).lasting.get(Mana::R), 2);
        assert!(s.has_restricted_mana(p));

        // The turn ends: the {R}{R} that lasted until then is kept as ordinary mana, its own duration over, joining the
        // ordinary {R} from the same source in one entry.
        s.empty_mana_keeping(p, ManaLasts::Turn, red, None);
        assert_eq!(s.player(p).pool.get(Mana::R), 4);
        assert_eq!(s.player(p).lasting.get(Mana::R), 0);
        let mut ordinary: Vec<_> = s.mana_from_of(p).filter(|e| e.restriction.is_none()).map(|e| (e.source, e.lasts, e.pool.get(Mana::R))).collect();
        ordinary.sort_by_key(|e| e.0);
        assert_eq!(ordinary, vec![(src, ManaLasts::Step, 1), (ObjectId(2), ManaLasts::Step, 3)]);
        s.empty_mana_keeping(p, ManaLasts::Step, red, None);
        assert_eq!(s.mana_from_of(p).filter(|e| e.restriction.is_none()).count(), 2);
        let restricted: Vec<_> = s.mana_from_of(p).filter(|e| e.restriction.is_some()).map(|e| (e.pool.get(Mana::R), e.pool.get(Mana::G))).collect();
        assert_eq!(restricted, vec![(1, 0)]);

        // Nothing keeps it any more: all of it is lost.
        s.empty_mana(p, ManaLasts::Step);
        assert_eq!(s.player(p).pool.get(Mana::R), 0);
        assert!(!s.has_restricted_mana(p));
        assert_eq!(s.mana_from_of(p).count(), 0);
    }

    /// CR 106.4, 106.6, 500.5 (Klauth, Unrivaled Ancient): restricted mana that lasts until end of combat or of turn stays,
    /// still restricted, through the endings it outlasts, while the same restriction's step mana empties; it is spent after
    /// that step mana; and a rollback across an emptying brings back what was lost.
    #[test]
    fn restricted_mana_that_lasts_stays_restricted_until_its_ending() {
        let mut s = GameState::new(2, 1);
        let p = PlayerId(0);
        let spells = Some(ManaRestriction::INSTANT_OR_SORCERY_SPELLS);
        let restricted = |s: &GameState| s.restricted_of(p).find(|&(r, _)| Some(r) == spells).map_or(ManaPool::default(), |(_, pool)| pool);
        s.add_mana(p, Mana::G, 1, ObjectId(1), spells, ManaLasts::Step, false);
        s.add_mana(p, Mana::G, 2, ObjectId(2), spells, ManaLasts::Turn, false);
        s.add_mana(p, Mana::R, 1, ObjectId(3), spells, ManaLasts::Combat, false);
        s.add_mana(p, Mana::U, 1, ObjectId(1), None, ManaLasts::Step, false);
        assert_eq!(s.mana_lasting_past(p, spells, ManaLasts::Step), ManaPool([0, 0, 0, 1, 2, 0]));
        assert!(s.would_lose_mana(p, ManaLasts::Step, [false; 6]));

        // A step ends: the restricted step {G} and the ordinary {U} are lost, the lasting restricted mana stays, restricted.
        let before = s.mark();
        let pool_before = restricted(&s);
        s.empty_mana(p, ManaLasts::Step);
        assert_eq!(restricted(&s), ManaPool([0, 0, 0, 1, 2, 0]));
        assert_eq!(s.player(p).pool, ManaPool::default());
        assert_eq!(s.mana_from_of(p).map(|e| (e.restriction, e.lasts)).collect::<Vec<_>>(), vec![(spells, ManaLasts::Turn), (spells, ManaLasts::Combat)]);
        // Nothing more is lost as another step ends.
        assert!(!s.would_lose_mana(p, ManaLasts::Step, [false; 6]));

        // Undone, the step's mana is back as it was.
        s.rollback(before);
        assert_eq!(restricted(&s), pool_before);
        assert_eq!(s.player(p).pool.get(Mana::U), 1);
        assert_eq!(s.mana_from_of(p).count(), 4);
        s.empty_mana(p, ManaLasts::Step);

        // On a later step, one {G} of the restriction is spent from the mana that lasts until end of turn.
        let mut taken = Vec::new();
        assert_eq!(s.spend_mana(p, spells, Mana::G, 1, ManaPick::Any, &mut taken), 1);
        assert_eq!(restricted(&s), ManaPool([0, 0, 0, 1, 1, 0]));

        // The combat phase ends: the {R} that lasted until then is lost; the turn's {G} stays.
        assert!(s.would_lose_mana(p, ManaLasts::Combat, [false; 6]));
        s.empty_mana(p, ManaLasts::Combat);
        assert_eq!(restricted(&s), ManaPool([0, 0, 0, 0, 1, 0]));
        // An effect that turns lost mana into another type has nothing of it to turn (CR 614.1a): it outlasts the step.
        s.empty_mana_keeping(p, ManaLasts::Step, [false; 6], Some(Mana::B));
        assert_eq!(restricted(&s), ManaPool([0, 0, 0, 0, 1, 0]));

        // The turn ends: it is lost.
        s.empty_mana(p, ManaLasts::Turn);
        assert!(!s.has_restricted_mana(p));
        assert_eq!(s.mana_from_of(p).count(), 0);
    }

    /// Restricted step mana and restricted lasting mana of one kind: spending takes the step mana first, so the lasting mana is
    /// what is left as the step ends (CR 106.4: never worse for the player).
    #[test]
    fn restricted_step_mana_is_spent_before_restricted_lasting_mana() {
        let mut s = GameState::new(2, 1);
        let p = PlayerId(0);
        let spells = Some(ManaRestriction::INSTANT_OR_SORCERY_SPELLS);
        s.add_mana(p, Mana::G, 1, ObjectId(2), spells, ManaLasts::Turn, false);
        s.add_mana(p, Mana::G, 1, ObjectId(1), spells, ManaLasts::Step, false);
        let mut taken = Vec::new();
        assert_eq!(s.spend_mana(p, spells, Mana::G, 1, ManaPick::Any, &mut taken), 1);
        assert_eq!(taken[0].source, ObjectId(1));
        s.empty_mana(p, ManaLasts::Step);
        assert_eq!(s.restricted_of(p).map(|(_, pool)| pool.get(Mana::G)).sum::<u32>(), 1);
    }

    /// Mana one source made as a Cave and mana it made as none (CR 106.3) are two entries, each spent as its own, also once
    /// they are kept as a step ends; mana it made as the same thing is one.
    #[test]
    fn mana_one_source_made_as_two_kinds_of_thing_is_two_entries_through_an_ending() {
        let mut s = GameState::new(2, 1);
        let (p, land) = (PlayerId(0), ObjectId(1));
        let cave = SourceKinds::of(SourceKind::Cave);
        s.add_mana_riding(p, Mana::R, 1, land, None, ManaLasts::Step, cave, 0);
        s.add_mana_riding(p, Mana::R, 1, land, None, ManaLasts::Step, SourceKinds::NONE, 0);
        s.add_mana_riding(p, Mana::R, 1, land, None, ManaLasts::Step, cave, 0);
        let rows = |s: &GameState| s.mana_from_of(p).map(|e| (e.kinds, e.pool.get(Mana::R))).collect::<Vec<_>>();
        assert_eq!(rows(&s), [(cave, 2), (SourceKinds::NONE, 1)]);
        s.empty_mana_keeping(p, ManaLasts::Step, [true; 6], None);
        assert_eq!(rows(&s), [(cave, 2), (SourceKinds::NONE, 1)]);
        let part = crate::ManaPart::of(land, cave, 0, cave, true);
        let mut taken = Vec::new();
        assert_eq!(s.spend_mana(p, None, Mana::R, 3, ManaPick::Except(&[part]), &mut taken), 1);
        assert_eq!(s.spend_mana(p, None, Mana::R, 1, ManaPick::From(part), &mut taken), 1);
        assert_eq!(taken.iter().map(|t| (t.kinds, t.n)).collect::<Vec<_>>(), [(SourceKinds::NONE, 1), (cave, 1)]);
        assert_eq!(rows(&s), [(cave, 1)]);
        // Where Caves aren't asked about, the land's mana is all one part.
        let any = crate::ManaPart::of(land, cave, 0, SourceKinds::of(SourceKind::Creature), true);
        assert!(any.takes(land, SourceKinds::NONE, 0));
        // Where whose mana it is isn't asked, another Cave's is the same part; a rider's is its source's always.
        let a_caves = crate::ManaPart::of(land, cave, 0, cave, false);
        assert!(a_caves.takes(ObjectId(2), cave, 0) && !a_caves.takes(land, SourceKinds::NONE, 0) && !part.takes(ObjectId(2), cave, 0));
        let ridden = crate::ManaPart::of(land, cave, 1, cave, false);
        assert!(ridden.takes(land, cave, 1) && !ridden.takes(ObjectId(2), cave, 1) && !a_caves.takes(land, cave, 1));
    }

    /// CR 109.2: a kind named by its noun is a permanent; "a snow source" and "an artifact source" are sources in any zone
    /// (CR 109.2c). A basic land is both basic and a land.
    #[test]
    fn what_a_source_is_by_its_type_line_and_where_it_is() {
        let of = |supertypes, types: &[CardType], subtypes: &[Subtype], permanent| {
            SourceKinds::of_source(supertypes, TypeSet::of(types), SubtypeSet::of(subtypes), permanent).iter().collect::<Vec<_>>()
        };
        let plain = Supertypes { basic: false, legendary: false, snow: false, world: false };
        let snow_basic = Supertypes { basic: true, snow: true, ..plain };
        use SourceKind::*;
        assert_eq!(of(plain, &[CardType::Artifact, CardType::Creature], &[Subtype::Treasure], true), [ArtifactSource, Artifact, Creature, Treasure]);
        assert_eq!(of(plain, &[CardType::Artifact, CardType::Creature], &[Subtype::Treasure], false), [ArtifactSource]);
        assert_eq!(of(snow_basic, &[CardType::Land], &[Subtype::Cave, Subtype::Desert], true), [Snow, BasicLand, Cave, Desert]);
        assert_eq!(of(snow_basic, &[CardType::Land], &[], false), [Snow]);
        assert_eq!(of(Supertypes { basic: true, ..plain }, &[CardType::Creature], &[], true), [Creature]);
    }
}
