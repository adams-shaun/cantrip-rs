//! Plays a `GameScript` against the native engine with the C# runner's semantics
//! (`src/Cantrip.Scripting/ScriptRunner.cs`): one cursor over the whole list, each line tried against whatever the
//! engine asks, the simplest answer given whenever the line under the cursor does not apply.

use std::collections::VecDeque;

use cantrip_engine::pay::{PayPlan, SourceWas, Spend};
use cantrip_engine::undo::Undo;
use cantrip_engine::*;

use crate::dump::{StateDump, bot};
use crate::parse::{self, ActionStep, Expectation, GameScript, HandoverStep, ScriptStep, ScriptVerb, WaitStep, bot_id, split_copy};

/// How many turns a line may wait to become possible before the script is taken to be stuck.
pub const TURNS_TO_WAIT: u32 = 4;
const ASK_LIMIT: usize = 20_000;

pub struct ScriptResult {
    pub game: Game,
    pub dump: StateDump,
    pub trace: Vec<String>,
    pub handed_over: bool,
    /// The state just before the line `Watch::before_line` was answered, when it was.
    pub before: Option<StateDump>,
}

/// What a run looks at besides the script, for someone writing one (`corpus --diff`, `--next`, `--brief`): nothing a
/// scenario's verdict depends on.
#[derive(Clone, Copy, Debug, Default)]
pub struct Watch {
    /// The line (by its number in the file) whose state just before it is answered is kept (`ScriptResult::before`).
    pub before_line: Option<usize>,
    /// Once every line has been played, stop at the first question that is not priority or a payment - what the next
    /// line would have to answer - and report it as a failure does.
    pub next: bool,
    /// A failure's report without the state dump: the message (with the keys nearest a missing one), the outstanding
    /// question and the trace.
    pub brief: bool,
}

#[derive(Debug, Clone)]
pub struct ScriptFailure {
    pub message: String,
    pub report: String,
}

impl std::fmt::Display for ScriptFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.report)
    }
}

struct Fail(String);

type R<T> = Result<T, Fail>;

fn fail<T>(message: impl Into<String>) -> R<T> {
    Err(Fail(message.into()))
}

/// A cast or activation in progress, from the line that began it: what `Spend:` still has to say, and the rest of how
/// the line pays (`cantrip_engine::pay::PayPlan`).
struct Casting<'s> {
    player: PlayerId,
    plan: PayPlan,
    /// The artifacts and creatures the line's `Convoke:` names still to be tapped, one per question in the order written
    /// (`Run::convoke`): each named as a target is, `#n` the dump's numbering of the ones so named.
    convoke: VecDeque<String>,
    /// The line named `Delve:` cards to exile, which `! Bot1.PayCost(Delve: 1)` is asked of once they are.
    delving: bool,
    /// The activation line of an ability that is not a mana ability, its source, and the permanents its `Sacrifice:` keys
    /// name still to be sacrificed: its cost's sacrifice is asked as the cost is paid (CR 602.2b, 601.2h), and these answer
    /// that source's questions, in the order written (`Run::carried_sacrifice`) - not those of a mana ability activated
    /// while paying, whose go with its own activation (`Run::match_option`).
    sacrifice: Option<(&'s ActionStep, Option<ObjectId>, VecDeque<&'s str>)>,
    /// The line whose keys made the plan, every part of which must be used by the time the cast or activation is over
    /// (`Casting::unused`); none for a payment no line began. A `Spend:` unit the payment pays without asking - the pool
    /// paying it one way only - must agree with the mana it spent (`Run::unread_spend`).
    step: Option<&'s ActionStep>,
    /// Every `Spend:` unit named for this payment, in the order named, with the line that named it: the cast's or
    /// activation's own, then those of the mana abilities activated while paying for it. `plan.spend` is what is left of
    /// them, the last ones, once the questions have taken theirs from the front.
    named: Vec<(&'s ActionStep, Spend)>,
    /// The lines that activated a mana ability while this payment was under way (CR 601.2g), each with the ability's
    /// source: what is spent on such an ability's own mana cost is recorded as spent on that source (`Event::ManaSpent`'s
    /// `on`), and pays for it, not for the cast or activation (`Run::unread_spend`).
    mana_lines: Vec<(&'s ActionStep, ObjectId)>,
    /// The length of the game's history as the line that began it was answered: what the payment spends is recorded after
    /// it (`Event::ManaSpent`).
    began: usize,
    /// The state's journal at the same moment: what restricted the mana that left the pool after it is read back from the
    /// journal (`pool_spends`).
    began_mark: Mark,
    /// Whether an X or a kicker count has been announced from the plan.
    announced: bool,
    /// Whether its player took the cast or activation back (CR 734.1: `Bot1.Cancel`): over, though no priority has come yet.
    cancelled: bool,
}

impl<'s> Casting<'s> {
    fn new(player: PlayerId, x: Option<u32>, spend: VecDeque<Spend>) -> Self {
        Casting {
            player,
            plan: PayPlan::new(x, spend),
            convoke: VecDeque::new(),
            delving: false,
            sacrifice: None,
            step: None,
            named: Vec::new(),
            mana_lines: Vec::new(),
            began: 0,
            began_mark: Mark(0),
            announced: false,
            cancelled: false,
        }
    }

    /// `new`, for the payment a line's keys plan, the line answered with the history `began` long and the journal at
    /// `began_mark`.
    fn of(step: &'s ActionStep, player: PlayerId, x: Option<u32>, spend: VecDeque<Spend>, (began, began_mark): (usize, Mark)) -> Self {
        let named = spend.iter().map(|unit| (step, unit.clone())).collect();
        Casting { step: Some(step), named, began, began_mark, ..Casting::new(player, x, spend) }
    }

    /// A mana ability of `source` its line activates while this payment is under way (CR 601.2g), and the `Spend:` units the
    /// line names for that ability's own mana cost, after those named before.
    fn spend_more(&mut self, step: &'s ActionStep, source: Option<ObjectId>, more: VecDeque<Spend>) {
        if let Some(source) = source {
            self.mana_lines.push((step, source));
        }
        self.named.extend(more.iter().map(|unit| (step, unit.clone())));
        self.plan.spend.extend(more);
    }

    /// What the line named that no question took, once the cast or activation is over: an answer to a question never
    /// asked, which would otherwise be dropped without a word.
    fn unused(&self) -> Option<String> {
        if let Some((step, _, names)) = &self.sacrifice
            && let Some(name) = names.front()
        {
            return Some(format!("line {}: {} names Sacrifice: {name}, but its cost asked for no more permanents to sacrifice", step.line, step.text));
        }
        let step = self.step?;
        let (line, text) = (step.line, &step.text);
        if self.plan.x.is_some() && !self.announced {
            let key = if step.named("X").is_some() { "X" } else { "Kicked" };
            return Some(format!(
                "line {line}: {text} names {key}: {}, but no {} was announced",
                step.named(key).unwrap_or_default(),
                if key == "X" { "X" } else { "number of kicks" }
            ));
        }
        if !self.convoke.is_empty() {
            let names: Vec<&str> = self.convoke.iter().map(String::as_str).collect();
            return Some(format!("line {line}: {text} names Convoke: {}, but the payment never offered to tap {}", step.named("Convoke").unwrap_or_default(), names.join(", ")));
        }
        if self.plan.delve > 0 {
            return Some(format!(
                "line {line}: {text} names Delve: {}, but the payment offered {} fewer graveyard cards to exile",
                step.named("Delve").unwrap_or_default(),
                self.plan.delve
            ));
        }
        None
    }
}

/// What the script means a player to answer a question with.
#[derive(Clone, Debug, PartialEq)]
pub enum Intent {
    Answer(Answer),
    /// Take back the latest mana ability (`Bot1.Undo`).
    Undo,
}

/// Where playing on stopped.
enum Stop<'s> {
    Done,
    Asked(Request),
    Check(&'s Expectation),
}

/// An intention, and the line it comes from (none for a default or a payment the line in progress implies).
struct Decision<'s> {
    intent: Intent,
    line: Option<&'s ActionStep>,
}

struct Run<'s> {
    script: &'s GameScript,
    game: Game,
    cursor: usize,
    since: u32,
    casting: Option<Casting<'s>>,
    /// An implicit mana operation is being finished before a post-action check.
    implicit_cost_mana: bool,
    /// The payment of the player assisting with another's spell (CR 702.132a), from the `PayCost(X: n)` line that announced
    /// how much they pay: what its `Spend:` says.
    assisting: Option<Casting<'s>>,
    trace: Vec<String>,
    handed_over: bool,
    /// The colors an activation line named (`Colors: Red, Red, Green`) for the "any combination" question its mana
    /// ability asks next, as the C# runner takes them, and that line: they must be taken before the activation is over.
    colors: Option<(&'s ActionStep, Vec<Color>)>,
    /// The mana abilities that can be taken back (`Bot1.Undo`), as the host offers them.
    undo: Undo<()>,
    /// A driven player's question, and what the script means them to answer, until they do.
    asked: Option<(Request, Decision<'s>)>,
    /// Where the game stood before the latest answer, or where the step a wait line reached began: where the window of a
    /// refusal that becomes the line under the cursor opens.
    before: Window,
    /// The refusal of a kind of question under the cursor (its index) and its window: what has happened since it was
    /// written, which must hold some point where that question could have been asked.
    refusal: Option<(usize, Window)>,
    /// How many questions other than priority and a payment's mana (`asks_beyond_mana`) have been answered so far: one asked
    /// in a refusal's window shows that what happened there asked something.
    questions: u32,
    watch: Watch,
    /// The state before the watched line was answered (`Watch::before_line`).
    before_line: Option<StateDump>,
}

/// A point of the game a refusal's window opens at: the history's length then, and the stack's items by their serials.
/// `header` is set where the window opens at the beginning of the step a wait line reached, its `StepBegan` the first
/// record: that beginning is a point some questions are asked at and others are not.
#[derive(Clone, Default)]
struct Window {
    log: usize,
    stack: Vec<u32>,
    header: bool,
    questions: u32,
}

pub fn run(script: &GameScript) -> Result<ScriptResult, ScriptFailure> {
    run_on(script, cards())
}

/// `run` on a card table of the caller's (`cantrip_engine::deal_on`): every card and some test-only ones, for a Rust test
/// that plays a scenario with a card no printed card is.
pub fn run_on(script: &GameScript, table: &'static CardTable) -> Result<ScriptResult, ScriptFailure> {
    run_watched_on(script, table, Watch::default())
}

/// `run`, looking at what `watch` says as it goes.
pub fn run_watched(script: &GameScript, watch: Watch) -> Result<ScriptResult, ScriptFailure> {
    run_watched_on(script, cards(), watch)
}

fn run_watched_on(script: &GameScript, table: &'static CardTable, watch: Watch) -> Result<ScriptResult, ScriptFailure> {
    let mut run = Run::deal_on(script, table)?;
    run.watch = watch;
    match run.play() {
        Ok(()) => {
            let dump = run.judge()?;
            Ok(ScriptResult { game: run.game, dump, trace: run.trace, handed_over: run.handed_over, before: run.before_line })
        }
        Err(Fail(message)) => Err(run.failure(message)),
    }
}

/// A scenario played through a table rather than by the runner alone (`docs/scenarios-in-the-browser.md`): the runner
/// answers for the seats it plays, and stops on each question to a driven seat - a browser page, say - with what the
/// script means it to answer, which the seat's answer must then be.
pub struct Scripted {
    run: Run<'static>,
}

/// Where a scenario played through a table stopped.
pub enum Advance {
    /// A driven seat is asked something, and the script means this answer.
    Ask(Expected),
    /// A check of what a client shows (`? Client.Bot1.Stack = ...`), to be judged by the driven seats' pages now.
    Check(Expectation),
    /// The script is over: [`Scripted::verdict`] judges the game, and [`Scripted::client_expectations`] are for the pages.
    Done,
}

/// A driven seat's question, and what the script means it to answer.
pub struct Expected {
    pub request: Request,
    pub intent: Intent,
    /// The line it comes from, `12: Bot1.Hand.Island.Play`, or none for a default or a payment the line in progress implies.
    pub line: Option<String>,
}

impl Scripted {
    /// Deals the scenario's game. The script lives as long as the process: a table plays few.
    pub fn deal(script: GameScript) -> Result<Scripted, ScriptFailure> {
        let script: &'static GameScript = Box::leak(Box::new(script));
        Ok(Scripted { run: Run::deal(script)? })
    }

    pub fn script(&self) -> &GameScript {
        self.run.script
    }

    /// The game the scenario is played in, which a table may hold in its stead between steps (`std::mem::swap`).
    pub fn game(&mut self) -> &mut Game {
        &mut self.run.game
    }

    /// Plays on, answering for every player but the `driven` ones, until a driven player is asked (`Some`) or the
    /// script ends (`None`; [`Scripted::verdict`] then judges it).
    pub fn advance(&mut self, driven: &[PlayerId]) -> Result<Advance, ScriptFailure> {
        match self.run.play_until(driven) {
            Ok(Stop::Done) => Ok(Advance::Done),
            Ok(Stop::Check(check)) => Ok(Advance::Check(check.clone())),
            Ok(Stop::Asked(request)) => {
                let (_, decision) = self.run.asked.as_ref().expect("held");
                let line = decision.line.map(|step| format!("{}: {}", step.line, step.text));
                Ok(Advance::Ask(Expected { request, intent: decision.intent.clone(), line }))
            }
            Err(Fail(message)) => Err(self.run.failure(message)),
        }
    }

    /// The permanent whose mana ability `player` may take back now, as the script's game has it.
    pub fn undo_offered(&self, player: PlayerId) -> Option<ObjectId> {
        self.run.undo.offered(player)
    }

    /// The `[Expect]` lines about what a client shows, for the pages to judge once the script is over.
    pub fn client_expectations(&self) -> Vec<Expectation> {
        self.run.script.expectations.iter().filter(|e| e.is_client()).cloned().collect()
    }

    /// The driven player's answer to the question `advance` stopped on. A failure if it is not the one the script means.
    pub fn answered(&mut self, given: Intent) -> Result<(), ScriptFailure> {
        self.run.answered(given).map_err(|Fail(message)| self.run.failure(message))
    }

    /// Whether the game ended as the scenario expects, once `advance` has said it is over.
    pub fn verdict(&mut self) -> Result<StateDump, ScriptFailure> {
        self.run.judge()
    }

    /// A failure of the scenario found outside the runner, with the runner's report.
    pub fn failure(&self, message: String) -> ScriptFailure {
        self.run.failure(message)
    }
}

impl<'s> Run<'s> {
    fn deal(script: &'s GameScript) -> Result<Run<'s>, ScriptFailure> {
        Run::deal_on(script, cards())
    }

    fn deal_on(script: &'s GameScript, table: &'static CardTable) -> Result<Run<'s>, ScriptFailure> {
        let decks: Vec<Vec<String>> = (0..script.decks.len()).map(|i| script.decklist(i)).collect();
        let sideboards: Vec<Vec<String>> = (0..script.sideboards.len()).map(|i| script.sideboard(i)).collect();
        let commanders: Vec<Vec<String>> = (0..script.commanders.len()).map(|i| script.commander_list(i)).collect();
        let chooser = if script.opening { Some(PlayerId((script.chooser.max(1) - 1) as u8)) } else { None };
        let manual_mana: Vec<PlayerId> = script.auto_mana_off.iter().map(|&seat| PlayerId(seat as u8)).collect();
        let outside = Outside {
            manual_mana: &manual_mana,
            sideboards: &sideboards,
            companions: &script.companions,
            basic_lands_outside: &script.basic_lands_outside,
            minimum_deck_size: script.minimum_deck_size.unwrap_or(Outside::default().minimum_deck_size),
            commander: script.commander,
            commanders: &commanders,
            variant: &script.variant,
        };
        let mut game = deal_on(table, &decks, &outside, 1, false, chooser).map_err(|m| ScriptFailure { message: m.clone(), report: m })?;
        // CANTRIP_VERIFY=1: every rollback is checked to restore the state exactly.
        game.verify = std::env::var_os("CANTRIP_VERIFY").is_some();
        game.state.force_rolls(&script.dice);
        game.state.fix_shuffles(&script.shuffles);
        for &(seat, life) in &script.life {
            if let Some(player) = game.state.players.get_mut(seat) {
                player.life = life;
            }
        }
        if let Some(limit) = script.event_limit {
            game.max_events = limit;
        }
        Ok(Run {
            script,
            game,
            cursor: 0,
            since: 1,
            casting: None,
            implicit_cost_mana: false,
            assisting: None,
            trace: Vec::new(),
            handed_over: false,
            colors: None,
            undo: Undo::default(),
            asked: None,
            before: Window::default(),
            refusal: None,
            questions: 0,
            watch: Watch::default(),
            before_line: None,
        })
    }

    /// The game as it ended, judged against `[Expect]`.
    fn judge(&self) -> Result<StateDump, ScriptFailure> {
        let dump = StateDump::of(&self.game);
        let mismatches = dump.mismatches(&self.script.expectations, &crate::dump::object_name(self.game.cards));
        if !mismatches.is_empty() {
            return Err(self.failure(format!("the game did not end as expected:
  {}", mismatches.join("
  "))));
        }
        Ok(dump)
    }
}

fn mana_symbol(text: &str) -> Option<Mana> {
    match text.trim().to_ascii_uppercase().as_str() {
        "W" => Some(Mana::W),
        "U" => Some(Mana::U),
        "B" => Some(Mana::B),
        "R" => Some(Mana::R),
        "G" => Some(Mana::G),
        "C" => Some(Mana::C),
        _ => None,
    }
}

fn is_colorless(text: &str) -> bool {
    let t = text.trim();
    t.eq_ignore_ascii_case("C") || t.eq_ignore_ascii_case("Colorless")
}

fn color_named(text: &str, short: bool) -> Option<Color> {
    let t = text.trim();
    for c in Color::ALL {
        if t.eq_ignore_ascii_case(c.name()) || (short && t.len() == 1 && t.eq_ignore_ascii_case(&c.symbol().to_string())) {
            return Some(c);
        }
    }
    None
}

fn engine_zone(zone: parse::ZoneKind) -> Option<ZoneKind> {
    Some(match zone {
        parse::ZoneKind::Library => ZoneKind::Library,
        parse::ZoneKind::Hand => ZoneKind::Hand,
        parse::ZoneKind::Battlefield => ZoneKind::Battlefield,
        parse::ZoneKind::Graveyard => ZoneKind::Graveyard,
        parse::ZoneKind::Stack => ZoneKind::Stack,
        parse::ZoneKind::Exile => ZoneKind::Exile,
        parse::ZoneKind::Sideboard => ZoneKind::Sideboard,
        _ => return None,
    })
}

fn engine_step(step: parse::TurnStep) -> Step {
    use parse::TurnStep as T;
    match step {
        T::Untap => Step::Untap,
        T::Upkeep => Step::Upkeep,
        T::Draw => Step::Draw,
        T::PrecombatMain => Step::PrecombatMain,
        T::BeginCombat => Step::BeginCombat,
        T::DeclareAttackers => Step::DeclareAttackers,
        T::DeclareBlockers => Step::DeclareBlockers,
        T::CombatDamage => Step::CombatDamage,
        T::EndOfCombat => Step::EndOfCombat,
        T::PostcombatMain => Step::PostcombatMain,
        T::End => Step::End,
        T::Cleanup => Step::Cleanup,
    }
}

fn player_of(bot: i32) -> PlayerId {
    PlayerId((bot - 1) as u8)
}

/// A refusal of a kind of question, written bare (`! Bot1.Accept`, `! Bot1.Choose`, `! Bot1.Search`, a bare `! Bot1.Target` or
/// `! Bot2.Block`): the player is not asked that kind of question before their next priority. `! Bot1.Search()` and
/// `! Bot1.Search(Plains)` are refusals of answers to the next search instead.
fn bare_refusal(action: &ActionStep) -> bool {
    (action.verb.is_question()
        && !(matches!(action.verb, ScriptVerb::Choose | ScriptVerb::ChoosePlayer | ScriptVerb::Colors | ScriptVerb::Name | ScriptVerb::Number)
            && action.positional().next().is_some())
        && !(matches!(action.verb, ScriptVerb::Choose | ScriptVerb::Search) && action.text.contains('('))
        && !(matches!(action.verb, ScriptVerb::Arrange) && !action.raw_arguments.trim().is_empty()))
        || (matches!(action.verb, ScriptVerb::Target | ScriptVerb::Modes | ScriptVerb::Block | ScriptVerb::Attack | ScriptVerb::Replace)
            && action.positional().next().is_none()
            // `! Bot1.Attack()` is the declaration of no attackers, not the absence of the question.
            && !(action.verb == ScriptVerb::Attack && action.text.contains('('))
            && action.named("Count").is_none())
}

/// Whether a question is more than priority or the mana of a payment (its mana abilities, and the colors one of them adds):
/// a cost's choices, a "you may" as a permanent enters, anything a resolution asks.
fn asks_beyond_mana(kind: &RequestKind) -> bool {
    !matches!(
        kind,
        RequestKind::Priority { .. } | RequestKind::PayCosts { .. } | RequestKind::ActivateManaAbility { .. } | RequestKind::ChooseColors { .. }
    )
}

/// Whether a verb answers a kind of question (`Answers` in the C# runner).
fn answers(verb: ScriptVerb, kind: &RequestKind) -> bool {
    use ScriptVerb as V;
    match verb {
        // A mana ability a resolving effect has the player activate (Drain Power) is activated with `Activate` too.
        V::Activate => matches!(kind, RequestKind::Priority { .. } | RequestKind::ActivateManaAbility { .. }),
        V::Play | V::Cast | V::Foretell | V::Suspend | V::TakeCompanion | V::Pass => matches!(kind, RequestKind::Priority { .. }),
        V::PayCost => matches!(kind, RequestKind::PayCosts { .. }),
        V::Undo => matches!(kind, RequestKind::Priority { .. } | RequestKind::PayCosts { .. }),
        V::Accept | V::Decline => matches!(kind, RequestKind::May { .. } | RequestKind::UnlessPays { .. }),
        V::Choose => matches!(kind, RequestKind::ChooseCostPayment { .. } | RequestKind::ChooseCards { .. } | RequestKind::TapToReduce { .. }),
        V::ChoosePlayer => matches!(kind, RequestKind::ChoosePlayer { .. }),
        V::Discard => matches!(kind, RequestKind::DiscardToHandSize { .. }),
        V::Attack => matches!(kind, RequestKind::DeclareAttackers { .. }),
        V::Block => matches!(kind, RequestKind::DeclareBlockers { .. }),
        V::AssignDamage => matches!(kind, RequestKind::AssignCombatDamage { .. }),
        V::Modes => matches!(kind, RequestKind::ChooseModes { .. } | RequestKind::ChooseSubtype { .. }),
        V::Target => matches!(kind, RequestKind::ChooseTarget { .. }),
        V::Divide => matches!(kind, RequestKind::ChooseDividedTargets { .. }),
        V::RemoveCounters => matches!(kind, RequestKind::RemoveCounters { .. }),
        V::Colors => matches!(kind, RequestKind::ChooseColors { .. }),
        V::Number => matches!(kind, RequestKind::ChooseNumber { .. }),
        V::PlayFirst | V::DrawFirst => matches!(kind, RequestKind::ChooseStartingPlayer { .. }),
        V::Mulligan | V::Keep => matches!(kind, RequestKind::Mulligan { .. }),
        V::Triggers => matches!(kind, RequestKind::OrderTriggers { .. }),
        V::Arrange => matches!(kind, RequestKind::DistributeCards { .. }),
        V::Search => matches!(kind, RequestKind::SearchLibrary { .. }),
        V::Replace => matches!(kind, RequestKind::ChooseReplacement { .. } | RequestKind::OrderReplacementOccurrences { .. }),
        V::Name => matches!(kind, RequestKind::ChooseName { .. } | RequestKind::ChooseModes { .. }),
        _ => false,
    }
}

fn kind_name(kind: &RequestKind) -> &'static str {
    match kind {
        RequestKind::ChooseCostPayment { .. } => "ChooseCostPayment",
        RequestKind::Priority { .. } => "Priority",
        RequestKind::PayCosts { .. } => "PayCosts",
        RequestKind::UnlessPays { .. } => "UnlessPays",
        RequestKind::ActivateManaAbility { .. } => "ActivateManaAbility",
        RequestKind::ChooseCards { .. } => "ChooseCards",
        RequestKind::ChooseTarget { .. } => "ChooseTarget",
        RequestKind::ChooseModes { .. } => "ChooseModes",
        RequestKind::ChooseColors { .. } => "ChooseColors",
        RequestKind::May { .. } => "May",
        RequestKind::ChoosePlayer { .. } => "ChoosePlayer",
        RequestKind::TapToReduce { .. } => "TapToReduce",
        RequestKind::RemoveCounters { .. } => "RemoveCounters",
        RequestKind::DeclareAttackers { .. } => "DeclareAttackers",
        RequestKind::DeclareBlockers { .. } => "DeclareBlockers",
        RequestKind::AssignCombatDamage { .. } => "AssignCombatDamage",
        RequestKind::DiscardToHandSize { .. } => "DiscardToHandSize",
        RequestKind::Mulligan { .. } => "Mulligan",
        RequestKind::ChooseStartingPlayer { .. } => "ChooseStartingPlayer",
        RequestKind::OrderTriggers { .. } => "OrderTriggers",
        RequestKind::DistributeCards { .. } => "DistributeCards",
        RequestKind::SearchLibrary { .. } => "SearchLibrary",
        RequestKind::ChooseReplacement { .. } => "ChooseReplacement",
        RequestKind::OrderReplacementOccurrences { .. } => "OrderReplacementOccurrences",
        RequestKind::ChooseName { .. } => "ChooseName",
        RequestKind::ChooseSubtype { .. } => "ChooseSubtype",
        RequestKind::ChooseNumber { .. } => "ChooseNumber",
        RequestKind::ChooseDividedTargets { .. } => "ChooseDividedTargets",
    }
}

impl<'s> Run<'s> {
    fn current(&self) -> Option<&'s ScriptStep> {
        self.script.steps.get(self.cursor)
    }

    fn turn(&self) -> u32 {
        self.game.state.turn.number
    }

    fn next(&mut self) {
        self.cursor += 1;
        self.since = self.turn().max(1);
    }

    fn failure(&self, message: String) -> ScriptFailure {
        let mut report = format!("{}: {message}\n", self.script.name);
        if let Some(r) = self.game.pending() {
            report.push_str(&format!("\nOutstanding: {} asked {}\n", bot(r.player), self.describe_request(r)));
        }
        report.push_str("\nTrace:\n");
        for line in self.trace.iter().rev().take(40).rev() {
            report.push_str(&format!("  {line}\n"));
        }
        if !self.watch.brief {
            report.push_str("\nState:\n");
            report.push_str(&StateDump::of(&self.game).render());
        }
        ScriptFailure { message, report }
    }

    fn describe_request(&self, r: &Request) -> String {
        let g = &self.game;
        let name = |id: ObjectId| g.known_name(id).to_string();
        match &r.kind {
            RequestKind::Priority { options } | RequestKind::PayCosts { options, .. } | RequestKind::UnlessPays { options, .. }
            | RequestKind::ActivateManaAbility { options, .. } => {
                let list: Vec<String> = options
                    .iter()
                    .map(|o| {
                        let src = o.source.map(name).unwrap_or_default();
                        let desc = describe(g.cards, &g.state, &g.log, o);
                        format!("{:?} {src} #{} {desc}{}", o.kind, o.index, o.mana.map(|m| format!(" {m:?}")).unwrap_or_default())
                    })
                    .collect();
                let detail = match &r.kind {
                    RequestKind::PayCosts { mana_abilities, announcing, .. } => format!(" mana_abilities={mana_abilities} announcing={announcing}"),
                    _ => String::new(),
                };
                format!("{}{detail} [{}]", kind_name(&r.kind), list.join(" | "))
            }
            RequestKind::ChooseCards { rule, .. } => {
                let words: String = rule.words(&|id| self.game.cards.get(CardId(id as u16)).name.to_string()).iter().map(|w| format!(" {w}")).collect();
                let eligible = first_choices(g, r);
                format!("ChooseCards {} of [{}]{words}", count_words(rule.count), eligible.iter().map(|&i| name(i)).collect::<Vec<_>>().join(", "))
            }
            RequestKind::ChooseTarget { candidates, least, count, label, .. } => {
                let list: Vec<String> = candidates
                    .iter()
                    .map(|t| match *t {
                        Target::Player(p) => bot(p),
                        Target::Object(id) => format!("{}.{:?}.{}", bot(self.holder(id)), g.state.obj(id).zone.kind(), name(id)),
                        Target::Ability(serial) => format!("ability #{serial}"),
                        Target::None => "nothing".to_string(),
                    })
                    .collect();
                format!("ChooseTarget {least} to {count} of [{}]: {label}", list.join("; "))
            }
            RequestKind::RemoveCounters { pools, total, up_to, .. } => {
                let list: Vec<String> = pools.iter().map(|p| format!("{}: {} {}", name(p.object), p.kind.token(), p.count)).collect();
                let up_to = if *up_to { "up to " } else { "" };
                format!("RemoveCounters {up_to}{total} from among [{}]", list.join("; "))
            }
            other => format!("{} {other:?}", kind_name(other)),
        }
    }

    fn deliver(&mut self, request: &Request, answer: Answer, step: Option<&ActionStep>) -> R<()> {
        let who = bot(request.player);
        match step {
            Some(s) => self.trace.push(format!("T{} {}: line {} {}", self.turn(), who, s.line, s.text)),
            None => {
                if !matches!(answer, Answer::Pass) {
                    self.trace.push(format!("T{} {}: (default) {answer:?} to {}", self.turn(), who, kind_name(&request.kind)));
                }
            }
        }
        let noted = Undo::<()>::before(&self.game, request.player, &answer);
        self.before = self.window();
        // Counted after the window it opens: the answer to the line above a refusal is part of that refusal's window.
        if asks_beyond_mana(&request.kind) {
            self.questions += 1;
        }
        match self.game.answer(request.id, request.player, answer.clone()) {
            // `~`: the engine had to refuse it.
            Ok(()) if step.is_some_and(|s| s.refused) => {
                let s = step.expect("a refused line");
                fail(format!("line {}: {} must be refused, and the engine took it", s.line, s.text))
            }
            Ok(()) => {
                let kept = noted.is_mana().then_some(());
                self.undo.track(&self.game, noted, kept);
                // Taken back (CR 734.1): the cast or activation under way is over, though its player's priority is still to come.
                if (answer == Answer::Cancel || matches!(&answer, Answer::Act(a) if a.kind == ActionKind::CancelCasting))
                    && let Some(casting) = self.casting.as_mut()
                    && casting.player == request.player
                {
                    casting.cancelled = true;
                }
                Ok(())
            }
            // Refused, and for the reason a `~` line is about - a required cast's search refusing an answer an attempt has
            // already failed by (`Game::answer`) - not for being no answer to the question at all (a malformed or illegal
            // one, which `validate` refuses), which would let a wrong line look right.
            Err(Rejected(why)) if step.is_some_and(|s| s.refused) => {
                let s = step.expect("a refused line");
                if !why.contains("can't complete the cast") {
                    return fail(format!("line {}: {} was refused, but not as an answer a failed attempt has used: {why}", s.line, s.text));
                }
                self.trace.push(format!("T{} {}: line {} refused: {why}", self.turn(), who, s.line));
                Ok(())
            }
            Err(Rejected(why)) => match step {
                Some(s) => fail(format!("line {}: the engine refused {}: {why}", s.line, s.text)),
                None => fail(format!("the engine refused {who}'s unscripted answer ({answer:?}): {why}")),
            },
        }
    }

    fn play(&mut self) -> R<()> {
        match self.play_until(&[])? {
            Stop::Done => Ok(()),
            _ => unreachable!("no player is driven"),
        }
    }

    /// Plays on, answering for every player but the `driven` ones, until the script ends, a driven player is asked (its
    /// intention held in `asked` until [`Run::answered`]), or, with a player driven, a check of what a client shows comes up.
    fn play_until(&mut self, driven: &[PlayerId]) -> R<Stop<'s>> {
        let mut asks = 0;
        loop {
            // Ordinary casts finish their already-funded, automatic payment before a post-action assertion: a seat with
            // auto-mana is asked no window its pool covers (`mana_activation_window`, #3838), and the mana is assigned here.
            let completing_cost_mana = self.game.pending().is_some_and(|r| self.completes_cost_mana(r));
            // So does the sacrifice an activation's `Sacrifice:` names (`carried_sacrifice`).
            let completing_sacrifice = self.game.pending().is_some_and(|r| self.carries_sacrifice(r));
            if !completing_cost_mana && !completing_sacrifice {
                if let Some(check) = self.run_checks(!driven.is_empty())? {
                    return Ok(Stop::Check(check));
                }
            }
            // A refusal's window opens where the game stood before the answer that brought the cursor to it - or, written
            // straight after another refusal (checks between), where that one's opened: they are judged together.
            if matches!(self.current(), Some(ScriptStep::Refused { .. })) && self.refusal.as_ref().is_none_or(|(at, _)| *at != self.cursor) {
                let window = match &self.refusal {
                    Some((at, window))
                        if *at < self.cursor
                            && self.script.steps[*at + 1..self.cursor].iter().all(|s| matches!(s, ScriptStep::Refused { .. } | ScriptStep::Check { .. })) =>
                    {
                        window.clone()
                    }
                    _ => self.before.clone(),
                };
                self.refusal = Some((self.cursor, window));
            }
            if self.game.is_over() {
                // A bare refusal of a kind of question still waiting for its player's next priority holds as the game ends:
                // nothing more is asked (CR 104.1). Its window must still have held a point where it could have been asked, and
                // the game's end must have cut off nothing that would have come before that priority: it ends as state-based
                // actions are checked (CR 704.3, 104.4), before the abilities that triggered are put on the stack (CR 117.5) -
                // so with a trigger pending, a spell or ability on the stack, or a resolution under way (an effect that wins
                // the game ends it mid-resolution, CR 104.1) the question the refusal means was never reached.
                if let Some(ScriptStep::Refused { action, line, text }) = self.current()
                    && bare_refusal(action)
                {
                    let s = &self.game.state;
                    if !s.triggers.is_empty() || !s.stack.is_empty() || s.agenda.iter().any(|f| matches!(f.kind, FrameKind::Resolve { .. })) {
                        return fail(format!(
                            "line {line}: {text} proves nothing: the game ended with {} still to come, which could have asked {} that; nothing more is asked once the game is over",
                            if !s.triggers.is_empty() { "a triggered ability" } else if !s.stack.is_empty() { "a spell or ability on the stack" } else { "a resolution" },
                            bot(player_of(action.bot))
                        ));
                    }
                    if !self.could_have_asked(action.verb, player_of(action.bot)) {
                        return fail(format!(
                            "line {line}: {text} proves nothing: nothing since the line above it could have asked {} that before the game ended",
                            bot(player_of(action.bot))
                        ));
                    }
                    self.next();
                    continue;
                }
                if let Some(step) = self.current() {
                    return fail(format!("the game ended before line {}: {}", step.line(), step.text()));
                }
                self.end_casting()?;
                return Ok(Stop::Done);
            }
            asks += 1;
            if asks > ASK_LIMIT {
                return fail("the game went on too long: looping?");
            }
            let Some(request) = self.game.pending().cloned() else {
                return fail("the engine stopped with nothing to ask and the game not over");
            };

            let stack_empty = self.game.state.stack.is_empty();
            if self.current().is_none()
                && self.casting.is_none()
                && self.colors.is_none()
                && stack_empty
                && matches!(request.kind, RequestKind::Priority { .. })
            {
                return Ok(Stop::Done);
            }

            if self.watch.next
                && self.current().is_none()
                && !matches!(request.kind, RequestKind::Priority { .. } | RequestKind::PayCosts { .. })
            {
                return fail(format!(
                    "--next: every line has been played, and the next question is {}'s {} (the default would answer it)",
                    bot(request.player),
                    kind_name(&request.kind)
                ));
            }

            if let Some(ScriptStep::Handover(h)) = self.current()
                && self.waiting(h, &request)
            {
                self.handed_over = true;
                let at = h.line;
                self.next();
                // The script stops here: a line after the handover would never be played, nor a check after it judged.
                if let Some(step) = self.current() {
                    return fail(format!("line {}: {} is never played: the script hands the position over at line {at}", step.line(), step.text()));
                }
                return Ok(Stop::Done);
            }

            // `Bot3.Concede`: the player concedes at once, whoever is asked (CR 104.3a: a player may concede the game at any time),
            // and the question outstanding is asked again, of the players still in the game.
            if let Some(ScriptStep::Action(step)) = self.current()
                && step.verb == ScriptVerb::Concede
            {
                let (who, line, text) = (player_of(step.bot), step.line, step.text.clone());
                if self.game.state.player(who).lost {
                    return fail(format!("line {line}: {text}: the player has already left the game"));
                }
                self.trace.push(format!("T{} {}: line {line} {text}", self.turn(), bot(who)));
                self.game.concede(who);
                self.next();
                continue;
            }

            // `! Bot1.Accept`, `! Bot1.Choose`, a bare `! Bot1.Target` or `! Bot2.Block`...: the player is not asked that kind of question
            // before their next priority (a bare Block: no block is possible, so the declaration is never asked for).
            if let Some(ScriptStep::Refused { action, line, text }) = self.current()
                && bare_refusal(action)
                && request.player == player_of(action.bot)
                && !(action.verb == ScriptVerb::Choose && action.named("Cost").is_none()
                    && action.positional().next().is_none() && !action.text.contains('(')
                    && matches!(request.kind, RequestKind::ChooseCostPayment { .. }))
            {
                // Judged at the player's next priority, or at the question to them the line after it answers (a sacrifice
                // chosen in the resolution whose "may" the refusal says is not asked), whichever comes first.
                let answered_next = matches!(
                    self.script.steps.get(self.cursor + 1),
                    Some(ScriptStep::Action(next)) if player_of(next.bot) == request.player && answers(next.verb, &request.kind)
                );
                match request.kind {
                    ref k if answers(action.verb, k) => return fail(format!("line {line} says {text}, but the player was asked that question")),
                    ref k if matches!(k, RequestKind::Priority { .. }) || answered_next => {
                        if !self.could_have_asked(action.verb, request.player) {
                            return fail(format!(
                                "line {line}: {text} proves nothing: nothing since the line above it could have asked {} that (nothing resolved or left the stack, no step ended, nothing was cast, activated or played); pass priority first, or wait for the step it means",
                                bot(request.player)
                            ));
                        }
                        if action.verb == ScriptVerb::Choose
                            && matches!(request.kind, RequestKind::Priority { .. })
                            && let Some(waiting) = self.waits_on_stack()
                        {
                            return fail(format!(
                                "line {line}: {text} proves nothing: {waiting} is still on the stack, and the choice it would ask comes as it resolves, after this priority; nothing before it could have asked {} to choose cards (a land played, a spell or ability whose cost is mana alone). Pass priority first - a `Pass` line for each player, in turn, who has priority before it resolves - so that it resolves before the refusal is judged",
                                bot(request.player)
                            ));
                        }
                        self.next();
                        continue;
                    }
                    _ => {}
                }
            }

            // A player who has lost has left the game and is asked nothing, priority included (CR 800.4a): the refusal of a
            // question to them holds once the stack they might have been asked about has emptied, with no such question put.
            if let Some(ScriptStep::Refused { action, .. }) = self.current()
                && action.verb.is_question()
                && (action.verb != ScriptVerb::Search || bare_refusal(action))
                && self.game.state.player(player_of(action.bot)).lost
                && stack_empty
                && matches!(request.kind, RequestKind::Priority { .. })
            {
                self.next();
                continue;
            }

            // `! Bot2.Block(Blocker > Attacker)` when the declare-blockers question never came: an effect (Headliner Scarlett's) left
            // the defender no legal block at all, so the engine asks nothing. The refusal holds if, with priority in the
            // declare-blockers step, the blocker is an untapped creature of that player, the attacker is attacking that player,
            // and no block was made.
            if let Some(ScriptStep::Refused { action, line, text }) = self.current()
                && matches!(action.verb, ScriptVerb::Block)
                && matches!(request.kind, RequestKind::Priority { .. })
                && self.game.state.turn.step() == Step::DeclareBlockers
            {
                self.check_block_never_asked(action, *line, text)?;
                self.next();
                continue;
            }

            // `! Bot1.Hand.Fire Covenant.Cast(X: 6)` after the cast that announces X: X cannot be announced as 6. The refusal
            // holds if the question refuses 6 - short of the most it lets be announced (life to pay, creatures to sacrifice), or
            // under the least (an X that can't be 0) - and fails if 6 could be. The card announcing must be the one named, or the
            // refusal proves nothing.
            if let Some(ScriptStep::Refused { action, line, text }) = self.current()
                && matches!(action.verb, ScriptVerb::Cast | ScriptVerb::Activate)
                && let Some(wanted) = action.named("X").or_else(|| action.named("Kicked"))
                && request.player == player_of(action.bot)
                && let RequestKind::PayCosts { announcing: true, source, most, least, x_cost, loyalty, governs, .. } = &request.kind
            {
                let Ok(wanted) = wanted.trim().parse::<u32>() else { return fail(format!("line {line}: {wanted} is not a number")) };
                if !action.card.as_deref().is_some_and(|card| self.game.known_name(*source).eq_ignore_ascii_case(card)) {
                    return fail(format!("line {line}: {text} proves nothing: {} is the one announcing X", self.game.known_name(*source)));
                }
                if check_answer(&self.game, &request, &Answer::Announce(wanted)).is_ok() {
                    // An X paid in mana, a loyalty cost's or one that governs something else; else how many times a kicker
                    // (multikicker, replicate) cost is paid (`announce_x`).
                    let counted = if x_cost.is_some() || *loyalty || !governs.is_empty() { "X" } else { "the number of times its kicker or replicate cost is paid" };
                    return fail(format!("line {line} says {text} must not be allowed, but {counted} could be announced from {least} to {most}"));
                }
                self.next();
                continue;
            }

            // The same refusal after a cast or activation that announces nothing at all (CR 107.3b: X is 0 for a spell cast
            // without paying its mana cost; a kicker its cost has no way to pay; a cost with no {X}): its player's next
            // priority comes with the line that began it still under way - not taken back - and nothing announced, so that
            // number can't have been. Written there and naming the same cast (its card, zone, copy and `Ability:`), it is about
            // that cast's number, not another copy of the card that may still be cast; one that differs is an ordinary refusal.
            if let Some(ScriptStep::Refused { action, .. }) = self.current()
                && matches!(action.verb, ScriptVerb::Cast | ScriptVerb::Activate)
                && action.named("X").or_else(|| action.named("Kicked")).is_some()
                && request.player == player_of(action.bot)
                && matches!(request.kind, RequestKind::Priority { .. })
                && let Some(Casting { player, step: Some(began), announced: false, cancelled: false, .. }) = &self.casting
                && *player == request.player
                && same_cast(began, action)
            {
                self.next();
                continue;
            }

            // `! Bot1.PayCost(Times: 4)`: at the player's next question to pay a cost up to a number of times (CR 603.12a), that
            // number can't be chosen - it is past the most the question allows.
            if let Some(ScriptStep::Refused { action, line, text }) = self.current()
                && matches!(action.verb, ScriptVerb::PayCost)
                && request.player == player_of(action.bot)
                && let RequestKind::UnlessPays { times, .. } = &request.kind
                && let Some(wanted) = times_of(action)?
            {
                let Some(most) = times else { return fail(format!("line {line}: {text}: the question is not of a number of times")) };
                if wanted >= 1 && wanted <= *most {
                    return fail(format!("line {line} says {text} must not be allowed, but the cost may be paid up to {most} times"));
                }
                self.next();
                continue;
            }

            // `! Bot1.PayCost(X: 1)`: that X cannot be chosen at this payment. A fixed cost offers no X choice even when
            // paying it is offered. Probe the actual increment/decrement options on a fork, leaving this question intact.
            if let Some(ScriptStep::Refused { action, line, text }) = self.current()
                && matches!(action.verb, ScriptVerb::PayCost)
                && request.player == player_of(action.bot)
                && let RequestKind::UnlessPays { times, .. } = &request.kind
                && let Some(wanted) = x_of(action)?
            {
                if times.is_some() {
                    return fail(format!("line {line}: {text}: the question chooses a number of times, not X"));
                }
                if payment_x_can_be_chosen(&self.game, wanted)? {
                    return fail(format!("line {line} says {text} must not be allowed, but X can be chosen as {wanted}"));
                }
                self.next();
                continue;
            }

            // `~ Bot1.PayCost(X: 3)`: X is raised (or lowered) toward 3 a step at a time, as `PayCost(X: 3)` moves it, until the
            // payment offers no step further - X can't be 3, past the bound the text gives it (CR 107.3f) - and the payment is
            // asked again where X stopped, for the next line: a check of what the stepper shows there, the X paid. Fails if X
            // reaches 3. The steps themselves are `intend`'s, as for `PayCost(X: 3)`, so a driven seat clicks each one.
            if let Some(ScriptStep::Action(step)) = self.current()
                && step.refused
                && step.verb == ScriptVerb::PayCost
                && request.player == player_of(step.bot)
                && let RequestKind::UnlessPays { options, x, times: None, .. } = &request.kind
                && let Some(wanted) = x_of(step)?
            {
                let (line, text) = (step.line, &step.text);
                let Some(x) = *x else { return fail(format!("line {line}: {text}: the question does not choose X")) };
                if x == wanted {
                    return fail(format!("line {line}: {text} must be refused, but X can be chosen as {wanted}"));
                }
                let toward = if wanted > x { ActionKind::IncreaseX } else { ActionKind::DecreaseX };
                if !options.iter().any(|option| option.kind == toward) {
                    self.trace.push(format!("T{} {}: line {line} refused: X stops at {x}", self.turn(), bot(request.player)));
                    self.next();
                    continue;
                }
            }

            // `! Bot1.PayCost(Delve: 1)`: once the cards the cast's `Delve:` named are exiled, the payment offers no further graveyard
            // card to exile (CR 702.66a, 601.2f-h: no more than the cards in the graveyard, no more than the generic mana the spell
            // owes). It is judged at the player's next payment or priority: a card offered there fails it, and a payment that is
            // done, or asks for mana alone, holds it.
            if let Some(ScriptStep::Refused { action, line, text }) = self.current()
                && matches!(action.verb, ScriptVerb::PayCost)
                && request.player == player_of(action.bot)
                && let Some(count) = action.named("Delve")
                && matches!(request.kind, RequestKind::PayCosts { .. } | RequestKind::Priority { .. })
                && let Some(casting) = &self.casting
                && casting.player == request.player
                && casting.plan.delve == 0
                // After a cast that names none, not in the window for mana abilities or the announcement before it.
                && (casting.delving || !matches!(request.kind, RequestKind::PayCosts { mana_abilities: true, .. } | RequestKind::PayCosts { announcing: true, .. }))
            {
                if !matches!(count.trim().parse::<u32>(), Ok(n) if n >= 1) {
                    return fail(format!("line {line}: {text}: `Delve: {count}` is not a number of cards of one or more"));
                }
                // After a cast that names no `Delve:` cards, it says the payment offers no graveyard card to exile at all (an
                // opponent's spell, which a "spells you cast have delve" does not reach): judged where the mana is paid, after
                // the window for mana abilities (CR 601.2g-h), which offers none in any case.
                if !casting.delving && matches!(request.kind, RequestKind::Priority { .. }) {
                    return fail(format!(
                        "line {line}: {text} proves nothing: the cast before it names no `Delve:` cards, and its payment asked nothing after the window for mana abilities; give its player mana to choose among"
                    ));
                }
                // Delve could have nothing to offer there anyway: no card in the graveyard but the spell itself, or no generic
                // mana owed (CR 702.66a), which says nothing of whether the spell has delve.
                if !casting.delving
                    && let RequestKind::PayCosts { source, remaining, .. } = &request.kind
                {
                    let graveyard = self.game.state.zone(Zone::graveyard(request.player)).iter().any(|&id| id != *source);
                    if !graveyard || remaining.generic == 0 {
                        return fail(format!(
                            "line {line}: {text} proves nothing: {}, so delve would offer nothing to exile either way",
                            if graveyard { "the payment owes no generic mana" } else { "the player's graveyard holds no card to exile" }
                        ));
                    }
                }
                if let RequestKind::PayCosts { options, .. } = &request.kind
                    && options.iter().any(|o| o.kind == ActionKind::ExileToPay)
                {
                    return fail(format!("line {line} says {text} must not be offered, but another graveyard card may be exiled to pay"));
                }
                self.next();
                continue;
            }

            // `! Bot1.PayCost(Mana: short)`: the payment of the cast or activation under way can't be finished from what its player
            // has (CR 601.2g-h): judged at their next payment question past the announcement, by trying on a fork every way of
            // answering it but taking it back (`payment_finishable`). Its player's priority coming first fails it: a payment the
            // pool makes one way is made without a question, so it could be finished. At an "unless pays" question it is the
            // bare refusal below.
            if let Some(ScriptStep::Refused { action, line, text }) = self.current()
                && matches!(action.verb, ScriptVerb::PayCost)
                && let Some(value) = action.named("Mana")
                && request.player == player_of(action.bot)
                && matches!(request.kind, RequestKind::PayCosts { announcing: false, .. } | RequestKind::Priority { .. })
            {
                if !value.trim().eq_ignore_ascii_case("short") {
                    return fail(format!("line {line}: {text}: `Mana: {value}` - the only value is `Mana: short`"));
                }
                let who = bot(request.player);
                let RequestKind::PayCosts { options, source, remaining, .. } = &request.kind else {
                    return fail(format!(
                        "line {line} says {text}, but {who} was asked no payment before their priority: a payment the pool makes one way is made without asking, so it was finished, or there was none. Write it right after the cast or activation (and its `Choose(Confirm X)`), where the payment is asked"
                    ));
                };
                let abilities: Vec<String> = options.iter().filter(|o| o.kind == ActionKind::ActivateAbility).filter_map(|o| o.source).map(|s| self.game.known_name(s).to_string()).collect();
                if !abilities.is_empty() {
                    return fail(format!(
                        "line {line}: {text} is judged by what the pool and the payment's other ways (convoke, delve, improvise) can pay, but {who} may still activate mana abilities here ({}); activate before the cast what the payment is to have, so that the window offers none",
                        abilities.join(", ")
                    ));
                }
                match payment_finishable(&self.game, &request) {
                    Ok(false) => {
                        self.next();
                        continue;
                    }
                    Ok(true) => {
                        return fail(format!(
                            "line {line} says {text}, but the payment for {} can be finished: what it still owes, {remaining}, can be paid with what {who} has",
                            self.game.known_name(*source)
                        ));
                    }
                    Err(why) => return fail(format!("line {line}: {text} can't be judged: {why}")),
                }
            }

            // `! Bot1.PayCost`: at the player's next "unless pays" question, paying is not among the options.
            if let Some(ScriptStep::Refused { action, line, text }) = self.current()
                && matches!(action.verb, ScriptVerb::PayCost)
                && request.player == player_of(action.bot)
                && let RequestKind::UnlessPays { options, .. } = &request.kind
            {
                if options.iter().any(|o| o.kind == ActionKind::PayCost) {
                    return fail(format!("line {line} says {text} must not be offered, but it is"));
                }
                self.next();
                continue;
            }

            // `! Bot2.PayCost(X: 3)` where the X of a cast is announced: it is outside what may be announced.
            if let Some(ScriptStep::Refused { action, line, text }) = self.current()
                && matches!(action.verb, ScriptVerb::PayCost)
                && let Some(n) = action.named("X").and_then(|x| x.parse::<u32>().ok())
                && request.player == player_of(action.bot)
                && let RequestKind::PayCosts { announcing: true, assist: AssistStep::None, least, most, .. } = &request.kind
            {
                if (*least..=*most).contains(&n) {
                    return fail(format!("line {line} says {text} must not be offered, but X may be announced from {least} to {most}"));
                }
                self.next();
                continue;
            }

            // A `! Bot1.PayCost` of an "unless pays" question - bare, `X:` or `Times:` - that meets the payment of a cast, an
            // activation or a cost to attack or block first would judge nothing there: that payment offers no `PayCost` to
            // refuse, so the refusal would hold whatever the rules say. It fails, saying which form says what it means.
            if let Some(ScriptStep::Refused { action, line, text }) = self.current()
                && matches!(action.verb, ScriptVerb::PayCost)
                && action.named("Delve").is_none()
                && action.named("Mana").is_none()
                && request.player == player_of(action.bot)
                && let RequestKind::PayCosts { source, attackers, blockers, .. } = &request.kind
            {
                let who = bot(request.player);
                let what = if !attackers.is_empty() {
                    "the cost to attack".to_string()
                } else if blockers.is_some() {
                    "the cost to block".to_string()
                } else {
                    format!("the cast or activation of {}", self.game.known_name(*source))
                };
                return fail(format!(
                    "line {line}: {text} proves nothing: it judges {who}'s next \"unless pays\" question, but {who} was asked first to pay for {what}, which it does not judge. Write it after that payment, where the spell or ability that asks \"unless pays\" resolves (after the passes that resolve it); to say this payment can't be finished, write `! {who}.PayCost(Mana: short)`"
                ));
            }

            // A refusal naming a cost operation tests the actual component menu, not an effect's object question.
            if let Some(ScriptStep::Refused { action, line, text }) = self.current()
                && action.verb == ScriptVerb::Choose && request.player == player_of(action.bot)
                && let RequestKind::ChooseCostPayment { choices, .. } = &request.kind
                && let Some(number) = action.named("Cost")
            {
                let index = number.parse::<usize>().ok().and_then(|n| n.checked_sub(1))
                    .ok_or_else(|| Fail(format!("line {line}: Cost must be a positive cost number")))?;
                if index < choices.len() {
                    return fail(format!("line {line} says {text} must not be offered, but it is"));
                }
                self.next();
                continue;
            }

            if let Some(ScriptStep::Refused { action, line, text }) = self.current()
                && action.verb == ScriptVerb::Choose && request.player == player_of(action.bot)
                && let RequestKind::ChooseCostPayment { choices, .. } = &request.kind
                && let Some(spec) = action.positional().next()
                && choices.iter().any(|choice| choice.label.eq_ignore_ascii_case(spec)
                    || choice.label.split(" — ").next().is_some_and(|label| label.eq_ignore_ascii_case(spec)))
            {
                return fail(format!("line {line} says {text} must not be offered, but it is"));
            }

            // `! Bot1.Undo`: at the player's next priority or payment, there is no mana ability to take back.
            if let Some(ScriptStep::Refused { action, line, text }) = self.current()
                && matches!(action.verb, ScriptVerb::Undo)
                && request.player == player_of(action.bot)
                && answers(action.verb, &request.kind)
            {
                if let Some(source) = self.undo.offered(request.player) {
                    return fail(format!("line {line} says {text}, but {}'s mana ability may be taken back", self.game.known_name(source)));
                }
                self.next();
                continue;
            }

            // `! Bot1.Cancel`: at the player's next question, the spell or ability under way may not be taken back (CR 734.1).
            if let Some(ScriptStep::Refused { action, line, text }) = self.current()
                && matches!(action.verb, ScriptVerb::Cancel)
                && request.player == player_of(action.bot)
            {
                let offered = request.may_cancel
                    || matches!(&request.kind, RequestKind::PayCosts { options, .. } if options.iter().any(|o| o.kind == ActionKind::CancelCasting));
                if offered {
                    return fail(format!("line {line} says {text}, but the question may be cancelled"));
                }
                self.next();
                continue;
            }

            if let Some(ScriptStep::Refused { action, line, text }) = self.current()
                && request.player == player_of(action.bot)
                && !(action.verb == ScriptVerb::PayCost && action.named("Delve").is_some())
                // `! Bot1.PayCost(Mana: short)` waits past the announcement for the payment it is judged at (above).
                && !(action.verb == ScriptVerb::PayCost && action.named("Mana").is_some())
                && (answers(action.verb, &request.kind) || self.refused_at_payment(action, &request.kind))
                && !(action.verb == ScriptVerb::Choose && action.named("Cost").is_none()
                    && action.positional().next().is_none() && !action.text.contains('(')
                    && matches!(request.kind, RequestKind::ChooseCostPayment { .. }))
            {
                if let RequestKind::Priority { options } | RequestKind::PayCosts { options, .. } | RequestKind::UnlessPays { options, .. }
                    | RequestKind::ActivateManaAbility { options, .. } = &request.kind {
                    if let Some(absent) = self.absent_source(action) {
                        return fail(format!(
                            "line {line}: {text} proves nothing: {absent}, so nothing it names could be offered whatever the rules say. Judge it where the card is (a spell resolves once its caster passes priority, `{}.Pass`); to show a card is not in a zone, check the zone (`? {}.Graveyard = ...`)",
                            bot(request.player),
                            bot(request.player)
                        ));
                    }
                    let short = match action.named("Mana") {
                        None => false,
                        Some(v) if v.trim().eq_ignore_ascii_case("short") => true,
                        Some(v) => return fail(format!("line {line}: {text}: `Mana: {v}` - the only value is `Mana: short`")),
                    };
                    let cost_short = match action.named("Cost") {
                        None => false,
                        Some(v) if v.trim().eq_ignore_ascii_case("short") => true,
                        Some(v) => return fail(format!("line {line}: {text}: `Cost: {v}` - the only value is `Cost: short`")),
                    };
                    // A play the rules let be begun is offered whatever it costs (the owner's decision of 2026-12-14): one that
                    // can't be paid for is tried and cancelled. A refusal that says so (`Mana: short`, or `Cost: short` for a
                    // part that isn't mana: a sacrifice, life, a tap) holds where it is offered and looks unpayable
                    // (`looks_payable`, the naive guess a client lights plays up by); any other, where it is not offered at all.
                    let found = self.refused_offered(action, *line, text, options)?;
                    let advice = Advice::new(&self.game);
                    let looks = |o: &ActionOption| looks_payable(&advice, request.player, o);
                    if short || cost_short {
                        // At a payment, the mana abilities offered are those that may help pay it (CR 601.2g): one that can't is
                        // not offered there, which the line may say.
                        if found.is_empty() && matches!(request.kind, RequestKind::Priority { .. }) {
                            return fail(format!("line {line}: {text} says it can't be paid for, but it is not offered at all: a play the rules let be begun is offered whatever it costs, so it is not refused for its cost"));
                        }
                        if found.iter().any(|o| looks(o)) {
                            return fail(format!("line {line}: {text} says it can't be paid for, but it looks payable"));
                        }
                    } else if !found.is_empty() {
                        // Offered, and looks unpayable: refused for its cost, which the line must say.
                        if !found.iter().any(|o| looks(o)) {
                            return fail(format!("line {line} says {text} must not be offered, but it is, and looks unpayable: a play is offered whatever it costs; if its cost is what the line tests, say `Mana: short` or `Cost: short`"));
                        }
                        return fail(format!("line {line} says {text} must not be offered, but it is"));
                    }
                    // A refusal that holds only for want of mana must say so (`Mana: short`), and is judged by it - looking
                    // unpayable now, and payable with mana to spare. Any other must still hold with mana to spare.
                    if !matches!(action.verb, ScriptVerb::Play) && !cost_short {
                        // Mana to spare changes affordability, not timing: after 601.2g the payer cannot activate
                        // another mana ability, even if it would be affordable with a larger pool.
                        let with_spare = match request.kind {
                            RequestKind::Priority { .. } => options_with_mana_to_spare(&self.game, request.player),
                            RequestKind::PayCosts { mana_abilities: false, .. } => Vec::new(),
                            _ => payment_mana_options_with_mana_to_spare(&self.game, request.player),
                        };
                        let spare = self.refused_offered(action, *line, text, &with_spare)?;
                        if short && !spare.iter().any(|o| looks_payable_with_mana_to_spare(&self.game, request.player, o)) {
                            return fail(format!("line {line}: {text} says `Mana: short`, but it does not look payable even with mana to spare"));
                        }
                        if !short && !spare.is_empty() {
                            return fail(format!(
                                "line {line}: {text} proves nothing: it is not offered only because {} cannot pay for it; give them the mana, or say `Mana: short` if the cost is what it tests",
                                bot(request.player)
                            ));
                        }
                    }
                }
                self.check_refused_declaration(action, *line, text, &request)?;
                self.next();
                continue;
            }

            self.fail_if_stuck()?;

            if let Some(ScriptStep::Wait(w)) = self.current()
                && !completing_cost_mana
                && self.reached(w)
            {
                // A line written under a step header waits from the step's beginning (or the latest answer, if later): what
                // happened before it is no part of the window of a refusal written there.
                if let Some(began) = self.game.log.iter().rposition(|r| matches!(r.event, Event::StepBegan { .. }))
                    && began >= self.before.log
                {
                    self.before = Window { log: began, header: true, ..self.window() };
                }
                self.next();
                continue;
            }

            // A driven seat answers for a player it controls (CR 724.5).
            if driven.contains(&self.game.state.player_controller(request.player)) {
                let decision = self.intend(&request)?;
                self.asked = Some((request.clone(), decision));
                return Ok(Stop::Asked(request));
            }
            self.decide(&request)?;
        }
    }

    /// Runs the checks under the cursor. A check of what a client shows is handed out when a client is watching
    /// (`watched`) and skipped when none is.
    fn run_checks(&mut self, watched: bool) -> R<Option<&'s Expectation>> {
        while let Some(ScriptStep::Check { expectation, .. }) = self.current() {
            if expectation.is_client() {
                self.next();
                if watched {
                    return Ok(Some(expectation));
                }
                continue;
            }
            let dump = StateDump::of(&self.game);
            let mismatches = dump.mismatches(std::slice::from_ref(expectation), &crate::dump::object_name(self.game.cards));
            if let Some(m) = mismatches.first() {
                return fail(format!("a check did not hold: {m}"));
            }
            self.next();
        }
        Ok(None)
    }

    fn waiting(&self, h: &HandoverStep, request: &Request) -> bool {
        match h.verb {
            None => true,
            Some(verb) => (h.bot == 0 || request.player == player_of(h.bot)) && answers(verb, &request.kind),
        }
    }

    fn reached(&self, w: &WaitStep) -> bool {
        let t = &self.game.state.turn;
        t.active == player_of(w.bot) && t.step() == engine_step(w.step) && w.turn.is_none_or(|n| n == t.number)
    }

    fn fail_if_stuck(&self) -> R<()> {
        let turn = self.turn();
        match self.current() {
            Some(ScriptStep::Wait(w)) => {
                if let Some(t) = w.turn {
                    if turn > t {
                        return fail(format!("turn {t} went by without reaching line {}: {}", w.line, w.text));
                    }
                } else if turn > self.since + TURNS_TO_WAIT {
                    return fail(format!("line {} was not reached in {TURNS_TO_WAIT} turns: {}", w.line, w.text));
                }
            }
            Some(step @ (ScriptStep::Handover(_) | ScriptStep::Refused { .. } | ScriptStep::Action(_))) => {
                if turn > self.since + TURNS_TO_WAIT {
                    return fail(format!(
                        "line {} did not become possible in {TURNS_TO_WAIT} turns: {}",
                        step.line(),
                        step.text()
                    ));
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// A driven player answered the question `play_until` stopped on: it must be the answer the script means, which is
    /// then given (`None` is a mana ability taken back).
    fn answered(&mut self, given: Intent) -> R<()> {
        let Some((request, decision)) = self.asked.take() else {
            return fail("an answer came with nothing asked");
        };
        // What an action says of the seat's auto-mana (`Action::manual_mana`) is the page's own setting, not part of the
        // answer the script means: the seat plays as the script's `[Auto Mana]` says, and the script's answer is the one given.
        let given = match given {
            Intent::Answer(Answer::Act(action)) if action.manual_mana.is_some() => Intent::Answer(Answer::Act(Action { manual_mana: None, ..action })),
            other => other,
        };
        // The web client pays floating mana as soon as it can, before tapping the next land it planned for X. That is a
        // legal ordering within this payment prompt; keep the activation line under the cursor so the next question can
        // still ask the page to tap that planned source.
        if let (
            Intent::Answer(Answer::Act(expected)),
            Intent::Answer(Answer::Act(actual)),
            RequestKind::PayCosts { options, .. },
        ) = (&decision.intent, &given, &request.kind)
            && expected.kind == ActionKind::ActivateAbility
            && actual.kind == ActionKind::AssignMana
            && options.iter().any(|option| {
                option.kind == actual.kind
                    && option.source == actual.source
                    && option.index == actual.index
                    && option.mana == actual.mana
                    && option.restriction == actual.restriction
            })
            && options.iter().any(|option| {
                option.kind == expected.kind
                    && option.source == expected.source
                    && option.index == expected.index
            })
        {
            return self.deliver(&request, Answer::Act(actual.clone()), None);
        }
        if !self.same_but_for_interchangeable(&given, &decision.intent) {
            let what = match decision.line {
                Some(step) => format!("line {}: {}", step.line, step.text),
                None => "the default".to_string(),
            };
            return fail(format!("{} answered {given:?} to {}, but {what} means {:?}", bot(request.player), kind_name(&request.kind), decision.intent));
        }
        self.carry_out(&request, decision)
    }

    /// Whether two answers are the same once objects nobody could tell apart are taken for one another: two untapped
    /// Forests of one player, two Islands in a hand (scenarios/README.md: same-named cards in one place are
    /// interchangeable). A page clicking the top of a pile of Forests answers what the script means by "a Forest".
    fn same_but_for_interchangeable(&self, given: &Intent, meant: &Intent) -> bool {
        match (given, meant) {
            (Intent::Undo, Intent::Undo) => true,
            (Intent::Answer(a), Intent::Answer(b)) => a == b || self.canonical(a) == self.canonical(b),
            _ => false,
        }
    }

    /// The answer with each object it names replaced by the first object it is indistinguishable from.
    fn canonical(&self, answer: &Answer) -> Answer {
        let s = &self.game.state;
        let signature = |id: ObjectId| {
            let o = s.obj(id);
            // Summoning sickness tells creatures apart (CR 302.6), and nothing else.
            let sick = o.controlled_since == s.turn.number && self.game.chars(id).is(CardType::Creature);
            (self.game.known_name(id), o.owner, o.controller, o.zone, o.token, o.tapped, o.damage, o.counter_array(), sick)
        };
        let one = |id: ObjectId| -> ObjectId {
            if id.index() >= s.objects.len() {
                return id;
            }
            let wanted = signature(id);
            (0..s.objects.len() as u32).map(ObjectId).find(|&other| live(s, other) && signature(other) == wanted).unwrap_or(id)
        };
        let target = |t: Target| match t {
            Target::Object(id) => Target::Object(one(id)),
            other => other,
        };
        match answer {
            Answer::Act(a) => {
                let mut a = a.clone();
                a.source = a.source.map(one);
                a.targets = a.targets.iter().map(|&t| target(t)).collect();
                Answer::Act(a)
            }
            Answer::Cards(ids) => Answer::Cards(ids.iter().map(|&id| one(id)).collect()),
            Answer::Targets(ts) => Answer::Targets(ts.iter().map(|&t| target(t)).collect()),
            Answer::Attack(v) => Answer::Attack(v.iter().map(|&(a, t)| (one(a), target(t))).collect()),
            Answer::Block(v) => Answer::Block(v.iter().map(|&(b, a)| (one(b), one(a))).collect()),
            Answer::Shares(v) => Answer::Shares(v.iter().map(|&(a, c, n)| (one(a), c.map(one), n)).collect()),
            Answer::Placements { placements, shuffle } => {
                Answer::Placements { placements: placements.iter().map(|p| p.iter().map(|&id| one(id)).collect()).collect(), shuffle: *shuffle }
            }
            Answer::Divided(v) => Answer::Divided(v.iter().map(|&(t, n)| (target(t), n)).collect()),
            Answer::Counters(v) => Answer::Counters(v.iter().map(|&(o, k, n)| (one(o), k, n)).collect()),
            other => other.clone(),
        }
    }

    fn decide(&mut self, request: &Request) -> R<()> {
        let decision = self.intend(request)?;
        self.carry_out(request, decision)
    }

    /// A post-action check follows the historical default of paying mana first. An explicit component
    /// choice or handover retains control, and only one offered mana operation can be inferred.
    fn completes_cost_mana(&self, request: &Request) -> bool {
        if !matches!(self.current(), Some(ScriptStep::Check { .. }))
            || self.casting.as_ref().is_some_and(|c| c.player != request.player)
        {
            return false;
        }
        if self.script.steps[..self.cursor].iter().rev().find(|s| !matches!(s, ScriptStep::Check { .. }))
            .is_some_and(|s| matches!(s, ScriptStep::Action(a) if matches!(a.verb, ScriptVerb::Choose | ScriptVerb::Undo | ScriptVerb::Cancel)))
        {
            return false;
        }
        if self.script.steps[self.cursor..].iter().find(|s| !matches!(s, ScriptStep::Check { .. }))
            .is_some_and(|s| matches!(s, ScriptStep::Handover(h) if self.waiting(h, request))
                || matches!(s, ScriptStep::Action(a) if matches!(a.verb, ScriptVerb::Choose | ScriptVerb::Undo | ScriptVerb::Cancel)))
        {
            return false;
        }
        match &request.kind {
            RequestKind::ChooseCostPayment { choices, .. } => choices.iter().filter(|c| c.kind == CostPaymentKind::Mana).count() == 1,
            RequestKind::PayCosts { mana_abilities: false, announcing: false, options, .. } if self.implicit_cost_mana =>
                options.iter().any(|o| matches!(o.kind, ActionKind::AssignMana | ActionKind::ConfirmCasting)),
            _ => false,
        }
    }

    /// A named object answer may be for the question after mana has been paid. Honor a matching
    /// component label or source first, and infer mana only when exactly one mana operation is offered.
    fn implicit_mana_for_named_choice(&self, request: &Request) -> Option<usize> {
        let RequestKind::ChooseCostPayment { choices, .. } = &request.kind else { return None };
        let step = match self.current() {
            Some(ScriptStep::Action(step)) => step,
            Some(ScriptStep::Refused { action: step, .. }) if !step.text.contains('(') => step,
            _ => return None,
        };
        if step.verb != ScriptVerb::Choose || step.named("Cost").is_some() || request.player != player_of(step.bot) { return None; }
        if let Some(spec) = step.positional().next() {
            if matches!(self.current(), Some(ScriptStep::Refused { .. })) { return None; }
            let needle = spec.to_lowercase();
            if choices.iter().any(|c| c.label.eq_ignore_ascii_case(spec)
                || c.label.split(" — ").next().is_some_and(|label| label.to_lowercase().contains(&needle))) { return None; }
            // Consecutive explicit choices can name a cost's source and then its selected object.
            if matches!(self.script.steps.get(self.cursor + 1), Some(ScriptStep::Action(next)) if next.verb == ScriptVerb::Choose)
                && choices.iter().any(|c| c.label.to_lowercase().contains(&needle)) { return None; }
            // A source name may intentionally disambiguate two cost components from different grants.
            if choices.iter().filter(|c| c.kind != CostPaymentKind::Mana).count() != 1 { return None; }
            let pool: Vec<ObjectId> = choices.iter().flat_map(|c| c.objects.iter().copied()).collect();
            if !spec.eq_ignore_ascii_case("Assign mana") && !self.objects(step, spec, &pool).ok()?.is_empty() { return None; }
        }
        let mut mana = choices.iter().enumerate().filter(|(_, c)| c.kind == CostPaymentKind::Mana);
        let (i, _) = mana.next()?;
        mana.next().is_none().then_some(i)
    }

    /// What the script means the asked player to answer: the line under the cursor if it applies, else the payment the
    /// line in progress implies, else the default. Called once per question: it moves the payment in progress on.
    fn intend(&mut self, request: &Request) -> R<Decision<'s>> {
        // A seat with auto-mana is never asked a window for mana abilities whose cost its pool covers, whatever its life: the
        // engine pays it at once (`mana_activation_window`, #3838). Every scenario checks it.
        if let RequestKind::PayCosts { mana_abilities: true, announcing: false, remaining, assist: AssistStep::None, source, .. } = &request.kind
            && remaining.is_zero()
            && !self.game.state.player(request.player).manual_mana
        {
            return fail(format!(
                "{} has auto-mana, and was asked the window for mana abilities while paying for {} though its pool covers the cost (#3838)",
                bot(request.player),
                self.game.known_name(*source)
            ));
        }
        if let Some(index) = self.implicit_mana_for_named_choice(request) {
            self.implicit_cost_mana = true;
            return Ok(Decision { intent: Intent::Answer(Answer::CostPayment(index)), line: None });
        }
        if self.completes_cost_mana(request)
            && let RequestKind::ChooseCostPayment { choices, .. } = &request.kind
        {
            let index = choices.iter().position(|c| c.kind == CostPaymentKind::Mana).expect("one mana operation");
            self.implicit_cost_mana = true;
            return Ok(Decision { intent: Intent::Answer(Answer::CostPayment(index)), line: None });
        }
        if !matches!(request.kind, RequestKind::PayCosts { mana_abilities: false, .. }) {
            self.implicit_cost_mana = false;
        }
        // The X or Times in a PayCost line moves the stepper before paying. Yield each step to a driven seat,
        // and keep the line under the cursor until the chosen amount is ready to pay.
        if let Some(ScriptStep::Action(step)) = self.current()
            && step.verb == ScriptVerb::PayCost
            && request.player == player_of(step.bot)
            && let RequestKind::UnlessPays { options, x, times, .. } = &request.kind
            && let Some(wanted) = x_of(step)?.or(times_of(step)?)
        {
            let (line, text) = (step.line, &step.text);
            let Some(x) = x else {
                return fail(format!("line {line}: {text}: the question does not choose {}", if step.named("Times").is_some() { "a number of times" } else { "X" }));
            };
            if step.named("Times").is_some() != times.is_some() {
                return fail(format!(
                    "line {line}: {text}: the question chooses {}",
                    if times.is_some() { "how many times the cost is paid, `Times:`" } else { "X, `X:`" }
                ));
            }
            if wanted != *x {
                let kind = if wanted > *x { ActionKind::IncreaseX } else { ActionKind::DecreaseX };
                let Some(option) = options.iter().find(|option| option.kind == kind) else {
                    return fail(format!("line {line}: {text}: X cannot be chosen as {wanted} (it stops at {x})"));
                };
                return Ok(Decision { intent: Intent::Answer(Answer::Act(Action::of(option))), line: None });
            }
        }

        // `Bot1.Undo`: the latest mana ability the player activated is taken back, and they are asked again.
        if let Some(ScriptStep::Action(step)) = self.current()
            && matches!(step.verb, ScriptVerb::Undo)
            && request.player == player_of(step.bot)
            && answers(step.verb, &request.kind)
        {
            if self.undo.offered(request.player).is_none() {
                return fail(format!("line {}: {} has no mana ability to take back", step.line, bot(request.player)));
            }
            return Ok(Decision { intent: Intent::Undo, line: Some(step) });
        }

        // The X of a required cast made again (Word of Command's, `required`) is the script's to announce, though the attempt
        // before it was being paid for.
        let explicit_x = matches!(request.kind, RequestKind::PayCosts { announcing: true, .. })
            && matches!(self.current(), Some(ScriptStep::Action(step)) if step.verb == ScriptVerb::PayCost
                && request.player == player_of(step.bot) && x_of(step).ok().flatten().is_some());
        let paying = !explicit_x
            && self.casting.as_ref().is_some_and(|c| c.player == request.player)
            && matches!(request.kind, RequestKind::PayCosts { .. });
        if !paying {
            if matches!(request.kind, RequestKind::Priority { .. }) {
                self.end_casting()?;
            }
        } else {
            // Explicitly finish the planned X announcement before a following state check. Intermediate increments are
            // still driven by the cast's X plan; only the final announcement consumes this script line.
            let confirm_x = matches!(&request.kind, RequestKind::PayCosts { announcing: true, .. })
                && matches!(self.current(), Some(ScriptStep::Action(step)) if step.verb == ScriptVerb::Choose
                    && request.player == player_of(step.bot)
                    && step.positional().next().is_some_and(|s| s.eq_ignore_ascii_case("Confirm X")));
            if confirm_x {
                let Some(answer) = self.auto_pay(request)? else {
                    return fail(format!("{} cannot confirm X", bot(request.player)));
                };
                let done = matches!(&answer, Answer::Announce(_))
                    || matches!(&answer, Answer::Act(action) if action.kind == ActionKind::ConfirmCasting);
                let line = if done { let Some(ScriptStep::Action(step)) = self.current() else { unreachable!() }; Some(step) } else { None };
                return Ok(Decision { intent: Intent::Answer(answer), line });
            }
            // An explicit payment line can advance one mana assignment after the mana window, so subsequent checks
            // observe the paid state. The ordinary payment plan still selects the unit, including any Spend: choices.
            let explicit_mana = matches!(&request.kind, RequestKind::PayCosts { mana_abilities: false, announcing: false, .. })
                && matches!(self.current(), Some(ScriptStep::Action(step)) if step.verb == ScriptVerb::Choose
                    && request.player == player_of(step.bot)
                    && step.positional().next().is_some_and(|s| s.eq_ignore_ascii_case("Assign mana")));
            if explicit_mana {
                let answer = self.auto_pay(request)?;
                if let Some(Answer::Act(action)) = answer && action.kind == ActionKind::AssignMana {
                    let Some(ScriptStep::Action(step)) = self.current() else { unreachable!() };
                    return Ok(Decision { intent: Intent::Answer(Answer::Act(action)), line: Some(step) });
                }
                return fail(format!("{} has no mana assignment available", bot(request.player)));
            }
            // A mana ability the line under the cursor activates is activated while paying (CR 601.2g), before the pool
            // pays: what it does - a source it sacrifices, a type it takes away - may change what the pool's mana pays for.
            if let Some(ScriptStep::Action(step)) = self.current()
                && (matches!(step.verb, ScriptVerb::Activate | ScriptVerb::Cancel) || (matches!(step.verb, ScriptVerb::Choose) && step.positional().next().is_some_and(|s| s.eq_ignore_ascii_case("Close mana window"))))
                && request.player == player_of(step.bot)
                && let Some(answer) = self.matches(step, request)?
            {
                return Ok(Decision { intent: Intent::Answer(answer), line: Some(step) });
            }
            if let Some(auto) = self.auto_pay(request)? {
                return Ok(Decision { intent: Intent::Answer(auto), line: None });
            }
        }

        if let Some(answer) = self.carried_sacrifice(request)? {
            return Ok(Decision { intent: Intent::Answer(answer), line: None });
        }

        if let Some(ScriptStep::Action(step)) = self.current()
            && request.player == player_of(step.bot)
            && let Some(answer) = self.matches(step, request)?
        {
            return Ok(Decision { intent: Intent::Answer(answer), line: Some(step) });
        }

        Ok(Decision { intent: Intent::Answer(self.default(request)?), line: None })
    }

    /// Whether `request` is the sacrifice question of the cost of the activation in progress, whose line named `Sacrifice:`.
    fn carries_sacrifice(&self, request: &Request) -> bool {
        let RequestKind::ChooseCards { purpose: Purpose::SacrificeCost, source: asker, .. } = &request.kind else { return false };
        matches!(&self.casting, Some(Casting { player, sacrifice: Some((_, source, _)), .. })
            if *player == request.player && source.is_none_or(|s| s == *asker))
    }

    /// The answer to a cost's sacrifice question (CR 601.2h, 602.2b) that the activation in progress named with `Sacrifice:`:
    /// each name the first permanent of that name the question may still take, as many as it takes. A name it cannot take
    /// fails the line, unless the question is answered already and the name is left for the next one; a question the names
    /// have run out for fails it too. Called once per question: it uses the names up.
    fn carried_sacrifice(&mut self, request: &Request) -> R<Option<Answer>> {
        if !self.carries_sacrifice(request) {
            return Ok(None);
        }
        let Some(Casting { sacrifice: Some((step, _, names)), .. }) = &self.casting else { return Ok(None) };
        let (step, mut names) = (*step, names.clone());
        let mut chosen: Vec<ObjectId> = Vec::new();
        let complete = loop {
            let Some((cards, verdict)) = selection_verdict(&self.game, request, &chosen) else {
                return fail(format!("line {}: not a choice of cards", step.line));
            };
            let addable: Vec<ObjectId> = verdict.addable.ones().map(|i| cards[i]).collect();
            let Some(&name) = names.front() else { break verdict.complete };
            if addable.is_empty() {
                break verdict.complete;
            }
            match self.objects(step, name, &addable)?.first() {
                Some(&id) => {
                    chosen.push(id);
                    names.pop_front();
                }
                None if verdict.complete => break true,
                None => {
                    let offered: Vec<String> = first_choices(&self.game, request).iter().map(|&id| self.game.known_name(id).to_string()).collect();
                    return fail(format!(
                        "line {}: {} cannot sacrifice {name}: its cost may sacrifice {}",
                        step.line,
                        step.text,
                        offered.join(", ")
                    ));
                }
            }
        };
        if !complete {
            return fail(format!(
                "line {}: {} sacrifices more permanents than it names; add Sacrifice: (a card name) for each",
                step.line, step.text
            ));
        }
        if let Some(Casting { sacrifice: Some((_, _, left)), .. }) = &mut self.casting {
            *left = names;
        }
        Ok(Some(Answer::Cards(chosen)))
    }

    /// Gives the answer `intend` decided on, and moves the cursor past its line.
    fn carry_out(&mut self, request: &Request, decision: Decision<'s>) -> R<()> {
        let answer = match decision.intent {
            Intent::Undo => {
                let step = decision.line.expect("an Undo line");
                if self.undo.take_back(&mut self.game, request.player).is_none() {
                    return fail(format!("line {}: {} has no mana ability to take back", step.line, bot(request.player)));
                }
                self.trace.push(format!("T{} {}: line {} {}", self.turn(), bot(request.player), step.line, step.text));
                self.next();
                return Ok(());
            }
            Intent::Answer(answer) => answer,
        };
        let Some(step) = decision.line else {
            return self.deliver(request, answer, None);
        };
        if self.watch.before_line == Some(step.line) && self.before_line.is_none() {
            self.before_line = Some(StateDump::of(&self.game));
        }
        // An activation of an ability that is not a mana ability, judged before it is answered: its cost's sacrifice is
        // asked as the cost is paid, not with the activation as a mana ability's is (`match_option`).
        let asks_sacrifice = match (&request.kind, &answer) {
            (RequestKind::Priority { options }, Answer::Act(a)) if a.kind == ActionKind::ActivateAbility => options
                .iter()
                .find(|o| o.kind == a.kind && o.source == a.source && o.index == a.index)
                .filter(|o| !self.is_mana_ability(o))
                .map(|o| o.source),
            _ => None,
        };
        self.next();
        // What a payment this line begins spends is recorded after this (`Casting::began`, `Casting::began_mark`).
        let began = (self.game.log.len(), self.game.state.mark());
        self.deliver(request, answer.clone(), Some(step))?;
        // Refused as it had to be: the question waits for the next line.
        if step.refused {
            return Ok(());
        }
        let act = match &answer {
            Answer::Act(a) => Some(a.kind),
            _ => None,
        };
        match (&request.kind, act) {
            (RequestKind::Priority { .. }, Some(ActionKind::CastSpell | ActionKind::ActivateAbility | ActionKind::TakeCompanion)) => {
                self.colors = colors_of(step)?.map(|colors| (step, colors));
                let x = x_of(step)?;
                let mut casting = Casting::of(step, request.player, x, spend_of(step)?, began);
                casting.convoke = names_of(step, "Convoke");
                casting.plan.delve = match step.named("Delve") {
                    None => 0,
                    Some(text) => match text.trim().parse::<u32>() {
                        Ok(n) => n,
                        Err(_) => return fail(format!("line {}: {text} is not a number", step.line)),
                    },
                };
                casting.delving = casting.plan.delve > 0;
                // `Bot1.Battlefield.Goblin Bombardment.Activate(Bot2; Sacrifice: Elvish Mystic)`: the permanents its cost
                // sacrifices, one key each (`Sacrifice: A; Sacrifice: B`), for the questions its payment asks.
                if let Some(source) = asks_sacrifice {
                    let names: VecDeque<&str> = step.arguments.iter().filter(|a| a.key.as_deref().is_some_and(|k| k.eq_ignore_ascii_case("Sacrifice"))).map(|a| a.value.as_str()).collect();
                    if !names.is_empty() {
                        casting.sacrifice = Some((step, source, names));
                    }
                }
                self.casting = Some(casting);
            }
            // `Bot1.Accept(X: 5)`: a cast the "may" makes as it resolves announces that X (CR 107.3a), as a miracle cost that
            // includes {X} does.
            (RequestKind::May { .. }, None) if answer == Answer::Yes && step.named("X").is_some() => {
                self.end_casting()?;
                self.casting = Some(Casting::of(step, request.player, x_of(step)?, spend_of(step)?, began));
            }
            // `Bot1.Choose(Burst Lightning; Kicked: 1)`: the card chosen to be cast as an effect resolves ("you may cast a
            // spell from your hand without paying its mana cost") announces that X or those kicks (CR 107.3a, 118.9d, 601.2b).
            (RequestKind::ChooseCards { purpose: Purpose::CastFree, .. }, None) if step.named("X").or_else(|| step.named("Kicked")).is_some() => {
                self.end_casting()?;
                self.casting = Some(Casting::of(step, request.player, x_of(step)?, spend_of(step)?, began));
            }
            // `Bot1.Choose(Conclave Tribunal; Convoke: Savannah Lions)`: the card chosen for the player whose hand it is in to
            // play (Word of Command's) is cast with those creatures and artifacts of theirs tapped for it (CR 702.51a).
            (RequestKind::ChooseCards { purpose: Purpose::Play, .. }, None) if step.named("Convoke").is_some() => {
                self.end_casting()?;
                let caster = match &answer {
                    Answer::Cards(cards) => cards.first().map_or(request.player, |&card| self.holder(card)),
                    _ => request.player,
                };
                let mut casting = Casting::of(step, caster, None, VecDeque::new(), began);
                casting.convoke = names_of(step, "Convoke");
                self.casting = Some(casting);
            }
            // `Bot2.PayCost(X: 2; Spend: G)`: the player assisting with a spell pays that much of its generic mana (CR
            // 702.132a), with that pool mana.
            (RequestKind::PayCosts { assist: AssistStep::HelperAnnounces, .. }, None) => {
                self.assisting = Some(Casting::of(step, request.player, None, spend_of(step)?, began));
            }
            // `Bot1.PayCost(Convoke: Memnite, Ornithopter)`: the artifacts and creatures tapped to pay a waterbend cost (CR 701.67a).
            (RequestKind::UnlessPays { .. }, Some(ActionKind::PayCost)) => {
                self.end_casting()?;
                let mut casting = Casting::of(step, request.player, None, spend_of(step)?, began);
                casting.convoke = names_of(step, "Convoke");
                self.casting = Some(casting);
            }
            // A mana ability activated while paying, or as an effect has the player activate it (CR 117.2e): its `Spend:`
            // joins the payment in progress, and its `Colors:` answer the "any combination" question it asks next.
            (_, Some(ActionKind::ActivateAbility)) => {
                let more = spend_of(step)?;
                match self.casting.as_mut() {
                    Some(casting) => {
                        let source = match &answer {
                            Answer::Act(a) => a.source,
                            _ => None,
                        };
                        casting.spend_more(step, source, more)
                    }
                    None if !more.is_empty() => {
                        return fail(format!("line {}: {} names Spend:, but no payment is under way for it to pay", step.line, step.text));
                    }
                    None => {}
                }
                if let Some(colors) = colors_of(step)? {
                    self.colors = Some((step, colors));
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Whether the script plays `player`'s seat with auto-mana, as it plays every seat unless an `[Auto Mana]` section says
    /// `BotN: off` (`Setup::manual_mana`, owner ruling 2026-12-06, #3838): the engine pays a cost the pool covers at once for
    /// it, and asks a seat without it, whose window only a line closes. Read from the script: a page playing the seat in the
    /// browser says what its own setting says with each action, and the script's answer, saying nothing, is the one given
    /// (`Run::answered`).
    fn auto_mana(&self, player: PlayerId) -> bool {
        !self.script.auto_mana_off.contains(&(player.0 as usize))
    }

    /// Whether `request` is a window for mana abilities with its cost covered (CR 601.2g) for a seat without auto-mana: one
    /// only a line answers.
    fn covered_window_without_auto_mana(&self, request: &Request) -> bool {
        matches!(&request.kind, RequestKind::PayCosts { mana_abilities: true, announcing: false, remaining, assist: AssistStep::None, .. } if remaining.is_zero())
            && !self.auto_mana(request.player)
    }

    /// Paying from the pool without being told (`AutoPay`): `Spend:` first, then any pool mana that pays what is owed
    /// (`cantrip_engine::pay::auto_pay`). Never the close of a covered window for a seat without auto-mana.
    fn auto_pay(&mut self, request: &Request) -> R<Option<Answer>> {
        if self.covered_window_without_auto_mana(request) {
            return Ok(None);
        }
        if let Some(tap) = self.convoke(request)? {
            return Ok(Some(tap));
        }
        let mut none = PayPlan::default();
        let plan = match self.casting.as_mut() {
            Some(casting) => &mut casting.plan,
            None => &mut none,
        };
        let answer = cantrip_engine::pay::auto_pay(&self.game, request, plan).map_err(Fail)?;
        if matches!(answer, Some(Answer::Announce(_)))
            && let Some(casting) = self.casting.as_mut()
            && casting.player == request.player
        {
            casting.announced = true;
        }
        Ok(answer)
    }

    /// The artifact or creature the payment in progress taps next, as its line's `Convoke:` names it (CR 702.51a, 702.126a,
    /// 701.67a), at a payment question that offers tapping one: each name is read as a target's is (`Run::objects`), `#n`
    /// the nth of that name its controller has on the battlefield in the order the dump lists them (`Goblin Token#2`), a
    /// bare name the first of that name offered. A name with a comma in it (`Eirdu, Carrier of Dawn`) arrives split at the
    /// comma: when the piece alone names nothing offered, the pieces after it are joined to it until they do. A name that
    /// names nothing the payment may tap fails the line.
    fn convoke(&mut self, request: &Request) -> R<Option<Answer>> {
        let RequestKind::PayCosts { options, announcing: false, .. } = &request.kind else { return Ok(None) };
        let Some(casting) = self.casting.as_ref().filter(|c| c.player == request.player && !c.convoke.is_empty()) else { return Ok(None) };
        let Some(step) = casting.step else { return Ok(None) };
        let offered: Vec<ObjectId> = options.iter().filter(|o| o.kind == ActionKind::TapToPay).filter_map(|o| o.source).collect();
        if offered.is_empty() {
            return Ok(None);
        }
        let names = &casting.convoke;
        let found = (1..=names.len()).find_map(|n| {
            let spec = names.iter().take(n).map(String::as_str).collect::<Vec<_>>().join(", ");
            self.objects(step, &spec, &offered).ok().and_then(|ids| ids.first().copied()).map(|id| (n, id))
        });
        let Some((used, id)) = found else {
            let wanted = &names[0];
            let offered_names: Vec<String> = offered.iter().map(|&id| self.label_on_battlefield(id)).collect();
            let base = split_copy(wanted).map_or_else(|| wanted.clone(), |(base, _)| base);
            let holder = request.player;
            let mine = self.same_named(ZoneKind::Battlefield, &base, holder);
            let why = match split_copy(wanted) {
                // An index past the permanents of that name, or one naming a permanent the payment may not tap (tapped already).
                Some((_, n)) if !mine.is_empty() => format!(
                    "{} has {} {base} on the battlefield, numbered #1 to #{} in the order the dump lists them, and #{n} {}",
                    bot(holder),
                    mine.len(),
                    mine.len(),
                    if n > mine.len() { "is none of them".to_string() } else { "is not among what the payment may tap".to_string() }
                ),
                _ => "it is not among what the payment may tap".to_string(),
            };
            return fail(format!(
                "line {}: {}: Convoke: {wanted} names nothing to tap: {why}; the payment may tap {}",
                step.line,
                step.text,
                offered_names.join(", ")
            ));
        };
        let option = options.iter().find(|o| o.kind == ActionKind::TapToPay && o.source == Some(id)).expect("an offered source");
        if let Some(casting) = self.casting.as_mut() {
            casting.convoke.drain(..used);
        }
        Ok(Some(Answer::Act(Action::of(option))))
    }

    /// A permanent's name as a line or the dump writes it, with `#n` where its controller has more than one of that name.
    fn label_on_battlefield(&self, id: ObjectId) -> String {
        let name = self.game.known_name(id).to_string();
        let same = self.same_named(ZoneKind::Battlefield, &name, self.holder(id));
        match same.iter().position(|&o| o == id) {
            Some(at) if same.len() > 1 => format!("{name}#{}", at + 1),
            _ => name,
        }
    }

    /// The cast or activation in progress is over (its player's next priority, or the end of the game): what its line
    /// pre-supplied for its questions - `X:`, `Kicked:`, `Convoke:`, `Delve:`, `Sacrifice:`, `Colors:` - must all have
    /// been taken by them. An answer left over was for a question the engine never asked, and fails its line.
    fn end_casting(&mut self) -> R<()> {
        let casting = self.casting.take();
        let assisting = self.assisting.take();
        let colors = self.colors.take();
        if let Some(message) = casting.iter().chain(assisting.iter()).find_map(Casting::unused) {
            return fail(message);
        }
        if let Some(message) = casting.iter().chain(assisting.iter()).find_map(|c| self.unread_spend(c)) {
            return fail(message);
        }
        if let Some((step, _)) = colors {
            return fail(format!(
                "line {}: {} names Colors: {}, but no question asked for colors",
                step.line,
                step.text,
                step.named("Colors").unwrap_or_default()
            ));
        }
        Ok(())
    }

    /// `Spend:` units no question took, once the cast or activation is over: where the pool pays a cost one way only, the
    /// engine spends it without asking (CR 601.2h), and the units its line named are never read. They must agree with the
    /// mana spent on the payment it was named for, as the history records it (`Event::ManaSpent`, from the answer to the
    /// line on). Each unit is tied to its payment by the record's `on`: a unit a mana ability's line names (CR 601.2g) to
    /// what was spent on that ability's own mana cost (`on` its source), a unit the cast's or activation's line names to
    /// what was spent on anything but the mana abilities activated while paying for it - the spell or ability itself. Within
    /// each payment every unit named for it - those its questions took and those left - is matched with a unit of mana its
    /// player spent there, of the unit's type, from the source it names (`from`), which was and was not what it says as it
    /// produced the mana (`Snow`, `NonSnow`, `Cave`), ridden or not (`Riding`, `NonRiding`), and restricted as it says (CR 106.6: a bare `R` is ordinary mana),
    /// each spent unit matched once. What restricts the mana spent is not in the record: it is read back from the pool, the
    /// entries the payment took its mana from (`pool_spends`), each record's units the ones its source spent
    /// (`restricted_records`). A payment made one way spends its mana all at once, in no order (CR 601.2h), so the units are
    /// matched as a whole, in any order; the order of the units the questions took is the questions' own, already followed.
    /// Which units paid {S} (`for {S}`, `for mana`) and the type a unit was spent as though it were (`as`, CR 609.4b) are in
    /// neither the record nor the pool: a unit left that names {S}, or a unit left of a type the payment may have spent as
    /// another (`spend_as_though_now`), can't be judged and fails, as does a payment whose spending can't be read back; an
    /// `as` no rule allowed in the payment is no way it was spent, and fails.
    fn unread_spend(&self, casting: &Casting<'s>) -> Option<String> {
        let unread = casting.plan.spend.len();
        if unread == 0 || casting.named.len() < unread {
            return None;
        }
        let named = &casting.named;
        let first_unread = named.len() - unread;
        let unjudged = |step: &ActionStep, units: &str, why: String| {
            Some(format!(
                "line {}: {} names Spend: {units}, which no question took (the pool paid the cost one way, without asking), and it can't be judged: {why}. Name it where the payment asks which mana to spend (give the pool a choice of mana), or leave it out",
                step.line, step.text
            ))
        };
        if let Some((step, unit)) = named[first_unread..].iter().find(|(_, unit)| unit.4.is_some()) {
            return unjudged(step, &spend_text(unit), "which of the units spent paid {S} (CR 107.4h) is in neither the history nor the pool".into());
        }
        let (step, _) = &named[first_unread];
        let left = || named[first_unread..].iter().map(|(_, unit)| spend_text(unit)).collect::<Vec<_>>().join(", ");
        // The mana spent, a record for each payment, type, source, what the source was and rider (`record_spent`), with what
        // restricts its units.
        let mut records: Vec<(ObjectId, ObjectId, SourceKinds, u32, ManaTally)> = Vec::new();
        for record in self.game.log.get(casting.began..).unwrap_or(&[]) {
            if let Event::ManaSpent { player, source, on, mana, kinds, rider, .. } = record.event
                && player == casting.player
            {
                records.push((on, source, kinds, rider, mana));
            }
        }
        let Some((spends, before)) = pool_spends(&self.game, casting.player, casting.began_mark) else {
            return unjudged(step, &left(), "the game's journal no longer goes back to the payment, so what restricted the mana it spent can't be read back".into());
        };
        let Some(records) = restricted_records(&records, &spends) else {
            return unjudged(step, &left(), "the mana that left the pool does not add up to the mana the history says was spent, so what restricted it can't be told".into());
        };
        // A unit spent as though it were another type is still mana of its own (CR 609.4b), so whether one was, the record and
        // the pool can't say. What the payment may spend as what is the engine's own reading (`spend_as_though_now`), of the
        // game as the payment began and as it ended: a unit left of a type it may have been spent as another is unjudgeable,
        // and an `as` no rule allowed is no way it was spent. Mana spent as though of any color or type (Mycosynth Lattice, a
        // permission's) is spent as its own type: such a payment views the cost's colored symbols as generic, and offers no
        // `as` (`AnyMana::view`).
        let mut at_start = self.game.fork_for_search();
        at_start.state = before;
        at_start.log.truncate(casting.began);
        let (start, end) = (spend_as_though_now(&at_start, casting.player), spend_as_though_now(&self.game, casting.player));
        let may_be_spent_as = |mana: Mana| start[mana as usize] | end[mana as usize];
        for (step, unit) in &named[first_unread..] {
            let types = may_be_spent_as(unit.0);
            match unit.6 {
                Some(other) if types & (1 << other as u8) == 0 => {
                    return Some(format!(
                        "line {}: {} names Spend: {}, which no question took (the pool paid the cost one way, without asking), but nothing let {{{:?}}} be spent as though it were {{{other:?}}} in this payment (CR 609.4b): `as` is for a rule that lets one type be spent as another (Sunglasses of Urza); mana spent as though it were mana of any color or type is named by its own type",
                        step.line,
                        step.text,
                        spend_text(unit),
                        unit.0
                    ));
                }
                _ if types != 0 => {
                    let others: Vec<String> = Mana::ALL.into_iter().filter(|&m| types & (1 << m as u8) != 0).map(|m| format!("{{{m:?}}}")).collect();
                    return unjudged(
                        step,
                        &spend_text(unit),
                        format!(
                            "{{{:?}}} may be spent as though it were {} in this payment (CR 609.4b), and whether this unit was is in neither the history nor the pool",
                            unit.0,
                            others.join(" or ")
                        ),
                    );
                }
                _ => {}
            }
        }
        // The payment a line's units are for: the source of the mana ability it activated while paying, or none for the cast's
        // or activation's own (anything but those sources).
        let payment_of = |step: &ActionStep| casting.mana_lines.iter().find(|(line, _)| std::ptr::eq(*line, step)).map(|&(_, source)| source);
        let for_payment = |payment: Option<ObjectId>, on: ObjectId| match payment {
            Some(source) => on == source,
            None => !casting.mana_lines.iter().any(|&(_, source)| source == on),
        };
        let source_name = |source: ObjectId| (source != ObjectId::NONE).then(|| self.game.known_name(source).to_string());
        let fits = |unit: &Spend, spent: &SpentUnit| {
            unit.0 == spent.mana
                && unit.1 == spent.restriction
                && unit.2.as_ref().is_none_or(|from| source_name(spent.source).is_some_and(|name| name.eq_ignore_ascii_case(from)))
                && unit.3.fits(spent.kinds)
                && unit.5.is_none_or(|riding| riding == (spent.rider != 0))
        };
        // A unit of mana for each named unit, each spent unit once (a bipartite matching, by augmenting paths).
        fn augment(i: usize, edges: &[Vec<usize>], seen: &mut [bool], taken: &mut [Option<usize>]) -> bool {
            for &j in &edges[i] {
                if seen[j] {
                    continue;
                }
                seen[j] = true;
                if taken[j].is_none_or(|k| augment(k, edges, seen, taken)) {
                    taken[j] = Some(i);
                    return true;
                }
            }
            false
        }
        // Each payment apart, in the order its first unit was named; one whose units the questions all took was judged by them.
        let mut payments: Vec<Option<ObjectId>> = Vec::new();
        for (step, _) in named {
            let payment = payment_of(step);
            if !payments.contains(&payment) {
                payments.push(payment);
            }
        }
        for payment in payments {
            let mine: Vec<usize> = (0..named.len()).filter(|&i| payment_of(named[i].0) == payment).collect();
            if !mine.iter().any(|&i| i >= first_unread) {
                continue;
            }
            let spent: Vec<&SpentUnit> = records.iter().filter(|r| for_payment(payment, r.on)).collect();
            // No unit is matched with more than one spent unit, so a record need not be counted past the units named.
            let units: Vec<&SpentUnit> = spent.iter().flat_map(|&r| std::iter::repeat_n(r, r.n.min(mine.len() as u32) as usize)).collect();
            let edges: Vec<Vec<usize>> = mine.iter().map(|&i| (0..units.len()).filter(|&j| fits(&named[i].1, units[j])).collect()).collect();
            let mut taken = vec![None; units.len()];
            if (0..mine.len()).all(|k| augment(k, &edges, &mut vec![false; units.len()], &mut taken)) {
                continue;
            }
            let left: Vec<&(&ActionStep, Spend)> = mine.iter().filter(|&&i| i >= first_unread).map(|&i| &named[i]).collect();
            let (step, _) = left[0];
            let mut paid: Vec<String> = Vec::new();
            for r in &spent {
                let from = match source_name(r.source) {
                    Some(name) => format!(" from {name}"),
                    None => " of the player's own".to_string(),
                };
                let quality = format!(
                    "{}{}{}",
                    r.restriction.map_or(String::new(), |restriction| format!(" {}", restriction.name())),
                    r.kinds.iter().map(|k| format!(" {k:?}")).collect::<String>(),
                    if r.rider != 0 { " Riding" } else { "" }
                );
                paid.push(format!("{}{quality}{from}", format!("{{{:?}}}", r.mana).repeat(r.n as usize)));
            }
            let what = match payment {
                Some(source) => format!("the mana cost of {}'s mana ability", self.game.known_name(source)),
                None => "the payment".to_string(),
            };
            return Some(format!(
                "line {}: {} names Spend: {}, which no question took (the pool paid the cost one way, without asking), and the mana {what} spent does not agree with what it names: {}. Name the mana it spent, in any order, or leave the units out",
                step.line,
                step.text,
                left.iter().map(|(_, unit)| spend_text(unit)).collect::<Vec<_>>().join(", "),
                if paid.is_empty() { "it spent none".to_string() } else { format!("it spent {}", paid.join(", ")) }
            ));
        }
        None
    }

    fn default(&mut self, request: &Request) -> R<Answer> {
        Ok(match &request.kind {
            RequestKind::ChooseCostPayment { .. } => Answer::CostPayment(0),
            RequestKind::Priority { .. } => Answer::Pass,
            // Paying for a spell with assist (CR 702.132a), where no line says more: a window for mana abilities is closed,
            // the player assisting pays nothing, and what they announced is paid from their pool as their line's `Spend:` says.
            RequestKind::PayCosts { assist, .. } if assist.activating() => {
                let done = match &request.kind {
                    RequestKind::PayCosts { options, .. } => options.iter().find(|o| o.kind == ActionKind::ConfirmCasting).cloned(),
                    _ => None,
                };
                Answer::Act(Action::of(&done.expect("a window for mana abilities can be closed")))
            }
            RequestKind::PayCosts { assist: AssistStep::HelperAnnounces, .. } => Answer::Announce(0),
            RequestKind::PayCosts { assist: AssistStep::HelperPays, source, remaining, .. } => {
                let mut assisting = self.assisting.take().filter(|a| a.player == request.player).unwrap_or_else(|| Casting::new(request.player, None, VecDeque::new()));
                let answer = cantrip_engine::pay::auto_pay(&self.game, request, &mut assisting.plan).map_err(Fail)?;
                self.assisting = Some(assisting);
                return match answer {
                    Some(answer) => Ok(answer),
                    None => fail(format!("{} is assisting with {} with {remaining} still owed, and their pool does not pay it", bot(request.player), self.game.known_name(*source))),
                };
            }
            RequestKind::PayCosts { source, .. } if self.covered_window_without_auto_mana(request) => {
                return fail(format!(
                    "{} has no auto-mana ([Auto Mana]), and its window for mana abilities while paying for {} is open with the cost covered (CR 601.2g): \
                     answer it with {}.Choose(Close mana window), or activate a mana ability it offers",
                    bot(request.player),
                    self.game.known_name(*source),
                    bot(request.player)
                ));
            }
            RequestKind::PayCosts { source, remaining, .. } => {
                if self.casting.is_none() {
                    self.casting = Some(Casting::new(request.player, None, VecDeque::new()));
                    if let Some(auto) = self.auto_pay(request)? {
                        return Ok(auto);
                    }
                    self.casting = None;
                }
                return fail(format!(
                    "{} is paying for {} with {remaining} still owed, and the next line does not pay it",
                    bot(request.player),
                    self.game.known_name(*source)
                ));
            }
            RequestKind::UnlessPays { options, .. } => {
                if let Some(ScriptStep::Action(step)) = self.current()
                    && step.verb == ScriptVerb::PayCost
                    && player_of(step.bot) == request.player
                {
                    return fail(format!("line {}: cannot pay yet: {}", step.line, step.text));
                }
                let decline = options.iter().find(|o| o.kind == ActionKind::DeclineCost).expect("decline offered");
                Answer::Act(Action::of(decline))
            }
            // A mana ability the effect has the player activate (CR 117.2e), where no line says which: the first offered, of
            // the first color it may add, with the first permanents its cost may take.
            RequestKind::ActivateManaAbility { options, .. } => {
                let option = &options[0];
                let mut action = Action::of(option);
                action.mana = None;
                action.color = option.color_choices.iter().next();
                if !option.targets_optional {
                    action.targets = option.target_candidates.iter().take(option.targets_required as usize).copied().collect();
                }
                Answer::Act(action)
            }
            RequestKind::May { .. } => Answer::No,
            RequestKind::ChoosePlayer { candidates, .. } => Answer::Player(candidates[0]),
            // What a part of a cost takes, with a total to come to: the first offered that do.
            RequestKind::TapToReduce { .. } => Answer::Cards(Vec::new()),
            // Craft's materials (CR 702.167a): the fewest it takes, the first offered - the permanents before the graveyard.
            RequestKind::ChooseCards { cards, rule, purpose: Purpose::Craft, .. } => {
                let least = rule.goal.as_ref().map_or_else(|| rule.count.most().unwrap_or(0), |goal| goal.least);
                Answer::Cards(cards.iter().take(least as usize).copied().collect())
            }
            RequestKind::ChooseCards { cards, rule, .. } if let Some(goal) = &rule.goal => Answer::Cards(goal.first(cards)),
            RequestKind::DiscardToHandSize { count, hand } => Answer::Cards(hand[hand.len() - *count as usize..].to_vec()),
            // An optional cost to attack (CR 508.1g) is paid only where the script says so: enlist nothing.
            RequestKind::ChooseCards { purpose: Purpose::Enlist, .. } => Answer::Cards(Vec::new()),
            // So is a soulbond pairing (CR 702.95a), a "you may": no pair unless the script names the creature.
            RequestKind::ChooseCards { purpose: Purpose::Pair, .. } => Answer::Cards(Vec::new()),
            // The first cards offered, as many as the rule lets be taken one after another.
            RequestKind::ChooseCards { source, cards, rule, .. } => {
                Answer::Cards(cantrip_engine::as_asked(&self.game, request, |q| select::first_answer(q, rule, request.player, *source, cards, true)).unwrap_or_default())
            }
            // A creature an effect requires to attack attacks whether or not the script says so (CR 508.1d): the engine's own
            // declaration, which obeys as many requirements as any can without paying a cost to attack.
            RequestKind::DeclareAttackers { requirements, players, .. } if !players.is_empty() => Answer::Attack(requirements.suggested.clone()),
            RequestKind::DeclareAttackers { .. } => Answer::Attack(Vec::new()),
            RequestKind::AssignCombatDamage { divisions } => Answer::Shares(DamageDivision::suggested_shares(divisions)),
            // No blocks, or where an effect requires blocks (CR 509.1c) the engine's own declaration, which obeys them.
            RequestKind::DeclareBlockers { requirements, .. } => Answer::Block(requirements.suggested.clone()),
            // The first eligible modes, the affordable ones first where the question advises (`FirstEligible`).
            // The first eligible mode as many times as are wanted, where a mode may be chosen more than once.
            RequestKind::ChooseModes { eligible, count, repeat: true, .. } => {
                Answer::Modes((0..*count as usize).map(|i| eligible[i.min(eligible.len() - 1)]).collect())
            }
            RequestKind::ChooseModes { eligible, count, affordable, .. } => {
                let mut modes = eligible.clone();
                if !affordable.is_empty() {
                    modes.sort_by_key(|m| !affordable.contains(m));
                }
                Answer::Modes(modes.into_iter().take(*count as usize).collect())
            }
            RequestKind::ChooseNumber { least, .. } => Answer::Announce(*least),
            // The fewest it takes; for a slot whose targets together are judged ("with total mana value X or less"), the first
            // of them that its rule allows together.
            RequestKind::ChooseTarget { source, candidates, least, together, .. } if together.is_some() => Answer::Targets(
                cantrip_engine::as_asked(&self.game, request, |q| cantrip_engine::select::first_targets(q, together.as_ref(), request.player, *source, candidates, *least as usize)).unwrap_or_default(),
            ),
            RequestKind::ChooseTarget { candidates, least, .. } => {
                Answer::Targets(candidates.iter().take(*least as usize).copied().collect())
            }
            // The whole total on the first candidate, whatever the slot allows: a legal division, not a good one.
            RequestKind::ChooseDividedTargets { candidates, total, .. } => {
                Answer::Divided(if *total > 0 && !candidates.is_empty() { vec![(candidates[0], *total)] } else { Vec::new() })
            }
            // Counters from among permanents (CR 118.3): as many as there are from each pool in turn, the first offered first.
            RequestKind::RemoveCounters { pools, total, .. } => {
                let mut left = *total;
                let mut taken = Vec::new();
                for p in pools {
                    let n = p.count.min(left);
                    if n > 0 {
                        taken.push((p.object, p.kind, n));
                        left -= n;
                    }
                }
                Answer::Counters(taken)
            }
            // The colors the activation line named, which must be an answer to it; else the first on offer.
            RequestKind::ChooseColors { choices, count, .. } => match self.colors.take_if(|(step, _)| player_of(step.bot) == request.player) {
                Some((_, named)) if named.len() == *count as usize && named.iter().all(|&c| choices.has(c)) => Answer::Colors(named),
                Some((step, named)) => {
                    return fail(format!(
                        "line {}: {} names Colors: {}, but the question asks for {count} of {:?}",
                        step.line,
                        step.text,
                        named.iter().map(|c| c.name()).collect::<Vec<_>>().join(", "),
                        choices.iter().map(|c| c.name()).collect::<Vec<_>>()
                    ));
                }
                None => Answer::Colors(choices.iter().collect::<Vec<_>>().into_iter().cycle().take(*count as usize).collect()),
            },
            RequestKind::ChooseStartingPlayer { .. } => Answer::Player(request.player),
            RequestKind::Mulligan { .. } => Answer::No,
            RequestKind::OrderTriggers { sources, .. } => Answer::Order((0..count_u32(sources.len())).collect()),
            RequestKind::ChooseReplacement { .. } => Answer::Index(0),
            RequestKind::OrderReplacementOccurrences { .. } => Answer::CostPayment(0),
            // A name must be chosen (CR 201.3): the suggestion, or the first name the question allows.
            RequestKind::ChooseName { suggestion, kind, .. } => Answer::Name(default_name(self.game.cards, *kind, *suggestion)),
            RequestKind::ChooseSubtype { choices, .. } => Answer::Subtype(choices[0]),
            RequestKind::DistributeCards { cards, destinations, .. } => {
                Answer::Placements { placements: greedy_distribution(cards, destinations), shuffle: false }
            }
            // Nothing found where finding nothing is allowed (CR 701.23b); otherwise the first cards offered, as few as the rule
            // takes.
            RequestKind::SearchLibrary { source, library, rule, .. } => {
                Answer::Cards(cantrip_engine::as_asked(&self.game, request, |q| select::first_answer(q, rule, request.player, *source, library, false)).unwrap_or_default())
            }
        })
    }

    fn matches(&self, step: &ActionStep, request: &Request) -> R<Option<Answer>> {
        use ScriptVerb as V;
        let options = match &request.kind {
            RequestKind::Priority { options } | RequestKind::PayCosts { options, .. } | RequestKind::UnlessPays { options, .. }
            | RequestKind::ActivateManaAbility { options, .. } => Some(options),
            _ => None,
        };
        Ok(match (step.verb, &request.kind) {
            // A cast an effect makes as it resolves (CR 608.2g) asks for its targets with the spell already on the
            // stack (CR 601.2a); the `Cast(...)` line that names it gives them.
            (V::Cast, RequestKind::ChooseTarget { source, purpose: Purpose::Targets, candidates, least, count, .. })
                if self.game.state.stack.iter().any(|i| i.kind == StackKind::Spell && i.object == *source) =>
            {
                self.choose_target(step, candidates, *least, *count)?
            }
            (V::Play | V::Cast | V::Activate | V::Foretell | V::Suspend | V::TakeCompanion, _) => match options {
                Some(options) => self.match_option(step, options)?,
                None => None,
            },
            (V::Pass, RequestKind::Priority { .. }) => Some(Answer::Pass),
            // How much of a spell's generic mana the player assisting with it pays (CR 702.132a): `PayCost(X: 2)`.
            (V::PayCost, RequestKind::PayCosts { announcing: true, assist: AssistStep::HelperAnnounces, most, .. }) => {
                let n = u32::from(x_of(step)?.unwrap_or(0));
                if n > *most {
                    return fail(format!("line {}: {} may pay at most {most} of the generic mana", step.line, bot(request.player)));
                }
                Some(Answer::Announce(n))
            }
            // The X of a cast an effect makes as it resolves with no "you may" to accept it with (Word of Command's "the player
            // plays that card if able"): `PayCost(X: 2)` announces it.
            (V::PayCost, RequestKind::PayCosts { announcing: true, assist: AssistStep::None, most, least, .. }) if x_of(step)?.is_some() => {
                let n = u32::from(x_of(step)?.unwrap_or(0));
                if n > *most || n < *least {
                    return fail(format!("line {}: X may be announced only from {least} to {most}", step.line));
                }
                Some(Answer::Announce(n))
            }
            (V::PayCost, RequestKind::UnlessPays { options, .. }) => {
                options.iter().find(|o| o.kind == ActionKind::PayCost).map(|o| Answer::Act(Action::of(o)))
            }
            // A payment of life alone (a shockland's 2 life, ward's): accepting it is paying it, as a "you may" is answered.
            // One with mana in it is paid with `PayCost`.
            (V::Accept, RequestKind::UnlessPays { options, total, .. }) if *total == ManaCost::ZERO => {
                options.iter().find(|o| o.kind == ActionKind::PayCost).map(|o| Answer::Act(Action::of(o)))
            }
            (V::Decline, RequestKind::UnlessPays { options, .. }) => {
                options.iter().find(|o| o.kind == ActionKind::DeclineCost).map(|o| Answer::Act(Action::of(o)))
            }
            (V::Decline, RequestKind::May { .. }) => Some(Answer::No),
            (V::Accept, RequestKind::May { .. }) => Some(Answer::Yes),
            (V::Cancel, RequestKind::PayCosts { options, .. }) => {
                options.iter().find(|o| o.kind == ActionKind::CancelCasting).map(|o| Answer::Act(Action::of(o)))
            }
            (V::Cancel, _) if request.may_cancel => Some(Answer::Cancel),
            (V::Choose, RequestKind::PayCosts { mana_abilities: true, options, .. }) if step.positional().next().is_some_and(|s| s.eq_ignore_ascii_case("Close mana window")) => {
                options.iter().find(|o| o.kind == ActionKind::ConfirmCasting).map(|o| Answer::Act(Action::of(o)))
            }
            (V::Choose, RequestKind::ChooseCostPayment { choices, .. }) => {
                if let Some(number) = step.named("Cost") {
                    let index = number.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
                    return match index.filter(|&i| i < choices.len()) {
                        Some(i) => Ok(Some(Answer::CostPayment(i))),
                        None => fail(format!("line {}: Cost must name an offered cost number", step.line)),
                    };
                }
                let Some(spec) = step.positional().next() else { return fail(format!("line {}: Choose needs a cost label or object", step.line)) };
                let mut found: Vec<usize> = choices.iter().enumerate().filter_map(|(i, c)| c.label.eq_ignore_ascii_case(spec).then_some(i)).collect();
                if found.is_empty() {
                    let needle = spec.to_lowercase();
                    found = choices.iter().enumerate().filter_map(|(i, c)| c.label.to_lowercase().contains(&needle).then_some(i)).collect();
                }
                if found.is_empty() {
                    let pool: Vec<ObjectId> = choices.iter().flat_map(|c| c.objects.iter().copied()).collect();
                    let objects = self.objects(step, spec, &pool)?;
                    found = choices.iter().enumerate().filter_map(|(i, c)| c.objects.iter().any(|id| objects.contains(id)).then_some(i)).collect();
                }
                if found.len() != 1 { return fail(format!("line {}: {spec} does not identify exactly one payment", step.line)); }
                Some(Answer::CostPayment(found[0]))
            }
            // Craft's materials (CR 702.167a): as many as it takes at most, each named.
            (V::Choose, RequestKind::ChooseCards { cards, rule, purpose: Purpose::Craft, .. }) => {
                let most = if rule.goal.is_some() { cards.len() } else { rule.count.most().unwrap_or(0) as usize };
                Some(self.pick(step, cards, most, false)?)
            }
            (V::Choose, RequestKind::ChooseCards { .. }) => Some(self.pick_by_rule(step, request)?),
            // Harmonize's creature is up to one (CR 702.180a): unless the script taps one, none is.
            (V::Choose, RequestKind::TapToReduce { cards, .. }) => Some(self.pick(step, cards, 1, false)?),
            (V::ChoosePlayer, RequestKind::ChoosePlayer { candidates, .. }) => {
                let Some(spec) = step.positional().next() else {
                    return fail(format!("line {}: ChoosePlayer needs a player", step.line));
                };
                match bot_id(spec).map(player_of) {
                    Some(p) if candidates.contains(&p) => Some(Answer::Player(p)),
                    _ => return fail(format!("line {}: {spec} is not a player who may be chosen", step.line)),
                }
            }
            (V::Discard, RequestKind::DiscardToHandSize { hand, count }) => Some(self.pick(step, hand, *count as usize, true)?),
            (V::Attack, RequestKind::DeclareAttackers { eligible, players, planeswalkers, battles, .. }) => {
                let both: Vec<ObjectId> = planeswalkers.iter().chain(battles.iter()).copied().collect();
                self.attack(step, eligible, players, &both)?
            },
            (V::Block, RequestKind::DeclareBlockers { eligible, attackers, allowed, requirements }) => {
                self.block(step, eligible, attackers, allowed, requirements)?
            }
            (V::AssignDamage, RequestKind::AssignCombatDamage { divisions }) => self.assign_damage(step, divisions)?,
            // "Choose odd or even" is a name in the C# engine's scripts: `Name(Odd)`.
            (V::Modes | V::Name, RequestKind::ChooseModes { modes, eligible, count, at_most, .. }) => {
                Some(self.modes(step, modes, eligible, *count, (*at_most).max(*count))?)
            }
            (V::Number, RequestKind::ChooseNumber { least, most, .. }) => {
                let spec = step.positional().next().unwrap_or("").trim();
                let Some(value) = spec.parse::<u32>().ok().filter(|n| (*least..=*most).contains(n)) else {
                    return fail(format!("line {}: {spec} is not a number between {least} and {most}", step.line));
                };
                Some(Answer::Announce(value))
            }
            (V::Target, RequestKind::ChooseTarget { candidates, least, count, replacing, .. }) => {
                // A script may name the original target to keep it. The wire answer is
                // empty, so the old target is never offered as a new candidate (115.7d).
                let named: Vec<&str> = step.positional().collect();
                if let (Some(replacing), [spec]) = (replacing, named.as_slice())
                    && self.target(step, spec, &[replacing.current])?.is_some()
                {
                    Some(Answer::Targets(Vec::new()))
                } else {
                    self.choose_target(step, candidates, *least, *count)?
                }
            }
            (V::Divide, RequestKind::ChooseDividedTargets { candidates, .. }) => Some(self.divide(step, candidates)?),
            (V::RemoveCounters, RequestKind::RemoveCounters { pools, total, up_to, .. }) => Some(self.remove_counters(step, pools, *total, *up_to)?),
            (V::Colors, RequestKind::ChooseColors { choices, count, .. }) => {
                let mut colors = Vec::new();
                for spec in step.positional() {
                    match color_named(spec, false) {
                        Some(c) if choices.has(c) => colors.push(c),
                        _ => return fail(format!("line {}: {spec} is not a color on offer", step.line)),
                    }
                }
                if colors.len() != *count as usize {
                    return fail(format!("line {}: {} colors wanted", step.line, count));
                }
                Some(Answer::Colors(colors))
            }
            (V::PlayFirst, RequestKind::ChooseStartingPlayer { .. }) => Some(Answer::Player(request.player)),
            (V::DrawFirst, RequestKind::ChooseStartingPlayer { candidates }) => {
                let at = candidates.iter().position(|&p| p == request.player).unwrap_or(0);
                Some(Answer::Player(candidates[(at + 1) % candidates.len()]))
            }
            (V::Triggers, RequestKind::OrderTriggers { sources, abilities }) => Some(self.order_triggers(step, sources, abilities)?),
            (V::Replace, RequestKind::ChooseReplacement { sources, hints, .. }) => Some(self.replacement(step, sources, hints)?),
            (V::Replace, RequestKind::OrderReplacementOccurrences { occurrences }) => {
                let spec = step.positional().next().unwrap_or("");
                let index = spec.parse::<usize>().ok().and_then(|n| n.checked_sub(1))
                    .filter(|&i| i < occurrences.len())
                    .ok_or_else(|| Fail(format!("line {}: choose an occurrence number from 1 to {}", step.line, occurrences.len())))?;
                Some(Answer::CostPayment(index))
            },
            (V::Arrange, RequestKind::DistributeCards { cards, destinations, may_shuffle, .. }) => {
                Some(self.arrange(step, cards, destinations, *may_shuffle)?)
            }
            (V::Search, RequestKind::SearchLibrary { .. }) => Some(self.pick_by_rule(step, request)?),
            // "Choose a creature type" is a modes question in the C# engine: `Modes(Elf)`.
            (V::Modes, RequestKind::ChooseSubtype { choices, .. }) => {
                let spec = step.positional().next().unwrap_or("").trim();
                match choices.iter().copied().find(|s| s.name().eq_ignore_ascii_case(spec)) {
                    Some(s) => Some(Answer::Subtype(s)),
                    None => return fail(format!("line {}: {spec} is not a type the question offers", step.line)),
                }
            }
            (V::Name, RequestKind::ChooseName { .. }) => {
                let spec = step.positional().next().unwrap_or("").trim();
                match self.game.cards.find(spec) {
                    Some(card) => Some(Answer::Name(Some(card))),
                    None => return fail(format!("line {}: no card is named {spec}", step.line)),
                }
            }
            (V::Mulligan, RequestKind::Mulligan { .. }) => Some(Answer::Yes),
            (V::Keep, RequestKind::Mulligan { .. }) => Some(Answer::No),
            _ => None,
        })
    }

    // --- Names ------------------------------------------------------------------------------------------------

    fn holder(&self, id: ObjectId) -> PlayerId {
        let obj = self.game.state.obj(id);
        if obj.zone.is(ZoneKind::Battlefield) || obj.zone.is(ZoneKind::Stack) || obj.zone.is(ZoneKind::PhasedOut) { obj.controller } else { obj.owner }
    }

    /// A zone's objects as the C# engine lists them: libraries, graveyards and the stack top first.
    fn zone_objects(&self, kind: ZoneKind) -> Vec<ObjectId> {
        let s = &self.game.state;
        let mut ids: Vec<ObjectId> = match kind {
            ZoneKind::Battlefield => s.battlefield().to_vec(),
            ZoneKind::Stack => s.zone(Zone::STACK).iter().rev().copied().collect(),
            ZoneKind::Exile => {
                let mut all: Vec<ObjectId> = s.seats().flat_map(|p| s.zone(Zone::exile(p)).to_vec()).collect();
                all.sort();
                all
            }
            ZoneKind::Graveyard => s.seats().flat_map(|p| s.zone(Zone::graveyard(p)).iter().rev().copied().collect::<Vec<_>>()).collect(),
            ZoneKind::Library => s.seats().flat_map(|p| s.zone(Zone::library(p)).to_vec()).collect(),
            ZoneKind::Hand => s.seats().flat_map(|p| s.zone(Zone::hand(p)).to_vec()).collect(),
            ZoneKind::Command => s.zone(Zone::COMMAND).to_vec(),
            ZoneKind::Sideboard => s.seats().flat_map(|p| s.zone(Zone::sideboard(p)).to_vec()).collect(),
            ZoneKind::PhasedOut => s.zone(Zone::PHASED_OUT).to_vec(),
            ZoneKind::Gone => Vec::new(),
        };
        ids.retain(|&id| live(s, id));
        ids
    }

    fn same_named(&self, kind: ZoneKind, name: &str, holder: PlayerId) -> Vec<ObjectId> {
        self.zone_objects(kind)
            .into_iter()
            .filter(|&id| self.holder(id) == holder && self.game.known_name(id).eq_ignore_ascii_case(name))
            .collect()
    }

    /// Check a refused mana activation at the actual payment, including after its 601.2g window closed. A mana
    /// ability cannot be activated after 601.2h begins, even if its source is untapped (CR 601.2g-h, 605.3a).
    /// A life-only payment is no mana window, and a non-mana ability instead waits for priority (CR 602.2).
    fn refused_at_payment(&self, step: &ActionStep, kind: &RequestKind) -> bool {
        let asks_mana = match kind {
            RequestKind::PayCosts { total, announcing: false, .. } | RequestKind::UnlessPays { total, .. } => !total.is_zero(),
            _ => false,
        };
        asks_mana && step.verb == ScriptVerb::Activate && self.names_only_mana_abilities(step)
    }

    /// Whether the activated abilities a refused `Activate` line names - every one of the named object's, or those its
    /// `Ability:` picks - are all mana abilities (CR 605.1a), and there is at least one.
    fn names_only_mana_abilities(&self, step: &ActionStep) -> bool {
        let g = &self.game;
        let needle = step.named("Ability").map(|a| a.to_lowercase());
        let mut any = false;
        for id in (0..g.state.objects.len()).map(|i| ObjectId(i as u32)) {
            if !self.is_source(step, Some(id)) {
                continue;
            }
            for (i, a) in g.chars(id).abilities().enumerate() {
                let AbilityDef::Activated(d) = g.cards.ability(a) else { continue };
                let named = match needle.as_deref() {
                    None => true,
                    Some(n) => match n.strip_prefix('#').and_then(|n| n.parse::<usize>().ok()) {
                        Some(n) => i + 1 == n,
                        None => d.text.to_lowercase().contains(n),
                    },
                };
                if named {
                    if !d.is_mana_ability() {
                        return false;
                    }
                    any = true;
                }
            }
        }
        any
    }

    /// A mana ability the player has of their own (CR 605.1a, 611.2a), or an action an effect lets them take at a later time
    /// (CR 116.2c: Channel's), named by the card that gave it and no zone, `Bot1.Channel.Activate`: it has no source, so it
    /// is offered wherever that card has gone.
    fn is_players_ability(&self, step: &ActionStep, option: &ActionOption) -> bool {
        let (Some(source), Some(card)) = (option.source, &step.card) else { return false };
        option.index >= PLAYER_SPECIAL_ACTION
            && step.zone.is_none()
            && self.game.cards.get(self.game.state.obj(source).card).name.eq_ignore_ascii_case(card)
    }

    fn is_source(&self, step: &ActionStep, source: Option<ObjectId>) -> bool {
        let Some(id) = source else { return false };
        let s = &self.game.state;
        if !live(s, id) {
            return false;
        }
        let Some(card) = &step.card else { return false };
        if !self.game.known_name(id).eq_ignore_ascii_case(card) {
            return false;
        }
        let zone = s.obj(id).zone.kind();
        if let Some(z) = step.zone.and_then(engine_zone)
            && z != zone
        {
            return false;
        }
        if let Some(n) = step.copy {
            let list = self.same_named(zone, card, self.holder(id));
            return list.get(n - 1) == Some(&id);
        }
        true
    }

    /// The objects of `pool` a spec names (`Objects` in the C# runner).
    fn objects(&self, step: &ActionStep, spec: &str, pool: &[ObjectId]) -> R<Vec<ObjectId>> {
        let mut parts: Vec<&str> = spec.split('.').collect();
        let mut holder = None;
        let mut zone = None;
        if parts.len() > 1
            && let Some(b) = bot_id(parts[0])
        {
            holder = Some(player_of(b));
            parts.remove(0);
        }
        // `Gone.Forest`: an object that is no longer the object it was (CR 400.7) - one that left the game with a player
        // who left it (CR 800.4a) - for a refusal that shows it is not offered.
        let gone = parts.len() > 1 && parts[0].eq_ignore_ascii_case("Gone");
        if gone {
            parts.remove(0);
        }
        if parts.len() > 1
            && let Some(z) = parse::ZoneKind::parse(parts[0])
        {
            zone = engine_zone(z);
            parts.remove(0);
        }
        let mut name = parts.join(".").trim().to_string();
        let mut copy = None;
        if let Some((base, n)) = split_copy(&name) {
            name = base;
            copy = Some(n);
        }
        let known = self.game.cards.find(&name).is_some() || self.game.state.objects.iter().enumerate().any(|(i, _)| self.game.known_name(ObjectId(i as u32)).eq_ignore_ascii_case(&name));
        if !known {
            return fail(format!("line {}: no card is named \"{name}\"", step.line));
        }
        let s = &self.game.state;
        Ok(pool
            .iter()
            .copied()
            .filter(|&id| {
                if live(s, id) == gone || !self.game.known_name(id).eq_ignore_ascii_case(&name) {
                    return false;
                }
                let kind = s.obj(id).zone.kind();
                if zone.is_some_and(|z| z != kind) || holder.is_some_and(|h| h != self.holder(id)) {
                    return false;
                }
                match copy {
                    Some(n) => self.same_named(kind, &name, self.holder(id)).get(n - 1) == Some(&id),
                    None => true,
                }
            })
            .collect())
    }

    fn target(&self, step: &ActionStep, spec: &str, candidates: &[Target]) -> R<Option<Target>> {
        if let Some(b) = bot_id(spec) {
            let p = player_of(b);
            return Ok(candidates.iter().copied().find(|&t| t == Target::Player(p)));
        }
        // A stack ability's identity and ordinal are independent of this question's candidates.
        if let Some(ability) = self.stack_ability(spec) {
            return Ok(ability.filter(|ability| candidates.contains(ability)));
        }
        let pool: Vec<ObjectId> = candidates.iter().filter_map(|t| t.object()).collect();
        let found = self.objects(step, spec, &pool)?;
        let Some(&first) = found.first() else { return Ok(None) };
        let place = |id: ObjectId| (self.game.state.obj(id).zone.kind(), self.holder(id));
        if found.iter().any(|&id| place(id) != place(first)) {
            return fail(format!("line {}: {spec} could be more than one card; write the one meant", step.line));
        }
        Ok(Some(Target::Object(first)))
    }

    /// `None` means no ability has this source name; `Some(None)` means the name exists but that ordinal does not.
    fn stack_ability(&self, spec: &str) -> Option<Option<Target>> {
        let (zone, name) = spec.split_once('.')?;
        if !zone.eq_ignore_ascii_case("Stack") { return None; }
        let (name, nth) = match name.rsplit_once('#') {
            Some((n, k)) if k.trim().parse::<usize>().is_ok_and(|k| k > 0) => (n, k.trim().parse::<usize>().unwrap() - 1),
            _ => (name, 0),
        };
        let abilities: Vec<Target> = self.game.state.stack.iter().rev()
            .filter(|i| i.kind != StackKind::Spell && self.game.known_name(i.object).eq_ignore_ascii_case(name.trim()))
            .map(|i| Target::Ability(i.serial)).collect();
        (!abilities.is_empty()).then(|| abilities.get(nth).copied())
    }

    /// The cards a `Choose(..)` or `Search(..)` line names for a choice of cards or a library search, judged by the question's
    /// own rule as a player picks (`selection_verdict`): each name is the first card of that name that may be added to the
    /// ones named before it, and together they must be an answer.
    fn pick_by_rule(&self, step: &ActionStep, request: &Request) -> R<Answer> {
        let mut chosen: Vec<ObjectId> = Vec::new();
        for spec in step.positional() {
            let Some((cards, verdict)) = selection_verdict(&self.game, request, &chosen) else {
                return fail(format!("line {}: not a choice of cards", step.line));
            };
            let addable: Vec<ObjectId> = verdict.addable.ones().map(|i| cards[i]).collect();
            // An object that has changed zones since (CR 400.7) may still be chosen as what it was, as "a source of your choice"
            // may be (CR 609.7a: a Dragonhawk exiled while its waiting ability names it): named when no live object is.
            let gone = || addable.iter().copied().find(|&id| !live(&self.game.state, id) && self.game.known_name(id).eq_ignore_ascii_case(spec.trim()));
            match self.objects(step, spec, &addable)?.first().copied().or_else(gone) {
                Some(id) => chosen.push(id),
                None => return fail(format!("line {}: {spec} is not among the cards that may be chosen", step.line)),
            }
        }
        let complete = selection_verdict(&self.game, request, &chosen).is_some_and(|(_, verdict)| verdict.complete);
        if !complete {
            let wanted = match &request.kind {
                RequestKind::ChooseCards { rule, .. } | RequestKind::SearchLibrary { rule, .. } => count_words(rule.count),
                _ => String::new(),
            };
            return fail(format!("line {}: {wanted} cards wanted, the line names {}, which the question does not take", step.line, chosen.len()));
        }
        Ok(Answer::Cards(chosen))
    }

    fn pick(&self, step: &ActionStep, pool: &[ObjectId], count: usize, exactly: bool) -> R<Answer> {
        let mut chosen: Vec<ObjectId> = Vec::new();
        for spec in step.positional() {
            let found = self.objects(step, spec, pool)?;
            match found.into_iter().find(|id| !chosen.contains(id)) {
                Some(id) => chosen.push(id),
                None => return fail(format!("line {}: {spec} is not among the cards that may be chosen", step.line)),
            }
        }
        if (exactly && chosen.len() != count as usize) || chosen.len() > count as usize {
            return fail(format!("line {}: {} cards wanted, the line names {}", step.line, count, chosen.len()));
        }
        Ok(Answer::Cards(chosen))
    }

    /// The refused block `Blocker > Attacker` (see the loop above) when no blockers question was asked in the step.
    fn check_block_never_asked(&self, action: &ActionStep, line: usize, text: &str) -> R<()> {
        let defender = player_of(action.bot);
        let battlefield: Vec<ObjectId> = self.game.state.battlefield().to_vec();
        for spec in action.positional() {
            let parts: Vec<&str> = spec.split('>').collect();
            if parts.len() != 2 {
                return fail(format!("line {line}: write a refused block as \"Blocker > Attacker\""));
            }
            let blockers: Vec<ObjectId> = self
                .objects(action, parts[0].trim(), &battlefield)?
                .into_iter()
                .filter(|&b| self.game.state.obj(b).controller == defender && !self.game.state.obj(b).tapped && self.game.chars(b).is(CardType::Creature))
                .collect();
            // The attackers that player is the defending player of: those attacking them, a planeswalker they control or a
            // battle they protect (CR 508.5, 802.4a).
            let attacking: Vec<ObjectId> =
                self.game.state.attackers.iter().filter(|a| a.defending == defender).map(|a| a.id).collect();
            let attackers = self.objects(action, parts[1].trim(), &attacking)?;
            if blockers.is_empty() || attackers.is_empty() {
                return fail(format!("line {line}: {text} proves nothing: the blocker must be an untapped creature of the defender and the attacker must be attacking that player, a planeswalker of theirs or a battle they protect"));
            }
            if self.game.state.blocks.iter().any(|b| blockers.contains(&b.blocker) && attackers.contains(&b.attacker)) {
                return fail(format!("line {line} says {text} must not be allowed, but the block was made"));
            }
        }
        Ok(())
    }

    /// `Blocker > Attacker` per block; only a pair the request allows.
    /// A refused block or attack (`! Bot2.Block(Bear > Ox)`, `! Bot1.Attack(Bear > Bot2.Battlefield.Karn)`): checked at the
    /// player's next declaration, failing if that pair is allowed. Both sides must be in the question, or the refusal
    /// proves nothing.
    fn check_refused_declaration(&self, action: &ActionStep, line: usize, text: &str, request: &Request) -> R<()> {
        match &request.kind {
            // A bare Number refuses the question; Number(n) refuses only that
            // answer, leaving this very question for the next scripted line.
            RequestKind::ChooseNumber { least, most, .. } => {
                let spec = action.positional().next().unwrap_or("").trim();
                let Ok(value) = spec.parse::<u32>() else {
                    return fail(format!("line {line}: {spec} is not a number"));
                };
                if check_answer(&self.game, request, &Answer::Announce(value)).is_ok() {
                    return fail(format!("line {line} says {text} must not be allowed, but a number from {least} to {most} may be chosen"));
                }
            }
            // `! Bot1.ChoosePlayer(Bot1)`: that player is no answer the question accepts - not among its candidates (Shinryu,
            // Transcendent Rival's "choose an opponent" leaves its controller out), judged by the rules' own check of the answer.
            RequestKind::ChoosePlayer { .. } => {
                let Some(spec) = action.positional().next() else {
                    return fail(format!("line {line}: {text}: name the player that must not be chosen"));
                };
                let Some(p) = bot_id(spec).map(player_of) else { return fail(format!("line {line}: {spec} is not a player")) };
                if p.0 as usize >= self.game.state.players.len() {
                    return fail(format!("line {line}: {text} proves nothing: there is no {spec} in the game"));
                }
                if check_answer(&self.game, request, &Answer::Player(p)).is_ok() {
                    return fail(format!("line {line} says {text} must not be choosable, but it is"));

                }
            }
            RequestKind::DeclareBlockers { eligible, attackers, allowed, requirements } => {
                // `! Bot2.Block()`: declaring no blockers at all is refused, because some creature must block (CR 509.1c).
                if action.positional().next().is_none() {
                    if check_answer(&self.game, request, &Answer::Block(Vec::new())).is_ok() {
                        return fail(format!("line {line} says {text} must not be allowed, but declaring no blockers is"));
                    }
                    return Ok(());
                }
                // The declaration the line names, the first candidate for each side of each pair.
                let mut pairs: Vec<(ObjectId, ObjectId)> = Vec::new();
                for spec in action.positional() {
                    if let Some((blk, atk)) = spec.split_once('>')
                        && let (Some(&b), Some(&a)) =
                            (self.objects(action, blk.trim(), eligible)?.first(), self.objects(action, atk.trim(), attackers)?.first())
                    {
                        pairs.push((b, a));
                    }
                }
                // A declaration of blocks each allowed alone is judged as a whole (CR 509.1a-c, the core's validator): refused
                // when it may not be declared as it is - an attacker short of the blockers menace requires, or over the most it
                // allows, or fewer requirements obeyed than a declaration could (Lure, "blocks this turn if able").
                if pairs.len() == action.positional().count() && pairs.iter().all(|p| allowed.contains(p)) {
                    if requirements.judge(allowed, &pairs, false).complete {
                        return fail(format!("line {line} says {text} must not be allowed, but it is"));
                    }
                    return Ok(());
                }
                for spec in action.positional() {
                    let parts: Vec<&str> = spec.split('>').collect();
                    if parts.len() != 2 {
                        return fail(format!("line {line}: write a refused block as \"Blocker > Attacker\""));
                    }
                    let blockers = self.objects(action, parts[0].trim(), eligible)?;
                    let targets = self.objects(action, parts[1].trim(), attackers)?;
                    // A blocker left out of the question is a refusal only if it is an untapped creature of the player
                    // asked, so that it is an effect ("can't block") that keeps it out and not a tapped or absent creature.
                    if blockers.is_empty() {
                        let mine: Vec<ObjectId> = self
                            .game
                            .state
                            .battlefield()
                            .iter()
                            .copied()
                            .filter(|&id| !self.game.state.obj(id).tapped && self.game.state.obj(id).controller == player_of(action.bot))
                            .collect();
                        if self.objects(action, parts[0].trim(), &mine)?.is_empty() {
                            return fail(format!("line {line}: {text} proves nothing: the blocker must be an untapped creature of the defender"));
                        }
                    }
                    if targets.is_empty() {
                        // An attacker attacking another defending player, a planeswalker they control or a battle they
                        // protect is in that player's question and never this one's (CR 802.4a): the refusal holds.
                        let combat = &self.game.state.attackers;
                        let defender = combat.iter().find(|a| attackers.contains(&a.id)).map(|a| a.defending);
                        let elsewhere: Vec<ObjectId> =
                            combat.iter().filter(|a| defender.is_some_and(|d| d != a.defending)).map(|a| a.id).collect();
                        if !self.objects(action, parts[1].trim(), &elsewhere)?.is_empty() {
                            continue;
                        }
                        return fail(format!("line {line}: {text} proves nothing: the attacker must be in the question, or attacking another player"));
                    }
                    if blockers.is_empty() {
                        continue;
                    }
                    if blockers.iter().any(|&b| targets.iter().any(|&a| allowed.contains(&(b, a)))) {
                        return fail(format!("line {line} says {text} must not be allowed, but it is"));
                    }
                }
            }
            RequestKind::DeclareAttackers { eligible, players, planeswalkers, battles, requirements, costs, .. } => {
                // `! Bot1.Attack()`: declaring no attackers at all is refused, because some creature must attack (CR 508.1d).
                if action.positional().next().is_none() {
                    if check_answer(&self.game, request, &Answer::Attack(Vec::new())).is_ok() {
                        return fail(format!("line {line} says {text} must not be allowed, but declaring no attackers is"));
                    }
                    return Ok(());
                }
                // Several attacks named together are one declaration (CR 508.1a), judged as a whole by the core's validator:
                // refused when it may not be declared as it is, even though each attack alone is legal - a cap on how many
                // creatures may attack one target (CR 508.1c) is what such a line proves. One attack with `Alone: yes` is a
                // declaration of that attack and nothing else: "can't attack alone" (CR 508.1c) refuses it, though the same
                // attack beside another is legal.
                if action.positional().count() > 1 || action.named("Alone").is_some_and(|v| v.trim().eq_ignore_ascii_case("yes")) {
                    let on_battlefield: Vec<ObjectId> = self.game.state.battlefield().to_vec();
                    let mut pairs: Vec<(ObjectId, Target)> = Vec::new();
                    for spec in action.positional() {
                        let Some((attacker, target)) = spec.split_once('>') else { break };
                        let Some(&attacker) = self.objects(action, attacker.trim(), eligible)?.first() else { break };
                        let target = match bot_id(target.trim()) {
                            Some(b) if players.contains(&player_of(b)) => Target::Player(player_of(b)),
                            Some(_) => break,
                            None => match self.objects(action, target.trim(), &on_battlefield)?.into_iter().find(|f| planeswalkers.contains(f) || battles.contains(f)) {
                                Some(id) => Target::Object(id),
                                None => break,
                            },
                        };
                        pairs.push((attacker, target));
                    }
                    if pairs.len() == action.positional().count() {
                        let targets = attack_targets(players, planeswalkers, battles);
                        if requirements.judge(eligible, &targets, costs, &pairs, false).complete {
                            return fail(format!("line {line} says {text} must not be allowed, but it is"));
                        }
                        return Ok(());
                    }
                }
                for spec in action.positional() {
                    let parts: Vec<&str> = spec.split('>').collect();
                    if parts.len() != 2 {
                        return fail(format!("line {line}: write a refused attack as \"Attacker > Target\""));
                    }
                    if self.objects(action, parts[0].trim(), eligible)?.is_empty() {
                        // An attacker the question leaves out is a refusal worth proving when only a restriction (Defender,
                        // "can't attack", summoning sickness) can be the reason: it is the asked player's own and untapped,
                        // and another creature of theirs is offered, so the declaration is being asked at all.
                        let on_battlefield: Vec<ObjectId> = self.game.state.battlefield().to_vec();
                        let named = self.objects(action, parts[0].trim(), &on_battlefield)?;
                        let player = player_of(action.bot);
                        let restricted = !eligible.is_empty()
                            && named.iter().any(|&id| {
                                let obj = self.game.state.obj(id);
                                self.game.controller(id) == player && !obj.tapped
                            });
                        if !restricted {
                            return fail(format!("line {line}: {text} proves nothing: the attacker must be able to attack"));
                        }
                        continue;
                    }
                    let on_battlefield: Vec<ObjectId> = self.game.state.battlefield().to_vec();
                    let offered = match bot_id(parts[1]) {
                        Some(b) => players.contains(&player_of(b)),
                        None => {
                            let found = self.objects(action, parts[1].trim(), &on_battlefield)?;
                            if found.is_empty() {
                                return fail(format!("line {line}: {text} proves nothing: nothing of that name to attack"));
                            }
                            found.iter().any(|f| planeswalkers.contains(f) || battles.contains(f))
                        }
                    };
                    if offered {
                        // Offered as a pair, the attack may still be one no legal declaration holds: a creature that must attack a
                        // certain player sent elsewhere while attacking that player is free (CR 508.1d). The rules' validator says
                        // whether any does (the attacks it offers on no attacks); none does, the refusal holds.
                        let attacker = self.objects(action, parts[0].trim(), eligible)?[0];
                        let target = match bot_id(parts[1]) {
                            Some(b) => Target::Player(player_of(b)),
                            None => Target::Object(
                                self.objects(action, parts[1].trim(), &on_battlefield)?
                                    .into_iter()
                                    .find(|f| planeswalkers.contains(f) || battles.contains(f))
                                    .expect("offered"),
                            ),
                        };
                        let extends = match &request.kind {
                            RequestKind::DeclareAttackers { requirements, costs, .. } => {
                                let targets = attack_targets(players, planeswalkers, battles);
                                requirements.judge(eligible, &targets, costs, &[], true).addable.contains(&(attacker, target))
                            }
                            _ => false,
                        };
                        if extends {
                            return fail(format!("line {line} says {text} must not be allowed, but it is"));
                        }
                    }
                }
            }
            RequestKind::ChooseModes { modes, source, .. } => {
                let mut chosen = Vec::new();
                // `! Bot1.Modes(Count: 0)`: choosing no mode at all, which no answer naming modes can say.
                if let Some(wanted) = action.named("Count") {
                    if wanted.trim() != "0" {
                        return fail(format!("line {line}: {text}: only Count: 0 (choosing no mode) can be refused this way; name the modes otherwise"));
                    }
                    if check_answer(&self.game, request, &Answer::Modes(chosen)).is_ok() {
                        return fail(format!("line {line} says {text} must not be a choice the question allows, but it is"));
                    }
                    return Ok(());
                }
                // A mode named by its text that the question does not have at all is not offered, which is what the line
                // says (a fused cast over a mana-value limit, `! Bot1.Modes(Fuse)`) - but only a mode the source could
                // offer somewhere (`modes_the_source_could_offer`): a name it never could is a typo, and fails.
                let mut absent = false;
                let could = modes_the_source_could_offer(&self.game, *source);
                for spec in action.positional() {
                    let index = match spec.trim().parse::<usize>() {
                        Ok(n) if n >= 1 => n - 1,
                        _ => match modes.iter().position(|m| label_text_in(self.game.cards, m).to_lowercase().contains(&spec.trim().to_lowercase())) {
                            Some(i) => i,
                            None if could.iter().any(|m| m.to_lowercase().contains(&spec.trim().to_lowercase())) => {
                                absent = true;
                                continue;
                            }
                            None => return fail(format!("line {line}: no mode reads \"{spec}\", and {} could offer none that does", self.game.known_name(*source))),
                        },
                    };
                    if index >= modes.len() {
                        return fail(format!("line {line}: there is no mode {spec}"));
                    }
                    chosen.push(index as u8);
                }
                // The rules' own check of the answer (a mode twice is refused unless the question lets a mode repeat).
                if !absent && check_answer(&self.game, request, &Answer::Modes(chosen)).is_ok() {
                    return fail(format!("line {line} says {text} must not be a choice the question allows, but it is"));
                }
            }
            // `! Bot1.Modes(Elf)` at a subtype question ("choose a land type", a text change's "a different one"): the named
            // subtype is no answer the question accepts, judged by the rules' own check of the answer. A name that is no
            // subtype at all is a typo, and proves nothing.
            RequestKind::ChooseSubtype { .. } => {
                for spec in action.positional() {
                    let Some(subtype) = Subtype::named(spec.trim()) else {
                        return fail(format!("line {line}: {text} proves nothing: no subtype is named {}", spec.trim()));
                    };
                    if check_answer(&self.game, request, &Answer::Subtype(subtype)).is_ok() {
                        return fail(format!("line {line} says {text} must not be a choice the question allows, but it is"));
                    }
                }
            }
            RequestKind::ChooseDividedTargets { candidates, .. } => {
                // `! Bot1.Divide(Grizzly Bears: 1; Bot2.Battlefield.Elvish Mystic: 1)`: a target named that the question
                // does not offer, though it is in the game, makes the division refused (CR 601.2c).
                let everything: Vec<ObjectId> = (0..self.game.state.objects.len() as u32).map(ObjectId).collect();
                for piece in action.positional() {
                    let who = piece.rsplit_once(':').map_or(piece, |(who, _)| who).trim();
                    if self.target(action, who, candidates)?.is_none() {
                        if bot_id(who).is_none() && self.objects(action, who, &everything)?.is_empty() {
                            return fail(format!("line {line}: {text} proves nothing: no such card is in the game"));
                        }
                        return Ok(());
                    }
                }
                let answer = self.divide(action, candidates)?;
                if check_answer(&self.game, request, &answer).is_ok() {
                    return fail(format!("line {line} says {text} must not be a division the question accepts, but it is"));
                }
            }
            RequestKind::ChooseTarget { candidates, least, count, .. } => {
                // `! Bot1.Target(Count: 2)`: the question does not take that many targets (CR 601.2c), though it has the
                // candidates for it; `Count: 0` is choosing none.
                if let Some(wanted) = action.named("Count") {
                    let Ok(wanted) = wanted.trim().parse::<usize>() else { return fail(format!("line {line}: {wanted} is not a number")) };
                    if wanted > candidates.len() {
                        return fail(format!("line {line}: {text} proves nothing: there are only {} candidates", candidates.len()));
                    }
                    if wanted >= *least as usize && wanted <= *count as usize {
                        return fail(format!("line {line} says {text} must not be a number of targets the question takes, but it is"));
                    }
                }
                let everything: Vec<ObjectId> = (0..self.game.state.objects.len() as u32).map(ObjectId).collect();
                // Several names that are all candidates are one answer, which the question must refuse: more targets than
                // the slot takes (`! Bot1.Target(A; B; C)` for "up to two"), or the same object named twice,
                // `! Bot1.Target(Grizzly Bears; Grizzly Bears)` (CR 115.3: one object is not chosen twice for one word
                // "target"), which must then be as many as the slot takes, so that the repetition is what is refused.
                let named: Vec<Option<Target>> = action.positional().map(|spec| self.target(action, spec.trim(), candidates)).collect::<R<_>>()?;
                // A lone name that is a candidate is one answer too when the slot takes more than one target (`! Bot1.Target(A)` for
                // "two target creatures"): too few, which the question must refuse.
                let too_few = named.len() == 1 && *least > 1;
                if (named.len() > 1 || too_few) && named.iter().all(Option::is_some) {
                    let repeated = named.iter().enumerate().any(|(i, t)| named[..i].contains(t));
                    if repeated
                        && let RequestKind::ChooseTarget { least, count, .. } = &request.kind
                        && (named.len() > *count as usize || named.len() < *least as usize)
                    {
                        return fail(format!("line {line}: {text} proves nothing: the question takes {least} to {count} targets"));
                    }
                    let answer = Answer::Targets(named.into_iter().flatten().collect());
                    if check_answer(&self.game, request, &answer).is_ok() {
                        return fail(format!("line {line} says {text} must not be an answer the question accepts, but it is"));
                    }
                    return Ok(());
                }
                for spec in action.positional() {
                    // Resolve a named stack ability against the stack itself, not only the offered
                    // candidates. Its source may be on the battlefield or have left the game.
                    // Prefer that ability over a same-named spell, as target() does when offered.
                    if let Some(ability) = self.stack_ability(spec.trim()) {
                        let Some(ability) = ability else {
                            return fail(format!("line {line}: {text} proves nothing: no such ability is on the stack"));
                        };
                        if candidates.contains(&ability) {
                            return fail(format!("line {line} says {text} must not be a legal target, but it is"));
                        }
                        continue;
                    }
                    if bot_id(spec).is_none() && self.objects(action, spec.trim(), &everything)?.is_empty() {
                        return fail(format!("line {line}: {text} proves nothing: no such card is in the game"));
                    }
                    if self.target(action, spec.trim(), candidates)?.is_some() {
                        return fail(format!("line {line} says {text} must not be a legal target, but it is"));
                    }
                }
            }
            // `! Bot1.Choose(Ornithopter)` for craft: no such material may be chosen. Naming only materials that may be, it is
            // one answer the question must refuse instead: too few for "two creatures" (CR 702.167a).
            RequestKind::ChooseCards { cards, purpose: Purpose::Craft, .. }
                if !action.positional().next().is_none()
                    && action.positional().all(|spec| self.objects(action, spec.trim(), cards).is_ok_and(|found| !found.is_empty())) =>
            {
                let mut chosen: Vec<ObjectId> = Vec::new();
                for spec in action.positional() {
                    if let Some(id) = self.objects(action, spec.trim(), cards)?.into_iter().find(|id| !chosen.contains(id)) {
                        chosen.push(id);
                    }
                }
                if check_answer(&self.game, request, &Answer::Cards(chosen)).is_ok() {
                    return fail(format!("line {line} says {text} must not be an answer the question accepts, but it is"));
                }
            }
            // `! Bot1.Choose(A; B)` for a part of a cost with a total to come to (collect evidence, crew): the cards named are one
            // answer the question must refuse - their total short of the least, a negative power taking from it - or a card it does
            // not offer (one the cost cannot take: another colour, another graveyard) that is in the game.
            RequestKind::ChooseCards { cards, rule, .. } if rule.goal.is_some() && action.positional().next().is_some() => {
                let everything: Vec<ObjectId> = (0..self.game.state.objects.len() as u32).map(ObjectId).collect();
                let mut chosen: Vec<ObjectId> = Vec::new();
                for spec in action.positional() {
                    match self.objects(action, spec.trim(), cards)?.into_iter().find(|id| !chosen.contains(id)) {
                        Some(id) => chosen.push(id),
                        None if self.objects(action, spec.trim(), &everything)?.is_empty() => {
                            return fail(format!("line {line}: {text} proves nothing: no such card is in the game"));
                        }
                        None => return Ok(()),
                    }
                }
                if check_answer(&self.game, request, &Answer::Cards(chosen)).is_ok() {
                    return fail(format!("line {line} says {text} must not be an answer the question accepts, but it is"));
                }
            }
            RequestKind::ChooseCards { .. } | RequestKind::TapToReduce { .. } => {
                // What may be chosen at all: the cards its rule lets be picked first.
                let eligible = &first_choices(&self.game, request);
                let everything: Vec<ObjectId> = (0..self.game.state.objects.len() as u32).map(ObjectId).collect();
                // Several names that are all eligible are one answer, which the question must refuse: more cards than it takes
                // (`! Bot1.Choose(A; B; C)` for "up to two"), as for targets.
                if matches!(request.kind, RequestKind::ChooseCards { .. }) && action.positional().count() > 1 {
                    let mut named: Vec<ObjectId> = Vec::new();
                    for spec in action.positional() {
                        match self.objects(action, spec.trim(), eligible)?.into_iter().find(|id| !named.contains(id)) {
                            Some(id) => named.push(id),
                            None => break,
                        }
                    }
                    if named.len() == action.positional().count() {
                        if check_answer(&self.game, request, &Answer::Cards(named)).is_ok() {
                            return fail(format!("line {line} says {text} must not be an answer the question accepts, but it is"));
                        }
                        return Ok(());
                    }
                }
                // `! Bot1.Choose()`: choosing nothing is an answer the question must refuse (a mandatory "put a land card").
                if matches!(request.kind, RequestKind::ChooseCards { .. }) && action.positional().next().is_none() && check_answer(&self.game, request, &Answer::Cards(Vec::new())).is_ok() {
                    return fail(format!("line {line} says {text} must not be an answer the question accepts, but it is"));
                }
                for spec in action.positional() {
                    if self.objects(action, spec.trim(), &everything)?.is_empty() {
                        return fail(format!("line {line}: {text} proves nothing: no such card is in the game"));
                    }
                    if !self.objects(action, spec.trim(), eligible)?.is_empty() {
                        return fail(format!("line {line} says {text} must not be choosable, but it is"));
                    }
                }
            }
            // `! Bot1.RemoveCounters(Dyadrine, Synthesis Amalgam: 2)`: a removal the question must refuse - more counters from a
            // permanent than the question lets come off it (Dyadrine's one counter from each of two creatures), judged by the
            // rules' own check of the answer.
            RequestKind::RemoveCounters { pools, total, up_to, .. } => {
                // A permanent the question does not offer at all (a noncreature, an opponent's) is itself the refusal, as long as it
                // exists: it is no pool of the question, so nothing could be taken from it.
                let offered: Vec<Target> = pools.iter().map(|p| Target::Object(p.object)).collect();
                let everything: Vec<ObjectId> = (0..self.game.state.objects.len() as u32).map(ObjectId).collect();
                for piece in action.positional() {
                    let who = piece.rsplit_once(':').map_or(piece, |(who, _)| who).trim();
                    if self.target(action, who, &offered)?.is_none() {
                        if self.objects(action, who, &everything)?.is_empty() {
                            return fail(format!("line {line}: {text} proves nothing: no such card is in the game"));
                        }
                        return Ok(());
                    }
                }
                let answer = self.remove_counters(action, pools, *total, *up_to)?;
                if check_answer(&self.game, request, &answer).is_ok() {
                    return fail(format!("line {line} says {text} must not be a removal the question allows, but it is"));
                }
            }
            // `! Bot1.Name(Lightning Bolt)`: the name may not be chosen (CR 201.4a), checked as the engine checks an answer.
            RequestKind::ChooseName { kind, .. } => {
                for spec in action.positional() {
                    let Some(card) = self.game.cards.find(spec.trim()) else { return fail(format!("line {line}: no card is named {spec}")) };
                    if name_problem(self.game.cards, *kind, card).is_none() {
                        return fail(format!("line {line} says {text} must not be a name the question allows, but it is"));
                    }
                }
            }
            RequestKind::ChooseColors { choices, .. } => {
                for spec in action.positional() {
                    match color_named(spec.trim(), false) {
                        Some(c) if choices.has(c) => {
                            return fail(format!("line {line} says {text} must not be a color on offer, but it is"));
                        }
                        Some(_) => {}
                        None => return fail(format!("line {line}: {spec} is not a color")),
                    }
                }
            }
            RequestKind::SearchLibrary { library, .. } => {
                // `! Bot1.Search()`: finding nothing is an answer the search must refuse ("a card", with no quality to fail
                // at, CR 701.23b).
                if action.positional().next().is_none() {
                    if check_answer(&self.game, request, &Answer::Cards(Vec::new())).is_ok() {
                        return fail(format!("line {line} says {text} must not be an answer the search accepts, but it is"));
                    }
                    return Ok(());
                }
                let eligible = first_choices(&self.game, request);
                // Several names that are all findable are one answer, which the search must refuse: more cards than it takes, or
                // cards it may not find together (`! Bot1.Search(Forest; Forest)` for "with different names").
                if action.positional().count() > 1 {
                    let mut named: Vec<ObjectId> = Vec::new();
                    for spec in action.positional() {
                        match self.objects(action, spec.trim(), &eligible)?.into_iter().find(|id| !named.contains(id)) {
                            Some(id) => named.push(id),
                            None => break,
                        }
                    }
                    if named.len() == action.positional().count() {
                        if check_answer(&self.game, request, &Answer::Cards(named)).is_ok() {
                            return fail(format!("line {line} says {text} must not be an answer the search accepts, but it is"));
                        }
                        return Ok(());
                    }
                }
                for spec in action.positional() {
                    let in_library = self.objects(action, spec.trim(), library)?;
                    if in_library.is_empty() {
                        return fail(format!("line {line}: {text} proves nothing: no such card is in the library searched"));
                    }
                    if in_library.iter().any(|c| eligible.contains(c)) {
                        return fail(format!("line {line} says {text} must not be findable, but it is"));
                    }
                }
            }
            // `! Bot1.Arrange(Shuffle)`: the question does not let the cards be shuffled instead of placed (Ponder's "you may
            // shuffle" does; Thassa's Oracle's arrangement does not).
            RequestKind::DistributeCards { may_shuffle, .. } if action.raw_arguments.trim().eq_ignore_ascii_case("shuffle") => {
                if *may_shuffle {
                    return fail(format!("line {line} says {text}, but the question lets the cards be shuffled"));
                }
            }
            // `! Bot1.Arrange(A; B | )`: the distribution is one the question refuses (too many to the hand, a card
            // unplaced), judged by the rules' own check of the answer.
            RequestKind::DistributeCards { cards, destinations, .. } if !action.raw_arguments.trim().is_empty() => {
                let placements = self.arrangement(action, cards, destinations)?;
                if check_answer(&self.game, request, &Answer::Placements { placements, shuffle: false }).is_ok() {
                    return fail(format!("line {line} says {text} must not be an answer the question accepts, but it is"));
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn block(
        &self,
        step: &ActionStep,
        eligible: &[ObjectId],
        attackers: &[ObjectId],
        allowed: &[(ObjectId, ObjectId)],
        rules: &BlockRequirements,
    ) -> R<Option<Answer>> {
        let mut blocks: Vec<(ObjectId, ObjectId)> = Vec::new();
        for spec in step.positional() {
            let parts: Vec<&str> = spec.split('>').collect();
            if parts.len() != 2 {
                return fail(format!("line {}: write a block as \"Blocker > Attacker\", not \"{spec}\"", step.line));
            }
            let Some(attacker) = self.objects(step, parts[1].trim(), attackers)?.into_iter().next() else { return Ok(None) };
            // A creature not yet blocking as many attackers as it can (CR 509.1a), nor this one.
            let blockers: Vec<ObjectId> = self
                .objects(step, parts[0].trim(), eligible)?
                .into_iter()
                .filter(|&b| count_u32(blocks.iter().filter(|x| x.0 == b).count()) < rules.capacity_of(b) && !blocks.contains(&(b, attacker)))
                .collect();
            if blockers.is_empty() {
                return Ok(None);
            }
            // Of creatures the line names alike, one that some legal declaration has blocking it with the blocks so far (the
            // core's validator, CR 509.1a-c), else any it may: the answer is checked as a whole when it is given.
            let addable = rules.judge(allowed, &blocks, true).addable;
            let Some(blocker) =
                blockers.iter().copied().find(|&b| addable.contains(&(b, attacker))).or_else(|| blockers.into_iter().find(|&b| allowed.contains(&(b, attacker))))
            else {
                return fail(format!("line {}: no {} may block {}", step.line, parts[0].trim(), parts[1].trim()));
            };
            blocks.push((blocker, attacker));
        }
        Ok(Some(Answer::Block(blocks)))
    }

    /// `Source > Creature: n` per share, or `Source > BotN: n` for the player a trampler attacks; a creature the line
    /// leaves out keeps the engine's own division.
    fn assign_damage(&self, step: &ActionStep, divisions: &[DamageDivision]) -> R<Option<Answer>> {
        let mut shares: Vec<(ObjectId, Option<ObjectId>, u32)> = Vec::new();
        let mut written: Vec<ObjectId> = Vec::new();
        for spec in step.positional() {
            let parts: Vec<&str> = spec.split('>').collect();
            let parsed = (parts.len() == 2)
                .then(|| parts[1].rfind(':').map(|c| (parts[1][..c].trim(), parts[1][c + 1..].trim().parse::<u32>())))
                .flatten();
            let Some((to, Ok(amount))) = parsed else {
                return fail(format!(
                    "line {}: write a share as \"Source > Creature: amount\" or \"Source > Bot2: amount\", not \"{spec}\"",
                    step.line
                ));
            };
            let source_name = parts[0].trim();
            let mut division = None;
            for d in divisions {
                if !self.objects(step, source_name, &[d.source])?.is_empty() {
                    division = Some(d);
                    break;
                }
            }
            let Some(d) = division else { return Ok(None) };
            let creature = match bot_id(to) {
                Some(b) => {
                    if !d.may_assign_to_defender || d.defender != Target::Player(player_of(b)) {
                        return fail(format!("line {}: {source_name} cannot assign damage to {to}", step.line));
                    }
                    None
                }
                None => match self.objects(step, to, &d.creatures)?.into_iter().next() {
                    Some(c) => Some(c),
                    None => return Ok(None),
                },
            };
            written.push(d.source);
            shares.push((d.source, creature, amount));
        }
        for share in DamageDivision::suggested_shares(divisions) {
            if !written.contains(&share.0) {
                shares.push(share);
            }
        }
        Ok(Some(Answer::Shares(shares)))
    }

    fn attack(&self, step: &ActionStep, eligible: &[ObjectId], players: &[PlayerId], battles: &[ObjectId]) -> R<Option<Answer>> {
        let mut attacks = Vec::new();
        for spec in step.positional() {
            let parts: Vec<&str> = spec.split('>').collect();
            let found = self.objects(step, parts[0].trim(), eligible)?;
            let Some(attacker) = found.into_iter().find(|id| !attacks.iter().any(|(a, _)| a == id)) else {
                return Ok(None);
            };
            let defender = if parts.len() > 1 {
                match bot_id(parts[1]) {
                    Some(b) if players.contains(&player_of(b)) => Target::Player(player_of(b)),
                    // A battle a defending player protects: named as any permanent is.
                    _ => match self.objects(step, parts[1].trim(), battles)?.first() {
                        Some(&battle) => Target::Object(battle),
                        None => return fail(format!("line {}: {} cannot be attacked", step.line, parts[1].trim())),
                    },
                }
            } else if players.len() == 1 {
                Target::Player(players[0])
            } else {
                return fail(format!("line {}: say who {} attacks", step.line, parts[0].trim()));
            };
            attacks.push((attacker, defender));
        }
        Ok(Some(Answer::Attack(attacks)))
    }

    fn modes(&self, step: &ActionStep, modes: &[Label], eligible: &[u8], count: u8, most: u8) -> R<Answer> {
        let mut chosen = Vec::new();
        // `Modes()` chooses none, where none may be chosen (CR 700.2i).
        for spec in step.positional().filter(|s| !s.trim().is_empty()) {
            let index = match spec.trim().parse::<usize>() {
                Ok(n) if n >= 1 => n - 1,
                _ => match modes.iter().position(|m| label_text_in(self.game.cards, m).to_lowercase().contains(&spec.trim().to_lowercase())) {
                    Some(i) => i,
                    None => return fail(format!("line {}: no mode reads \"{spec}\"", step.line)),
                },
            };
            if index >= modes.len() {
                return fail(format!("line {}: there is no mode {spec}", step.line));
            }
            chosen.push(index as u8);
        }
        if chosen.len() < count as usize || chosen.len() > most as usize || !chosen.iter().all(|m| eligible.contains(m)) {
            return fail(format!("line {}: not a choice the question allows", step.line));
        }
        Ok(Answer::Modes(chosen))
    }

    /// `RemoveCounters(Grizzly Bears: 2; Hill Giant: PlusOnePlusOne 1)`: each permanent named, with how many counters come off
    /// it, and the kind (as the dump spells it) where it has more than one. For "up to" (`up_to`), `RemoveCounters()` removes
    /// none, and a number of them past the most is left for the rules to refuse (`! Bot1.RemoveCounters(..)`).
    fn remove_counters(&self, step: &ActionStep, pools: &[CounterPool], total: u32, up_to: bool) -> R<Answer> {
        let mut objects: Vec<Target> = Vec::new();
        for p in pools {
            if !objects.contains(&Target::Object(p.object)) {
                objects.push(Target::Object(p.object));
            }
        }
        let mut taken = Vec::new();
        for piece in step.positional() {
            let Some((who, amount)) = piece.rsplit_once(':') else {
                return fail(format!("line {}: RemoveCounters wants \"permanent: [kind] amount\", not \"{piece}\"", step.line));
            };
            let (kind, amount) = match amount.trim().rsplit_once(' ') {
                Some((kind, amount)) => (Some(kind.trim()), amount),
                None => (None, amount.trim()),
            };
            let Ok(amount) = amount.parse::<u32>() else {
                return fail(format!("line {}: {amount} is not a number of counters", step.line));
            };
            let Some(Target::Object(object)) = self.target(step, who.trim(), &objects)? else {
                return fail(format!("line {}: {} has no counters the cost may take", step.line, who.trim()));
            };
            let on: Vec<&CounterPool> = pools.iter().filter(|p| p.object == object).collect();
            let pool = match kind {
                Some(kind) => on.iter().find(|p| p.kind.token().eq_ignore_ascii_case(kind) || p.kind.name().eq_ignore_ascii_case(kind)),
                None if on.len() == 1 => on.first(),
                None => return fail(format!("line {}: {} has more than one kind of counter; name the kind", step.line, who.trim())),
            };
            let Some(pool) = pool else {
                return fail(format!("line {}: {} has no such counters", step.line, who.trim()));
            };
            taken.push((object, pool.kind, amount));
        }
        // In the order the question offers the pools, as a page answering it sends them, so the two are the same answer.
        taken.sort_by_key(|&(o, k, _)| pools.iter().position(|p| p.object == o && p.kind == k));
        let sum: u32 = taken.iter().map(|t| t.2 as u32).sum();
        if !up_to && sum != total as u32 {
            return fail(format!("line {}: {sum} counters named, {total} to remove", step.line));
        }
        Ok(Answer::Counters(taken))
    }

    /// `Divide(Guerrilla Gorilla: 1; Llanowar Elves: 1)`: each target named, with its share of the total.
    fn divide(&self, step: &ActionStep, candidates: &[Target]) -> R<Answer> {
        let mut shares = Vec::new();
        for piece in step.positional() {
            let Some((who, amount)) = piece.rsplit_once(':') else {
                return fail(format!("line {}: Divide wants \"target: amount\", not \"{piece}\"", step.line));
            };
            let Ok(amount) = amount.trim().parse::<u32>() else {
                return fail(format!("line {}: {} is not a share", step.line, amount.trim()));
            };
            match self.target(step, who.trim(), candidates)? {
                Some(t) => shares.push((t, amount)),
                None => return fail(format!("line {}: {} is not a target on offer", step.line, who.trim())),
            }
        }
        Ok(Answer::Divided(shares))
    }

    fn choose_target(&self, step: &ActionStep, candidates: &[Target], least: u32, count: u32) -> R<Option<Answer>> {
        let specs: Vec<&str> = step.positional().collect();
        if specs.is_empty() {
            if least > 0 {
                return fail(format!("line {}: this needs a target", step.line));
            }
            return Ok(Some(Answer::Targets(Vec::new())));
        }
        if specs.len() > count as usize || specs.len() < least as usize {
            return fail(format!("line {}: takes {least} to {count} target(s) but the line gives {}", step.line, specs.len()));
        }
        let mut targets = Vec::new();
        for spec in specs {
            match self.target(step, spec, candidates)? {
                Some(t) => targets.push(t),
                None => return Ok(None),
            }
        }
        Ok(Some(Answer::Targets(targets)))
    }

    /// `Arrange(A; B | C)`: one `|`-separated group per destination, in the order the question lists them, each
    /// card named where it goes; every card looked at must be placed. `Arrange(Shuffle)` shuffles where allowed.
    fn arrange(&self, step: &ActionStep, cards: &[ObjectId], destinations: &[Destination], may_shuffle: bool) -> R<Answer> {
        let raw = step.raw_arguments.trim();
        if raw.eq_ignore_ascii_case("shuffle") {
            if !may_shuffle {
                return fail(format!("line {}: shuffling is not allowed here", step.line));
            }
            return Ok(Answer::Placements { placements: vec![Vec::new(); destinations.len()], shuffle: true });
        }
        let placements = self.arrangement(step, cards, destinations)?;
        if let Some(problem) = distribution_problem(cards, destinations, &placements) {
            return fail(format!("line {}: {problem}", step.line));
        }
        Ok(Answer::Placements { placements, shuffle: false })
    }

    /// The placements `Arrange(A; B | C)` names, as named: the cards must be among those looked at, but whether the
    /// question accepts the distribution is not judged (a refusal, `! Bot1.Arrange(..)`, asks the rules that).
    fn arrangement(&self, step: &ActionStep, cards: &[ObjectId], destinations: &[Destination]) -> R<Vec<Vec<ObjectId>>> {
        let groups: Vec<&str> = step.raw_arguments.split('|').collect();
        if groups.len() > destinations.len() {
            return fail(format!("line {}: {} groups for {} destinations", step.line, groups.len(), destinations.len()));
        }
        let mut placements: Vec<Vec<ObjectId>> = vec![Vec::new(); destinations.len()];
        for (i, group) in groups.iter().enumerate() {
            for piece in parse::ScriptArgument::split(group) {
                let found = self.objects(step, &piece.value, cards)?;
                match found.into_iter().find(|id| !placements.iter().any(|p| p.contains(id))) {
                    Some(id) => placements[i].push(id),
                    None => return fail(format!("line {}: {} is not among the cards looked at", step.line, piece.value)),
                }
            }
        }
        Ok(placements)
    }

    /// Which applicable replacement effect applies first (CR 616.1), named by its source card or by part of the hint
    /// that effect supplies.
    fn replacement(&self, step: &ActionStep, sources: &[ObjectId], hints: &[std::borrow::Cow<'static, str>]) -> R<Answer> {
        let named: Vec<&str> = step.positional().collect();
        let offered = || {
            sources.iter().zip(hints).map(|(&s, h)| format!("{} ({h})", self.game.known_name(s))).collect::<Vec<_>>().join(" | ")
        };
        let [spec] = named[..] else {
            return fail(format!("line {}: Replace takes one effect, one of: {}", step.line, offered()));
        };
        if let Ok(number) = spec.trim().parse::<usize>() {
            return number.checked_sub(1).filter(|&i| i < sources.len())
                .and_then(|i| u8::try_from(i).ok()).map(Answer::Index)
                .ok_or_else(|| Fail(format!("line {}: choose an effect number from 1 to {}", step.line, sources.len())));
        }
        let wanted = spec.trim().to_lowercase();
        // A source named with a copy number or a zone (`Ancient Adamantoise#2`, `Bot1.Battlefield.X`): two effects of
        // same-named permanents, told apart as everywhere else.
        if spec.contains('#') || spec.contains('.') {
            let ids = self.objects(step, spec.trim(), sources)?;
            return match ids.first().and_then(|id| sources.iter().position(|s| s == id)) {
                Some(i) => Ok(Answer::Index(i as u8)),
                None => fail(format!("line {}: \"{spec}\" is not one of: {}", step.line, offered())),
            };
        }
        let found = (0..sources.len())
            .find(|&i| self.game.known_name(sources[i]).to_lowercase() == wanted || hints[i].to_lowercase().contains(&wanted));
        match found {
            Some(i) => Ok(Answer::Index(i as u8)),
            None => fail(format!("line {}: \"{spec}\" is not one of: {}", step.line, offered())),
        }
    }

    /// `Triggers(A; B)`: each trigger named by its source's name or part of its text, in the order they go on the
    /// stack; every one must be named.
    fn order_triggers(&self, step: &ActionStep, sources: &[ObjectId], abilities: &[AbilityRef]) -> R<Answer> {
        let mut order: Vec<u32> = Vec::new();
        for spec in step.positional() {
            let wanted = spec.trim().to_lowercase();
            let found = (0..sources.len()).find(|&i| {
                !order.contains(&count_u32(i))
                    && (self.game.known_name(sources[i]).to_lowercase() == wanted
                        || self.game.cards.ability(abilities[i]).text().to_lowercase().contains(&wanted))
            });
            match found {
                Some(i) => order.push(count_u32(i)),
                None => return fail(format!("line {}: \"{spec}\" is not one of the triggers to order", step.line)),
            }
        }
        if order.len() != sources.len() {
            return fail(format!("line {}: Triggers takes every one of the {} triggers", step.line, sources.len()));
        }
        Ok(Answer::Order(order))
    }

    /// The game as it stands, as a refusal's window opens at it.
    fn window(&self) -> Window {
        Window {
            log: self.game.log.len(),
            stack: self.game.state.stack.iter().map(|i| i.serial).collect(),
            header: false,
            questions: self.questions,
        }
    }

    /// Whether the window of the refusal under the cursor (`! Bot1.Accept`, `! Bot1.Modes`, a bare `! Bot2.Block`) holds a
    /// point where a question of that kind could have been asked. For targets and modes, asked as a triggered ability is put
    /// on the stack (CR 603.3c-d), that is anything at all that happened, since anything may trigger - the beginning of the
    /// step under its header too ("at the beginning of"). For any other kind: every player passing in succession, so that
    /// a spell or ability left the stack (resolved, countered, or with no legal target) or the step ended - a trigger that
    /// should not have been there would have resolved first (CR 117.4, 500.2) - or anything a resolution did; a spell cast,
    /// an ability activated (a mana ability only for the colors it makes), a land played, a spell copied, a permanent turned
    /// face up (their costs, and the replacements as a permanent enters); a declaration of attackers with banding among
    /// them, for a choice of the attacking player's (a band, CR 702.22c); and the beginning of the step under its header
    /// where its turn-based action asks that question (a declaration of blockers, the discard at cleanup, CR 703.4).
    /// Anything else - a priority reached with the trigger that would ask still on the stack, a declaration of attackers,
    /// combat damage dealt - asks nothing of these before that priority, so a refusal judged there holds whatever the card
    /// does. (A question a turn-based action puts as it is taken comes before the priority, where the refusal sees it.)
    fn could_have_asked(&self, verb: ScriptVerb, player: PlayerId) -> bool {
        let Some((_, window)) = &self.refusal else { return true };
        let stack = &self.game.state.stack;
        if window.stack.iter().any(|&serial| !stack.iter().any(|i| i.serial == serial)) {
            return true;
        }
        // A spell or ability that was on the stack is resolving, and asking (CR 608.2).
        if self.game.state.agenda.iter().any(|f| matches!(f.kind, FrameKind::Resolve { serial } if window.stack.contains(&serial))) {
            return true;
        }
        let triggers = matches!(verb, ScriptVerb::Modes | ScriptVerb::Target);
        let records = self.game.log.get(window.log..).unwrap_or(&[]);
        // A declaration of attackers with banding among them, where the attacking player announces bands (CR 702.22c).
        let bands = verb == ScriptVerb::Choose
            && records.iter().any(|r| matches!(r.event, Event::Attacks { attacker, .. } if self.game.chars(attacker).keywords.has(Keyword::Banding)));
        records.iter().enumerate().any(|(at, r)| {
            if triggers {
                return true;
            }
            matches!(r.cause, Cause::Spell(_) | Cause::Ability { .. })
                || match r.event {
                    // A mana ability asks only what mana it makes (CR 605.3b).
                    Event::AbilityActivated { ability, .. } => {
                        verb == ScriptVerb::Colors || !matches!(self.game.cards.ability(ability), AbilityDef::Activated(d) if d.is_mana_ability())
                    }
                    Event::Resolved { .. }
                    | Event::SpellCast { .. }
                    | Event::LandPlayed { .. }
                    | Event::Copied { .. }
                    | Event::TurnedFaceUp { .. }
                    | Event::DoorUnlocked { .. }
                    | Event::TurnBegan { .. } => true,
                    Event::ZoneChange { from, .. } => from.is(ZoneKind::Stack),
                    Event::AttackersDeclared { player: attacker, .. } => (bands || matches!(verb, ScriptVerb::Accept | ScriptVerb::Decline)) && attacker == player,
                    // The step under the header began: a point only where its turn-based action asks this (the declaration
                    // of blockers, the discard to hand size). Any later step began because every player passed with the
                    // stack empty (CR 500.2).
                    Event::StepBegan { step } => {
                        !(window.header && at == 0)
                            || matches!((verb, step), (ScriptVerb::Block, Step::DeclareBlockers) | (ScriptVerb::Attack, Step::DeclareAttackers) | (ScriptVerb::Discard, Step::Cleanup) | (ScriptVerb::Accept | ScriptVerb::Decline, Step::Draw))
                    }
                    _ => false,
                }
        })
    }

    /// A bare `! Bot1.Choose` judged at its player's priority with a spell or ability its window put on the stack still there
    /// (the land's enters trigger, the spell just cast): what that object would ask, it asks as it resolves (CR 608.2), after
    /// this priority (CR 117.3c-d). The refusal then holds only for what happened before, and proves nothing where nothing
    /// before could have asked a choice of cards by the rules: a land played asks one only through a replacement effect as it
    /// enters (CR 305.1, 614.12), and the cards that have one ask "you may" first (Choked Estuary's reveal), a question this
    /// window would hold - so the refusal of the reveal is written after the `Bot1.Accept` that answers it; a spell cast for its
    /// mana cost with no additional, optional or kicker cost, and an ability whose cost is mana alone, have no cost that chooses
    /// cards (CR 601.2b-h, 602.2b) - a cast for any other way, an alternative cost (harmonize's creature, CR 702.180a), keeps
    /// the refusal of that cost's choice; a mana ability's effect asks only what mana it makes (CR 605.3b), but its cost is
    /// judged as any ability's: one that sacrifices or discards (Ashnod's Altar, Krark-Clan Ironworks) chooses cards, so a
    /// refusal written after it is kept. Anything else `could_have_asked`
    /// counts - a spell or ability that resolved or left the stack, a step that ended, any question but priority and mana
    /// answered - holds the refusal as before. Returns the name of the object waiting on the stack where it proves nothing.
    fn waits_on_stack(&self) -> Option<String> {
        let (_, window) = self.refusal.as_ref()?;
        let g = &self.game;
        let stack = &g.state.stack;
        let waiting = stack.iter().filter(|i| !window.stack.contains(&i.serial)).last()?;
        if window.stack.iter().any(|&serial| !stack.iter().any(|i| i.serial == serial))
            || g.state.agenda.iter().any(|f| matches!(f.kind, FrameKind::Resolve { .. }))
            || self.questions > window.questions
        {
            return None;
        }
        let mana_ability = |ability: AbilityRef| matches!(g.cards.ability(ability), AbilityDef::Activated(d) if d.is_mana_ability());
        let records = g.log.get(window.log..).unwrap_or(&[]);
        let point = records.iter().enumerate().any(|(at, r)| {
            match r.cause {
                Cause::Spell(_) => return true,
                Cause::Ability { ability, .. } if !mana_ability(ability) => return true,
                _ => {}
            }
            match r.event {
                // Its costs: a way other than its mana cost (an alternative cost, CR 118.9), an optional cost it paid, or a
                // cost the card adds (kicker, "as an additional cost", CR 601.2b).
                Event::SpellCast { spell, options, .. } => {
                    let def = g.cards.get(g.state.obj(spell).card);
                    options != 0
                        || stack.iter().find(|i| i.object == spell).is_none_or(|i| i.way != 0)
                        || def.kicker.is_some()
                        || def.optional_cost.is_some()
                        || def.additional_cost.is_some()
                        || !def.additional_choice.is_empty()
                        || def.cost_of_targets.is_some()
                }
                Event::AbilityActivated { ability, .. } => match g.cards.ability(ability) {
                    // A mana ability's cost too: Ashnod's Altar's sacrifice chooses a creature (CR 602.2b, 605.3a). Mana, {T} and
                    // sacrificing the source itself (Black Lotus) choose nothing.
                    AbilityDef::Activated(d) => {
                        !Cost { parts: Cost::NONE.parts, ..d.cost }.is_mana_only() || d.cost.parts.iter().count() > usize::from(d.cost.sacrifices_self())
                    }
                    _ => true,
                },
                Event::LandPlayed { .. } => false,
                // A replacement of an entering permanent's own that sacrificed as it entered, a lone candidate unasked.
                Event::EntrySacrifice { .. } => true,
                Event::Resolved { .. } | Event::Copied { .. } | Event::TurnedFaceUp { .. } | Event::DoorUnlocked { .. } | Event::TurnBegan { .. } => true,
                Event::ZoneChange { from, .. } => from.is(ZoneKind::Stack),
                Event::AttackersDeclared { .. } => true,
                Event::StepBegan { .. } => !(window.header && at == 0),
                _ => false,
            }
        });
        (!point).then(|| g.known_name(waiting.object).to_string())
    }

    /// A refused play, cast or activation named by its card and zone (`! Bot1.Battlefield.Gowron.Activate`) when no object
    /// is that card there: nothing could be offered, so it holds whatever the rules say - the card still on the stack, a
    /// spell yet to resolve, or never there at all. Says where objects of that name are instead.
    fn absent_source(&self, step: &ActionStep) -> Option<String> {
        if !matches!(step.verb, ScriptVerb::Play | ScriptVerb::Cast | ScriptVerb::Activate | ScriptVerb::Foretell | ScriptVerb::Suspend | ScriptVerb::TakeCompanion) {
            return None;
        }
        let (Some(zone), Some(card)) = (step.zone, step.card.as_deref()) else { return None };
        let s = &self.game.state;
        let ids = || (0..s.objects.len()).map(|i| ObjectId(i as u32));
        if ids().any(|id| self.is_source(step, Some(id))) {
            return None;
        }
        let mut places: Vec<(String, usize)> = Vec::new();
        for id in ids().filter(|&id| live(s, id) && self.game.known_name(id).eq_ignore_ascii_case(card)) {
            let who = bot(self.holder(id));
            let place = match s.obj(id).zone.kind() {
                ZoneKind::Battlefield => format!("on the battlefield under {who}"),
                ZoneKind::Stack => "on the stack".to_string(),
                ZoneKind::Exile => format!("in {who}'s exile"),
                kind => format!("in {who}'s {}", format!("{kind:?}").to_lowercase()),
            };
            match places.iter_mut().find(|(p, _)| *p == place) {
                Some((_, n)) => *n += 1,
                None => places.push((place, 1)),
            }
        }
        let many = places.len() > 1 || places.iter().any(|&(_, n)| n > 1);
        let places: Vec<String> = places.into_iter().map(|(p, n)| if n > 1 { format!("{p} ({n})") } else { p }).collect();
        let zone = match format!("{zone:?}").to_lowercase() {
            z if z == "battlefield" || z == "stack" => format!("on the {z}"),
            z if z == "exile" => "in exile".to_string(),
            z => format!("in a {z}"),
        };
        let copy = step.copy.map(|n| format!(" (as #{n})")).unwrap_or_default();
        Some(if places.is_empty() {
            format!("no {card} is {zone}{copy}, nor anywhere else")
        } else {
            format!("no {card} is {zone}{copy}: {} {}", if many { "they are" } else { "one is" }, places.join(", "))
        })
    }

    /// The options among `options` a refused play, cast or activation (`! Bot1.Hand.Lightning Bolt.Cast(..)`) names: the
    /// action, and with targets or `Sacrifice:` named only the options that could be announced or paid with them.
    fn refused_offered(&self, action: &ActionStep, line: usize, text: &str, options: &[ActionOption]) -> R<Vec<ActionOption>> {
        let mut offered = self.offered(action, options, true)?;
        // A refused activation with `Sacrifice:` judges a mana ability's sacrifice, which comes with the activation. Any other
        // ability's is asked only as its cost is paid, past where a refusal of the action looks: it is refused at that question.
        if action.named("Sacrifice").is_some() && offered.iter().any(|o| o.kind == ActionKind::ActivateAbility && !self.is_mana_ability(o)) {
            return fail(format!(
                "line {line}: {text}: Sacrifice: on a refusal judges only a mana ability's sacrifice; refuse another ability's at its cost's question, with `! {}.Choose(..)` after the line that activates it",
                bot(player_of(action.bot))
            ));
        }
        // A refusal that names targets - in its arguments or as `Target:` - refuses the action only as it would be announced
        // with them (`! Bot2.Hand.Lightning Bolt.Cast(Bot1.Battlefield.Emrakul)`), so an activation whose target slot cannot
        // take them is refused while the ability itself stays offered (CR 601.2c, 602.2b): `! Bot1.Battlefield.Spot, Felis
        // catus.Activate(Target: Llanowar Elves)`. An action whose targets are chosen as it resolves has no slot to judge
        // them by, so it is refused as before, by whether it is offered at all. It proves nothing when no such object exists.
        let specs: Vec<&str> = action
            .positional()
            .chain(action.arguments.iter().filter(|a| a.key.as_deref() == Some("Target")).map(|a| a.value.as_str()))
            .collect();
        if !specs.is_empty() {
            let all: Vec<ObjectId> = (0..self.game.state.objects.len()).map(|i| ObjectId(i as u32)).collect();
            for spec in &specs {
                if bot_id(spec).is_none() && !spec.to_ascii_lowercase().starts_with("stack.") && self.objects(action, spec, &all)?.is_empty() {
                    return fail(format!("line {line}: {text} proves nothing: nothing is named {spec}"));
                }
            }
            let mut kept = Vec::new();
            for o in offered {
                // An option with no target slot takes none of them.
                let mut every = o.targets_required > 0;
                for spec in &specs {
                    every &= self.target(action, spec, &o.target_candidates)?.is_some();
                }
                if every {
                    kept.push(o);
                }
            }
            // A refusal that says the mana is short is refused for that, not for the target: it is judged below, where the
            // same line must hold with mana to spare. Any other holds only if no option could be announced with the target.
            let short = ["Mana", "Cost"].iter().any(|k| action.named(k).is_some_and(|v| v.trim().eq_ignore_ascii_case("short")));
            if !kept.is_empty() && !short {
                // Offered, and looks unpayable: refused for its cost, which the line must say.
                let advice = Advice::new(&self.game);
                if !kept.iter().any(|o| looks_payable(&advice, player_of(action.bot), o)) {
                    return fail(format!("line {line} says {text} must not be offered, but it is, and looks unpayable: a play is offered whatever it costs; if its cost is what the line tests, say `Mana: short` or `Cost: short`"));
                }
                return fail(format!("line {line}: {text} must not be offered, but it is: {} may be chosen", specs.join(", ")));
            }
            offered = kept;
        }
        // A refused activation with `Sacrifice:` (`! Bot1.Battlefield.Krark-Clan Ironworks.Activate(Sacrifice:
        // Hithlain Rope)`) refuses only a mana ability whose sacrifice could be paid with that permanent.
        if let Some(name) = action.named("Sacrifice") {
            let all: Vec<ObjectId> = (0..self.game.state.objects.len()).map(|i| ObjectId(i as u32)).collect();
            if self.objects(action, name, &all)?.is_empty() {
                return fail(format!("line {line}: {text} proves nothing: nothing is named {name}"));
            }
            let mut kept = Vec::new();
            for o in offered {
                if self.target(action, name, &o.target_candidates)?.is_some() {
                    kept.push(o);
                }
            }
            offered = kept;
        }
        Ok(offered)
    }

    fn offered(&self, step: &ActionStep, options: &[ActionOption], every_cost: bool) -> R<Vec<ActionOption>> {
        let kind = match step.verb {
            ScriptVerb::Play => ActionKind::PlayLand,
            ScriptVerb::Cast => ActionKind::CastSpell,
            ScriptVerb::Activate => ActionKind::ActivateAbility,
            // A special action (CR 116.2) is an ability of the card that is done at once, named by its keyword.
            ScriptVerb::Foretell | ScriptVerb::Suspend => ActionKind::ActivateAbility,
            // Taking a companion is the player's special action of its own (CR 116.2g), the card outside the game its source.
            ScriptVerb::TakeCompanion => ActionKind::TakeCompanion,
            _ => return Ok(Vec::new()),
        };
        let g = &self.game;
        let mut offered: Vec<ActionOption> =
            options.iter().filter(|o| o.kind == kind && (self.is_source(step, o.source) || self.is_players_ability(step, o))).cloned().collect();
        if matches!(step.verb, ScriptVerb::Foretell | ScriptVerb::Suspend) {
            let word = step.verb.name();
            offered.retain(|o| o.source.is_some_and(|s| {
                g.chars(s).abilities().nth(o.index as usize).is_some_and(|a| {
                    matches!(g.cards.ability(a), AbilityDef::Activated(d) if d.special_action && d.text.starts_with(word))
                })
            }));
        }
        if let Some(ability) = step.named("Ability") {
            let needle = ability.to_lowercase();
            if let Some(n) = needle.strip_prefix('#').and_then(|n| n.parse::<usize>().ok()) {
                // The card's nth own option (`#1` its mana cost), not paid for by an alternative cost another object gives.
                offered.retain(|o| o.index as usize == n - 1 && (o.kind != ActionKind::CastSpell || o.paid_by.is_none()));
            } else {
                offered.retain(|o| {
                    // An Adventure or an Omen says which face of the card is cast, as the C# engine's description does.
                    let text = describe(g.cards, &g.state, &g.log, o);
                    let text = match o.index {
                        WAY_ADVENTURE => format!("as its Adventure, {text}"),
                        WAY_OMEN => format!("as its Omen, {text}"),
                        WAY_BACK_FACE => format!("as its back face, {text}"),
                        _ => text.to_string(),
                    };
                    text.to_lowercase().contains(&needle)
                });
            }
        } else if kind == ActionKind::CastSpell && !every_cost {
            // A cast named without its way is the card's for its mana cost: by the rules or a permission, not for an
            // alternative cost another object gives nor by a way a permanent gives (which say themselves).
            offered.retain(|o| o.index == 0 && o.paid_by.is_none() && !o.granted_by.is_some_and(|by| g.cards.get(by.ability.card).permanent_way(by.ability).is_some()));
        }
        // A refused `Activate(Color: Green)` is offered only where green is among the colors the ability may add; a
        // refused `Activate(Color: Colorless)`, only where colorless is among the mana it may add.
        if every_cost && let Some(text) = step.named("Color") {
            let colorless = is_colorless(text);
            let color = if colorless { None } else { color_named(text, true) };
            if colorless || color.is_some() {
                offered.retain(|o| self.may_add(o, color));
            }
        }
        Ok(offered)
    }

    /// Whether an offered mana ability may add mana of `color` (colorless for `None`): one that adds a color of the
    /// player's choosing, from its choices; one that adds fixed mana, from what it adds. Anything else is not judged.
    fn may_add(&self, option: &ActionOption, color: Option<Color>) -> bool {
        if !option.color_choices.is_empty() {
            return color.is_some_and(|c| option.color_choices.has(c)) || (color.is_none() && option.mana == Some(Mana::C));
        }
        let g = &self.game;
        let Some(source) = option.source else { return true };
        let Some(ability) = g.chars(source).abilities().nth(option.index as usize) else { return true };
        match g.cards.ability(ability) {
            // What it adds as the replacement effects on a tap for mana leave it (CR 106.12b), in some order: Damping Sphere's
            // {C} for an Ancient Tomb's {C}{C}, Contamination's {B} for a Forest's {G}.
            AbilityDef::Activated(d) if d.is_mana_ability() && d.adds.total() > 0 => {
                let mana = color.map_or(Mana::C, |c| c.mana());
                match cantrip_engine::replaced_mana_yields(&cantrip_engine::Advice::new(g), g.state.obj(source).controller, source, option.index) {
                    Some(yields) => yields.iter().any(|(_, outcomes)| outcomes.iter().any(|o| o.get(mana) > 0)),
                    None => d.adds.get(mana) > 0,
                }
            }
            // An ability that adds no mana (a land's sacrifice-to-draw) is not one that adds this color.
            AbilityDef::Activated(d) if !d.is_mana_ability() => false,
            // Mana of a color to be chosen with no color to choose adds none (CR 106.5): a copy of Sunken Citadel that
            // never chose one.
            AbilityDef::Activated(d) if d.any_color => false,
            _ => true,
        }
    }

    fn is_mana_ability(&self, option: &ActionOption) -> bool {
        let Some(source) = option.source else { return false };
        let g = &self.game;
        let ability = g.chars(source).abilities().nth(option.index as usize);
        matches!(ability.map(|a| g.cards.ability(a)), Some(AbilityDef::Activated(d)) if d.is_mana_ability())
    }

    fn match_option(&self, step: &ActionStep, options: &[ActionOption]) -> R<Option<Answer>> {
        let mut offered = self.offered(step, options, false)?;
        // Every play the rules let be begun is offered whatever it costs: of several a line could name, those that look payable
        // are taken (`looks_payable`, the naive guess a client lights plays up by), as a player would - an unqualified `Activate` of a land with two abilities names the
        // one its mana pays for. A line waits for one that does, as it waits for one offered at all, unless it says it tries one
        // that doesn't (`Mana: short`, `Cost: short`), which must look unpayable.
        let short = ["Mana", "Cost"].iter().any(|k| step.named(k).is_some_and(|v| v.trim().eq_ignore_ascii_case("short")));
        // `Looks: unpayable` (or `payable`) takes the option the guess says so of, and fails where it says otherwise: a play the
        // guess gets wrong is tried and paid all the same.
        let player = player_of(step.bot);
        let advice = Advice::new(&self.game);
        let looks = |o: &ActionOption| looks_payable(&advice, player, o);
        if let Some(wanted) = step.named("Looks") {
            let wanted = match wanted.trim().to_ascii_lowercase().as_str() {
                "payable" => true,
                "unpayable" => false,
                other => return fail(format!("line {}: `Looks: {other}` - it is `payable` or `unpayable`", step.line)),
            };
            if offered.iter().any(|o| looks(o) != wanted) {
                let said = if wanted { "unpayable" } else { "payable" };
                return fail(format!("line {}: {} says it looks {}, but it looks {said}", step.line, step.text, if wanted { "payable" } else { "unpayable" }));
            }
        } else if short {
            if offered.iter().any(|o| looks(o)) {
                return fail(format!("line {}: {} says it can't be paid for, but it looks payable", step.line, step.text));
            }
        } else {
            offered.retain(|o| looks(o));
        }
        let Some(first) = offered.first() else { return Ok(None) };
        let on_source: Vec<&ActionOption> = offered.iter().filter(|o| o.source == first.source).collect();
        let mut indices: Vec<u8> = on_source.iter().map(|o| o.index).collect();
        indices.dedup();
        // Two instances of one ability (CR 113.2c: Locus of Enlightenment crafted with two of a card) are interchangeable,
        // as same-named cards in one place are: the first offered is used.
        if let Some(source) = first.source {
            let chars = self.game.chars(source);
            let ability_at = |i: u8| chars.abilities().nth(i as usize);
            if indices.iter().all(|&i| ability_at(i).is_some() && ability_at(i) == ability_at(indices[0])) {
                indices.truncate(1);
            }
        }
        if indices.len() > 1 {
            return fail(format!(
                "line {}: {} has {} abilities to activate; say which with Ability: ...",
                step.line,
                step.card.as_deref().unwrap_or(""),
                indices.len()
            ));
        }
        let option = on_source[0];
        // A mana ability whose cost chooses no permanent (Black Lotus sacrifices itself) has nothing for `Sacrifice:` to name.
        if option.kind == ActionKind::ActivateAbility && option.targets_required == 0 && self.is_mana_ability(option) && step.named("Sacrifice").is_some() {
            return fail(format!("line {}: {} chooses no permanent to sacrifice; drop Sacrifice:", step.line, step.text));
        }
        // A mana ability's sacrifice comes with the activation: `Sacrifice:` names it, a lone candidate is taken. Any other
        // ability's is asked as its cost is paid, and its `Sacrifice:` answers that question (`carried_sacrifice`).
        if option.kind == ActionKind::ActivateAbility && option.targets_required > 0 && self.is_mana_ability(option) {
            // A cost of several permanents (Supportive Parents' two creatures) repeats the key: `Tap: A; Tap: B`, each name
            // taking a candidate not already named.
            let names: Vec<&str> = step
                .arguments
                .iter()
                .filter(|a| a.key.as_deref().is_some_and(|k| k.eq_ignore_ascii_case("Sacrifice") || k.eq_ignore_ascii_case("Tap")))
                .map(|a| a.value.as_str())
                .collect();
            let targets = match names.as_slice() {
                [_, ..] => {
                    let mut chosen: Vec<Target> = Vec::new();
                    for name in &names {
                        let left: Vec<Target> = option.target_candidates.iter().copied().filter(|t| !chosen.contains(t)).collect();
                        match self.target(step, name, &left)? {
                            Some(t) => chosen.push(t),
                            None => return fail(format!("line {}: {} cannot sacrifice {name}", step.line, step.text)),
                        }
                    }
                    chosen
                }
                [] if option.targets_optional => Vec::new(),
                [] if option.target_candidates.len() == option.targets_required as usize => option.target_candidates.clone(),
                [] => {
                    return fail(format!(
                        "line {}: {} sacrifices one of several permanents; add Sacrifice: (a card name)",
                        step.line, step.text
                    ));
                }
            };
            let mut action = Action::of(option);
            action.targets = targets;
            // The option's own `mana` says colorless may be named; only naming it puts it in the action (CR 106.7).
            action.mana = None;
            action.color = match step.named("Color") {
                Some(text) if is_colorless(text) => {
                    action.mana = Some(Mana::C);
                    None
                }
                Some(text) => match color_named(text, true) {
                    Some(c) => Some(c),
                    None => return fail(format!("line {}: {text} is not a color", step.line)),
                },
                None => None,
            };
            return Ok(Some(Answer::Act(action)));
        }
        let specs: Vec<&str> = step
            .positional()
            .chain(step.arguments.iter().filter(|a| a.key.as_deref() == Some("Target")).map(|a| a.value.as_str()))
            .collect();
        if option.targets_required > 0 && !option.targets_optional && specs.is_empty() {
            return fail(format!("line {}: {} needs a target", step.line, step.text));
        }
        if option.targets_required == 0 && !specs.is_empty() {
            return fail(format!("line {}: {} takes no target", step.line, step.text));
        }
        let mut targets = Vec::new();
        for spec in specs {
            match self.target(step, spec, &option.target_candidates)? {
                Some(t) => targets.push(t),
                None => return Ok(None),
            }
        }
        let color = match step.named("Color") {
            Some(text) => {
                if option.color_choices.is_empty() {
                    return fail(format!("line {}: {} adds no mana of a chosen color", step.line, step.text));
                }
                match color_named(text, true) {
                    Some(c) => Some(c),
                    None => return fail(format!("line {}: {text} is not a color", step.line)),
                }
            }
            None => {
                if !option.color_choices.is_empty() {
                    return fail(format!("line {}: {} adds mana of a color it has to be told; add Color:", step.line, step.text));
                }
                None
            }
        };
        let mut action = Action::of(option);
        action.mana = None;
        action.targets = targets;
        action.color = color;
        Ok(Some(Answer::Act(action)))
    }
}

/// The X or kicker count a line names (`X: 3`, `Kicked: 2`).
/// The number of times a line pays a cost it may pay up to a number of times (`PayCost(Times: 2)`, CR 603.12a).
fn times_of(step: &ActionStep) -> R<Option<u32>> {
    match step.named("Times") {
        None => Ok(None),
        Some(text) => match text.trim().parse::<u32>() {
            Ok(n) => Ok(Some(n)),
            Err(_) => fail(format!("line {}: {text} is not a number", step.line)),
        },
    }
}

/// Whether two lines name the same cast or activation: the verb, the card, its zone, which copy of it and the `Ability:`
/// way it is cast or activated (the X, kicks and targets aside).
fn same_cast(a: &ActionStep, b: &ActionStep) -> bool {
    let same = |x: Option<&str>, y: Option<&str>| match (x, y) {
        (Some(x), Some(y)) => x.trim().eq_ignore_ascii_case(y.trim()),
        (None, None) => true,
        _ => false,
    };
    a.verb == b.verb && a.zone == b.zone && a.copy == b.copy && same(a.card.as_deref(), b.card.as_deref()) && same(a.named("Ability"), b.named("Ability"))
}

fn x_of(step: &ActionStep) -> R<Option<u32>> {
    match step.named("X").or_else(|| step.named("Kicked")) {
        None => Ok(None),
        Some(text) => match text.trim().parse::<u32>() {
            Ok(n) => Ok(Some(n)),
            Err(_) => fail(format!("line {}: {text} is not a number", step.line)),
        },
    }
}

/// Whether the payment's actual picker can reach this X (regardless of whether the pool could then pay it). No picker
/// means no X choice. Only offered steps are taken, on a fork; neither a failed answer nor an unexpected new question
/// counts as proof that the original payment refused X.
fn payment_x_can_be_chosen(game: &Game, wanted: u32) -> R<bool> {
    let Some(request) = game.pending() else { return fail("no payment question to probe") };
    let RequestKind::UnlessPays { x, times: None, source, subject, .. } = &request.kind else {
        return fail("the payment probe requires an X question, not a number of times");
    };
    let Some(mut current) = *x else { return Ok(false) };
    if current == wanted {
        return Ok(true);
    }
    let (player, source, subject) = (request.player, *source, *subject);
    let mut probe = game.fork_for_search();
    while current != wanted {
        let request = probe.pending().cloned().ok_or_else(|| Fail("the X probe lost its payment question".into()))?;
        let RequestKind::UnlessPays { options, .. } = &request.kind else { return fail("the X probe changed question") };
        let direction = if current < wanted { ActionKind::IncreaseX } else { ActionKind::DecreaseX };
        let Some(option) = options.iter().find(|o| o.kind == direction) else { return Ok(false) };
        probe.answer(request.id, request.player, Answer::Act(Action::of(option)))
            .map_err(|why| Fail(format!("the engine refused its offered X step: {why:?}")))?;
        probe.run();
        let next = probe.pending().ok_or_else(|| Fail("the X probe ended its payment question".into()))?;
        let RequestKind::UnlessPays { x: Some(n), times: None, source: next_source, subject: next_subject, .. } = &next.kind else {
            return fail("the X probe changed question");
        };
        let expected = if direction == ActionKind::IncreaseX { current + 1 } else { current - 1 };
        if next.player != player || *next_source != source || *next_subject != subject || *n != expected {
            return fail("the X probe did not take exactly one step of the same payment");
        }
        current = *n;
    }
    Ok(true)
}

/// How many answers `payment_finishable` may give on its fork before it gives up judging.
const PAYMENT_PROBE_ANSWERS: u32 = 20_000;

/// Whether the payment the pending question asks of its player (`RequestKind::PayCosts`, past the announcement and with no
/// mana ability left to activate) can still be finished, every way it may be answered tried on a fork of the game: each
/// unit of pool mana it offers to spend, each artifact or creature it offers to tap (convoke, improvise, waterbend), each
/// graveyard card it offers to exile (delve), the pool's one way of paying, the window for mana abilities closed - never
/// taking the payment back. Creatures of the same colors tapped for the same way, and graveyard cards, pay alike, so one of
/// each is tried. The payment is finished once its player is asked anything else with the game not rolled back to before
/// it (the engine takes back a payment that can't go on, CR 601.2h, 734.1). A payment reached again by spending the same
/// units in another order - the same pool, life and mana owed, the same permanents tapped and graveyard - is not tried again
/// (`seen`). `Err` where it can't say: an answer of another kind offered, or more
/// answers tried than `PAYMENT_PROBE_ANSWERS`.
fn payment_finishable(game: &Game, request: &Request) -> Result<bool, String> {
    let RequestKind::PayCosts { source, .. } = &request.kind else { return Err("no payment is asked".into()) };
    let mut probe = game.fork_for_search();
    let start = probe.log.len();
    let mut budget = PAYMENT_PROBE_ANSWERS;
    finishable(&mut probe, request.player, *source, start, &mut budget, &mut std::collections::HashSet::new())
}

fn finishable(probe: &mut Game, player: PlayerId, source: ObjectId, start: usize, budget: &mut u32, seen: &mut std::collections::HashSet<String>) -> Result<bool, String> {
    let Some(request) = probe.pending().cloned() else { return Ok(true) };
    let paying = request.player == player && matches!(&request.kind, RequestKind::PayCosts { source: s, announcing: false, .. } if *s == source);
    if !paying {
        // Over: taken back - the history back before the payment was asked, the spell or ability not on the stack - or made.
        let taken_back = probe.log.len() < start && !probe.state.stack.iter().any(|item| item.object == source);
        return Ok(!taken_back);
    }
    // A payment already tried, the same units spent in another order, could not be finished from there.
    let RequestKind::PayCosts { remaining, .. } = &request.kind else { unreachable!() };
    let s = &probe.state;
    let tapped: Vec<ObjectId> = s.battlefield().iter().copied().filter(|&id| s.obj(id).tapped).collect();
    let p = s.player(player);
    if !seen.insert(format!("{:?}|{}|{remaining:?}|{tapped:?}|{:?}", p.pool, p.life, s.zone(Zone::graveyard(player)))) {
        return Ok(false);
    }
    let RequestKind::PayCosts { options, .. } = &request.kind else { unreachable!() };
    if let Some(other) = options.iter().find(|o| !matches!(o.kind, ActionKind::AssignMana | ActionKind::TapToPay | ActionKind::ExileToPay | ActionKind::ConfirmCasting | ActionKind::CancelCasting)) {
        return Err(format!("the payment offers {:?}, which this check does not try", other.kind));
    }
    let node = probe.checkpoint();
    let mut tapped: Vec<(u8, ColorSet)> = Vec::new();
    let mut exiled = false;
    for option in options.iter().filter(|o| o.kind != ActionKind::CancelCasting) {
        match option.kind {
            ActionKind::TapToPay => {
                let colors = option.source.map_or(ColorSet::NONE, |s| probe.chars(s).colors);
                if tapped.contains(&(option.index, colors)) {
                    continue;
                }
                tapped.push((option.index, colors));
            }
            ActionKind::ExileToPay if exiled => continue,
            ActionKind::ExileToPay => exiled = true,
            _ => {}
        }
        if *budget == 0 {
            return Err(format!("more than {PAYMENT_PROBE_ANSWERS} answers would have to be tried"));
        }
        *budget -= 1;
        probe.goto(node);
        if probe.answer(request.id, request.player, Answer::Act(Action::of(option))).is_err() {
            continue;
        }
        if finishable(probe, player, source, start, budget, seen)? {
            return Ok(true);
        }
    }
    probe.goto(node);
    Ok(false)
}

/// The comma-separated names a line's key lists (`Convoke: Llanowar Elves, Birds of Paradise`).
fn names_of(step: &ActionStep, key: &str) -> VecDeque<String> {
    step.named(key).map(|t| t.split(',').map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect()).unwrap_or_default()
}

/// The colors a line names with `Colors:` (`Colors: Red, Red, Green`).
fn colors_of(step: &ActionStep) -> R<Option<Vec<Color>>> {
    let Some(text) = step.named("Colors") else { return Ok(None) };
    let mut out = Vec::new();
    for piece in text.split(',') {
        match color_named(piece.trim(), true) {
            Some(c) => out.push(c),
            None => return fail(format!("line {}: Colors: {piece} is not a color", step.line)),
        }
    }
    Ok(Some(out))
}

/// `Spend:` names pool mana by its symbol, and for mana that carries a restriction its name after it: `R`, `R GainsHaste`;
/// mana told apart by its source names the source after `from`: `W from Barracks of the Thousand`, and `Riding` or
/// `NonRiding` says whether a "when that mana is spent" ability rides it (`W Riding from Path of Ancestry`), a kind of source or
/// `Non` and it what that source was as it produced the mana (`R NonCave from Echoing Deeps`; `SourceKind`), and `as` a type it is
/// spent as though it were (`W as R`, CR 609.4b: Sunglasses of Urza). A restriction's name
/// has a comma in it (`LegendarySpells, CantBeCountered`), so pieces are split where a symbol begins.
fn spend_of(step: &ActionStep) -> R<VecDeque<Spend>> {
    let mut out = VecDeque::new();
    if let Some(text) = step.named("Spend") {
        let mut pieces: Vec<String> = Vec::new();
        for piece in text.split(',') {
            let piece = piece.trim();
            if piece.split_whitespace().next().is_some_and(|w| mana_symbol(w).is_some()) || pieces.is_empty() {
                pieces.push(piece.to_string());
            } else if let Some(last) = pieces.last_mut() {
                last.push_str(", ");
                last.push_str(piece);
            }
        }
        for piece in pieces {
            let mut words = piece.split_whitespace();
            let Some(mana) = words.next().and_then(mana_symbol) else {
                return fail(format!("line {}: Spend: {piece} is not a kind of mana", step.line));
            };
            let mut rest: Vec<&str> = words.collect();
            let from = match rest.iter().position(|w| *w == "from") {
                Some(at) => {
                    let name = rest[at + 1..].join(" ");
                    rest.truncate(at);
                    Some(name)
                }
                None => None,
            };
            let mut was = SourceWas::default();
            let mut riding = None;
            rest.retain(|word| {
                if let Some(kind) = SourceKind::ALL.into_iter().find(|k| word.eq_ignore_ascii_case(&format!("{k:?}"))) { was.is = was.is.and(SourceKinds::of(kind)); false }
                else if let Some(kind) = SourceKind::ALL.into_iter().find(|k| word.eq_ignore_ascii_case(&format!("Non{k:?}"))) { was.not = was.not.and(SourceKinds::of(kind)); false }
                else if word.eq_ignore_ascii_case("Riding") { riding = Some(true); false }
                else if word.eq_ignore_ascii_case("NonRiding") { riding = Some(false); false }
                else { true }
            });
            // `W as R`: spent as though it were another type (CR 609.4b).
            let mut spend_as = None;
            if let Some(at) = rest.iter().position(|word| word.eq_ignore_ascii_case("as")) {
                spend_as = match rest.get(at + 1).copied().and_then(mana_symbol) { Some(m) => Some(m), None => return fail(format!("line {}: Spend: {piece} must say as what type", step.line)) };
                rest.drain(at..at + 2);
            }
            let mut pay_snow = None;
            if let Some(at) = rest.iter().position(|word| word.eq_ignore_ascii_case("for")) {
                pay_snow = match rest.get(at + 1).copied() { Some("{S}") => Some(true), Some("mana") => Some(false), _ => return fail(format!("line {}: Spend: {piece} must say for {{S}} or for mana", step.line)) };
                rest.drain(at..at + 2);
            }
            let restriction = if rest.is_empty() {
                None
            } else {
                match ManaRestriction::parse(rest.into_iter()) {
                    Some(r) => Some(r),
                    None => return fail(format!("line {}: Spend: {piece} names something that is not a mana restriction", step.line)),
                }
            };
            out.push_back((mana, restriction, from, was, pay_snow, riding, spend_as));
        }
    }
    Ok(out)
}

/// Mana a player spent of one kind: on what (`Event::ManaSpent`'s `on`), its type, its source, what that source was, the rider it carried, what restricts it (CR 106.6), and how much.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SpentUnit {
    on: ObjectId,
    mana: Mana,
    source: ObjectId,
    kinds: SourceKinds,
    rider: u32,
    restriction: Option<ManaRestriction>,
    n: u32,
}

/// The mana that left `player`'s pool since the journal stood at `since`, in the order it left (`on` unset): what left their
/// pool's entries (`GameState::mana_from`), each of which holds its source, what it was, rider and restriction. Read back from
/// the journal of the game-log tree, which holds every write to them: a copy of the state is stepped back one write at a
/// time, and a write after which an entry of the player's holds less of a type than before it took that much out
/// (`GameState::spend_mana`: within a payment mana leaves a pool no other way, the pools emptying only as a step ends) -
/// spent, or taken out and put back by a payment that tried it (`restricted_records` allows for that). With the copy as the
/// state stood at `since`. `None` where the journal no longer goes back to `since`.
fn pool_spends(game: &Game, player: PlayerId, since: Mark) -> Option<(Vec<SpentUnit>, GameState)> {
    let state = &game.state;
    if since.0 < state.journal.base || since.0 > state.mark().0 {
        return None;
    }
    let same = |a: &ManaFrom, b: &ManaFrom| (a.source, a.kinds, a.rider, a.restriction) == (b.source, b.kinds, b.rider, b.restriction);
    let held = |rows: &[ManaFrom], key: &ManaFrom, mana: Mana| -> u32 {
        rows.iter().filter(|e| e.player == player && same(e, key)).map(|e| e.pool.get(mana)).sum()
    };
    let mut copy = state.clone_with_journal_from(since);
    let mut after = copy.mana_from.clone();
    let mut spent = Vec::new();
    while copy.mark().0 > since.0 {
        copy.rollback(Mark(copy.mark().0 - 1));
        if copy.mana_from == after {
            continue;
        }
        let mut keys: Vec<ManaFrom> = Vec::new();
        for e in copy.mana_from.iter().filter(|e| e.player == player) {
            if !keys.iter().any(|k| same(k, e)) {
                keys.push(*e);
            }
        }
        // Stepping back, so the spends of one write are pushed after those of the writes that came after it.
        for key in &keys {
            for mana in Mana::ALL {
                let (was, is) = (held(&copy.mana_from, key, mana), held(&after, key, mana));
                if was > is {
                    spent.push(SpentUnit { on: ObjectId::NONE, mana, source: key.source, kinds: key.kinds, rider: key.rider, restriction: key.restriction, n: was - is });
                }
            }
        }
        after = copy.mana_from.clone();
    }
    spent.reverse();
    Some((spent, copy))
}

/// The units each `Event::ManaSpent` record (`on`, `source`, its kinds, rider, mana) counts, with what restricts them, from
/// what left the pool (`pool_spends`). A unit a record counts left the pool from an entry of its source, kinds, rider
/// and type, so where all that left of that kind had one restriction, so did the record's units - mana a payment took out
/// and put back included, which leaves the pool more than once. Where what left of that kind had more than one, each
/// record's units are the earliest of that kind not yet counted, the records and what left both in the order made (a
/// payment records what it spent once it has spent it, `record_spent`, so the units one record counts all left before those
/// of a later one), and that holds only if nothing of that kind was put back: the records must count every unit that left,
/// no more and no fewer. `None` where it can't be told: a record more than what left makes up, or units of more than one
/// restriction that left and are not all counted.
fn restricted_records(records: &[(ObjectId, ObjectId, SourceKinds, u32, ManaTally)], spends: &[SpentUnit]) -> Option<Vec<SpentUnit>> {
    let kind = |s: &SpentUnit| (s.mana, s.source, s.kinds, s.rider);
    // Of each kind, its one restriction - `Some` - or `None` where what left had more than one.
    let one_restriction = |k: (Mana, ObjectId, SourceKinds, u32)|-> Option<Option<ManaRestriction>> {
        let mut of_kind = spends.iter().filter(|s| kind(s) == k).map(|s| s.restriction);
        let first = of_kind.next()?;
        of_kind.all(|r| r == first).then_some(first)
    };
    let mut left: Vec<u32> = spends.iter().map(|s| s.n).collect();
    let mut out: Vec<SpentUnit> = Vec::new();
    let mut add = |on: ObjectId, s: &SpentUnit, n: u32| match out.iter_mut().find(|u| u.on == on && kind(u) == kind(s) && u.restriction == s.restriction) {
        Some(unit) => unit.n += n,
        None => out.push(SpentUnit { on, n, ..*s }),
    };
    for &(on, source, kinds, rider, tally) in records {
        for mana in Mana::ALL {
            let mut need = tally.get(mana);
            if need == 0 {
                continue;
            }
            let k = (mana, source, kinds, rider);
            for (s, n) in spends.iter().zip(left.iter_mut()) {
                if need == 0 {
                    break;
                }
                if *n == 0 || kind(s) != k {
                    continue;
                }
                let take = need.min(*n);
                *n -= take;
                need -= take;
                add(on, s, take);
            }
            if need > 0 {
                return None;
            }
        }
    }
    // Units that left and no record counts - put back, or never recorded - leave the count open only where their kind had
    // more than one restriction.
    let open = spends.iter().zip(&left).any(|(s, &n)| n > 0 && one_restriction(kind(s)).is_none());
    (!open).then_some(out)
}

/// A `Spend:` unit as a line writes it (`spend_of`): `R GainsHaste`, `W Riding from Path of Ancestry`, `W as R`.
fn spend_text(unit: &Spend) -> String {
    let (mana, restriction, from, was, pay_snow, riding, spend_as) = unit;
    let mut text = format!("{mana:?}");
    if let Some(r) = restriction {
        text.push_str(&format!(" {}", r.name()));
    }
    for kind in was.is.iter() {
        text.push_str(&format!(" {kind:?}"));
    }
    for kind in was.not.iter() {
        text.push_str(&format!(" Non{kind:?}"));
    }
    match riding {
        Some(true) => text.push_str(" Riding"),
        Some(false) => text.push_str(" NonRiding"),
        None => {}
    }
    if let Some(m) = spend_as {
        text.push_str(&format!(" as {m:?}"));
    }
    match pay_snow {
        Some(true) => text.push_str(" for {S}"),
        Some(false) => text.push_str(" for mana"),
        None => {}
    }
    if let Some(name) = from {
        text.push_str(&format!(" from {name}"));
    }
    text
}

/// The text of every mode a choice of modes asked by `source` could have, wherever it is offered: its card's faces and
/// halves by name, the fused cast of a fuse card, its mana cost, its modes, its own ways of being cast and alternative
/// costs, and the labels its card names. What a refusal of an absent mode (`! Bot1.Modes(Fuse)`) is checked against, so that a mode
/// the source never could offer is a typo, not a refusal that holds.
fn modes_the_source_could_offer(game: &Game, source: ObjectId) -> Vec<String> {
    if source.0 as usize >= game.state.objects.len() {
        return Vec::new();
    }
    let def = game.cards.get(game.state.obj(source).card);
    let mut out = vec![def.name.to_string()];
    if let Some((left, right)) = def.split {
        out.extend([left.name.to_string(), right.name.to_string()]);
    }
    let card = game.state.obj(source).card;
    if def.fuse {
        out.push(label_text(&Label::Fused(card)).into_owned());
    }
    if def.has_cost {
        out.push(label_text(&Label::ManaCost).into_owned());
    }
    if def.overload.is_some() {
        out.push(label_text(&Label::Overload(card)).into_owned());
    }
    if def.bestow.is_some() {
        out.push(label_text(&Label::Bestow(card)).into_owned());
    }
    out.extend(def.inset_faces().map(|(_, f)| f.name.to_string()));
    out.extend(def.back.map(|b| b.name.to_string()));
    let faces = std::iter::once(def).chain(def.split.into_iter().flat_map(|(l, r)| [l, r])).chain(def.inset_faces().map(|(_, f)| f)).chain(def.back);
    for face in faces {
        out.extend(face.modal.iter().flat_map(|m| m.modes.iter().map(|mode| mode.text.to_string())));
        out.extend(face.ways.iter().map(|w| w.text.to_string()));
        out.extend(face.spell_alternatives.iter().map(|a| a.text.to_string()));
        out.extend(face.labels.iter().map(|text| text.to_string()));
    }
    // The alternative costs resolved spells and abilities gave a player's next spell (CR 611.2c), whatever card it is.
    out.extend(game.state.effects.iter().filter_map(|e| match e.kind {
        EffectKind::SpellAlternative { card, index, .. } => game.cards.get(card).lasting_spell_alternatives.get(index as usize).map(|a| a.text.to_string()),
        _ => None,
    }));
    out
}

/// A count as a failure report words it: "2", "up to 2", "any number".
fn count_words(count: Count) -> String {
    match count {
        Count::Exactly(n) | Count::AsManyAsCan(n) => n.to_string(),
        Count::UpTo(n) => format!("up to {n}"),
        Count::AnyNumber => "any number of".to_string(),
    }
}
