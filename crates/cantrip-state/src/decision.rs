//! Decisions are data (docs/engine-design.md, "Decisions are data"): what the engine is in the middle of is a
//! stack of frames in the state, and a question waiting for an answer is a frame holding the typed request.
//!
//! The requests mirror the C# engine's prompts kind for kind and option for option, in the same order, because the
//! protocol the clients speak and the scenarios' "the first one offered" both depend on it.

use crate::object::*;
use crate::vocab::*;
use crate::AttackRules;

/// One unit of work in progress. The engine runs the top frame; a frame that asks a question stops there, holding the
/// request, and runs again from its start when the answer arrives, with its answers so far replayed (or, for a frame
/// written as explicit stages, from the stage it stopped at).
#[derive(Clone, Debug)]
pub struct Frame {
    pub kind: FrameKind,
    /// The answers this run of the frame has been given, in the order it asked, each with the player who gave it where the
    /// engine knows it (a test may give answers with none): a replayed answer is only ever the answer of the player it is
    /// asked of.
    pub answers: Vec<(Option<PlayerId>, Answer)>,
    /// Players who conceded while this run was waiting (CR 104.3a), each with the point of the run it came at (`leave_at` as it
    /// was then): every replay of the run leaves the game for them there, after the work done before it (`Game::concede`).
    pub conceded: Concessions,
    /// For a staged frame whose question was asked of a player who has left the game, while the controller of the object it
    /// is for chooses who makes it instead (CR 800.4g): the stage the question continues at, the question, and the words of
    /// the text asking it (`Request::words`).
    pub stand_in: Option<Box<(u16, RequestKind, Option<Box<Words>>)>>,
    /// The question it is waiting on.
    pub pending: Option<Request>,
    /// Where the journal stood when this run of the frame began: what an answer rolls back to before the re-run.
    /// Bookkeeping of the run, not of the game: written without the journal, and no part of the position.
    pub mark: u32,
    /// Where the game log stood then, for the same reason.
    pub log_mark: u32,
    /// While it waits on a question: how much of the game log no answer to it, cancel or take-back can cut back - the start
    /// of its run for an action being taken (`FrameKind::Act`, which may be given up whole, CR 734.1), else the start of the
    /// outermost action still under way within the run (a cast or a payment an effect makes, a mana ability activated for
    /// one: `cantrip_rules::takeback`), else all of it. What came before is the game's whatever is answered: an answer runs
    /// the frame again from its start, and the run makes those records again, the same. Set as the question is put, in the
    /// same journalled write, so the game-log tree brings it back with the question. Bookkeeping of the run, as `log_mark` is:
    /// no part of the position.
    pub log_kept: u32,
    /// While it waits on a question: the point of the run a player who concedes there leaves the game at - how many answers it
    /// had been given, and how many events it had begun and ended to judge whole (`cantrip_rules::OneEvent`): the question's
    /// own, or, for one asked as such an event is worked out, where the event began. Bookkeeping of the run, as `log_kept` is.
    pub leave_at: (u32, u32),
    /// For a frame written as explicit stages: the stage to continue from, and values kept between stages. A staged
    /// frame is not rolled back when answered.
    pub stage: u16,
    /// The stage a staged frame's pending question continues at.
    pub next_stage: u16,
    pub staged: bool,
    pub scratch: [u32; 4],
    /// Start of this frame's first effect-reveal scope (CR 701.20a), retained across staged continuations.
    /// None avoids scanning history on the ordinary path.
    pub effect_reveal_start: Option<u32>,
    /// For a staged frame waiting on a question: a change with no event an earlier stage made that the state triggers have
    /// not judged yet (CR 603.8). The resolution goes on with it when answered, as a run never stopped would
    /// (`cantrip_rules::StateCheck`).
    pub unjudged: bool,
    /// Top cards at the start of an announcement or special action (CR 401.5).
    /// New top cards cannot be revealed or looked at before that procedure finishes.
    pub library_tops: Option<Box<[Option<ObjectId>]>>,
    /// The mana abilities being activated in this run, outermost first, each with its player, its source and the ability as
    /// the source had it when the activation began, with how it had it (CR 602.2a, 113.7a): begun and not yet activated, as
    /// one is while its costs are paid. A mana ability never goes on the stack (CR 605.3a), so this is where the position says
    /// one is under way - what "haven't begun to activate an exhaust ability" (CR 702.177b), a {T} cost still to be paid and
    /// "that ability can't be activated again until it has resolved" (CR 605.3c; another instance of an identically worded
    /// ability is another ability, CR 113.2c) read. Part of the position, as `library_tops` is: a run stopped at a question
    /// inside an activation keeps it, the game-log tree restores it with the position, and the answer's re-run rolls it back
    /// with the rest of the run. Empty in nearly every frame.
    pub mana_abilities: Vec<(PlayerId, ObjectId, AbilityInstance)>,
}

/// `Frame::conceded`: the answers given and the events begun and ended by then (`Frame::leave_at`), and who conceded there. Nearly
/// every frame has none, so they are allocated apart from it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Concessions(Option<Box<[(u32, u32, PlayerId)]>>);

impl Concessions {
    pub fn push(&mut self, concession: (u32, u32, PlayerId)) {
        self.0 = Some(self.iter().copied().chain([concession]).collect());
    }

    pub fn clear(&mut self) {
        self.0 = None;
    }
}

impl std::ops::Deref for Concessions {
    type Target = [(u32, u32, PlayerId)];
    fn deref(&self) -> &Self::Target {
        self.0.as_deref().unwrap_or(&[])
    }
}

impl Frame {
    pub fn new(kind: FrameKind) -> Frame {
        Frame {
            kind,
            answers: Vec::new(),
            conceded: Concessions::default(),
            stand_in: None,
            pending: None,
            mark: 0,
            log_mark: 0,
            log_kept: 0,
            leave_at: (0, 0),
            stage: 0,
            next_stage: 0,
            staged: false,
            scratch: [0; 4],
            effect_reveal_start: None,
            unjudged: false,
            library_tops: None,
            mana_abilities: Vec::new(),
        }
    }

    #[allow(clippy::type_complexity)]
    fn position(
        &self,
    ) -> (&FrameKind, (&Vec<(Option<PlayerId>, Answer)>, &Concessions, &Option<Box<(u16, RequestKind, Option<Box<Words>>)>>),Option<(&PlayerId, &RequestKind)>, u16, u16, (bool, bool), &[u32; 4]) {
        (
            &self.kind,
            (&self.answers, &self.conceded, &self.stand_in),
            self.pending.as_ref().map(|r| (&r.player, &r.kind)),
            self.stage,
            self.next_stage,
            (self.staged, self.unjudged),
            &self.scratch,
        )
    }
}

/// Two frames are the same work in progress whatever bookkeeping their runs carry: the marks and request ids.
impl PartialEq for Frame {
    fn eq(&self, other: &Frame) -> bool {
        self.position() == other.position() && self.library_tops == other.library_tops && self.mana_abilities == other.mana_abilities
            && self.effect_reveal_start == other.effect_reveal_start
    }
}

impl Eq for Frame {}

impl std::hash::Hash for Frame {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.position().hash(state);
        self.library_tops.hash(state);
        self.mana_abilities.hash(state);
        self.effect_reveal_start.hash(state);
    }
}

/// What a frame is doing. Only the core's procedures are here: card behavior runs inside them, by function index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FrameKind {
    /// The game's start (CR 103): who goes first, opening hands, mulligans.
    Opening,
    /// The current step's turn-based actions (CR 500.2), then priority if the step has it.
    BeginStep,
    /// The mana pools emptying as a step or phase ends (CR 500.5), when a player whose mana would be lost has more than one
    /// effect that would turn it into mana of another type and chooses which applies (CR 616.1); then the next step begins.
    /// Without such a choice the pools empty between steps, with no frame.
    EmptyMana,
    /// A player has priority (CR 117).
    Priority,
    /// State-based actions until none apply, then triggered abilities onto the stack (CR 117.5).
    Settle,
    /// Taking an action a player chose with priority: playing a land, casting a spell (CR 601.2), activating an
    /// ability (CR 602.2). The action is the frame's first answer.
    Act { player: PlayerId },
    /// Resolving the stack item with this serial (CR 608): the top of the stack as it began. What it casts or copies as it
    /// resolves goes on the stack above it (CR 608.2g, 707.10), and it is still the one resolving.
    Resolve { serial: u32 },
}

/// A question for one player.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Request {
    /// Never reused within a game.
    pub id: u32,
    pub player: PlayerId,
    pub kind: RequestKind,
    /// Asked while a spell or ability is still being announced, so the player may give it up (CR 734.1).
    pub may_cancel: bool,
    /// The words of the text asking it (CR 612), for a question its card words (`RequestKind::worded_by`): what that text
    /// reads now, as the engine read it where it asked - a resolving ability's text as it was put on the stack (CR 113.7a).
    /// The question's caption is read through them where it is shown, so it names what the changed text does: "create a
    /// 1/1 green Goblin Warrior token?" once Artificial Evolution made Lys Alana Huntmaster's Elf a Goblin; and a selection
    /// rule judges the cards in them wherever it is judged, the offer and the answer (`cantrip_rules::validate`): a Forest
    /// card still, for Wood Elves' trigger once Magical Hack made the Elves' Forest an Island after it went on the stack
    /// (CR 113.7a). The core fills it in
    /// as it asks; `None` for printed words, whatever the source's text says now, and every other question, so a question
    /// costs a pointer for it and allocates nothing unless a text change is in effect (`Request::words` reads it).
    pub words: Option<Box<Words>>,
}

impl Request {
    /// The words of the text asking it (the field `words`): printed where none were captured.
    pub fn words(&self) -> Words {
        self.words.as_deref().copied().unwrap_or(Words::NONE)
    }
}

/// The kinds of action an option can be, as the C# engine numbers them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActionKind {
    PlayLand,
    CastSpell,
    ActivateAbility,
    CancelCasting,
    /// Pay an "unless" cost now that the pool covers it.
    PayCost,
    DeclineCost,
    /// Put a unit of pool mana of this kind towards the cost.
    AssignMana,
    ConfirmCasting,
    /// While announcing (CR 601.2b): one more for X, or one more time kicked.
    IncreaseX,
    DecreaseX,
    /// While paying (CR 601.2h): tap this permanent to pay for convoke (CR 702.51a) or improvise (CR 702.126a); the
    /// option's `index` is which of `PAY_*` it pays for.
    TapToPay,
    /// While paying (CR 601.2h): exile this card from the graveyard to pay for delve (CR 702.66a).
    ExileToPay,
    /// Pay {3} and put the companion its player revealed before the game into their hand from outside the game (CR
    /// 702.139a, 116.2g): a special action, at sorcery timing, once a game. `source` is the card outside the game.
    TakeCompanion,
}

/// The `index` of an `ActivateAbility` option that is an action an effect lets the player take at a later time (CR 116.2c,
/// `EffectKind::PlayerSpecialAction`) and not an ability of any object: the nth such effect of theirs, added to this, below
/// `PLAYER_SPECIAL_ACTION_END`. Its `source` is the card whose effect it is, wherever it is now.
pub const PLAYER_SPECIAL_ACTION: u8 = 64;
const _: () = assert!(crate::object::MAX_ABILITIES <= PLAYER_SPECIAL_ACTION as usize, "an object's own abilities are numbered below it");
/// The end (exclusive) of the `ActivateAbility` indexes `PLAYER_SPECIAL_ACTION` numbers; no option is numbered from it up.
pub const PLAYER_SPECIAL_ACTION_END: u8 = 200;

/// The steps of paying for a spell with assist (CR 702.132a) a `PayCosts` question can be: the player the caster chose
/// activates mana abilities (`ConfirmCasting` when done), then the caster does, then the chosen player announces how much of
/// the generic mana they pay (`most` at most) and pays it from their pool alone; then the caster pays the rest from theirs,
/// no mana ability offered (CR 601.2g: they had their chance).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum AssistStep {
    #[default]
    None,
    HelperActivates,
    CasterActivates,
    HelperAnnounces,
    HelperPays,
    CasterPays,
}

impl AssistStep {
    /// A window for activating mana abilities, which `ConfirmCasting` closes, nothing being paid in it.
    pub fn activating(self) -> bool {
        matches!(self, AssistStep::HelperActivates | AssistStep::CasterActivates)
    }
}

/// Which way of paying with something other than mana a `TapToPay` or `ExileToPay` option is (its `index`).
pub const PAY_DELVE: u8 = 0;
pub const PAY_IMPROVISE: u8 = 1;
pub const PAY_CONVOKE: u8 = 2;
/// Waterbend (CR 701.67a): an untapped artifact or creature tapped pays {1}.
pub const PAY_WATERBEND: u8 = 3;
/// The `most` of a cost a player "may pay any number of times" as an effect resolves (`RequestKind::UnlessPays::times`,
/// `Game::may_pay_times`): no number but what the cost's shape holds (`ManaCost::times`).
pub const ANY_NUMBER_OF_TIMES: u32 = u32::MAX;

/// One thing a player could do: an option of a priority, payment or "unless" question, as a prototype the answer
/// fills in (targets, a color).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ActionOption {
    pub kind: ActionKind,
    pub source: Option<ObjectId>,
    /// Which of the source's own options it is: for a cast or a land play, its way number (the face it casts and the cost
    /// of the card's own it is cast for: 0 its mana cost, n its nth printed alternative way, `WAY_ADVENTURE` and the rest);
    /// for an activation, which ability of the source's computed ability list. Never a position in a list another object
    /// makes: what another object adds is `granted_by` and `paid_by`.
    pub index: u8,
    /// What made the action possible, where the rules every player has do not (CR 601.3, 305.1): the permission a cast or a
    /// land play is made by, from a zone other than the hand (Lurrus of the Dream-Den, Mystic Forge, Snapcaster Mage's
    /// grant, Yawgmoth's Will, retrace). Each permission that would allow a cast is an option of its own, so the player
    /// chooses which one is used (CR 601.2b), and the cast is made by that one, on its terms, and recorded with it.
    pub granted_by: Option<Grant>,
    /// The alternative cost another object gives that the cast pays rather than its mana cost (CR 118.9, 601.2b): Jodah,
    /// Archmage Eternal's, Omniscience's, Primal Prayers'. None for a cost of the card's own (its mana cost, evoke) or one
    /// the permission names.
    pub paid_by: Option<Grant>,
    /// Targets the action is announced with, and who may be chosen for them (CR 601.2c): the candidates of every
    /// target slot together.
    pub targets_required: u32,
    pub targets_optional: bool,
    pub target_candidates: Vec<Target>,
    /// A mana ability's colors to choose from, when it adds one mana of any one color (CR 106.5).
    pub color_choices: ColorSet,
    /// A mana ability whose sacrificed permanent sets the mana (CR 106.7) may sacrifice one that could produce none:
    /// then it is activated naming no type, and adds no mana.
    pub names_nothing: bool,
    /// For `AssignMana`: the kind of mana.
    pub mana: Option<Mana>,
    /// For `AssignMana`: the restriction on the mana (CR 106.6), if it has one. For a mana ability: the restriction on
    /// the mana it adds.
    pub restriction: Option<ManaRestriction>,
    /// For AssignMana, the captured source quality; for a mana ability, its current source quality as advice.
    /// `pay_snow` chooses whether an assigned unit pays a {S} symbol.
    pub snow: bool,
    pub pay_snow: bool,
    /// For `AssignMana`: the "when that mana is spent" delayed ability the mana carries (`ManaFrom::rider`, CR 603.7a), 0
    /// for none. Mana of each rider is told apart from all other mana (`ManaPart`): two riders are two abilities, whose
    /// words may differ (CR 603.7, 612), so which of them pays is the payer's choice (CR 601.2h).
    pub rider: u32,
    /// For `AssignMana`: what the mana's source was as it produced it, of the kinds some rule asks about (`ManaPart::kinds`,
    /// CR 106.3). Mana one source made as a Cave and as no Cave is two options; that of several Caves is one, which names no
    /// source, unless some rule asks whose mana it is.
    pub kinds: SourceKinds,
    /// For a mana ability offered while a cost is paid: the mana it adds is restricted so that none of it may pay this
    /// cost (CR 106.6). Activating it is still a choice the player has (CR 601.2g, 605.3a); it only fills the pool.
    pub pays_nothing: bool,
    /// For `AssignMana`: the type of mana the unit of `mana` is spent as though it were, where a static ability lets the
    /// payer (CR 609.4b: Sunglasses of Urza's white as though red). The unit spent is still `mana`. None for every other.
    pub spend_as: Option<Mana>,
    /// Whether a play offered with priority looks payable on the board as it stands (`Looks`): advice for a client to light up
    /// what looks castable and for a bot to prune with. It gates nothing: what may be begun is offered whatever its cost, and a
    /// payment that can't be finished is cancelled and taken back (CR 734.1). `Payable` on every option it says nothing of.
    pub looks: Looks,
}

/// How payable a play looks on the board as it stands (`ActionOption::looks`): the cost added up against the mana the
/// player's mana abilities state they make and the pool, and its other parts as they stand - no search of the orders mana
/// abilities could be activated in, and no board after one. A guess, never a judgment: the payment decides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Looks {
    #[default]
    Payable,
    /// Its cost looks more than what there is to pay with.
    Unpayable,
    /// It can't be told without paying: a mana ability that states no yield, or a search that gave up.
    Unsure,
}

impl Looks {
    /// Whether it looks worth trying: payable, or unsure.
    pub fn worth_trying(self) -> bool {
        self != Looks::Unpayable
    }
}

impl ActionOption {
    pub fn simple(kind: ActionKind) -> ActionOption {
        ActionOption {
            kind,
            source: None,
            index: 0,
            granted_by: None,
            paid_by: None,
            targets_required: 0,
            targets_optional: false,
            target_candidates: Vec::new(),
            color_choices: ColorSet::NONE,
            names_nothing: false,
            mana: None,
            restriction: None,
            snow: false,
            pay_snow: false,
            rider: 0,
            kinds: SourceKinds::NONE,
            pays_nothing: false,
            spend_as: None,
            looks: Looks::Payable,
        }
    }

    pub fn on(kind: ActionKind, source: ObjectId, index: u8) -> ActionOption {
        ActionOption { source: Some(source), index, ..ActionOption::simple(kind) }
    }
}

/// A taken action: an option, filled in.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Action {
    pub kind: ActionKind,
    pub source: Option<ObjectId>,
    pub index: u8,
    pub granted_by: Option<Grant>,
    pub paid_by: Option<Grant>,
    pub targets: Vec<Target>,
    pub color: Option<Color>,
    pub mana: Option<Mana>,
    pub restriction: Option<ManaRestriction>,
    /// For AssignMana, the captured source quality; for a mana ability, its current source quality as advice.
    /// `pay_snow` chooses whether an assigned unit pays a {S} symbol.
    pub snow: bool,
    pub pay_snow: bool,
    /// For AssignMana, the delayed ability the mana carries (`ActionOption::rider`).
    pub rider: u32,
    /// For AssignMana, what the source it names was as it produced the mana (`ActionOption::kinds`).
    pub kinds: SourceKinds,
    /// For AssignMana, the type the unit is spent as though it were (`ActionOption::spend_as`).
    pub spend_as: Option<Mana>,
    /// For an action taken with priority: whether the seat taking it has no auto-mana from now on (`Player::manual_mana`,
    /// #3838), where it says; `None` leaves it as it is, as every bot's and the search's action does.
    pub manual_mana: Option<bool>,
}

impl Action {
    pub fn of(option: &ActionOption) -> Action {
        Action {
            kind: option.kind,
            source: option.source,
            index: option.index,
            granted_by: option.granted_by,
            paid_by: option.paid_by,
            targets: Vec::new(),
            color: None,
            mana: option.mana,
            restriction: option.restriction,
            snow: option.snow,
            pay_snow: option.pay_snow,
            rider: option.rider,
            kinds: option.kinds,
            spend_as: option.spend_as,
            manual_mana: None,
        }
    }
}

/// What a chosen card name must be the name of (CR 201.4a: "a name chosen with certain characteristics must be the name
/// of a card that has them"), as the card words it: every printed restriction is card types the named card has, card types
/// it has none of, and "other than a basic land card name". "A card name" (`ANY`), "a nonland card name" (`NONLAND`: Cabal
/// Therapy, Tamiyo, Collector of Tales), "a land card name" (`LAND`: Petrified Hamlet), "a creature card name" (Infinite
/// Obliteration), "an artifact card name" (Dispossess), "a noncreature, nonland card name" (Council of the Absolute), "a
/// card name other than a basic land card name" (`OTHER_THAN_BASIC_LAND`: Necromentia, Booby Trap, Desperate Research, Null
/// Chamber), and "a nonbasic land card name" (Alpine Moon), which is a land card name other than a basic land card name.
/// The name's own card is what is judged, a back face by the back face's characteristics alone (CR 201.4d).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct NameKind {
    /// The card types the named card has, every one of them ("a land card name").
    pub types: TypeSet,
    /// The card types it has none of ("a noncreature, nonland card name").
    pub non_types: TypeSet,
    /// "Other than a basic land card name": it is not a basic land, a land with the supertype basic (CR 205.4c).
    pub other_than_basic_land: bool,
}

impl NameKind {
    /// "A card name": any card's.
    pub const ANY: NameKind = NameKind { types: TypeSet::NONE, non_types: TypeSet::NONE, other_than_basic_land: false };
    /// "A nonland card name".
    pub const NONLAND: NameKind = NameKind { non_types: TypeSet::of(&[CardType::Land]), ..NameKind::ANY };
    /// "A land card name".
    pub const LAND: NameKind = NameKind { types: TypeSet::of(&[CardType::Land]), ..NameKind::ANY };
    /// "A card name other than a basic land card name".
    pub const OTHER_THAN_BASIC_LAND: NameKind = NameKind { other_than_basic_land: true, ..NameKind::ANY };

    /// Whether the name of a card with these card types and supertypes may be chosen.
    pub fn allows(self, types: TypeSet, supertypes: Supertypes) -> bool {
        types.0 & self.types.0 == self.types.0
            && types.0 & self.non_types.0 == 0
            && !(self.other_than_basic_land && supertypes.basic && types.has(CardType::Land))
    }

    /// What the card asks for, in its words: "a card name", "a nonland card name", "an artifact card name", "a
    /// noncreature, nonland card name", "a card name other than a basic land card name", "a nonbasic land card name".
    pub fn words(self) -> String {
        let mut words: Vec<String> = self.non_types.iter().map(|t| format!("non{}", t.name().to_lowercase())).collect();
        let nonbasic_land = self.other_than_basic_land && self.types.has(CardType::Land);
        let types: Vec<String> = self.types.iter().map(|t| t.name().to_lowercase()).collect();
        if !types.is_empty() {
            let types = types.join(" ");
            words.push(if nonbasic_land { format!("nonbasic {types}") } else { types });
        }
        let mut phrase = words.join(", ");
        phrase.push_str(if phrase.is_empty() { "card name" } else { " card name" });
        if self.other_than_basic_land && !nonbasic_land {
            phrase.push_str(" other than a basic land card name");
        }
        let article = if phrase.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
        format!("{article} {phrase}")
    }
}

/// Who makes a choice asked of a player who has left the game (CR 800.4f-h): `RequestKind::stand_in`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StandIn {
    /// A cost, or whether to pay one: it is not paid (CR 800.4f).
    Unpaid,
    /// One of the player's own game actions (priority, attacks, blocks, the discard to hand size, a mulligan, the order of
    /// their triggers, combat damage): it ends with them, and no one makes it (CR 800.4a, 800.4d, 800.4j). The procedure
    /// asking it reads the player as gone (`Cx::ask_rule`).
    NotAsked,
    /// This player makes the choice: the one another object's controller is left to choose among, or the next player in turn
    /// order for a choice a rule asks (CR 800.4g-h).
    By(PlayerId),
    /// `chooser` chooses which of these players makes it: the controller of the object the choice is for (CR 800.4g), or the
    /// next player in turn order after them once they have left too (CR 800.4h).
    Chosen { chooser: PlayerId, source: ObjectId, candidates: Vec<PlayerId> },
}

/// What the total cost of a spell or an activated ability comes to at each X announced for it, where X is paid in mana
/// (CR 601.2b, 107.3a): the cost before X and what X adds, as the cast or the activation takes it once X is announced
/// (`cantrip_rules::x_total`), and what it then announces and applies before the total is locked in (CR 601.2c, 601.2f):
/// the targets, the cost changes, and a reduction announced before X. Carried by the announcement for the advice of how much
/// X could be paid (`cantrip_rules::most_affordable_x`), which works the total out by the same steps.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct XCost {
    /// The total before X is announced, with what may pay X (`ManaCost::x_mana`).
    pub base: ManaCost,
    /// The generic mana each X adds: the cost's {X} symbols, or a kicker's ({X} kicker).
    pub per: u32,
    /// The rest of a kicker with {X} (CR 702.33a), added once when X is not 0; `None` for an X of the cost itself.
    pub kicker: Option<ManaCost>,
    /// What a cost paid instead was reduced by that its own generic mana could not take, which comes off X's (CR 118.7a).
    pub less: u32,
    /// The generic mana a reduction announced before X takes off once the total is determined (CR 601.2f, 118.7a): the
    /// cards exiled from the hand for "{2} less for each".
    pub reduced: u32,
    /// The creature harmonize taps, chosen before X (CR 702.180b, 601.2b): its power comes off the total once it is
    /// determined (CR 702.180a), and it is tapped for the cost, so it makes no mana for it (CR 601.2h).
    pub reducer: Option<ObjectId>,
    /// What the X is announced for, as the cost changes know it.
    pub costed: XCosted,
    /// The modes chosen before X (CR 601.2b, 700.2), as `StackItem::modes` holds them; `None` where the modes are chosen
    /// after it, and 0 for no modes.
    pub modes: Option<u32>,
    /// The targets announced with the action (CR 601.2c).
    pub targets: Vec<Target>,
    /// Whether targets are chosen once X is announced (CR 601.2c): the ones the action did not announce.
    pub targets_later: bool,
    /// The share of `base` that is the spell's mana cost (CR 601.2f), kept apart for a rule its caster has that reaches only
    /// it (`EffectKind::ManaCostRuleForOneSpell`, CR 609.4b); `ManaCost::ZERO` where there is none, or the spell is cast for an
    /// alternative cost (CR 118.9), and for an ability.
    pub mana_cost: ManaCost,
    /// What mana the permission a spell is cast by lets pay for it (CR 609.4b: Robber of the Rich's "as though it were mana of
    /// any color"), as its payment will have it; `AnyMana::No` for a cast no permission says so of, and for an ability or a
    /// special action. What a static ability lets be spent is asked of the game (`SpendAnyManaRule`).
    pub any: AnyMana,
    /// How many cards the cost's other parts exile from the graveyard (an escape cost's): delve can't exile those too (CR
    /// 702.66a, 601.2h). 0 for an ability and a special action, which delve pays nothing of.
    pub exiled: u32,
    /// The generic mana of a waterbend cost a spell is cast for instead of its mana cost (CR 701.67a-b, 118.9: Hama's), which
    /// artifacts and creatures may be tapped for; 0 for any other cast, and for an ability or a special action.
    pub bent: u32,
    /// Whether a part of a spell's cost chosen before X - that of the way it is cast by, what the permission adds, an
    /// additional cost - may take a permanent off the battlefield (CR 601.2b, 601.2h), and with it what stops life being
    /// paid; false for an ability and a special action, whose own costs say so.
    pub takes: bool,
}

/// What an X paid in mana is announced for (`XCost`), the request's source being the spell or the source of the ability.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum XCosted {
    /// A spell being cast.
    Spell,
    /// An activated ability of the source, a mana ability among them, as linked abilities know it (CR 607.5).
    /// Which of the source's abilities it is (CR 113.2c) is what a rule about the mana that may pay for it reads (CR 609.4b).
    Ability(AbilityInstance, Option<Linked>),
    /// A special action taken for the source (CR 116.2: a morph cost with {X} paid to turn it face up).
    SpecialAction(AbilityRef),
}
/// One currently payable operation of a total cost (CR 601.2h). The label describes the actual cost to the player;
/// objects are the real objects involved, never stand-ins for non-object costs.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CostPaymentChoice {
    pub label: String,
    pub objects: Vec<ObjectId>,
    pub kind: CostPaymentKind,
}

/// The kind of operation, independently of its position in an unbounded list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CostPaymentKind { Life, Tap, Sacrifice, Return, Exile, Mana, Energy, Counters, Discard, Behold, Exert, Unattach, Library, CommitHelpers, Choose, Reveal }

/// One still-pending event whose replacement choices a player may order with their other choices (CR 101.4c).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReplacementOccurrence {
    Life { player: PlayerId, amount: i32, occurrence: usize },
    Object { object: ObjectId, reason: ZoneReason, component: bool, occurrence: usize },
}

/// The target occurrence a "you may choose new targets" question is about (CR 115.7d, 707.10c): the `index`th target of the
/// spell or ability and the `current` target it has, which an empty answer keeps even if it is illegal. It is display
/// context, not a candidate or a newly chosen target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Retargeting {
    pub index: u32,
    pub current: Target,
    /// The kind of thing copied, when the targets are a copy's chosen as it is made (CR 707.10c): a copy of a spell
    /// (Twincast, storm) or of an activated or triggered ability (Rings of Brighthearth, Strionic Resonator), on no stack yet
    /// and not the spell or ability it copies, which the question's `source` names. None for a spell or ability on the stack.
    pub copy: Option<StackKind>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RequestKind {
    /// Choose which currently payable operation of a cost to pay next (CR 601.2h).
    ChooseCostPayment { source: ObjectId, choices: Vec<CostPaymentChoice> },
    /// Act or pass (CR 117). Passing is always legal.
    Priority { options: Vec<ActionOption> },
    /// Pay what is still owed on a spell or ability (CR 601.2g-h): activate a mana ability, put pool mana towards it,
    /// confirm once paid, or give up.
    PayCosts {
        source: ObjectId,
        total: ManaCost,
        remaining: ManaCost,
        options: Vec<ActionOption>,
        /// The CR 601.2g mana ability window; confirming closes the window without spending mana.
        mana_abilities: bool,
        /// Announcing X or how many times it is kicked (CR 601.2b), with the value so far, rather than paying.
        announcing: bool,
        x: u32,
        /// While announcing: the largest value that may be announced (`Answer::Announce`). Zero while paying.
        most: u32,
        /// While announcing: the smallest value that may be announced, 1 for an X that can't be 0 (CR 107.3a, 601.2b), else
        /// 0. Zero while paying.
        least: u32,
        /// The X being announced is a "−X" loyalty cost's (CR 606.4, 107.3): it removes that many loyalty counters from
        /// `source`, up to the loyalty it has, and costs no mana.
        loyalty: bool,
        /// The creatures whose cost to attack this pays (CR 508.1h-j), when it is one: `source` is then the permanent
        /// whose static ability makes attacking cost something (the first, when several do). Empty for anything else.
        attackers: Vec<ObjectId>,
        /// The creatures whose cost to block this pays (CR 509.1d-f), when it is one: `source` is then the permanent whose
        /// static ability makes blocking cost something (the first, when several do). None for anything else: boxed, as
        /// `x_cost` is, so the question stays its size for every payment that is not one.
        #[allow(clippy::box_collection)]
        blockers: Option<Box<Vec<ObjectId>>>,
        /// The life the total cost asks besides its mana (CR 119.4, 601.2h: "an additional 3 life", "pay X life"), paid with it
        /// once the mana is. Zero while X is announced, and for anything but a spell.
        life: u32,
        /// While announcing an X that is not paid in mana: what X governs, as the cost words it ("the least power of the
        /// While announcing an X that is not paid in mana: what X governs, in words ("the least power of the creature you
        /// sacrifice", casualty X, CR 702.153a), for the player to read where "mana for X" would be false.
        /// Empty for an X that is mana's, life's or a count of loyalty counters, and while paying.
        governs: &'static str,
        /// Where this question stands in paying for a spell with assist (CR 702.132a), `AssistStep::None` for any other.
        assist: AssistStep,
        /// While announcing an X paid in mana: what the total comes to at each X (`XCost`), for the advice of how much X
        /// the mana at hand could pay. `None` for any other question.
        x_cost: Option<Box<XCost>>,
    },
    /// A cost paid as a spell or ability resolves (CR 118.12, 608.2d): "[a player] may pay [cost]. If they do, ...", and
    /// "... unless [a player] pays [cost]" (CR 118.12a). One payment of the whole cost, `total` mana and `life` life:
    /// activate mana abilities while there is mana to pay (CR 605.3a), pay once the pool covers the mana and the life
    /// total covers the life (CR 118.3, 119.4), or decline. `question` is the card's words for what paying does, with
    /// `{cost}` and `{subject}` where the cost and the subject's name go, as they stand at this ask; its verb is what the bots
    /// read it by. `payment` is the payment's own question, the same at every ask of one payment however its words are
    /// chosen afresh at each (a counter-unless question once the spell has become counterable while it is paid,
    /// `cantrip_api::Wording`): what tells one payment from the next of the same source and subject.
    /// `remaining` is the mana the pool does not cover yet, and `life_payable` whether the life total still covers the
    /// life (false once a mana ability has cost the life the payment needed). `x` is the X chosen so far when the cost is
    /// "{X}" and the payer chooses X as they pay it ("you may pay {X}", CR 107.3f): `total` is then the cost at that X (its
    /// {X} as that much generic mana), `IncreaseX` and
    /// `DecreaseX` among the options change it, and paying pays that X. `None` for a cost with no X, and for an X the text
    /// defines ("where X is the number of +1/+1 counters on it", CR 107.3c): the cost keeps its {X}, but there is nothing to
    /// choose, and `total` is the cost at that X.
    ///
    /// `x_most` is the most the payer may choose X as where the text bounds it ("X can't be greater than the amount of life
    /// you gained this turn", CR 107.3f): `IncreaseX` is not offered once X is there. `None` where nothing in the text bounds
    /// X - it is then raised as far as the payer could pay it - and for a question that chooses no X.
    ///
    /// `times` is `Some(most)` for a cost the payer "may pay up to [most] times" or "any number of times"
    /// (`ANY_NUMBER_OF_TIMES`), as one payment whose number is chosen as it is paid (CR 603.12a): `x` is then the number of
    /// times so far, from 1 (declining is paying it no times), `total` the cost that many times over, and `IncreaseX` and
    /// `DecreaseX` change the number within 1 to `most`.
    ///
    /// `removes` is the kind of counter `x` counts when the X is "remove any number of [kind] counters from" the source
    /// (`VariableCost::RemoveAnyNumberOfCounters`, CR 118.3) rather than mana - paying removes X of them, and `total` has no
    /// part of it. `None` for any other cost.
    ///
    /// `parts` is what the cost asks by rules of its own (`Cost::parts`), each in its words with the X so far put in ("Collect
    /// evidence 4"), and `x_of_part` is set when the X is the number of one of them (CR 107.3f) rather than mana. `total` has no
    /// part of them.
    UnlessPays {
        source: ObjectId,
        subject: ObjectId,
        total: ManaCost,
        remaining: ManaCost,
        life: u32,
        life_payable: bool,
        question: &'static Question,
        payment: &'static Question,
        options: Vec<ActionOption>,
        x: Option<u32>,
        x_most: Option<u32>,
        times: Option<u32>,
        removes: Option<CounterKind>,
        parts: Box<[String]>,
        x_of_part: bool,
    },
    /// A mana ability to activate because the resolving `source` says to (CR 117.2e, 605.3a): "target player activates a mana
    /// ability of each land they control" (Drain Power). `options` are the mana abilities of the permanents it names that the
    /// player can activate now (CR 602.2, 118.3, 602.5e), each answered as a priority's or a payment's mana ability is
    /// (`Answer::Act`), with its color and the permanents its cost takes. There is no declining: the effect is not optional.
    ActivateManaAbility { source: ObjectId, options: Vec<ActionOption> },
    /// Choose cards from among `cards`, every one of which the player sees: which sets of them are an answer is `rule`'s to
    /// say (`Selection`; the core checks every answer with it), and what may be chosen next as the player picks is asked of
    /// it too. `rule.kind` is what the asking card calls what may be chosen when it says more than "card" ("artifact or
    /// creature", "nonland"): the dock words the choice as the card does.
    ChooseCards {
        source: ObjectId,
        purpose: Purpose,
        cards: Vec<ObjectId>,
        /// Boxed, so that a question of another kind is no bigger for it.
        rule: Box<Selection>,
    },
    /// `least` to `count` targets are chosen (a range, "one or two target creatures", CR 601.2c); `optional` is `least == 0`.
    /// Targets for an ability as it goes on the stack, or any other "choose a [thing]" the C# engine asks as targets.
    /// `label` is what the slot is for as its card words it (`TargetSpec::label`, empty when it has nothing to add), and
    /// `slot_player` the opponent whose slot it is when the ability has one for each opponent. `together` is the rule of the
    /// slot's targets together (`TargetSpec::together`, a set rule: "with total mana value X or less", "with different mana
    /// values"), its number read (`TargetSpec::COUNTED` as the slot's count), none for a slot that asks
    /// nothing of them together: `cantrip_api::select::judge_targets` judges a choice by it, the core refuses one it does not
    /// call complete, and a client asks it which candidates may be added as the player picks (the host's `Check`).
    ChooseTarget {
        source: ObjectId, purpose: Purpose, candidates: Vec<Target>, optional: bool,
        least: u32, count: u32, any_number: bool, label: &'static str,
        slot_player: Option<PlayerId>, together: Option<Part>,
        /// The original target occurrence when new targets are chosen; an empty answer keeps it, even if illegal (CR 115.7d).
        replacing: Option<Retargeting>,
        /// The activated or triggered ability on the stack whose targets are being changed, by its serial (`Target::Ability`),
        /// when the question is about one (CR 115.7: "choose new targets for target spell or ability", "change the target of
        /// target spell or ability"): `source` is only its source, which two abilities on the stack may share and which may
        /// have left (CR 113.7a), so a player is told which ability it is by this. None for a spell (`source` is the spell),
        /// for a question whose `source` is what does the changing (Spellskite's "to this creature", CR 115.7b), and for any
        /// question not about something on the stack - nor for a copy whose targets are chosen as it is made (CR 707.10c),
        /// which is on no stack yet: `replacing`'s `copy` and the question's `label` say the targets are the copy's.
        ability: Option<u32>,
    },
    /// One or more of these labelled options (a pile, a mode), by index.
    /// `count` to `at_most` of them when `at_most` is more than `count` (zero `count` is "up to"). `affordable` is
    /// the eligible modes whose own cost the chooser could pay as well, advice for a default; `additional_cost`
    /// marks choices that are costs (Phyrexian mana paid with life, CR 107.4f) rather than modes; `repeat` lets one
    /// mode be chosen more than once (CR 700.2d). `pawprints`, when not empty, is how many pawprint symbols each mode lists
    /// (CR 700.2i): then `at_most` bounds the pawprints of the modes chosen together, not their number.
    ChooseModes { source: ObjectId, modes: Vec<Label>, eligible: Vec<u8>, count: u8, at_most: u8, affordable: Vec<u8>, additional_cost: bool, repeat: bool, pawprints: Vec<u8> },
    /// `purpose` says what the colors are for, which a player or a bot choosing them reads (`ColorUse`).
    ChooseColors { source: ObjectId, choices: ColorSet, count: u32, purpose: ColorUse },
    /// A card name (CR 201.3, 614.12a): any card the game knows. `looked_at` are the cards the player has just been
    /// shown, and `suggestion` the name an unscripted player takes (the costliest nonland card among them).
    /// `kind` is what the name must be the name of (CR 201.4a): any card, a nonland card or a land card. A name must be
    /// chosen (CR 201.3): `Answer::Name(None)` is refused, and with no suggestion an unscripted player takes the first name
    /// `kind` allows (`cantrip_rules::default_name`).
    ChooseName { source: ObjectId, looked_at: Vec<ObjectId>, suggestion: Option<CardId>, kind: NameKind },
    /// One subtype of `choices`, in order ("choose a creature type", CR 205.3m: the C# engine asks it as a modes
    /// question over every creature type, more than a mode index holds).
    ChooseSubtype { source: ObjectId, choices: Vec<Subtype>, purpose: WordUse },
    /// Choose a whole number in the inclusive range (CR 107.1), as "choose a number between 0 and 10". `heading` is the
    /// card's text for this choice.
    ChooseNumber { source: ObjectId, least: u32, most: u32, heading: &'static str },
    /// "You may".
    May { source: ObjectId, purpose: Purpose },
    /// A player chosen without targeting (CR 608.2d, 614.12a): True-Name Nemesis's "as this enters, choose a player",
    /// Baleful Mastery's "an opponent draws a card". Answered with `Answer::Player`. `verb` and `amount` say what the
    /// chosen player will do, as hint text; `subject` is the object the choice is for, when it is one of several the effect
    /// treats one at a time (Dack Fayden, Helping Hand's "for each of those permanents, choose a different opponent").
    ChoosePlayer { source: ObjectId, candidates: Vec<PlayerId>, verb: &'static str, amount: u32, subject: Option<ObjectId> },
    /// Harmonize's creature (CR 702.180a), up to one of `cards`: `powers` is what tapping each takes off the generic mana of the
    /// total cost, exactly, or, with `up_to`, the most it could take, the total not yet settled as the creature is chosen (CR
    /// 702.180b, 601.2b: X, a kicker and the targets come after it).
    TapToReduce { source: ObjectId, cards: Vec<ObjectId>, powers: Vec<i32>, up_to: bool },
    /// Craft's materials (CR 702.167a): exile `minimum` to `maximum` of `cards`, which are permanents the player controls
    /// and cards in their graveyard, each one of what `quality` names ("artifact", "creature"). An exact number of
    /// materials has `minimum == maximum`; "one or more" has `maximum` of every card offered.
    Craft { source: ObjectId, cards: Vec<ObjectId>, minimum: u32, maximum: u32, quality: &'static str },
    /// Remove `total` counters from among permanents (CR 118.3, 122.1): "remove three counters from among creatures you
    /// control" (Dawnhand Dissident; Tayam, Luminous Enigma). Each of `pools` is the counters of one kind on one permanent,
    /// with how many there are; any of them may be taken, of any kind and from any of the permanents, adding up to `total`.
    /// Answered with `Answer::Counters`.
    ///
    /// With `up_to`, an effect's "remove up to `total` counters from target creature" (Heartless Act, Hex Parasite) as it
    /// resolves (CR 608.2d, 122.1): any number of them from none to `total`, of whichever kinds the player chooses. Without
    /// it, exactly `total` (a cost, CR 118.3, or an effect that removes a fixed number).
    ///
    /// `onto` says what the chosen counters are for, which a player or a client choosing them reads: None, they are removed;
    /// a permanent, they are moved onto it (CR 122.5: Resourceful Defense's "move any number of counters from target permanent
    /// you control onto a second target permanent you control"). The choice is the same either way.
    RemoveCounters { source: ObjectId, pools: Vec<CounterPool>, total: u32, up_to: bool, onto: Option<ObjectId> },
    /// The targets of a slot that divides a total among them, and each one's share (CR 601.2d): "distribute two +1/+1
    /// counters among up to two target creatures". At most `max_targets` of `candidates` (any number when 0), each with a
    /// share of at least 1, adding up to `total`; none at all when the slot is `optional`.
    ///
    /// `trigger` is the triggered ability that divides, with the words its text has as it is put on the stack (CR 603.3,
    /// 113.7a), for a request that asks before the ability is on the stack (CR 603.3d): what a client reads to say what is
    /// divided. None for a spell or an activated ability, which is on the stack as it is announced (CR 601.2a, 602.2a).
    ChooseDividedTargets { source: ObjectId, candidates: Vec<Target>, total: u32, max_targets: u32, optional: bool, trigger: Option<(AbilityRef, Words)> },
    /// Declare attackers (CR 508.1): any of `eligible`, each at one of `players`; `requirements` are the requirements on
    /// the declaration (CR 508.1d), counted and judged by `AttackRules::judge`.
    /// Who attacks what (CR 508.1): each attacker names a player, a planeswalker a defending player controls, or a battle a defending player protects (`battles`,
    /// CR 310.9b, 508.1b).
    /// `costs` is what each attack that costs something to declare costs (CR 508.1d, 508.1h: "creatures can't attack you
    /// unless their controller pays {2} for each ..."), one entry for each attacker and what it would attack, empty when
    /// nothing costs anything; the declaration's total is what its attacks' entries add up to, paid once it is declared.
    DeclareAttackers {
        eligible: Vec<ObjectId>,
        players: Vec<PlayerId>,
        planeswalkers: Vec<ObjectId>,
        battles: Vec<ObjectId>,
        requirements: AttackRules,
        costs: Vec<AttackCost>,
        /// Advice while `costs` has any: the most unrestricted mana the attacking player could pay now (their pool and what
        /// their mana abilities add, `u32::MAX` when that is not known), counting creatures that may yet be tapped by
        /// attacking. Restricted mana is left out: `can_pay_total` counts what of it may pay a declaration's total.
        can_pay: u32,
        /// Advice while `costs` has any: the most mana the attacking player could pay a declaration's total cost to attack
        /// with, restricted mana that may be spent on it counted (CR 106.6, 508.1h-j), by whether that total contains {X}.
        can_pay_total: AttackMana,
    },
    /// How creatures divide their combat damage (CR 510.1c-d): one division per creature with a choice.
    AssignCombatDamage { divisions: Vec<DamageDivision> },
    /// Declare blockers (CR 509.1): `allowed` lists every (blocker, attacker) pair the rules allow, and `requirements` the
    /// blocks effects require if able (CR 509.1c).
    DeclareBlockers { eligible: Vec<ObjectId>, attackers: Vec<ObjectId>, allowed: Vec<(ObjectId, ObjectId)>, requirements: BlockRequirements },
    /// Discard down to maximum hand size (CR 514.1).
    DiscardToHandSize { count: u32, hand: Vec<ObjectId> },
    /// Keep the opening hand or take a mulligan (CR 103.5).
    Mulligan { mulligans: u8 },
    /// Who takes the first turn (CR 103.1).
    ChooseStartingPlayer { candidates: Vec<PlayerId> },
    /// The order a player's triggered abilities go on the stack (CR 603.3b): a permutation, first on the stack first.
    OrderTriggers { sources: Vec<ObjectId>, abilities: Vec<AbilityRef> },
    /// Cards looked at, each to be put in one of the destinations (Ponder, surveil, "put one into your hand and the
    /// rest into your graveyard"). `cards` are top of the library first.
    DistributeCards { source: ObjectId, cards: Vec<ObjectId>, destinations: Vec<Destination>, may_shuffle: bool },
    /// Search a library (CR 701.23): `library` is the whole library, which the searcher sees, and `rule` which sets of its
    /// cards the search may find (`Selection`: how many, of what quality, CR 701.23b). `destination` is where the searcher
    /// is told the cards found are going; whose library it is, is the owner of the cards in `library`. `zones` are the kinds
    /// of that player's zones searched, for the searcher to be told (CR 701.23a): the library alone for most searches; with
    /// it the zones the same instruction searches (a graveyard and hand, the cards owned outside the game), whose cards
    /// `library` lists first; and those zones alone when the library search can't be made (`Game::may_search`). A zone
    /// searched is named even when it holds no card.
    SearchLibrary { source: ObjectId, library: Vec<ObjectId>, rule: Box<Selection>, destination: SearchDestination, zones: ZoneKinds },
    /// Which of several replacement effects applies to an event first (CR 616.1), asked of the affected player:
    /// `sources` are the objects whose effects apply and `hints` say what each does, in the order they are offered.
    /// `subject` is the object the event is about, if it is about one; `life`, for an event that changes the affected
    /// player's life total (CR 119.3), how much: a gain above zero, a loss below; `damage`, for damage about to be dealt,
    /// what it is as the effects applied so far have left it (whom it would now be dealt to, CR 614.6); `turn`, whether the
    /// event is the beginning of the asked player's turn, which effects would skip (CR 614.10); `counters`, for counters
    /// about to be put on `subject` (CR 122.6), how many of each kind as the effects so far have left them; `draw`, whether
    /// the event is a card the asked player would draw (CR 121.6); mana, whether the event is the asked player losing their
    /// unspent mana (CR 106.4, 500.5). `hint_words`, in the order of `hints`, the card and the words of the text each hint is
    /// written in, where a text-changing effect changed them (CR 612.1): its source's words as the effect reads them, a
    /// resolved effect's as it was made; None for a hint in a rule's own words. Empty where every hint reads as printed -
    /// every game no text-changing effect has touched (`GameState::text_changed`) - so no question pays for them.
    /// Which simultaneous event's replacement choice to make next; `CostPayment` is the full-width occurrence index.
    OrderReplacementOccurrences { occurrences: Vec<ReplacementOccurrence> },
    ChooseReplacement {
        subject: Option<ObjectId>,
        life: Option<i32>,
        sources: Vec<ObjectId>,
        hints: Vec<std::borrow::Cow<'static, str>>,
        hint_words: Vec<Option<(CardId, Words)>>,
        damage: Option<DamageAbout>,
        turn: bool,
        counters: Vec<(CounterKind, i32)>,
        draw: bool,
        mana: bool,
    },
}

impl RequestKind {
    /// A choice of `count` of `eligible` (or up to `count` with `up_to`) from among `cards`, called `kind`: the shape the
    /// core's costs and turn-based choices ask, as a `ChooseCards` with that rule (`Selection::listed`).
    pub fn choose_cards(source: ObjectId, purpose: Purpose, cards: Vec<ObjectId>, eligible: Vec<ObjectId>, count: u32, up_to: bool, kind: &'static str) -> RequestKind {
        let count = if up_to { Count::UpTo(count) } else { Count::Exactly(count) };
        let rule = Selection::listed(count, &cards, eligible).called(kind).or_fewer();
        RequestKind::ChooseCards { source, purpose, cards, rule: Box::new(rule) }
    }

    /// The object whose rules text words this question, where a text-changing effect on it changes what the question says
    /// (CR 612.1): a "you may" or a payment its card words (`Question`); a choice of cards or a search whose cards the card
    /// calls something or judges by a rule of its own (`Selection::kind`, its parts, behold's quality, CR 701.4a), which
    /// judges them in those words wherever it is judged (`cantrip_rules::validate`); a choice of targets its card labels
    /// (`TargetSpec::label`, the words of its rule of the targets together); craft's materials (`quality`, CR 702.167a); a
    /// choice of a modal spell's or ability's modes (CR 700.2, 601.2b, 602.2b, 603.3c) or of the ways of paying a cost its text
    /// names (CR 601.2b, 118.9: `Label::in_asking_words`) - each asked with its source. None for any other: a question in a rule's own words (`Question::by_rule`,
    /// `Selection::by_rule`, a change of targets' own caption, CR 115.7), and one with no caption its card words. The core
    /// captures that text's words as it asks (`Request::words`).
    pub fn worded_by(&self) -> Option<ObjectId> {
        match self {
            RequestKind::May { source, purpose: Purpose::Ask(q) | Purpose::AskDamage(q, _) | Purpose::AskMove(q, _) }
            | RequestKind::UnlessPays { source, question: q, .. }
                if !q.by_rule =>
            {
                Some(*source)
            }
            // Behold's quality is the cost's, shown where the rule names none (CR 701.4a: "behold a Dragon").
            RequestKind::ChooseCards { source, purpose, rule, .. } if rule.worded() || (*purpose == Purpose::Behold && !rule.by_rule) => Some(*source),
            RequestKind::SearchLibrary { source, rule, .. } if rule.worded() => Some(*source),
            RequestKind::ChooseTarget { source, label, together, replacing: None, .. }
                if !label.is_empty() || together.as_ref().is_some_and(|p| !p.words.is_empty()) =>
            {
                Some(*source)
            }
            RequestKind::Craft { source, quality, .. } if !quality.is_empty() => Some(*source),
            RequestKind::ChooseModes { source, modes, .. } if modes.iter().any(Label::in_asking_words) => Some(*source),
            _ => None,
        }
    }

    /// The object a question is for: the spell, ability or permanent whose text asks it. None for a choice the rules
    /// themselves ask: attacks, blocks, combat damage, the discard to hand size, mulligans, who goes first, the order of
    /// triggers, which replacement effect applies first.
    pub fn source(&self) -> Option<ObjectId> {
        use RequestKind as K;
        match self {
            K::ChooseCostPayment { source, .. }
            | K::PayCosts { source, .. }
            | K::UnlessPays { source, .. }
            | K::ActivateManaAbility { source, .. }
            | K::ChooseCards { source, .. }
            | K::ChooseTarget { source, .. }
            | K::ChooseModes { source, .. }
            | K::ChooseColors { source, .. }
            | K::ChooseName { source, .. }
            | K::ChooseSubtype { source, .. }
            | K::ChooseNumber { source, .. }
            | K::May { source, .. }
            | K::ChoosePlayer { source, .. }
            | K::TapToReduce { source, .. }
            | K::Craft { source, .. }
            | K::RemoveCounters { source, .. }
            | K::ChooseDividedTargets { source, .. }
            | K::DistributeCards { source, .. }
            | K::SearchLibrary { source, .. } => Some(*source),
            K::Priority { .. }
            | K::DeclareAttackers { .. }
            | K::AssignCombatDamage { .. }
            | K::DeclareBlockers { .. }
            | K::DiscardToHandSize { .. }
            | K::Mulligan { .. }
            | K::ChooseStartingPlayer { .. }
            | K::OrderTriggers { .. }
            | K::ChooseReplacement { .. }
            | K::OrderReplacementOccurrences { .. } => None,
        }
    }

    /// Whether the question is the paying of a cost, or whether to pay one (CR 118, 800.4f): the costs of a spell or ability
    /// being paid, a cost paid as one resolves ("unless [a player] pays", "[a player] may pay"), what a part of a cost takes
    /// (`Selection::pays`), and a cost's tapping for less and crafting.
    pub fn is_cost(&self) -> bool {
        matches!(
            self,
            RequestKind::ChooseCostPayment { .. }
                | RequestKind::PayCosts { .. }
                | RequestKind::UnlessPays { .. }
                | RequestKind::TapToReduce { .. }
                | RequestKind::Craft { .. }
        ) || matches!(self, RequestKind::ChooseCards { rule, .. } if rule.pays.is_some())
    }

    /// Every object the request names, which its player must be able to see while it is outstanding: a library being
    /// searched, the cards looked at, an opponent's hand taken from (the host shows them; the rules record `Shown`).
    pub fn objects(&self, f: &mut impl FnMut(ObjectId)) {
        let mut add = |ids: &[ObjectId]| ids.iter().for_each(|&id| f(id));
        fn options(add: &mut dyn FnMut(&[ObjectId]), options: &[ActionOption]) {
            for o in options {
                if let Some(s) = o.source {
                    add(&[s]);
                }
                add(&o.target_candidates.iter().filter_map(|t| t.object()).collect::<Vec<_>>());
            }
        }
        match self {
            RequestKind::ChooseCostPayment { source, choices } => {
                add(&[*source]);
                for choice in choices { add(&choice.objects); }
            }
            RequestKind::Priority { options: o } => options(&mut add, o),
            RequestKind::UnlessPays { options: o, source, subject, .. } => {
                options(&mut add, o);
                add(&[*source, *subject]);
            }
            RequestKind::ActivateManaAbility { source, options: o } => {
                add(&[*source]);
                options(&mut add, o);
            }
            RequestKind::PayCosts { source, options: o, attackers, blockers, .. } => {
                add(&[*source]);
                add(attackers);
                if let Some(blockers) = blockers {
                    add(blockers);
                }
                options(&mut add, o);
            }
            RequestKind::ChooseCards { source, cards, rule, .. } => {
                add(&[*source]);
                add(cards);
                add(rule.among.as_deref().unwrap_or(&[]));
            }
            RequestKind::ChooseTarget { source, candidates, .. } | RequestKind::ChooseDividedTargets { source, candidates, .. } => {
                add(&[*source]);
                add(&candidates.iter().filter_map(|t| t.object()).collect::<Vec<_>>());
            }
            RequestKind::ChooseModes { source, modes, .. } => {
                add(&[*source]);
                for mode in modes {
                    if let Label::Pile { cards, .. } | Label::FaceUpPile { cards } = mode {
                        add(cards);
                    }
                }
            }
            RequestKind::ChooseColors { source, .. }
            | RequestKind::ChooseSubtype { source, .. }
            | RequestKind::ChooseNumber { source, .. }
            | RequestKind::May { source, .. } => add(&[*source]),
            RequestKind::ChoosePlayer { source, subject, .. } => {
                add(&[*source]);
                add(subject.as_slice());
            }
            RequestKind::ChooseName { source, looked_at, .. } => {
                add(&[*source]);
                add(looked_at);
            }
            RequestKind::TapToReduce { source, cards, .. } | RequestKind::Craft { source, cards, .. } => {
                add(&[*source]);
                add(cards);
            }
            RequestKind::RemoveCounters { source, pools, onto, .. } => {
                add(&[*source]);
                add(&pools.iter().map(|p| p.object).collect::<Vec<_>>());
                add(onto.as_slice());
            }
            RequestKind::DeclareAttackers { eligible, battles, planeswalkers, .. } => {
                add(battles);
                add(planeswalkers);
                add(eligible);
            }
            RequestKind::AssignCombatDamage { divisions } => {
                for d in divisions {
                    add(&[d.source]);
                    add(&d.creatures);
                    if let Target::Object(id) = d.defender {
                        add(&[id]);
                    }
                }
            }
            RequestKind::DeclareBlockers { eligible, attackers, allowed, .. } => {
                add(eligible);
                add(attackers);
                add(&allowed.iter().flat_map(|(a, b)| [*a, *b]).collect::<Vec<_>>());
            }
            RequestKind::DiscardToHandSize { hand, .. } => add(hand),
            RequestKind::Mulligan { .. } | RequestKind::ChooseStartingPlayer { .. } => {}
            RequestKind::OrderTriggers { sources, .. } => add(sources),
            RequestKind::DistributeCards { source, cards, destinations, .. } => {
                add(&[*source]);
                add(cards);
                for d in destinations {
                    add(&d.eligible);
                }
            }
            RequestKind::SearchLibrary { source, library, rule, .. } => {
                add(&[*source]);
                add(library);
                add(rule.among.as_deref().unwrap_or(&[]));
            }
            // Ordering replacements does not reveal a hidden event object to another player's optional effect controller.
            RequestKind::OrderReplacementOccurrences { .. } => {}
            RequestKind::ChooseReplacement { subject, sources, damage, .. } => {
                if let Some(s) = subject {
                    add(&[*s]);
                }
                add(sources);
                if let Some(d) = damage {
                    add(&[d.source]);
                    if let Target::Object(to) = d.to {
                        add(&[to]);
                    }
                }
            }
        }
    }
}

/// Who makes a choice the rules or an object ask of `player`, who has left the game (CR 800.4f-h): no one, for a cost
/// (800.4f); for another choice an object asks, another player its controller chooses (800.4g, `another_chooser`); for who
/// goes first, or which replacement effect applies first to an event that is still to happen, the next player in turn order
/// (800.4h); and for the player's own game actions, no one (800.4a, 800.4j: `StandIn::NotAsked`).
///
/// The object a choice is for is the spell or ability resolving, where one is, on the stack or having left it as it resolves
/// (CR 608.2m): its controller is the one it has there (CR 113.8), whoever controls what the question names - its source by
/// now, or only the card it is about. Any other question's is its source.
pub fn stand_in(state: &crate::GameState, kind: &RequestKind, player: PlayerId) -> StandIn {
    if kind.is_cost() {
        return StandIn::Unpaid;
    }
    if matches!(kind, RequestKind::ChooseStartingPlayer { .. } | RequestKind::ChooseReplacement { .. } | RequestKind::OrderReplacementOccurrences { .. }) {
        return state.turn_order_from(player).next().map_or(StandIn::NotAsked, StandIn::By);
    }
    let Some(source) = kind.source().filter(|&s| s != ObjectId::NONE && s.index() < state.objects.len()) else {
        return StandIn::NotAsked;
    };
    let resolving = state.agenda.last().and_then(|f| match f.kind {
        FrameKind::Resolve { serial } => state.stack.iter().chain(&state.left_stack).find(|i| i.serial == serial),
        _ => None,
    });
    another_chooser(state, source, resolving.map_or(state.obj(source).controller, |i| i.controller))
}

/// Who makes a choice an object of `controller`'s requires of a player who has left the game (CR 800.4g): a player the
/// controller chooses, who is another opponent of theirs where an opponent was to choose - as every player still in the game
/// but the controller is. Where the controller has left as well, that choice of who makes it is one the rules require of a
/// player who has left, so the next player in turn order after them makes it (CR 800.4h), among everyone still in the game,
/// themselves included. Nobody is asked who makes it where only one player can.
pub fn another_chooser(state: &crate::GameState, source: ObjectId, controller: PlayerId) -> StandIn {
    let candidates: Vec<PlayerId> = state.apnap().filter(|&p| p != controller).collect();
    match (candidates.as_slice(), state.turn_order_from(controller).next()) {
        ([], _) | (_, None) => StandIn::NotAsked,
        ([only], _) => StandIn::By(*only),
        (_, Some(chooser)) => StandIn::Chosen { chooser, source, candidates },
    }
}

/// Whether `id` left with a player who has left the game (CR 800.4a): it is no longer the object it was - it ceased to
/// exist, or was exiled as what they controlled (CR 400.7) - and its owner or controller has left.
pub fn departed(state: &crate::GameState, id: ObjectId) -> bool {
    if id == ObjectId::NONE || id.index() >= state.objects.len() {
        return false;
    }
    let o = state.obj(id);
    (o.became.is_some() || o.zone.is(ZoneKind::Gone)) && (state.player(o.owner).lost || state.player(o.controller).lost)
}

/// A question asked after a player left the game earlier in the same run (`Frame::conceded`), worked out by code that
/// listed what it offers before they left: what it offers without the objects that left with them and the players who
/// have left (CR 800.4a, 400.7), for none of them can be chosen, targeted or paid with. A choice of exactly N with fewer
/// left, and a target slot left with fewer candidates than it needs, is given up (`Answer::Cancel`) where the question is part
/// of an announcement or a cost, which can't be completed (CR 601.2c, 601.2h, 118.3), and otherwise takes as many as there are
/// (CR 609.3). A question left with nothing to choose is answered with nothing, unasked (`Err`), as is a payment for an object
/// that left, and one that asks for more than there is left to give is not made. What a declaration of attackers
/// or blockers, a division of combat damage or the discard to hand size offers follows from everything there is, so their
/// steps work it out again themselves (`cantrip_rules::turn`).
pub fn without_departed(state: &crate::GameState, mut kind: RequestKind, may_cancel: bool) -> Result<RequestKind, Answer> {
    let gone = |id: ObjectId| departed(state, id);
    let lost = |p: PlayerId| state.player(p).lost;
    let out = |t: &Target| match *t {
        Target::Object(id) => gone(id),
        Target::Player(p) => lost(p),
        _ => false,
    };
    // Keeps the entries of `ids` still in the game, and the same entries of `beside`, a list kept in step with it.
    fn keep<T>(ids: &mut Vec<ObjectId>, beside: &mut Vec<T>, gone: impl Fn(ObjectId) -> bool) {
        let mut at = 0;
        beside.retain(|_| {
            at += 1;
            ids.get(at - 1).is_none_or(|&id| !gone(id))
        });
        ids.retain(|&id| !gone(id));
    }
    let options = |o: &mut Vec<ActionOption>| o.retain(|o| !o.source.is_some_and(gone));
    // What is asked only where all of it can be done - a cost, a "you may remove two counters. If you do" - isn't done in part.
    let short = Err(if may_cancel { Answer::Cancel } else { Answer::Pass });
    // A search finds what it can (CR 701.23b).
    let search = matches!(kind, RequestKind::SearchLibrary { .. });
    match &mut kind {
        RequestKind::ChooseCostPayment { choices, .. } => {
            choices.retain(|c| !c.objects.iter().any(|&id| gone(id)));
            if choices.is_empty() {
                return Err(if may_cancel { Answer::Cancel } else { Answer::Pass });
            }
        }
        // A payment for an object that has left (Tidal Flats' "for each attacking creature") is for nothing: not made.
        RequestKind::UnlessPays { source, subject, .. } if subject != source && gone(*subject) => return Err(Answer::Pass),
        RequestKind::Priority { options: o } | RequestKind::PayCosts { options: o, .. } | RequestKind::UnlessPays { options: o, .. } => options(o),
        // A permanent that left with a player who has left the game has nothing left to activate.
        RequestKind::ActivateManaAbility { options: o, .. } => {
            options(o);
            if o.is_empty() {
                return Err(Answer::Pass);
            }
        }
        RequestKind::ChooseCards { cards, rule, .. } | RequestKind::SearchLibrary { library: cards, rule, .. } => {
            match &mut rule.goal {
                Some(goal) => keep(cards, &mut goal.worth, gone),
                None => cards.retain(|&c| !gone(c)),
            }
            if !rule.goal_reachable() {
                return short;
            }
            if let Some(among) = &mut rule.among {
                among.retain(|&c| !gone(c));
            }
            let eligible = rule.among.as_ref().map_or(cards.len(), Vec::len);
            if let Count::Exactly(n) = rule.count
                && eligible < n as usize
            {
                if may_cancel {
                    return Err(Answer::Cancel);
                }
                if !search && !rule.or_fewer {
                    return Err(Answer::Cards(Vec::new()));
                }
                rule.count = Count::AsManyAsCan(n);
            }
            if cards.is_empty() {
                return Err(Answer::Cards(Vec::new()));
            }
        }
        RequestKind::ChooseTarget { candidates, least, count, .. } => {
            candidates.retain(|t| !out(t));
            let n = crate::count_u32(candidates.len());
            if n < *least {
                if may_cancel {
                    return Err(Answer::Cancel);
                }
                *least = n;
            }
            *count = (*count).min(n);
            if n == 0 {
                return Err(Answer::Targets(Vec::new()));
            }
        }
        RequestKind::ChooseDividedTargets { candidates, max_targets, optional, .. } => {
            candidates.retain(|t| !out(t));
            *max_targets = (*max_targets).min(crate::count_u32(candidates.len()));
            if candidates.is_empty() {
                return Err(if may_cancel && !*optional { Answer::Cancel } else { Answer::Divided(Vec::new()) });
            }
        }
        RequestKind::ChoosePlayer { candidates, .. } | RequestKind::ChooseStartingPlayer { candidates } => {
            candidates.retain(|&p| !lost(p));
            if candidates.is_empty() {
                return Err(Answer::Pass);
            }
        }
        RequestKind::TapToReduce { cards, powers, .. } => keep(cards, powers, gone),
        RequestKind::Craft { cards, minimum, .. } => {
            cards.retain(|&c| !gone(c));
            if cards.len() < *minimum as usize {
                return short;
            }
        }
        // What each place takes at least is judged with the cards there are left, the places in their order (CR 608.2c, 609.3).
        RequestKind::DistributeCards { cards, destinations, .. } => {
            cards.retain(|&c| !gone(c));
            if cards.is_empty() {
                return Err(Answer::Placements { placements: vec![Vec::new(); destinations.len()], shuffle: false });
            }
            let mut left = crate::count_u32(cards.len());
            for to in destinations.iter_mut() {
                to.eligible.retain(|&c| !gone(c));
                to.min = to.min.min(crate::count_u32(to.eligible.len())).min(left);
                left -= to.min;
            }
        }
        RequestKind::RemoveCounters { pools, total, up_to, .. } => {
            pools.retain(|p| !gone(p.object));
            if !*up_to && pools.iter().map(|p| u64::from(p.count)).sum::<u64>() < u64::from(*total) {
                return short;
            }
            if pools.is_empty() {
                return Err(Answer::Counters(Vec::new()));
            }
        }
        _ => {}
    }
    Ok(kind)
}

/// The counters of one kind on one permanent that a `RequestKind::RemoveCounters` may take from, and how many it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CounterPool {
    pub object: ObjectId,
    pub kind: CounterKind,
    pub count: u32,
}

/// Damage a question about replacement effects is about (CR 616.1): its source, whom it would be dealt to and how much.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DamageAbout {
    pub source: ObjectId,
    pub to: Target,
    pub amount: u32,
}

/// Where the cards a library search finds are going (CR 701.23), as the searcher is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SearchDestination {
    Hand,
    TopOfLibrary,
    Graveyard,
    Battlefield,
    Exile,
    ExileFaceDown,
    /// Cast by the searcher as the effect resolves.
    Cast,
    /// Onto the battlefield tapped (Nissa, Winds of Abandon).
    BattlefieldTapped,
    /// Cast by the searcher without paying its mana cost (Sunforger).
    CastFree,
    /// Where it goes depends on the card found and on choices made after (Transmute Artifact): the search says only what
    /// it looks for.
    Found,
    /// A land card onto the battlefield tapped under the searcher's control, any other card into the searcher's hand
    /// (Archdruid's Charm): the type of the card found decides, as it was in the library.
    LandTappedElseHand,
}

/// What declaring one creature as an attacker of one player, planeswalker or battle costs (CR 508.1d, 508.1h): the sum of
/// every static ability that makes that attack cost something ("creatures can't attack you unless their controller pays
/// {1} for each of those creatures"). Attacks that cost nothing have no entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AttackCost {
    pub attacker: ObjectId,
    pub target: Target,
    /// What it comes to: an {X} its text defines is in the generic mana already (`ManaCost::defined_x`), and its `x` is 0.
    pub cost: ManaCost,
    /// The first permanent whose static ability asks it, or the source of the first rule a resolved spell or ability made
    /// that does (`LastingRuleKind::AttackingYouCosts`, which may have left the battlefield): what the payment is shown as
    /// being for.
    pub source: ObjectId,
    /// Some ability's cost in it contains {X} (CR 107.3c: Sphere of Safety's "{X} for each of those creatures"), which
    /// `cost` no longer shows (`contains_x`).
    pub contains_x: bool,
}

impl AttackCost {
    /// What declaring `attacks` costs in all (CR 508.1h): each attack's own cost, added up.
    pub fn total(costs: &[AttackCost], attacks: &[(ObjectId, Target)]) -> ManaCost {
        let mut total = ManaCost::ZERO;
        for &(attacker, target) in attacks {
            if let Some(c) = costs.iter().find(|c| c.attacker == attacker && c.target == target) {
                total = total.plus(&c.cost);
            }
        }
        total
    }

    /// Whether `attacker` attacking `target` costs nothing to declare.
    pub fn free(costs: &[AttackCost], attacker: ObjectId, target: Target) -> bool {
        !costs.iter().any(|c| c.attacker == attacker && c.target == target)
    }

    /// Whether its cost contains {X} (CR 107.3c: Sphere of Safety's "{X} for each of those creatures"): a declaration's total
    /// with it does too (CR 508.1h), which mana for "costs that contain {X}" may pay (CR 106.6: Rosheen Meanderer's).
    pub fn contains_x(&self) -> bool {
        self.contains_x
    }
}

/// The most mana a player could pay a declaration's total cost to attack with (CR 508.1h-j), as advice: the pool and what
/// their mana abilities add, with the restricted mana that may be spent on that total (CR 106.6) - mana that "can't be spent
/// to cast nonartifact spells" may pay any total, mana for "costs that contain {X}" only one that does (Rosheen Meanderer's
/// and Sphere of Safety's {X}). Whether a total contains {X} is the one thing about it restricted mana can turn on: a total
/// to attack is paid as anything else is (`ManaPayment::Other`). `u32::MAX` where some mana ability's yield is not known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct AttackMana {
    /// For a total with no {X}.
    pub without_x: u32,
    /// For a total that contains {X}: never less than `without_x`.
    pub with_x: u32,
}

/// An optional cost to attack (CR 508.1g): a cost a player may pay "as" a creature attacks, chosen once the attackers are
/// chosen and tapped (CR 508.1f), locked in with every other cost to attack (CR 508.1h) and paid with them (CR 508.1j). The
/// ability that makes it is a static ability of the attacker, and the triggered ability printed with it ("When you do,
/// ...") is linked to it (CR 607.2h) and triggers when it is paid: the engine keeps both as that one triggered ability
/// (`TriggeredDef::attack_option`), so each instance has its own cost and its own trigger (CR 702.154d).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AttackOption {
    /// Enlist (CR 702.154a-c): tap up to one untapped creature the attacking player controls that they didn't choose to attack
    /// with and that either has haste or has been under their control continuously since the turn began. A creature tapped
    /// for one enlist ability can't be tapped for another (the rulings): each is tapped for one at most.
    Enlist,
    /// "You may exert this creature as it attacks" (CR 701.43d): it won't untap during its controller's next untap step
    /// (CR 701.43a).
    Exert,
}

/// The rules of a declaration of blockers past which blocks are allowed (CR 509.1b-d), held in the question so the game-log
/// tree moves through them: each attacker's fewest and most blockers (menace, "can't be blocked by more than one creature");
/// each requirement an effect puts on the declaration (CR 509.1c), among the blocks the restrictions allow; what blocks cost
/// (CR 509.1d); the most requirements any declaration that obeys every restriction obeys without paying a cost, which the
/// declaration must obey too; and one such declaration, the engine's suggestion. `judge` (crate::blocks) says what they make
/// of any declaration.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct BlockRequirements {
    /// Whole-declaration counts of distinct blocking creatures (CR 509.1b).
    pub groups: Vec<crate::CombatGroup>,
    /// The requirements (CR 509.1c), one for each effect or static ability and each creature it is about: two Lures on a
    /// creature make two of each creature able to block it; "target creature blocks this turn if able" one of that creature,
    /// for any attacker.
    pub required: Vec<RequiredBlock>,
    pub most: u32,
    pub suggested: Vec<(ObjectId, ObjectId)>,
    /// The attacking bands (CR 702.22h), each attacker in one with its band's number; empty where no attacker is banded.
    pub bands: Vec<(ObjectId, u32)>,
    /// Each attacker offered with the fewest creatures that may block it, if any do (2 for menace, CR 702.111b), and the
    /// most (`u32::MAX` for any number; 1 for "can't be blocked by more than one creature", CR 509.1b).
    pub limits: Vec<(ObjectId, u32, u32)>,
    /// What each block that costs something costs (CR 509.1d), an entry for each ability that taxes it; a block with no entry
    /// is free. A requirement is never obeyed
    /// by paying (CR 509.1c): `most` counts free blocks only. Empty where no static ability makes blocking cost something.
    pub costs: Vec<BlockCost>,
    /// The declaration made before this one in the same step was taken back, its cost not paid (CR 509.1f, 734.1). Said
    /// so the player knows why they are asked again, and so a seat that answers alike each time may declare differently -
    /// only blocks that cost nothing, say - rather than make the same one forever.
    pub taken_back: bool,
    /// Each creature offered that can block more than one attacker (CR 509.1a, `BlockCapacity`), with how many it can block
    /// (`u32::MAX` for any number); one not listed blocks one at most. Empty where no creature can block more than one.
    pub capacities: Vec<(ObjectId, u32)>,
}

/// How many creatures a creature can block, past the one every creature can (CR 509.1a): "can block any number of
/// creatures" (Wall of Glare, Valor Made Real), or "can block an additional creature" - or "an additional N creatures"
/// (Watcher in the Web's seven, Hundred-Handed One's ninety-nine). They add up: two "an additional creature" make three,
/// and "any number" is any number whatever else applies. From a static ability (`CardDef::block_capacities`), or from a
/// resolved spell or ability (`EffectKind::BlockCapacity`), which is an effect on the creature and no ability of it (CR
/// 113.1a, 611.2c).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockCapacity {
    AnyNumber,
    Additional(u32),
}

impl BlockCapacity {
    /// How many creatures a creature under `capacities` can block (CR 509.1a): one, and each additional one; `u32::MAX` for
    /// any number.
    pub fn total(capacities: impl IntoIterator<Item = BlockCapacity>) -> u32 {
        let mut total = 1u32;
        for c in capacities {
            match c {
                // `u32::MAX` additional is "any number" (`block_allowance`), as `AnyNumber` is.
                BlockCapacity::AnyNumber | BlockCapacity::Additional(u32::MAX) => return u32::MAX,
                BlockCapacity::Additional(n) => total += n,
            }
        }
        total
    }
}

/// One requirement on a declaration of blockers (CR 509.1c), obeyed by a block that matches it: `blocker` blocks `attacker`
/// if able (Lure); with no attacker, `blocker` blocks if able, whichever attacker it blocks ("target creature blocks this turn
/// if able"); with no blocker, `attacker` is blocked if able, by any creature ("must be blocked if able"). At least one of the
/// two is named. An attacker is blocked through its band too (CR 702.22h).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RequiredBlock {
    pub blocker: Option<ObjectId>,
    pub attacker: Option<ObjectId>,
}

/// What one static ability asks for declaring `blocker` as a blocker of `attacker` (CR 509.1d), with the permanent asking it,
/// which the payment is shown as being for. `ability` tells the abilities consulted as the question was made apart: an
/// ability's cost is paid once for each creature it taxes, however many of the attackers that creature is declared blocking
/// it taxes - Hipparion's "can't block creatures with power 3 or greater unless you pay {1}" asks {1} of a Hipparion blocking
/// two such creatures, and Archangel of Tithes' "{1} for each of those creatures" counts blocking creatures, not blocks
/// (`BlockRequirements::total_cost`). Paid as attack costs are (CR 509.1d-f, 508.1h-j: mana abilities, then the total at
/// once), through the same payment question.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BlockCost {
    pub blocker: ObjectId,
    pub attacker: ObjectId,
    pub cost: ManaCost,
    pub source: ObjectId,
    pub ability: u32,
}

impl BlockRequirements {
    /// Whether a creature blocking `declared` blocks `attacker` too: the same creature, or one in the same attacking band (a
    /// creature blocking one member of a band blocks every member, CR 702.22h).
    pub fn blocks_through(&self, declared: ObjectId, attacker: ObjectId) -> bool {
        let band = |a: ObjectId| self.bands.iter().find(|b| b.0 == a).map_or(0, |b| b.1);
        declared == attacker || (band(declared) != 0 && band(declared) == band(attacker))
    }

    /// Whether `blocker` blocking `declared` obeys `r`.
    pub fn obeys(&self, r: &RequiredBlock, blocker: ObjectId, declared: ObjectId) -> bool {
        r.blocker.is_none_or(|b| b == blocker) && r.attacker.is_none_or(|a| self.blocks_through(declared, a))
    }

    /// How many of the requirements a declaration obeys (CR 509.1c): each one some block matches, as declared or through the
    /// attacker's band - so one block of a band may obey two.
    pub fn obeyed(&self, blocks: &[(ObjectId, ObjectId)]) -> u32 {
        crate::count_u32(self.required.iter().filter(|r| blocks.iter().any(|&(b, x)| self.obeys(r, b, x))).count())
    }

    /// The fewest and most creatures that may block `attacker` (1 and any number for one not listed).
    pub fn limits_of(&self, attacker: ObjectId) -> (u32, u32) {
        self.limits.iter().find(|l| l.0 == attacker).map_or((1, u32::MAX), |l| (l.1, l.2))
    }

    /// How many attackers `blocker` can block (CR 509.1a): one for a creature not listed, `u32::MAX` for any number.
    pub fn capacity_of(&self, blocker: ObjectId) -> u32 {
        self.capacities.iter().find(|c| c.0 == blocker).map_or(1, |c| c.1)
    }

    /// Whether `blocker` blocking `attacker` costs nothing to declare (CR 509.1d).
    pub fn free(&self, blocker: ObjectId, attacker: ObjectId) -> bool {
        !self.costs.iter().any(|c| c.blocker == blocker && c.attacker == attacker)
    }

    /// What declaring `blocks` costs in all (CR 509.1d): for each blocking creature, what each ability that taxes any of its
    /// declared blocks asks, once (`BlockCost::ability`), added up.
    pub fn total_cost(&self, blocks: &[(ObjectId, ObjectId)]) -> ManaCost {
        let mut total = ManaCost::ZERO;
        for (i, c) in self.costs.iter().enumerate() {
            if blocks.contains(&(c.blocker, c.attacker))
                && !self.costs[..i].iter().any(|d| d.blocker == c.blocker && d.ability == c.ability && blocks.contains(&(d.blocker, d.attacker)))
            {
                total = total.plus(&c.cost);
            }
        }
        total
    }
}

/// One creature's combat damage to divide among the creatures it is blocked by (and, with trample, the player or
/// planeswalker it attacks), with what is lethal to each and the engine's own suggestion.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DamageDivision {
    /// The creature whose combat damage this is: an attacker among its blockers, or a blocker among the attackers it blocks.
    pub source: ObjectId,
    /// The player asked is not its controller (CR 702.22j-k): banding gives the division of this creature's damage to the
    /// controller of the creatures with banding it is blocked by or is blocking, who divides it among them as they choose.
    pub banding: bool,
    pub damage: u32,
    pub creatures: Vec<ObjectId>,
    pub lethal: Vec<u32>,
    pub may_assign_to_defender: bool,
    pub defender: Target,
    pub suggested: Vec<u32>,
    pub suggested_to_defender: u32,
}

impl DamageDivision {
    /// The engine's own division of every creature's combat damage, as an answer's shares: lethal to each in turn,
    /// the rest to the defender.
    pub fn suggested_shares(divisions: &[DamageDivision]) -> Vec<(ObjectId, Option<ObjectId>, u32)> {
        let mut shares = Vec::new();
        for d in divisions {
            for (i, &c) in d.creatures.iter().enumerate() {
                if d.suggested[i] > 0 {
                    shares.push((d.source, Some(c), d.suggested[i]));
                }
            }
            if d.suggested_to_defender > 0 {
                shares.push((d.source, None, d.suggested_to_defender));
            }
        }
        shares
    }
}

/// How many cards a choice of cards takes: the count of its `Selection`, which its caption words ("up to two").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Count {
    /// Exactly this many.
    Exactly(u32),
    /// From none to this many ("up to two").
    UpTo(u32),
    /// "Any number": none, some or all (CR 701.23, 608.2d).
    AnyNumber,
    /// This many, or fewer only when nothing more may be added: a search for "a card" or "two cards" with no quality it
    /// could fail to find takes what it can (CR 701.23b), and a choice of "a [quality] card" among cards some of which may
    /// not be chosen takes one if there is one.
    AsManyAsCan(u32),
}

impl Count {
    /// The most it takes, or `None` for any number.
    pub fn most(self) -> Option<u32> {
        match self {
            Count::Exactly(n) | Count::UpTo(n) | Count::AsManyAsCan(n) => Some(n),
            Count::AnyNumber => None,
        }
    }

    /// Whether a selection of `n` cards has room for one more.
    pub fn room(self, n: usize) -> bool {
        self.most().is_none_or(|most| (n as u64) < u64::from(most))
    }

    /// Whether `n` cards are as many as it takes, `more` saying whether any card could still be added to them.
    pub fn complete(self, n: usize, more: bool) -> bool {
        let n = n as u64;
        match self {
            Count::Exactly(most) => n == u64::from(most),
            Count::UpTo(most) => n <= u64::from(most),
            Count::AnyNumber => true,
            Count::AsManyAsCan(most) => n == u64::from(most) || (n < u64::from(most) && !more),
        }
    }
}

/// One part of a selection rule (`Selection`), or the rule of a target slot's targets together (`TargetSpec::together`):
/// a validator over the cards chosen so far, with the one number it is parameterised by.
///
/// **Every part is downward-closed**: any of the cards of a set it allows are a set it allows too (a quality of each card,
/// "with different names", a total that only grows as cards are added). The core relies on it - adding only addable cards
/// reaches every allowed set, and a set's reachability is the size of the largest one (`largest`) - so a part that is not
/// (one that asks for a total of at least N, or for the cards to share a quality) is no part, and is written another way. The validator is a `cantrip_api::select::SelectFn` - a plain function, never a closure, so the rule is
/// data that the game-log tree moves through and replays like any other (`Game::goto`) - held here as `dyn Any`, because
/// this crate can't name the `Query` it reads the game through; `cantrip_api::select` makes parts and runs them. Two parts
/// are the same when they hold the same function with the same number and words.
#[derive(Clone, Copy)]
pub struct Part {
    /// The validator, private so that a part is made only by `cantrip_api::select::part` / `tallied`, the one place that
    /// knows its type; read it with `Part::judge`.
    judge: &'static (dyn std::any::Any + Send + Sync),
    /// The number the part is parameterised by: a count, a mana value, a card's id. Zero when it takes none.
    pub n: u32,
    /// What the part asks, in the words a caption puts after the cards' noun ("with different names", "with total mana
    /// value {n} or less", `{n}` standing for `n`); empty for a part the noun already says (`Selection::kind`).
    pub words: &'static str,
    /// What a client keeps count of for the player as the cards are chosen, beside the words: nothing, or a running total.
    pub tally: Tally,
    /// For a rule of the cards together (a set rule: "with different mana values", "with total mana value N or less"), a
    /// `cantrip_api::select::LargestFn` that finds one of the largest sets it allows among any cards, exactly and in
    /// polynomial time: what decides whether a target slot's fewest targets can be chosen together at all (CR 601.2c). A
    /// target slot's rule must have it (`TargetSpec::together`); a quality of each card alone has none (it is the slot's
    /// filter's to ask).
    largest: Option<&'static (dyn std::any::Any + Send + Sync)>,
}

/// What a client keeps count of for a part of a selection rule as the cards are chosen (`Part::tally`): display alone,
/// the rule's verdicts still judge the cards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tally {
    #[default]
    Nothing,
    /// The cards' total mana value, against the part's number as its most (CR 202.3).
    ManaValueAtMost,
}

impl Part {
    /// A part of `judge`, which must be a `cantrip_api::select::SelectFn`: called only by `cantrip_api::select::part` and
    /// `tallied`, which are the ways to make a part.
    #[doc(hidden)]
    pub const fn erased(judge: &'static (dyn std::any::Any + Send + Sync), n: u32, words: &'static str, tally: Tally) -> Part {
        Part { judge, n, words, tally, largest: None }
    }

    /// A set rule's part: `erased`, with its `cantrip_api::select::LargestFn` (`cantrip_api::select::set_part`).
    #[doc(hidden)]
    pub const fn erased_set(
        judge: &'static (dyn std::any::Any + Send + Sync),
        largest: &'static (dyn std::any::Any + Send + Sync),
        n: u32,
        words: &'static str,
        tally: Tally,
    ) -> Part {
        Part { judge, n, words, tally, largest: Some(largest) }
    }

    /// Whether it is a rule of the cards together that can say how large a set it allows (`largest`).
    pub const fn is_set_rule(&self) -> bool {
        self.largest.is_some()
    }

    /// Its `cantrip_api::select::LargestFn`, as `dyn Any`, for a set rule.
    #[doc(hidden)]
    pub fn largest(&self) -> Option<&'static (dyn std::any::Any + Send + Sync)> {
        self.largest
    }

    /// The validator, as `dyn Any`: `cantrip_api::select` knows its type.
    #[doc(hidden)]
    pub fn judge(&self) -> &'static (dyn std::any::Any + Send + Sync) {
        self.judge
    }

    /// `words`, with `n` where it says `{n}`, and the name of the card whose id is `n` (`card`) where it says `{card}`.
    pub fn worded(&self, card: &dyn Fn(u32) -> String) -> String {
        self.worded_as(self.words, card)
    }

    /// `worded` with `words` for the part's own: its words as the text asking it reads them now (CR 612.1), so that only
    /// the template is read through them and never the number or the card's name filled in.
    pub fn worded_as(&self, words: &str, card: &dyn Fn(u32) -> String) -> String {
        let words = words.replace("{n}", &self.n.to_string());
        if words.contains("{card}") { words.replace("{card}", &card(self.n)) } else { words }
    }
}

impl std::fmt::Debug for Part {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Part({:?}, {})", self.words, self.n)
    }
}

impl PartialEq for Part {
    fn eq(&self, other: &Part) -> bool {
        std::ptr::addr_eq(self.judge as *const _, other.judge as *const _) && self.n == other.n && self.words == other.words && self.tally == other.tally
    }
}

impl Eq for Part {}

/// Hashed by its number and words alone, which equal parts share: an address is no part of a position's fingerprint.
impl std::hash::Hash for Part {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.n.hash(state);
        self.words.hash(state);
    }
}

/// The parts of a selection rule, as many as it has: borrowed for ever when a rule is built in a constant
/// (`Selection::of`), shared when one is put together as the question is asked (`Selection::with`).
#[derive(Clone, Debug)]
pub enum Parts {
    Static(&'static [Part]),
    Shared(std::sync::Arc<[Part]>),
}

impl Parts {
    /// No parts: a rule that asks nothing.
    pub const NONE: Parts = Parts::Static(&[]);

    /// Whether it has no part.
    pub fn is_empty(&self) -> bool {
        self.as_slice().is_empty()
    }

    /// The parts, in order.
    pub fn as_slice(&self) -> &[Part] {
        match self {
            Parts::Static(parts) => parts,
            Parts::Shared(parts) => parts,
        }
    }
}

impl PartialEq for Parts {
    fn eq(&self, other: &Parts) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl Eq for Parts {}

impl std::hash::Hash for Parts {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.as_slice().hash(state);
    }
}

/// A selection rule (docs/engine-design.md, "Selection rules"): which sets of a question's cards answer a choice of cards
/// (`RequestKind::ChooseCards`) or a library search (`RequestKind::SearchLibrary`). Plain data: the `count`, the `parts`,
/// every one of which must allow a card for it to be added and call the cards chosen complete for them to be an answer,
/// and `among`, the cards a question asked by a list (`cantrip_mechanics::choose`'s older functions, `search_library`, the
/// core's costs) lets be chosen at all. `cantrip_api::select::judge` judges a selection by it; the core checks every
/// answer with it, and a client asks it which cards may be added as the player picks (the host's `Check`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Selection {
    pub count: Count,
    /// What the asking card calls the cards that may be chosen when it says more than "card" ("basic land", "nonland"):
    /// the caption's noun. Empty for "card". Written in the card's printed words: the question's caption is read through
    /// the words of the text asking it where it is shown (`Request::words`, CR 612.1), as are its parts' words.
    pub kind: &'static str,
    pub parts: Parts,
    /// The only cards that may be chosen, worked out as the question was asked; `None` for any of the question's cards.
    pub among: Option<Vec<ObjectId>>,
    /// Whether its caption is in a rule's words - a keyword action's own (amass's Army, CR 701.47a) - and not the rules text
    /// of the card that asks it: a text-changing effect on that card changes none of them (CR 612.1), so it is never read
    /// through the card's words (`RequestKind::worded_by`), as `Question::by_rule`.
    pub by_rule: bool,
    /// Whether its exact count was already no more than could be chosen when it was asked, for an instruction that does as much as
    /// it can (CR 609.3: "sacrifice two creatures"): where a player who leaves the game at the question (CR 800.4a) leaves fewer to
    /// choose, all of them are. Any other exact count is done whole or not at all (CR 118.3, 608.2d: "you may tap two untapped
    /// creatures you control. If you do"), and then none is chosen (`without_departed`).
    pub or_fewer: bool,
    /// What the cards chosen must add up to at least ("with total power N or more"), if anything. Not a part: those are
    /// downward-closed (`Part`), and a total of at least N is the opposite. A rule that has one has no parts.
    pub goal: Option<Goal>,
    /// For the question of what a part of a cost takes (`cantrip_api::pay`), that part in its own words ("Collect evidence 4"):
    /// what is being paid. The answer pays a cost (`RequestKind::is_cost`).
    pub pays: Option<String>,
}

/// A total the cards chosen must come to between them (`Selection::goal`): what each of the question's cards counts for, in
/// their order. A card that counts for less than nothing takes from it (CR 107.1b).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Goal {
    pub least: u32,
    /// What is counted ("power", "mana value", "black mana symbols").
    pub of: &'static str,
    pub worth: Vec<i32>,
}

impl Goal {
    /// What the cards of `among`, the question's, that `chosen` picks come to.
    pub fn total(&self, among: &[ObjectId], chosen: &[ObjectId]) -> i64 {
        among.iter().zip(&self.worth).filter(|(c, _)| chosen.contains(c)).map(|(_, &w)| i64::from(w)).sum()
    }

    /// The first of `among` that come to enough, those that add nothing left out: the answer of a player who takes the first
    /// offered.
    pub fn first(&self, among: &[ObjectId]) -> Vec<ObjectId> {
        let mut total = 0i64;
        let adding = among.iter().zip(&self.worth).filter(|&(_, &w)| w > 0);
        adding.take_while(|&(_, &w)| { let more = total < i64::from(self.least); total += i64::from(w); more }).map(|(&c, _)| c).collect()
    }
}

impl Selection {
    /// `count` cards, any of the question's.
    pub const fn new(count: Count) -> Selection {
        Selection { count, kind: "", parts: Parts::Static(&[]), among: None, by_rule: false, or_fewer: false, goal: None, pays: None }
    }

    /// `count` of `eligible`, from among `cards`: a question asked with its eligible cards listed. An `eligible` that is
    /// all of `cards` leaves the rule no list to keep.
    pub fn listed(count: Count, cards: &[ObjectId], eligible: Vec<ObjectId>) -> Selection {
        let among = if eligible.as_slice() == cards { None } else { Some(eligible) };
        Selection { among, ..Selection::new(count) }
    }

    /// The same rule, with `part` as well: any number of parts may be added.
    pub fn with(mut self, part: Part) -> Selection {
        let mut parts = self.parts.as_slice().to_vec();
        parts.push(part);
        self.parts = Parts::Shared(parts.into());
        self
    }

    /// `count` cards with exactly `parts`: how a rule is built in a constant (`&[BASIC_LAND]` is kept for the whole
    /// program).
    pub const fn of(count: Count, parts: &'static [Part]) -> Selection {
        Selection { count, kind: "", parts: Parts::Static(parts), among: None, by_rule: false, or_fewer: false, goal: None, pays: None }
    }

    /// The same rule, its cards called `kind` ("basic land").
    pub const fn called(mut self, kind: &'static str) -> Selection {
        self.kind = kind;
        self
    }

    /// The same rule, of as many as there still are should fewer be left than its exact count (`or_fewer`).
    pub const fn or_fewer(mut self) -> Selection {
        self.or_fewer = true;
        self
    }

    /// The same rule, its caption in a rule's words and not the asking card's (`by_rule`).
    pub const fn by_rule(mut self) -> Selection {
        self.by_rule = true;
        self
    }

    /// Whether the asking card's text words anything of it (`worded_by`): its noun, or a part - whose caption is that
    /// text's, and which may read that text's words to judge the cards, a creature type or a color it names (CR 612.2), in
    /// those words as the text read them where it asked: a triggered ability's as it went on the stack (CR 113.7a).
    pub fn worded(&self) -> bool {
        !self.by_rule && (!self.kind.is_empty() || !self.parts.is_empty())
    }

    /// The same rule, taking `count` cards.
    pub const fn taking(mut self, count: Count) -> Selection {
        self.count = count;
        self
    }

    /// Whether some of the question's cards come to its `goal`, as many as its count takes at most: those that add the most,
    /// and none that takes from the total (CR 107.1b). Nothing to come to is reached.
    pub fn goal_reachable(&self) -> bool {
        let Some(goal) = &self.goal else { return true };
        debug_assert!(self.parts.is_empty() && self.among.is_none(), "a total is judged of all the question's cards: {self:?}");
        let mut adding: Vec<i64> = goal.worth.iter().map(|&w| i64::from(w)).filter(|&w| w > 0).collect();
        if let Some(most) = self.count.most().map(|n| n as usize).filter(|&n| n < adding.len()) {
            adding.sort_unstable_by(|a, b| b.cmp(a));
            adding.truncate(most);
        }
        adding.iter().sum::<i64>() >= i64::from(goal.least)
    }

    /// The parts it has.
    pub fn parts(&self) -> impl Iterator<Item = &Part> {
        self.parts.as_slice().iter()
    }

    /// The words of every part that has some, `{n}` filled in: what a caption says after the noun. `card` names the card
    /// of an id, for a part that asks for a name ("named {card}").
    pub fn words(&self, card: &dyn Fn(u32) -> String) -> Vec<String> {
        self.parts().filter(|p| !p.words.is_empty()).map(|p| p.worded(card)).collect()
    }

    /// Whether `card` is one of the cards `among` lets be chosen.
    pub fn listed_card(&self, card: ObjectId) -> bool {
        self.among.as_ref().is_none_or(|among| among.contains(&card))
    }
}

/// One place the cards of a `DistributeCards` can go, and how many.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Destination {
    pub kind: DestinationKind,
    /// Counts of cards, 32-bit (CR 107.1): a distribution may take more than 255 cards (Stargaze with X of 128).
    pub min: u32,
    /// `u32::MAX` for "the rest".
    pub max: u32,
    /// The cards it may take; every card looked at, when it takes any.
    pub eligible: Vec<ObjectId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DestinationKind {
    LibraryTop,
    LibraryBottom,
    /// Into a graveyard, as one of the cards of the distribution: which cards, not their order, which the rules ask of their
    /// owner as they arrive when it can matter (`GraveyardOrder`).
    Graveyard,
    /// The order of cards put into their owner's graveyard together (CR 404.3), the first on top: the rules' own question
    /// (`ops::move_together`), its one destination taking every card.
    GraveyardOrder,
    Hand,
    Exile,
    /// Onto the battlefield face down (CR 701.40a, 708.3): manifest.
    BattlefieldFaceDown,
}

/// What a gift is (CR 702.174d-i): the effect the chosen opponent gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gift {
    /// "Gift a Food": the chosen player creates a Food token (CR 702.174d).
    Food,
    /// "Gift a card": the chosen player draws a card (CR 702.174e).
    Card,
    /// "Gift a tapped Fish": the chosen player creates a tapped 1/1 blue Fish creature token (CR 702.174f).
    TappedFish,
    /// "Gift an extra turn": the chosen player takes an extra turn after this one (CR 702.174g).
    ExtraTurn,
    /// "Gift a Treasure": the chosen player creates a Treasure token (CR 702.174h).
    Treasure,
    /// "Gift an Octopus": the chosen player creates an 8/8 blue Octopus creature token (CR 702.174i).
    Octopus,
}

/// A "you may" in the words of the card or rule that asks it (CR 608.2d), so the player is asked what the card says and
/// each answer is named for what it does: "Pay 2 life" and "Enters tapped", not Yes and No.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Question {
    /// What the bots read the choice by, a verb of the card vocabulary: `PayLife`, `Draw`, `SearchLibrary`.
    pub verb: &'static str,
    /// The question, after the source's name and a colon ("pay 2 life?"), or with `{source}` where the name goes.
    pub ask: &'static str,
    /// What the choice means beyond its buttons: "If you don't, it enters tapped". May be empty.
    pub detail: &'static str,
    /// The button that accepts, named for what it does.
    pub yes: &'static str,
    /// The button that declines, named for what it does.
    pub no: &'static str,
    /// How much, for a verb with an amount: the life `PayLife` pays.
    pub amount: u8,
    /// Whether accepting is the default a player passing through prompts takes. False for a choice that costs or risks
    /// something, so passing never pays it by accident.
    pub yes_is_default: bool,
    /// Whether its words are a rule's - a keyword action's or ability's own (CR 701, 702) - and not the rules text of the
    /// card that asks it: a text-changing effect on that card changes none of them (CR 612.1), so its caption is never read
    /// through the card's words (`Request::words`). Endure's "instead of creating a Spirit token" stays a Spirit.
    pub by_rule: bool,
}

impl Question {
    /// A question whose answer yes is the default, with no amount, in the words of the card that asks it.
    pub const fn new(verb: &'static str, ask: &'static str, detail: &'static str, yes: &'static str, no: &'static str) -> Self {
        Question { verb, ask, detail, yes, no, amount: 0, yes_is_default: true, by_rule: false }
    }

    /// The same question, in a rule's words and not the asking card's (`by_rule`): a keyword's own question.
    pub const fn by_rule(self) -> Self {
        Question { by_rule: true, ..self }
    }

    /// The same question, with an amount for its verb.
    pub const fn amount(self, amount: u8) -> Self {
        Question { amount, ..self }
    }

    /// The same question, with neither answer the default.
    pub const fn no_default(self) -> Self {
        Question { yes_is_default: false, ..self }
    }
}

/// What a choice of a subtype is for, as far as the chooser needs to know to choose well.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WordUse {
    /// The type an effect names from now on ("as this enters, choose a creature type", CR 205.3m).
    Chosen,
    /// The word a text-changing effect replaces in its target's text (CR 612.1): "one creature type ...".
    Replaced,
    /// The word that replaces it ("... with another", CR 612.1).
    Replacing,
    /// First of two ordered subtype choices. Append variants: observation encodes their ordinal.
    FirstChosen,
    /// Second of two ordered subtype choices.
    SecondChosen,
}

/// What a choice of colors is for (CR 105.1), as far as the chooser needs to know to choose well.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColorUse {
    /// Nothing is said of it: the effect's own use (a color to protect from, a color everything becomes).
    Any,
    /// The color of mana to add (CR 106.1b): a color the chooser's hand asks for.
    AddMana,
    /// The color word a text-changing effect replaces in its target's text (CR 612.1).
    ReplacedWord,
    /// The color word that replaces it (CR 612.1).
    ReplacingWord,
    /// A color that helps the chooser: the one most of their own creatures and spells are, for "creatures you control of the
    /// chosen color get +1/+0" or "mana of the chosen color".
    Benefit,
}

/// Why a player is choosing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Purpose {
    /// The other attacking creatures that attack in a band with the request's source, a creature with banding (CR 702.22c,
    /// 508.1e): any number with banding and at most one without, all attacking what it attacks. None chosen is no band.
    Band,
    /// The creature an attacking creature's enlist ability taps (CR 702.154a, 508.1g), the request's source being that attacker:
    /// up to one, none chosen being the cost not paid.
    Enlist,
    /// The creature the request's source, a creature with soulbond, is paired with as its soulbond ability resolves (CR
    /// 702.95a): up to one unpaired creature its controller controls - the one that entered, for "whenever another creature
    /// you control enters" - none chosen being no pair. Chosen, not targeted.
    Pair,
    Discard,
    Sacrifice,
    /// A card chosen from a revealed hand (Duress).
    TakeFromHand,
    /// Which objects go in the first pile (CR 700.3).
    SeparatePiles,
    /// Which objects go in the face-down pile of two, a face-down pile and a face-up pile (CR 700.3): the rest are the face-up
    /// pile. Riddles in the Dark.
    SeparateFaceDown,
    /// Which pile.
    ChoosePile,
    /// Enter as a copy (CR 707.2).
    CopyAsEnters,
    /// A creature to copy.
    CopyWhich,
    /// The targets of a triggered or activated ability.
    Targets,
    /// Which target of a spell or ability is changed to the request's source (CR 115.7b: "change a target of target spell or
    /// ability to this creature", Spellskite): a choice among its targets, not a target.
    ChangeTargetTo,
    Color,
    /// A cost's sacrifice (Fireblast's Mountains).
    SacrificeCost,
    /// Permanents returned to their owners' hands as a cost (Gush's Islands).
    ReturnToHand,
    /// Cards put back on top of a library (Brainstorm).
    PutOnLibrary,
    /// A card put onto the battlefield (Show and Tell).
    PutOntoBattlefield,
    /// The player, planeswalker or battle a creature put onto the battlefield attacking attacks, chosen by its controller
    /// as it enters when the effect names none (CR 508.4): not a target.
    EnterAttacking,
    /// "You may reselect which player or permanent that creature is attacking" (CR 508.4, 508.5): the player, planeswalker or
    /// battle an attacking creature could attack now, chosen by the ability's controller. Not a target, and none chosen is
    /// no change. Tuvok, Chief Tactical Officer.
    ReselectAttackTarget,
    /// A plain "you may" with nothing more to say about it. A prompt that asks only this shows the source's text and Yes
    /// and No; a card says what it asks with [`Purpose::Ask`] instead.
    Optional,
    /// A "you may" worded by the card or rule that asks it: the question, and what each answer does.
    Ask(&'static Question),
    /// An optional replacement of damage (CR 614.1a), worded as `Ask` is, with the damage it would replace as the effects
    /// applied so far have left it: Blood of the Martyr asked once for each creature Pyroclasm would deal damage to says
    /// which creature, how much and from what.
    AskDamage(&'static Question, DamageAbout),
    /// An optional replacement of an object's move to another zone (CR 614.1a), worded as `Ask` is, with the object it
    /// would move: Library of Leng asked once for each card one effect discards (the rulings: "decide whether or not to use
    /// it on each of the cards"), Pulmonic Sliver's slivers once for each one a wrath destroys, say which card this is.
    AskMove(&'static Question, ObjectId),
    /// "The player whose turn it is may end the turn" (CR 725.1): Obeka, Brute Chronologist.
    EndTurn,
    /// The rest of the C# engine's purposes (CardChoicePurpose), one for one.
    PutOnTop,
    KeepLegend,
    Exile,
    Untap,
    /// Permanents an effect taps as it resolves (CR 701.26a), not to pay a cost: Thousand Moons Smithy's "you may tap five
    /// untapped artifacts and/or creatures you control".
    Tap,
    ExileToPay,
    Keep,
    PutIntoHand,
    Cast,
    TapToPay,
    OrderSimultaneous,
    Destroy,
    Vote,
    PutIntoGraveyard,
    Play,
    Splice,
    PutOnBottom,
    Attach,
    /// A creature to exile a card with cipher encoded on (CR 702.99a).
    Encode,
    /// Whether to promise a gift (CR 702.174a), and which gift it is.
    PromiseGift(Gift),
    /// Whether to choose another player to help pay for the spell with assist (CR 702.132a).
    Assist,
    /// "You may reveal this card from your hand as you draw it" (CR 702.94a): miracle, with the card's one miracle ability.
    /// None for a card with more than one, which is then asked which it is revealed with (`Label::Miracle`).
    RevealForMiracle(Option<MiracleOf>),
    /// "You may cast it by paying its miracle cost" (CR 702.94a), as the linked ability resolves: the miracle ability it was
    /// revealed with.
    CastForMiracleCost(MiracleOf),
    /// Whether to pay another cost rather than an activated ability's (CR 118.9).
    AlternativeCost,
    /// What a cost beholds (CR 701.4a): a permanent chosen or a card revealed from the hand.
    Behold,
    /// A permanent chosen as the source enters, which its text then refers to as "the chosen [permanent]" (CR 614.12a,
    /// 607.2d): Dauntless Bodyguard's "choose another creature you control". Chosen, not targeted; nothing happens to it.
    ChooseAsEnters,
    /// Objects chosen as an effect resolves, without targeting, that nothing happens to yet: the effect's later words refer to
    /// them as "the chosen" ones (CR 608.2d, 608.2c). Spry and Mighty's "choose exactly two creatures you control" and
    /// Final Showdown's "choose a creature you control. It gains indestructible until end of turn" print it. (A choice of what
    /// is kept, the rest sacrificed - Tragic Arrogance, Cataclysm - is [`Purpose::Keep`].) Also the object a spell's cost
    /// chooses (`Cost::choose`, CR 601.2h), which its effect names "the chosen" one: Close Encounter's.
    Choose,
    /// The creature a cost blights (CR 701.68a).
    Blight,
    /// The permanent that gets this many counters of this kind, chosen without targeting (CR 122.1, 608.2d): which Jace
    /// planeswalker token empower Jace puts its loyalty counters on (Theorist's Sanctum, Fatehold Charm, Countersculpt),
    /// which Army amass puts its +1/+1 counters on (CR 701.47a; Orcish Bowmasters).
    PutCounters(CounterKind, u8),
    /// The creature harmonize taps, if any (CR 702.180a-b): up to one untapped creature, whose power comes off the generic
    /// mana of the total cost.
    TapToReduce,
    /// A card chosen to be revealed (CR 701.20a) from among cards looked at: what becomes of it is for the effect to say
    /// (Break Out reveals a creature card, then puts it onto the battlefield or into the hand).
    Reveal,
    /// A card an effect exiles that then becomes plotted (CR 702.170a, 702.170d): its owner may cast it as a sorcery on a later
    /// turn without paying its mana cost. Something gained, not given up, as with plot's own special action (Jace
    /// Reawakened's "you may exile a nonland card with mana value 3 or less from your hand. If you do, it becomes plotted").
    Plot,
    /// "You may cast it without paying its mana cost" as an effect resolves (CR 118.9, 608.2g), the card staying where it is
    /// if not: suspend, rebound, hideaway, Malcolm.
    CastFree,
    /// "You may cast a copy of it without paying its mana cost" (CR 707.12): paradigm, cipher.
    CastCopyFree,
    /// "You may cast it transformed without paying its mana cost" (CR 310.12b): a Siege defeated.
    CastTransformedFree,
    /// "You may cast it by paying its madness cost" (CR 702.35a).
    CastForMadness,
    /// "You may cast it without paying its mana cost. Put it into your hand if you don't" (Beseech the Mirror).
    CastFoundOrHand,
    /// "You may cast it without paying its mana cost. If you don't, it goes on the bottom of your library" (cascade).
    CastOrBottom,
    /// "You may cast any number of copies without paying their mana costs" within a budget (Uldaros Theorix): a copy chosen to be
    /// cast, with this much mana value left to spend in all.
    CastCopyFreeWithin(u8),
    /// Whose damage a prevention shield prevents first, where two or more sources would deal damage to the shielded
    /// permanent or player at the same time (CR 615.7): a source chosen from among them, by the player or the controller
    /// of the permanent, with this much left on the shield to prevent. The rest of the shield goes to the others.
    PreventDamageFrom(u32),
    /// Cards in the chooser's hand drawn this turn, for each of which they will pay this much life or put it on top of their
    /// library (Sylvan Library): which of them the choice is about, not which go back.
    PayLifeOrPutOnTop(u8),
}

/// One option's meaning: usually an index into fixed text; a pile carries the objects the chooser sees.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Label {
    /// The nth label of the source card's definition.
    Card(CardId, u8),
    /// The nth label of a card's definition as one of the words its text offers to choose between (CR 607.2f): "choose
    /// Jeskai or Temur", "choose odd or even". Worded as `Card`; a question of these alone is captioned with all of them.
    Option(CardId, u8),
    /// A card's name: an option that is one of several cards, named as the C# engine offers them.
    Name(CardId),
    /// One of two piles (CR 700.3), whose members the chooser sees. Fact or Fiction and Liliana of the Veil ask it.
    Pile { first: bool, cards: Vec<ObjectId> },
    /// The face-up pile of a face-down pile and a face-up pile (CR 700.3), whose members everyone sees: Riddles in the Dark.
    FaceUpPile { cards: Vec<ObjectId> },
    /// The face-down pile of a face-down pile and a face-up pile (CR 700.3): only how many cards it holds is shown to a chooser
    /// who may not look at them, so nothing of what they are is here. Riddles in the Dark.
    FaceDownPile { count: u16 },
    /// The nth mode of a modal spell (its ability has index `u8::MAX`) or ability.
    Mode(AbilityRef, u8),
    /// The nth way of paying the source card's additional cost (`CardDef::additional_choice`).
    Extra(CardId, u8),
    /// The nth way of paying the part of an activated ability's cost that names a choice (`ActivatedDef::cost_choice`).
    AbilityExtra(AbilityRef, u8),
    /// The nth way of paying the additional cost a way of casting gives that names a choice (`GrantedWay::additional_choice`),
    /// the way named by its `Grant`'s ability.
    WayExtra(AbilityRef, u8),
    /// "Pay 2 life for {W/P}": one Phyrexian symbol paid with life (CR 107.4f).
    PayLife(Color),
    /// "Pay 2 life for {G/U/P}": one hybrid Phyrexian symbol paid with life (CR 107.4f), its colors as `HYBRID_PHYREXIAN`
    /// lists them; not chosen, it is paid with mana of either color.
    PayLifeHybrid(Color, Color),
    /// "Pay 2 life for {B}": one symbol of a cost paid with `u8` life rather than its mana, as a static ability lets its payer
    /// (CR 601.2h, `CardDef::life_for_symbols`: K'rrik, Son of Yawgmoth). `{a/a}` is the colored symbol {a}; `{a/b}` the hybrid
    /// symbol, paid so as its half a rule reaches. Not chosen, it is paid with mana.
    PayLifeFor(Mana, Mana, u8),
    /// "Pay {2} for {2/W}": one monocolored hybrid symbol paid with two generic mana rather than its color (CR 107.4e).
    PayGeneric(Color),
    /// "Pay {U/R} with {R}": the two-color hybrid symbol {a/b} announced as the half `as` (CR 601.2b), where a reduction
    /// meets its other half (`announce_hybrids`).
    PayHybridAs(Mana, Mana, Mana),
    /// "Reduce by {R} for {U/R}": a hybrid symbol {a/b} of a reduction taken as its half `as` (CR 118.7e).
    ReduceAs(Mana, Mana, Mana),
    /// "Apply the cost reductions so {2} is left to pay": an order of applying a cost's reductions (CR 601.2f, "the player may
    /// apply them in any order"), named by the total it locks in, where the orders lock in different totals
    /// (`announce_order`); `true` where emerge's sacrifice, chosen as the mana is paid, is still to come off it.
    ReductionOrder(ManaCost, bool),
    /// "Reduce by {2} for {2/W}": a {2/C} symbol of a reduction taken as two generic mana (CR 118.7e).
    ReduceGeneric(Color),
    /// A kind of counter, to remove one of as a cost (CR 118.3).
    Counter(CounterKind),
    /// One of the faces a card may be cast as (CR 709.3, 716.3, 712.6a), named by the face's name.
    Face(CardId),
    /// A split card with fuse cast as both halves at once (CR 702.102a), beside its halves.
    Fused(CardId),
    /// One of a card's miracle abilities, to reveal it with (CR 702.94a, 607.5).
    Miracle(MiracleOf),
    /// A type of mana to add (CR 106.1b: white, blue, black, red, green or colorless): "one mana of any type that land
    /// produced".
    ManaType(Mana),
    /// Paying a spell's mana cost, as it is cast (CR 601.2b), beside the alternative costs it could be cast for instead.
    ManaCost,
    /// The `u8`th alternative cost a permanent of this card gives the spells a player casts (CR 118.9:
    /// `CardDef::spell_alternatives`), to pay rather than the mana cost.
    AlternativeCost(CardId, u8),
    /// The `u8`th of a card's `lasting_spell_alternatives` (CR 611.2c, 118.9): an alternative cost a resolved spell or ability
    /// of that card gave the next spell a player casts, to pay rather than the mana cost.
    LastingAlternativeCost(CardId, u8),
    /// The `u8`th of a card's own alternative ways to be cast (`CardDef::ways`, CR 118.9): evoke, Force of Will's.
    Way(CardId, u8),
    /// A way a permanent gives a card to be cast (CR 118.9, 400.7g: `CardDef::granted_ways`), as a cost to pay rather than its mana
    /// cost, with the mana it costs: the warp Tannuk, Steadfast Second gives.
    GivenWay(AbilityRef, ManaCost),
    /// A card cast for its overload cost (CR 702.96a, 118.9: `CardDef::overload`), to pay rather than its mana cost.
    Overload(CardId),
    /// A card cast bestowed, for its bestow cost (CR 702.103a, 118.9: `CardDef::bestow_cost`), as the Aura it becomes.
    Bestow(CardId),
    /// One instance of the word "target" on a spell or ability (CR 115.3), named by its slot's text, with what it holds:
    /// which of the instances that hold the same object a "change a target" effect changes (CR 115.7b, Spellskite). The
    /// slot's text is that spell's or ability's, so it is shown in the words it has (CR 612.1, 113.7a), captured as the
    /// question is asked: the card whose text has it, whose names are kept (CR 612.2), and the words, `Words::NONE` where
    /// they are printed or the slot is named by its place, in a rule's words.
    TargetSlot(&'static str, Target, CardId, Words),
    /// The permission a spell is cast by at a time a sorcery couldn't have been cast (CR 601.3, 307.5), where its card's text
    /// asks which (Necromancy's cycle, `CardDef::untimely_cleanup_rider`): its own "you may cast this spell as though it had
    /// flash" (`own`), or another one - `by` the card that gives it, where a card does (Valley Floodcaller), none for a rule
    /// of the spell's own (an instant, flash).
    CastPermission { own: bool, by: Option<CardId> },
    /// Where a mutating creature spell is put as it merges with the creature it targets (CR 702.140c): on top of it, or
    /// under it.
    Mutate { on_top: bool },
    /// A card label in the captured words of the text offering it (CR 612).
    /// The card and printed index remain the option's identity.
    WordedCard(CardId, u8, Words),
    /// An `Option` in its captured words, including the prospective copy's
    /// words for a choice made before a permanent enters (CR 614.12).
    WordedOption(CardId, u8, Words),
}

impl Label {
    /// Capture the text offering a printed label. An already captured label
    /// keeps its own context; names, modes and other typed choices are unchanged.
    pub fn with_words(self, words: Words) -> Self {
        if words.is_printed() { return self; }
        match self {
            Self::Card(card, index) => Self::WordedCard(card, index, words),
            Self::Option(card, index) => Self::WordedOption(card, index, words),
            other => other,
        }
    }

    /// Whether it is rules text of the spell or ability asking (CR 612.1), read where it is shown through the words the core
    /// captured of that text (`Request::words`): a modal spell's or ability's mode (CR 700.2; its name before " — " is a label,
    /// kept, CR 207.2c-d) and a way of paying a cost its own text names - an additional cost's (`Extra`, CR 601.2b), an
    /// activated ability's (`AbilityExtra`, CR 602.2b), an alternative way to cast it (`Way`, CR 118.9). Not a label another
    /// card's text gives the question (a permanent's alternative cost, a granted way's choice), whose words are that card's,
    /// nor a slot's text, which carries the words of the spell or ability whose target it is (`TargetSlot`).
    pub fn in_asking_words(&self) -> bool {
        matches!(self, Label::Mode(..) | Label::Extra(..) | Label::AbilityExtra(..) | Label::Way(..))
    }
}

/// One miracle ability of a card (CR 702.94a), named without the object, which a question asked as the card is drawn may not
/// yet have: the card's own (`granter` the card itself, `index` `MiracleOf::OWN`), or the `index`th a permanent of the
/// `granter` card gives it (`CardDef::granted_miracles`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MiracleOf {
    pub card: CardId,
    pub granter: CardId,
    pub index: u8,
}

impl MiracleOf {
    pub const OWN: u8 = u8::MAX;

    pub fn is_own(&self) -> bool {
        self.index == Self::OWN
    }
}

/// An answer to a request.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Answer {
    /// The exact ordinal of one currently offered cost payment operation.
    CostPayment(usize),
    Pass,
    Act(Action),
    Cards(Vec<ObjectId>),
    Targets(Vec<Target>),
    Modes(Vec<u8>),
    Colors(Vec<Color>),
    /// "You may", and a mulligan (yes is take one).
    Yes,
    No,
    Attack(Vec<(ObjectId, Target)>),
    Block(Vec<(ObjectId, ObjectId)>),
    Player(PlayerId),
    /// A card name chosen (CR 201.3).
    Name(Option<CardId>),
    /// A subtype chosen.
    Subtype(Subtype),
    /// Indices in order: the order to put triggered abilities on the stack.
    Order(Vec<u32>),
    /// Combat damage shares: (source, the creature it is dealt to, or `None` for the defender, amount).
    Shares(Vec<(ObjectId, Option<ObjectId>, u32)>),
    /// Where each looked-at card goes: one list per destination, in placing order (for a library top, the first is
    /// the top card); or, where allowed, shuffle instead.
    Placements { placements: Vec<Vec<ObjectId>>, shuffle: bool },
    /// A divided slot's targets, each with its share (CR 601.2d).
    Divided(Vec<(Target, u32)>),
    /// Give up the spell or ability being announced (CR 734.1).
    Cancel,
    /// The value of X, or how many times the spell is kicked, announced at once (CR 601.2b): an answer to a `PayCosts` that
    /// is `announcing`, up to its `most`, in place of raising and lowering it a step at a time.
    Announce(u32),
    /// The counters removed for a `RequestKind::RemoveCounters`: how many of each kind from each permanent.
    Counters(Vec<(ObjectId, CounterKind, u32)>),
    /// The index of the option chosen, for a question of one-of-several (which replacement effect applies first).
    Index(u8),
}


#[cfg(test)]
mod word_use_tests {
    use super::WordUse;
    #[test]
    fn subtype_choice_purpose_ordinals_remain_stable_for_observations() {
        assert_eq!(WordUse::Chosen as u8, 0);
        assert_eq!(WordUse::Replaced as u8, 1);
        assert_eq!(WordUse::Replacing as u8, 2);
        assert_eq!(WordUse::FirstChosen as u8, 3);
        assert_eq!(WordUse::SecondChosen as u8, 4);
    }
}

#[cfg(test)]
mod size_tests {
    use super::*;

    /// A question is copied into the journal with its frame on every change to the frame (`GameState::update_frame`), so
    /// what it carries is paid on every decision of a search: the words of a worded question (`Request::words`) are a
    /// pointer, allocated only under a text change. Box what grows, rather than raise these.
    #[test]
    fn a_request_and_a_frame_keep_their_size() {
        assert_eq!(std::mem::size_of::<RequestKind>(), 440);
        assert_eq!(std::mem::size_of::<Request>(), 456);
        assert_eq!(std::mem::size_of::<Frame>(), 608);
    }

    /// A question its card words captures the words of its source's text, and only that question.
    #[test]
    fn only_a_question_its_card_words_reads_its_sources_words() {
        static CARDS: Question = Question::new("Create", "create a 1/1 green Elf Warrior token?", "", "Create", "Don't");
        static RULES: Question = CARDS.by_rule();
        let source = ObjectId(7);
        assert_eq!(RequestKind::May { source, purpose: Purpose::Ask(&CARDS) }.worded_by(), Some(source));
        assert_eq!(RequestKind::May { source, purpose: Purpose::Ask(&RULES) }.worded_by(), None);
        assert_eq!(RequestKind::May { source, purpose: Purpose::Optional }.worded_by(), None);
    }

    /// A choice of cards or a search its card calls something or judges by a rule of its own, a target slot its card labels
    /// and craft's quality read the source's words; one with neither, one in a rule's words and a change of targets' own
    /// caption do not.
    #[test]
    fn only_a_caption_its_card_words_reads_its_sources_words() {
        let source = ObjectId(7);
        let choose = |rule: Selection, purpose: Purpose| RequestKind::ChooseCards { source, purpose, cards: Vec::new(), rule: Box::new(rule) };
        let search = |rule: Selection| RequestKind::SearchLibrary { source, library: Vec::new(), rule: Box::new(rule), destination: SearchDestination::Hand, zones: ZoneKinds::NONE };
        let target = |label: &'static str, replacing: Option<Retargeting>| RequestKind::ChooseTarget {
            source, purpose: Purpose::Targets, candidates: Vec::new(), optional: false, least: 1, count: 1, any_number: false,
            label, slot_player: None, together: None, replacing, ability: None,
        };
        let any = Selection::new(Count::UpTo(1));
        assert_eq!(choose(any.clone().called("Elf"), Purpose::Choose).worded_by(), Some(source));
        assert_eq!(choose(any.clone(), Purpose::Choose).worded_by(), None);
        assert_eq!(choose(any.clone(), Purpose::Behold).worded_by(), Some(source), "behold's quality is the cost's");
        assert_eq!(choose(any.clone().called("Army").by_rule(), Purpose::Choose).worded_by(), None);
        assert_eq!(search(any.clone().called("basic Plains")).worded_by(), Some(source));
        assert_eq!(search(any.clone()).worded_by(), None);
        // A rule of the card's own with no caption of its own: its parts may read the card's words (a Forest card).
        static PARTS: [Part; 1] = [Part::erased(&0u8, 0, "", Tally::Nothing)];
        assert_eq!(search(Selection::of(Count::UpTo(1), &PARTS)).worded_by(), Some(source));
        assert_eq!(choose(Selection::of(Count::UpTo(1), &PARTS), Purpose::Choose).worded_by(), Some(source));
        assert_eq!(choose(Selection::of(Count::UpTo(1), &PARTS).by_rule(), Purpose::Choose).worded_by(), None);
        assert_eq!(target("Dinosaur you control to deal damage equal to its power", None).worded_by(), Some(source));
        assert_eq!(target("", None).worded_by(), None);
        let replacing = Retargeting { index: 0, current: Target::None, copy: None };
        assert_eq!(target("Choose a new target or none to keep the current one.", Some(replacing)).worded_by(), None);
        assert_eq!(RequestKind::Craft { source, cards: Vec::new(), minimum: 1, maximum: 1, quality: "Dinosaur" }.worded_by(), Some(source));
    }

    /// #3851: a choice of a modal spell's or ability's modes, or of the ways of paying a cost its text names, reads its
    /// source's words; a choice of labels another card's text or a rule words does not.
    #[test]
    fn only_a_choice_of_modes_or_of_its_own_costs_reads_its_sources_words() {
        let source = ObjectId(7);
        let (card, ability) = (CardId(3), AbilityRef { card: CardId(3), index: 0 });
        let choose = |modes: Vec<Label>| RequestKind::ChooseModes {
            source, eligible: (0..modes.len() as u8).collect(), modes, count: 1, at_most: 0, affordable: Vec::new(),
            additional_cost: false, repeat: false, pawprints: Vec::new(),
        };
        for label in [Label::Mode(ability, 0), Label::Extra(card, 0), Label::AbilityExtra(ability, 0), Label::Way(card, 0)] {
            assert_eq!(choose(vec![label.clone(), Label::ManaCost]).worded_by(), Some(source), "{label:?}");
        }
        for label in [Label::Card(card, 0), Label::AlternativeCost(card, 0), Label::WayExtra(ability, 0), Label::Name(card), Label::Counter(CounterKind::PlusOne)] {
            assert_eq!(choose(vec![label.clone(), Label::ManaCost]).worded_by(), None, "{label:?}");
        }
    }
}
