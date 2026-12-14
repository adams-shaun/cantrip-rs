//! Taking back a cast or an activation (CR 734.1) without undoing what may not be undone.
//!
//! An illegal action - a cast or an activation given up part way, or one whose payment cannot be completed - is reversed
//! whole, and so may be the mana abilities its player activated while making it, "unless mana from those abilities or from
//! any triggered mana abilities they caused to trigger was spent on another mana ability that wasn't reversed. Players may
//! not reverse actions that moved cards to a library, moved cards from a library to any zone other than the stack, caused a
//! library to be shuffled, or caused cards from a library to be revealed" (CR 734.1). With the owner's ruling beside it: an
//! undo never reveals information, so a mana ability that made hidden information known - a card drawn, a card leaving a
//! hand, a library or face-down exile (Elvish Spirit Guide's exile, Lion's Eye Diamond's discard, Chromatic Sphere's draw),
//! a reveal, a look, a search - is not reversed either. One that only moved a card into a hidden zone may be. Nor is one
//! whose result was random - a die rolled, a coin flipped, a choice at random: reversing it is the same game as activating
//! it again only where it would do the same again, and it would not (`reveals`).
//!
//! Every write of the action is in the journal, so the game as it stood when a mana ability's activation began, and as it
//! stood when it was done, is the journal rolled back to each. What the ability did is the difference between the two. So the
//! action is reverted whole (`GameState::revert`), and what each mana ability that stays did is done to the game again, in
//! order (`again`). One line divides it:
//!
//! - **What was done once stands**, whatever the board is now: each object the ability moved, mana it added, damage it dealt,
//!   effect it made and shield it used, each event of it in the history, what that triggered, what it rolled and what its
//!   player answered. It is carried over as it was (`GameState::carry`), and never judged again on a board it was not done on.
//! - **What the rules say of the board is said of the board as it now is**, at each moment they were asked as the ability ran: who
//!   controls a permanent, what is still attacking and paired, what still lasts, whose hand is public, who has the city's
//!   blessing, which state triggers trigger - and what a player who conceded leaves the game with. Two things may have made it
//!   so together, one reversed and the other kept, so nothing is carried of what they said then: each is said again (`Rule`),
//!   with the events and triggers of what does change here, and none of what doesn't.
//!
//! The line is drawn where the rules are asked: every function that settles the game runs through `settled`, which notes when it
//! did while a mana ability runs (`Trail::steps`). All else the ability wrote was done by it, and each field of the state says
//! which of the two it is (`GameState::carry`). With debug assertions each part kept is first done again to the game as it
//! stood before it, and has to make the game that it made (`does_it_again`).
//!
//! All of it is journalled as any run's writes are, so the game-log tree moves through it as through anything else.
//!
//! A player who conceded while the action was under way has left the game (CR 104.3a, 800.4a), whatever is taken back: they
//! leave the game as it is without what is reversed, in the place among the mana abilities that stay that they left in
//! (`Rule::Left`), or after them. So what they had as they left (CR 800.4i) is what they have with the action taken back,
//! wherever in it they left. What their leaving brought back from exile (CR 610.3) is done once, and carried over: what came
//! after may be about it.
//!
//! Which mana abilities stay is read from what they did, never from the card: each activation's events in the history
//! (`reveals`), and the mana that paid for the ones that stay (`Run::spent`).
//!
//! The action's own payment never gets here with anything hidden shown: by the owner's ruling of 2026-11-21 a part of it
//! that would make hidden information known - a card discarded, exiled or revealed from a hand, a card put into a library,
//! the cards Ashiok, Wicked Manipulator exiles from the top of a library in place of the life a cost pays - is chosen as it
//! is paid and carried out only as the action is committed, when nothing more may give it up (`pay::executor::Later`,
//! `committing`). A part that can't wait, because a step paid after it reads what it does, is carried out at once, and then
//! the action is past taking back: its player is offered no cancel after it (`may_take_back`, `paid`). The rest of the
//! action can't be undone from under that part (the journal undoes in order only), so the player goes on and completes it.

use cantrip_api::*;
use cantrip_state::{ManaFrom, ManaPick, ManaTaken, Mark, Undo};

use crate::{Cx, Game, StateCheck, ops};

/// A moment of a run: where the journal and the history stood.
type At = (Mark, usize);

fn now(g: &Game) -> At {
    (g.state.mark(), g.log.len())
}

/// The part of a run from one moment to another.
#[derive(Clone, Copy, Debug)]
struct Part {
    from: At,
    to: At,
    /// The objects made during it: the ids from the first to the one past the last.
    objects: (usize, usize),
    /// What the rules settled during it: the first of `Trail::steps` to the one past the last.
    steps: (usize, usize),
}

impl Part {
    fn begins(g: &Game) -> Part {
        let (at, objects, steps) = (now(g), g.state.objects.len(), g.takeback.trail.steps.len());
        Part { from: at, to: at, objects: (objects, objects), steps: (steps, steps) }
    }

    fn ends(&mut self, g: &Game) {
        let end = Part::begins(g);
        (self.to, self.objects.1, self.steps.1) = (end.to, end.objects.1, end.steps.1);
    }

    fn holds(&self, other: &Part) -> bool {
        self.from.0 <= other.from.0 && other.to.0 <= self.to.0
    }

    /// What of it was done once: the stretches before, between and after what the rules settled, of the trail's `steps`.
    fn done<'a>(self, steps: &'a [Step]) -> impl Iterator<Item = (At, At)> + use<'a> {
        let (mut at, end) = (self.from, self.to);
        steps[self.steps.0..self.steps.1].iter().map(Some).chain([None]).map(move |step| {
            let stretch = (at, step.map_or(end, |s| s.from));
            at = step.map_or(end, |s| s.to);
            stretch
        })
    }
}

/// What the rules say of the board, by what says it: each is asked again, of the board as it then is, where a take-back does
/// again what was done around it (`settle_again`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rule {
    /// What lasts, who controls what and what is in combat (`ops::settle_lasting_and_control`).
    Lasting,
    /// What is in combat, and more, after a change with no event (`Cx::state_changed`).
    Changed,
    /// Who controls what (`ops::settle_control`).
    Control,
    /// What lasts of the effects on an object (`ops::end_lapsed_durations`).
    Durations(ObjectId),
    /// Which permanents are world permanents, and since when (`world::sync`).
    World,
    /// Which abilities objects were given they have lost (`given::sync`).
    Given,
    /// Which libraries' top cards are revealed (`library_visibility::sync`).
    Library,
    /// Whose hands are public (`hand_visibility::sync`).
    Hands,
    /// Who has a designation that a keyword gives (`designations::keyword_designations`).
    Designations,
    /// The state triggers trigger (`settle::state_triggers_now`), or would have had anything they hadn't judged changed, as an
    /// event's triggers are found among others (`settle::collect_batch`).
    StateTriggers,
    /// The player, who conceded, leaves the game (`ops::concede`), up to the returns their leaving makes due.
    Left(PlayerId),
    /// What something a take-back did again leaves behind (`left_behind`).
    LeftBehind,
    /// All of it, as a take-back ends (`undo`).
    All,
}

/// One time the rules settled the game.
#[derive(Clone, Copy, Debug)]
struct Step {
    rule: Rule,
    from: At,
    to: At,
    /// What instruction it was in, as it began.
    check: StateCheck,
}

/// A mana ability's activation as the run made it.
#[derive(Clone, Debug)]
struct Run {
    source: ObjectId,
    /// The activation under way when it began: the mana ability it was activated to pay for.
    parent: Option<usize>,
    /// What it did, or, where a take-back did it again, the part of the action it was done again in.
    part: Part,
    /// Its own place in the history, from and to.
    log: (usize, usize),
    /// The mana its own mana cost was paid with, by all a pool keeps it apart by (`ManaFrom`, with no amount): its source, its
    /// restriction, what rides it.
    spent: Vec<(ManaFrom, Mana, u32)>,
    /// The mana added while it was the innermost activation, in the same way: its own, and that of the triggered mana
    /// abilities it triggered (CR 605.1b, 605.4a).
    made: Vec<(ManaFrom, Mana, u32)>,
    /// It was activated; one still under way when the action was given up is part of what is given up.
    done: bool,
}

/// What a frame's run has done with mana abilities, for taking it back: every activation, and the leavings among them.
/// Bookkeeping of a run, not of the game: cleared as each run begins, never part of a position.
#[derive(Clone, Debug, Default)]
pub(crate) struct Trail {
    runs: Vec<Run>,
    /// What the rules did between the activations that no take-back undoes for good, in order: a player's leaving the game as
    /// they conceded (`leave`), and what a take-back within the action settled once it was done (`undo`).
    leaves: Vec<Part>,
    /// The activations under way, innermost last.
    open: Vec<usize>,
    /// What the rules settled while an activation was under way, in order (`settled`).
    steps: Vec<Step>,
    /// They are settling it: what that settles in turn is part of it.
    settling: bool,
    /// What isn't an activation's, but is noted as one's is: a player's leaving (`leave`), a take-back (`undo`).
    noting: bool,
    /// The leaving under way, until its returns (`returns`).
    leaving: Option<Step>,
    /// A leaving is being done again (`settle_again`): what followed from its returns on is done again after it.
    leaves_again: bool,
    /// The cards of a library that became a new object with no change of zones (CR 701.20d, `library_visibility::renew`): what
    /// each was and what it became.
    renewed: Vec<(ObjectId, ObjectId)>,
    /// The positions in the history of the events a step of an action's own payment made that no undo may hide again
    /// (`reveals`, `paid`), in the order made.
    fixed: Vec<usize>,
    /// The parts of an action's payment chosen to be carried out as it is committed are being carried out
    /// (`pay::executor::commit`): nothing asked meanwhile may give the action up (`may_take_back`).
    committing: bool,
    /// How many casts an effect requires are being made (`CastTerms::if_able`): nothing asked meanwhile may give them up
    /// (`may_take_back`).
    required: u32,
    /// Where the journal and the history stood as each action under way began that a take-back may wind back to its start
    /// (`action_begins`), outermost first: a cast or a payment an effect makes, a mana ability activated for one, a
    /// declaration of attackers or blockers with its costs. One that ended without saying so (left by a question) stays until
    /// the run ends.
    actions: Vec<(u32, usize)>,
}

/// Where the trail stood: what an action begun then has added since. A frame's run begins with it empty.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Since {
    runs: usize,
    leaves: usize,
    steps: usize,
    renewed: usize,
    fixed: usize,
    /// How many actions were under way (`Trail::actions`).
    actions: usize,
}

/// The game's take-back bookkeeping (`Game::takeback`): the trail of the run under way.
#[derive(Debug, Default)]
pub(crate) struct Takeback {
    trail: Trail,
    /// The searches of the required casts under way (`required`), innermost last.
    pub(crate) search: Vec<crate::required::Search>,
    /// Whether the run has made a control of a player that lasts until a resolution is over (`Duration::UntilResolved`):
    /// only then is one looked for to end as the resolution finishes (`resolve::resolve`).
    pub(crate) controls_until_resolved: bool,
}

/// Bookkeeping of a run: a copy of a game begins with none.
impl Clone for Takeback {
    fn clone(&self) -> Takeback {
        Takeback::default()
    }
}

impl Takeback {
    /// A frame's run begins: nothing of an earlier run is taken back with it.
    pub(crate) fn reset(&mut self) {
        let t = &mut self.trail;
        t.runs.clear();
        t.leaves.clear();
        t.open.clear();
        t.steps.clear();
        (t.settling, t.noting, t.leaving, t.leaves_again) = (false, false, None, false);
        t.renewed.clear();
        t.fixed.clear();
        t.committing = false;
        t.required = 0;
        t.actions.clear();
        if !self.search.is_empty() {
            self.end_searches();
        }
        self.controls_until_resolved = false;
    }

    /// The searches of required casts a run had under way are over with it: off the ordinary path, where there are none.
    #[cold]
    #[inline(never)]
    fn end_searches(&mut self) {
        self.search.clear();
    }
}

/// Where the trail stands now.
fn since(g: &Game) -> Since {
    let t = &g.takeback.trail;
    Since { runs: t.runs.len(), leaves: t.leaves.len(), steps: t.steps.len(), renewed: t.renewed.len(), fixed: t.fixed.len(), actions: t.actions.len() }
}

/// An action begins that a take-back may wind back to where the journal stands now (CR 734.1): where the trail stands, for
/// `finished` or `take_back` to end it with.
pub(crate) fn action_begins(g: &mut Game) -> Since {
    let since = since(g);
    let at = (g.state.mark().0, g.log.len());
    g.takeback.trail.actions.push(at);
    since
}

/// How much of the history no take-back can cut back now (CR 734.1): up to the start of the outermost action still under way
/// in the run (`action_begins`), or all of it where none is. Within the run, not counting the run itself: an action taken
/// (`FrameKind::Act`) may be given up whole (`Game::run`), which its frame's start says.
pub(crate) fn kept_to(g: &Game) -> usize {
    g.takeback.trail.actions.iter().map(|&(_, log)| log).min().unwrap_or(g.log.len()).min(g.log.len())
}

/// The action begun at `since` is over, neither finished as a payment nor taken back (a mana ability activated as an effect
/// or a payment asks): no take-back winds back to its start any more.
pub(crate) fn action_over(g: &mut Game, since: Since) {
    g.takeback.trail.actions.truncate(since.actions);
}

/// Whether no action still under way began before the journal's `mark`: then nothing the run goes on to do can be taken back
/// to before it (`take_back` reverts only to an action's start).
pub(crate) fn none_under_way_since_before(g: &Game, mark: Mark) -> bool {
    g.takeback.trail.actions.iter().all(|&(m, _)| m >= mark.0)
}

/// A step of an action's own payment, begun at `from` in the history, is paid (CR 601.2h, 602.2b): what it did that made
/// hidden information known (`reveals`) may not be reversed (CR 734.1 and the owner's ruling beside it), and the action may
/// no longer be taken back by its player (`may_take_back`). What a mana ability activated within it did is that ability's,
/// kept by a take-back as it is (`kept`).
pub(crate) fn paid(g: &mut Game, from: usize) {
    let end = g.log.len();
    for i in from.min(end)..end {
        if reveals(g, &g.log[i].event) && !g.takeback.trail.fixed.contains(&i) {
            g.takeback.trail.fixed.push(i);
        }
    }
}

/// Whether the action under way may still be taken back by its player (CR 734.1): no step of its own payment, or of the
/// payment of a mana ability still being activated for it, has made hidden information known (`paid`). A mana ability that
/// did and was activated stays through a take-back (`kept`), so what it did leaves the action free to be given up.
pub(crate) fn may_take_back(g: &Game) -> bool {
    let t = &g.takeback.trail;
    !t.committing && t.required == 0 && t.fixed.iter().all(|&i| t.runs.iter().any(|r| r.done && r.log.0 <= i && i < r.log.1))
}

/// A cast an effect requires begins, or ends, being made (`CastTerms::if_able`, CR 608.2g): while it is, its caster may not
/// give it up (`may_take_back`), but where it can't go on (CR 734.1).
pub(crate) fn require(g: &mut Game, on: bool) {
    let t = &mut g.takeback.trail;
    t.required = if on { t.required + 1 } else { t.required.saturating_sub(1) };
}

/// The parts of an action's payment chosen to be carried out as it is committed begin, or end, being carried out
/// (`pay::executor::commit`): while they are, the action may not be given up (`may_take_back`).
pub(crate) fn committing(g: &mut Game, on: bool) {
    g.takeback.trail.committing = on;
}

/// The action begun at `since` ended with the player taking it, who left the game part-way (CR 800.4a): what it did stands,
/// and nothing of it is part of whatever the run goes on to do, a mana ability it was in the middle of least of all.
pub(crate) fn abandoned(g: &mut Game, since: Since) {
    truncate(g, since);
    g.takeback.trail.committing = false;
}

/// The action begun at `since` was made: what its payment fixed (`paid`) is no part of whatever the run goes on to do.
pub(crate) fn finished(g: &mut Game, since: Since) {
    g.takeback.trail.fixed.truncate(since.fixed);
    g.takeback.trail.actions.truncate(since.actions);
}

/// A mana ability's activation begins.
pub(crate) fn begin(g: &mut Game, source: ObjectId) -> usize {
    let part = Part::begins(g);
    let t = &mut g.takeback.trail;
    let run = t.runs.len();
    t.runs.push(Run { source, parent: t.open.last().copied(), part, log: (part.from.1, part.to.1), spent: Vec::new(), made: Vec::new(), done: false });
    t.open.push(run);
    run
}

/// It ended: activated, or given up.
pub(crate) fn end(g: &mut Game, run: usize, done: bool) {
    let now = Part::begins(g);
    let t = &mut g.takeback.trail;
    if let Some(at) = t.open.iter().rposition(|&r| r == run) {
        t.open.truncate(at);
    }
    if let Some(r) = t.runs.get_mut(run) {
        r.part = Part { from: r.part.from, to: now.to, objects: (r.part.objects.0, now.objects.1), steps: (r.part.steps.0, now.steps.1) };
        r.log = (r.part.from.1, r.part.to.1);
        r.done = done;
    }
}

/// The rules settle what `rule` says of the board, by `settle`: every function that does runs through here, so that what a mana
/// ability did is told from what the rules said of the board meanwhile. Free while none is being activated.
#[inline]
pub(crate) fn settled<T>(cx: &mut Cx, rule: Rule, settle: impl FnOnce(&mut Cx) -> T) -> T {
    if !cx.g.takeback.trail.notes() {
        return settle(cx);
    }
    let step = opened(cx, rule);
    let done = settle(cx);
    closed(cx, step);
    done
}

impl Trail {
    /// Whether what the rules settle now is to be noted.
    #[inline]
    fn notes(&self) -> bool {
        (self.noting || !self.open.is_empty()) && !self.settling
    }
}

fn opened(cx: &mut Cx, rule: Rule) -> Step {
    let at = now(cx.g);
    let t = &mut cx.g.takeback.trail;
    t.settling = true;
    Step { rule, from: at, to: at, check: cx.g.check }
}

fn closed(cx: &mut Cx, mut step: Step) {
    step.to = now(cx.g);
    let t = &mut cx.g.takeback.trail;
    t.settling = false;
    t.steps.push(step);
}

/// A moment for the state triggers at which nothing they haven't judged had changed (`Rule::StateTriggers`).
#[inline]
pub(crate) fn nothing_to_judge(cx: &mut Cx) {
    settled(cx, Rule::StateTriggers, |_| ());
}

/// Whether a leaving is being done again: the state triggers judge it where they did, after its returns (`Cx::judge_if_due`).
pub(crate) fn leaves_again(g: &Game) -> bool {
    g.takeback.trail.leaves_again
}

/// `player`, who conceded by this point of the run, leaves the game here (`Cx::concessions_here`).
pub(crate) fn leave(cx: &mut Cx, player: PlayerId) {
    let mut part = Part::begins(cx.g);
    let noting = std::mem::replace(&mut cx.g.takeback.trail.noting, true);
    left(cx, player);
    cx.g.takeback.trail.noting = noting;
    part.ends(cx.g);
    cx.g.takeback.trail.leaves.push(part);
}

/// The player's leaving itself (`Rule::Left`), which is over where it comes to its returns (`returns`), or with the game.
fn left(cx: &mut Cx, player: PlayerId) {
    let step = opened(cx, Rule::Left(player));
    let outer = cx.g.takeback.trail.leaving.replace(step);
    ops::concede(cx, player);
    if let Some(step) = cx.g.takeback.trail.leaving.take() {
        closed(cx, step);
    }
    cx.g.takeback.trail.leaving = outer;
}

/// What was exiled or phased out until something left that has gone with a player who left comes back (CR 610.3, 610.4), the
/// last thing their leaving does (`ops::leave_game`). It is done once, with what its permanents' controllers answered as they
/// entered: a leaving done again goes without it, as the returns it made are carried over after it, and any it makes due
/// only here are made last (`undo`).
pub(crate) fn returns(cx: &mut Cx) {
    let Some(step) = cx.g.takeback.trail.leaving.take() else { return ops::return_until_left(cx) };
    closed(cx, step);
    if !leaves_again(cx.g) {
        ops::return_until_left(cx);
    }
}

/// A card of a library became a new object where it is (`library_visibility::renew`).
pub(crate) fn renewed(g: &mut Game, old: ObjectId, new: ObjectId) {
    let t = &mut g.takeback.trail;
    if t.noting || !t.actions.is_empty() || !t.open.is_empty() {
        t.renewed.push((old, new));
    }
}

/// The first object the card of a library `id` was, `renewed` saying what each was and what it became, in order.
fn first_of(renewed: &[(ObjectId, ObjectId)], id: ObjectId) -> ObjectId {
    renewed.iter().rev().fold(id, |id, &(old, new)| if new == id { old } else { id })
}

/// Adds mana `source` produced to `player`'s pool (CR 106.3), as `GameState::add_mana_riding` does, what rides it the rider of
/// the mana ability resolving (`Game::mana_rider`); a mana ability's is kept (`Run::made`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn add_mana(cx: &mut Cx, player: PlayerId, mana: Mana, n: u32, source: ObjectId, restriction: Option<ManaRestriction>, lasts: ManaLasts, kinds: SourceKinds) {
    let rider = cx.g.mana_rider;
    cx.st().add_mana_riding(player, mana, n, source, restriction, lasts, kinds, rider);
    let t = &mut cx.g.takeback.trail;
    if let Some(&run) = t.open.last() {
        t.runs[run].made.push((ManaFrom { player, restriction, source, kinds, lasts, rider, pool: ManaPool::default() }, mana, n));
    }
}

/// Whether an event made hidden information known, which no undo may hide again (the owner's ruling beside CR 734.1): a card
/// left a hidden zone - a library, a hand, outside the game - or left anywhere face down (CR 708.9), a card was moved into a
/// library (CR 734.1), drawn, revealed, looked at, searched for, shown by a question, shuffled into or put at random into a
/// library, scried or surveilled, or turned face up.
///
/// Or it made known a random result, which no undo may draw again: a die rolled (CR 706), a coin flipped (CR 705), one of
/// several things chosen at random. Reversing a mana ability is the player's option (CR 734.1's "may"), the same game as
/// activating it again only where it would do the same again; one that rolled, flipped or chose at random would not, and
/// reversing it would take from its player the result they may keep (Vexing Puzzlebox's d20, and the charge counters it
/// puts) and let a cancel draw it anew. These, with the shuffle and the random placing in a library above, are every random
/// draw a card makes (`Game::roll_die`, `flip_coins`, `choose_at_random`, `shuffle`, a random order on the bottom of a
/// library). So whatever drew from the generator is kept, and the generator with it (`GameState::carry`).
fn reveals(g: &Game, event: &Event) -> bool {
    match *event {
        Event::ZoneChange { old, from, to, .. } => {
            from.kind().is_hidden() || to.is(ZoneKind::Library) || (old.index() < g.state.objects.len() && g.state.obj(old).face_down)
        }
        Event::Drew { .. }
        | Event::Revealed { .. }
        | Event::Looked { .. }
        | Event::Searched { .. }
        | Event::Shown { .. }
        | Event::Shuffled { .. }
        | Event::Randomized { .. }
        | Event::Scried { .. }
        | Event::Surveilled { .. }
        | Event::ManifestedDread { .. }
        | Event::Explored { .. }
        | Event::TurnedFaceUp { .. }
        | Event::DieRolled { .. }
        | Event::CoinFlipped { .. }
        | Event::ChosenAtRandom { .. } => true,
        _ => false,
    }
}

/// What a take-back keeps (CR 734.1), in order: the mana abilities activated since `since` that are not reversed, the outermost
/// of them, each with the activations it is (its own and those within it), and the leavings of players who conceded that the
/// last of them came after, with none. `pool` is how much of some mana there was as the action began. Read before
/// the action is reverted.
fn kept(g: &Game, log_mark: usize, since: Since, pool: impl Fn(ManaFrom, Mana) -> u32) -> Vec<(Part, Vec<usize>)> {
    let t = &g.takeback.trail;
    let runs = &t.runs;
    let first = since.runs;
    if runs.len() <= first {
        return Vec::new();
    }
    let leaves = &t.leaves[since.leaves..];
    let end = g.log.len();
    // Each event's innermost activation among the action's: the one begun last whose part holds it. Activations nest, and
    // are in the order begun. A leaving's are no activation's.
    let mut owners: Vec<Option<usize>> = vec![None; end.saturating_sub(log_mark)];
    for (r, (from, to)) in runs.iter().enumerate().skip(first).map(|(r, run)| (Some(r), run.log)).chain(leaves.iter().map(|l| (None, (l.from.1, l.to.1)))) {
        for slot in owners.iter_mut().take(to.min(end).saturating_sub(log_mark)).skip(from.saturating_sub(log_mark)) {
            *slot = r;
        }
    }
    let mut keep: Vec<bool> = vec![false; runs.len()];
    for (i, owner) in owners.iter().enumerate() {
        if let Some(r) = *owner && runs[r].done && reveals(g, &g.log[log_mark + i].event) {
            keep[r] = true;
        }
    }
    if !keep.iter().any(|&k| k) {
        return Vec::new();
    }
    // The innermost activation that made the object, if one of the action's did. A card of a library that became a new object where
    // it is, as its top is no longer revealed (CR 401.6), is the card it was, which none made.
    let maker = |id: ObjectId| {
        let id = first_of(&t.renewed[since.renewed..], id);
        (first..runs.len()).rev().find(|&r| runs[r].done && (runs[r].part.objects.0..runs[r].part.objects.1).contains(&id.index()))
    };
    // What was moved from where it was: by the part itself, not by what the rules said of the board meanwhile (`Rule`).
    let moved = |part: Part| {
        part.done(&t.steps).flat_map(move |(from, to)| &g.log[from.1.clamp(log_mark, end)..to.1.clamp(log_mark, end)]).filter_map(|r| match r.event {
            Event::ZoneChange { old, .. } => Some(old),
            _ => None,
        })
    };
    // What it changed where it is: a creature tapped for its cost (Springleaf Drum).
    let changed = |part: Part| {
        let base = g.state.journal.base;
        part.done(&t.steps).flat_map(|(from, to)| from.0.0..to.0.0).filter_map(move |at| match g.state.journal.entries[(at - base) as usize] {
            Undo::Object(id, _) => Some(id),
            _ => None,
        })
    };
    loop {
        // What was activated within one that stays is part of it.
        for r in first..runs.len() {
            if runs[r].parent.is_some_and(|p| p >= first && keep[p]) {
                keep[r] = true;
            }
        }
        let last = (first..runs.len()).rev().find(|&r| keep[r]).expect("one is kept");
        let mut more: Option<usize> = None;
        for r in (first..runs.len()).filter(|&r| keep[r]) {
            // The mana abilities whose mana paid for it are not reversed either: as many as it takes, of that very mana,
            // beside what was there before the action and what others that stay made.
            for &(from, mana, _) in &runs[r].spent {
                let of = |list: &[(ManaFrom, Mana, u32)]| list.iter().filter(|&&(f, m, _)| (f, m) == (from, mana)).map(|&(_, _, n)| n).sum::<u32>();
                let spent: u32 = (first..=r).filter(|&x| keep[x]).map(|x| of(&runs[x].spent)).sum();
                let made: u32 = (first..runs.len()).filter(|&x| keep[x] && runs[x].part.from.0 < runs[r].part.to.0).map(|x| of(&runs[x].made)).sum();
                if spent > pool(from, mana) + made {
                    more = more.or_else(|| (first..runs.len()).find(|&x| !keep[x] && runs[x].done && runs[x].part.to.0 <= runs[r].part.to.0 && of(&runs[x].made) > 0));
                }
            }
            // Nor one that made an object it moved or changed, or is an ability of: what it did is done to that ability's doing.
            more = more.or_else(|| moved(runs[r].part).chain(changed(runs[r].part)).chain([runs[r].source]).filter_map(maker).find(|&x| !keep[x]));
        }
        // Nor one that made what a player's leaving before one of them brought back.
        for &leaving in leaves.iter().filter(|l| l.from.0 < runs[last].part.from.0) {
            more = more.or_else(|| moved(leaving).filter_map(maker).find(|&x| !keep[x]));
        }
        let Some(x) = more else { break };
        keep[x] = true;
    }
    let mut parts: Vec<(Part, Vec<usize>)> = Vec::new();
    for r in (first..runs.len()).filter(|&r| keep[r]) {
        match parts.last_mut() {
            Some((part, within)) if part.holds(&runs[r].part) => within.push(r),
            _ => parts.push((runs[r].part, vec![r])),
        }
    }
    let last = parts.last().expect("one is kept").0;
    // One in the middle of another's returns is part of that one, which ended after it.
    let before: Vec<(Part, Vec<usize>)> = leaves
        .iter()
        .enumerate()
        .filter(|&(at, l)| l.from.0 < last.from.0 && !parts.iter().any(|(p, _)| p.holds(l)) && !leaves[at + 1..].iter().any(|outer| outer.holds(l)))
        .map(|(_, &l)| (l, Vec::new()))
        .collect();
    parts.extend(before);
    parts.sort_by_key(|(part, _)| part.from.0);
    parts
}

/// Takes back the action begun at `mark` (the journal), `log_mark` (the history) and `since` (the trail): reverts everything
/// it did (CR 734.1) but what each mana ability activated during it did that may not be reversed. Every write is journalled. A
/// player who conceded while it was under way has left the game all the same (CR 104.3a, 800.4a): no action given up brings
/// them back, so one whose leaving went with it leaves again once it is taken back.
pub(crate) fn take_back(cx: &mut Cx, mark: Mark, log_mark: usize, since: Since) {
    undo(cx, mark, log_mark, since);
    if cx.s().agenda.get(cx.frame).is_some() {
        cx.concessions_here();
    }
}

/// `take_back`, but for the players whose leaving was reverted.
fn undo(cx: &mut Cx, mark: Mark, log_mark: usize, since: Since) {
    if cx.g.takeback.trail.runs.len() == since.runs {
        cx.st().revert(mark);
        cx.g.log.truncate(log_mark);
        return truncate(cx.g, since);
    }
    let start = std::cell::OnceCell::new();
    let pool = |from: ManaFrom, mana: Mana| {
        let start = start.get_or_init(|| {
            let mut start = cx.s().clone_with_journal_from(mark);
            start.rollback(mark);
            start
        });
        start.mana_from.iter().filter(|m| ManaFrom { pool: ManaPool::default(), ..**m } == from).map(|m| m.pool.get(mana)).sum()
    };
    let parts = kept(cx.g, log_mark, since, pool);
    let runs = cx.g.takeback.trail.runs.split_off(since.runs);
    let was = (!parts.is_empty()).then(|| Was::of(cx, mark, log_mark, &parts));
    cx.st().revert(mark);
    cx.g.log.truncate(log_mark);
    truncate(cx.g, since);
    let Some(was) = was else { return };
    #[cfg(debug_assertions)]
    for (part, _) in &parts {
        does_it_again(cx, &was, part);
    }
    #[cfg(debug_assertions)]
    let held = cards(cx.s());
    let said = cx.g.check;
    let noting = std::mem::replace(&mut cx.g.takeback.trail.noting, true);
    let tops = cx.s().agenda.get(cx.frame).and_then(|f| f.library_tops.clone());
    cx.st().make_room(was.last());
    let mut redo = Redo { was: &was, places: Vec::new(), due: said.due };
    for (part, within) in &parts {
        let mut done = Part::begins(cx.g);
        again(cx, &mut redo, part);
        done.ends(cx.g);
        // It is one of the activations of an action this one was part of, and stays through a take-back of that one too.
        let t = &mut cx.g.takeback.trail;
        if within.is_empty() {
            t.leaves.push(done);
        }
        let base = t.runs.len();
        for &r in within {
            let run = &runs[r - since.runs];
            let parent = within.iter().position(|&x| Some(x) == run.parent).map(|at| base + at).or(t.open.last().copied());
            let log = (redo.begins(run.log.0), redo.place(run.log.1 as u32) as usize);
            t.runs.push(Run { parent, part: Part { objects: run.part.objects, ..done }, log, ..run.clone() });
        }
    }
    holds(cx, &tops);
    // What is left to settle of the whole. What was exiled until something that left with a part kept, and had come back only
    // with one reversed, comes back (CR 610.3).
    let mut rest = Part::begins(cx.g);
    settle_again(cx, &mut redo, Rule::All);
    ops::return_until_left(cx);
    rest.ends(cx.g);
    let t = &mut cx.g.takeback.trail;
    if rest.from != rest.to {
        t.leaves.push(rest);
    }
    t.noting = noting;
    // It was no instruction of a spell or ability resolving meanwhile (`StateCheck`), and is judged with what comes next.
    cx.g.check = StateCheck { due: redo.due, ..said };
    #[cfg(debug_assertions)]
    assert!(
        cards(cx.s()).iter().eq(held.iter().filter(|(owner, _)| cx.s().in_game(*owner))),
        "a card is somewhere else too, or nowhere, after a take-back (CR 734.1)"
    );
    #[cfg(debug_assertions)]
    for p in cx.s().seats() {
        let of_sources = cx.s().mana_from_of(p).fold(ManaPool::default(), |sum, m| ManaPool(std::array::from_fn(|i| sum.0[i] + m.pool.0[i])));
        let held = cx.s().restricted_of(p).fold(cx.s().player(p).pool, |sum, (_, pool)| ManaPool(std::array::from_fn(|i| sum.0[i] + pool.0[i])));
        assert_eq!(of_sources, held, "the mana in {p:?}'s pool is not that of its sources after a take-back (CR 106.3)");
    }
}

/// An action as it was made, read before it is reverted.
struct Was {
    /// Where its part of the history began, and that part.
    log_mark: usize,
    log: Vec<Record>,
    steps: Vec<Step>,
    renewed: Vec<(ObjectId, ObjectId)>,
    /// The game as it stood at each moment something kept was done from or to, by where the journal was.
    stood: Vec<(Mark, GameState)>,
}

impl Was {
    fn of(cx: &Cx, mark: Mark, log_mark: usize, parts: &[(Part, Vec<usize>)]) -> Was {
        let t = &cx.g.takeback.trail;
        let mut at: Vec<Mark> = parts.iter().flat_map(|(part, _)| part.done(&t.steps)).flat_map(|(from, to)| [from.0, to.0]).collect();
        at.sort_unstable();
        at.dedup();
        let mut back = cx.s().clone_with_journal_from(mark);
        let mut stood: Vec<(Mark, GameState)> = Vec::with_capacity(at.len());
        for &mark in at.iter().rev() {
            back.rollback(mark);
            stood.push((mark, back.clone()));
        }
        stood.reverse();
        Was { log_mark, log: cx.g.log[log_mark..].to_vec(), steps: t.steps.clone(), renewed: t.renewed.clone(), stood }
    }

    fn stood(&self, at: Mark) -> &GameState {
        &self.stood[self.stood.binary_search_by_key(&at, |&(mark, _)| mark).expect("a moment something kept was done from or to")].1
    }

    /// The last of them.
    fn last(&self) -> &GameState {
        &self.stood.last().expect("something is kept").1
    }
}

/// The doing again of what stays of an action.
struct Redo<'a> {
    was: &'a Was,
    /// Where each stretch of the history done again was, from and to, and where it begins now.
    places: Vec<(usize, usize, usize)>,
    /// A change with no event that the state triggers haven't judged (`StateCheck::due`).
    due: bool,
}

impl Redo<'_> {
    /// Where the place `at` in the history now is. One in none of what is done again is where the next of it begins.
    fn place(&self, at: u32) -> u32 {
        let was = at as usize;
        if was <= self.was.log_mark {
            return at;
        }
        let of = self.places.iter().rev().find(|&&(from, to, _)| from <= was && was <= to);
        let of = of.or_else(|| self.places.iter().find(|&&(from, ..)| from > was)).or(self.places.last());
        let &(from, to, now) = of.expect("the stretch being done again");
        (now + was.clamp(from, to) - from) as u32
    }

    /// The same of where something began: before what the rules say again there.
    fn begins(&self, at: usize) -> usize {
        self.places.iter().find(|&&(from, to, _)| from <= at && at <= to).map_or(self.place(at as u32) as usize, |&(from, _, now)| now + at - from)
    }
}

/// Does `part` of an action to the game again: what it did once as it was, and what the rules said meanwhile as they say it now.
fn again(cx: &mut Cx, redo: &mut Redo, part: &Part) {
    let was = redo.was;
    let steps = &was.steps[part.steps.0..part.steps.1];
    for (at, (from, to)) in part.done(&was.steps).enumerate() {
        carry(cx, redo, from, to);
        let Some(step) = steps.get(at) else { continue };
        // A new top card waits for the spell or ability being announced then (CR 401.5), whatever became of that.
        holds(cx, &was.stood(step.from.0).agenda.get(cx.frame).and_then(|f| f.library_tops.clone()));
        let check = cx.g.check;
        cx.g.check = StateCheck { open: false, done: false, ..step.check };
        settle_again(cx, redo, step.rule);
        cx.g.check = check;
    }
}

/// The top cards announcing holds (`library_visibility::hold`) are `tops`.
fn holds(cx: &mut Cx, tops: &Option<Box<[Option<ObjectId>]>>) {
    let frame = cx.frame;
    if cx.s().agenda.get(frame).is_some_and(|f| f.library_tops != *tops) {
        cx.st().update_frame(frame, |f| f.library_tops = tops.clone());
    }
}

/// Carries over what was done once between two moments of an action: its changes to the game, and its events.
fn carry(cx: &mut Cx, redo: &mut Redo, from: At, to: At) {
    if from == to {
        return;
    }
    let was = redo.was;
    let begins = cx.g.log.len();
    let waiting = cx.s().triggers.clone();
    redo.places.push((from.1, to.1, begins));
    let place = |at: u32| redo.place(at);
    let records = &was.log[from.1 - was.log_mark..to.1 - was.log_mark];
    debug_assert!(
        !records.iter().any(|r| matches!(r.event, Event::ControlChanged { .. })),
        "control was changed but by settling the game (`Rule`)"
    );
    cx.g.log.extend(records.iter().enumerate().map(|(i, r)| Record { serial: (begins + i) as u32, event: placed_event(r.event, &place), ..*r }));
    if from.0 != to.0 {
        let (from, to) = (was.stood(from.0), was.stood(to.0));
        same_cards(cx, was, from, to);
        cx.st().carry(from, to, &place);
        let there = |s: &GameState, id: ObjectId| s.objects.get(id.index()).is_some_and(|o| !o.zone.is(ZoneKind::Gone));
        let renewed = was.renewed.iter().filter(|&&(old, new)| there(from, old) && !there(to, old) && !there(from, new));
        cx.g.takeback.trail.renewed.extend(renewed);
    }
    settled(cx, Rule::LeftBehind, |cx| {
        // A state trigger that triggered as an event was judged does only where its state is so, and it isn't waiting already
        // (CR 603.8). One that was waiting here stays, whatever became of its state since.
        for at in (0..cx.s().triggers.len()).rev() {
            let t = cx.s().triggers[at];
            if !waiting.contains(&t) && crate::settle::state_not_met_anew(cx, &t, &waiting) {
                cx.st().trigger_remove(at);
            }
        }
        left_behind(cx, records);
    });
}

/// What the rules say of what left the battlefield in the part that made `records`, where the part itself doesn't: there may be
/// something here that a reversed part had taken from it first. It is in no combat (CR 506.4), and what is attached to it
/// becomes unattached (CR 701.3d).
fn left_behind(cx: &mut Cx, records: &[Record]) {
    let s = cx.s();
    let combat = s.attackers.iter().flat_map(|a| [Some(a.id), a.target.object()]).flatten();
    let combat = combat.chain(s.blockers.iter().copied()).chain(s.blocks.iter().flat_map(|b| [b.blocker, b.attacker]));
    let left: Vec<ObjectId> = combat.filter(|&id| !s.obj(id).zone.is(ZoneKind::Battlefield)).collect();
    ops::remove_from_combat(cx, &left);
    let said = |id: ObjectId, host: ObjectId| records.iter().any(|r| r.event == Event::Unattached { attachment: id, from: host });
    for r in records {
        let Event::ZoneChange { old: host, from, part: false, .. } = r.event else { continue };
        if !from.is(ZoneKind::Battlefield) {
            continue;
        }
        let attached = |&id: &ObjectId| cx.s().obj(id).attached_to == Some(host) && !said(id, host);
        let attached: Vec<ObjectId> = cx.s().battlefield().iter().copied().filter(attached).collect();
        for attachment in attached {
            cx.emit(Event::Unattached { attachment, from: host });
        }
    }
}

/// A card of a library that a part takes from it, or puts in another order there, is the object the part did it to: it may be
/// another here, where the library's top was revealed for longer or for less long (CR 401.6, `library_visibility::renew`).
fn same_cards(cx: &mut Cx, was: &Was, from: &GameState, to: &GameState) {
    for player in cx.s().seats().collect::<Vec<_>>() {
        let library = Zone::library(player);
        if from.zone(library) == to.zone(library) {
            continue;
        }
        for &card in from.zone(library) {
            if cx.s().obj(card).zone == library {
                continue;
            }
            let first = first_of(&was.renewed, card);
            let here = cx.s().zone(library).iter().copied().find(|&id| first_of(&cx.g.takeback.trail.renewed, id) == first);
            if let Some(here) = here {
                crate::library_visibility::renew_as(cx, player, here, card);
            }
        }
    }
}

/// The rules say what `rule` is of the board again, as it is now.
fn settle_again(cx: &mut Cx, redo: &mut Redo, rule: Rule) {
    cx.g.check.due = redo.due;
    match rule {
        Rule::Lasting => {
            ops::settle_lasting_and_control(cx);
        }
        Rule::Changed => cx.state_changed(),
        Rule::Control => {
            ops::settle_control(cx);
        }
        Rule::Durations(id) => ops::end_lapsed_durations(cx, id),
        Rule::World => crate::world::sync(cx),
        Rule::Given => crate::given::sync(cx),
        Rule::Library => crate::library_visibility::sync(cx),
        Rule::Hands => crate::hand_visibility::sync(cx),
        Rule::Designations => {
            crate::designations::keyword_designations(cx);
        }
        Rule::StateTriggers => crate::settle::state_triggers_now(cx),
        Rule::Left(player) => {
            let outer = std::mem::replace(&mut cx.g.takeback.trail.leaves_again, true);
            left(cx, player);
            cx.g.takeback.trail.leaves_again = outer;
        }
        // Said with what is carried (`carry`).
        Rule::LeftBehind => {}
        Rule::All => settled(cx, Rule::All, |cx| {
            left_behind(cx, &[]);
            cx.state_changed();
            ops::settle_lasting_and_control(cx);
            crate::library_visibility::sync(cx);
            crate::designations::keyword_designations(cx);
        }),
    }
    redo.due = cx.g.check.due;
}

/// `event` with each place in the history it names where that now is.
fn placed_event(event: Event, place: &dyn Fn(u32) -> u32) -> Event {
    match event {
        Event::ResolutionPaymentBegan { payment, source, payer, resolving } => Event::ResolutionPaymentBegan { payment: place(payment), source, payer, resolving },
        Event::ResolutionCostObjectPaid { payment, source, payer, object, receipt } => {
            Event::ResolutionCostObjectPaid { payment: place(payment), source, payer, object, receipt }
        }
        Event::CombatPaymentBegan { payment, payer } => Event::CombatPaymentBegan { payment: place(payment), payer },
        Event::CombatCostObjectPaid { payment, source, attacker, payer, object, receipt } => {
            Event::CombatCostObjectPaid { payment: place(payment), source, attacker, payer, object, receipt }
        }
        _ => event,
    }
}

/// `part`, done again to the game as it stood before it, makes the game as it stood after it, in every field and every event:
/// where it doesn't, it changed something that `GameState::carry` leaves out or carries over as something else, or the rules
/// settled the game where nothing noted it (`settled`).
#[cfg(debug_assertions)]
fn does_it_again(cx: &Cx, was: &Was, part: &Part) {
    let mut g = cx.g.hypothetical();
    g.state = was.stood(part.from.0).clone();
    g.log.extend_from_slice(&was.log[..part.from.1 - was.log_mark]);
    g.takeback.trail.noting = true;
    g.takeback.trail.renewed.clone_from(&was.renewed);
    let mut cx = Cx {
        g: &mut g,
        frame: cx.frame,
        cursor: cx.cursor,
        mana_source: None,
        entering: None,
        lineage: Vec::new(),
        damage: None,
        asked_at: None,
        doer: None,
        producing: None,
        reached: None,
    };
    let mut redo = Redo { was, places: Vec::new(), due: false };
    again(&mut cx, &mut redo, part);
    let to = was.stood(part.to.0);
    // The frames are the run's: only the mana ability under way is noted in one (`Frame::mana_abilities`).
    g.state.agenda.clone_from(&to.agenda);
    g.state.unsettled = to.unsettled;
    let what = "what a mana ability kept through a take-back (CR 734.1) did was not done again whole";
    assert!(g.log[was.log_mark..] == was.log[..part.to.1 - was.log_mark], "{what}: its events");
    assert!(g.state == *to, "{what}");
}

/// The cards of the players in the game, each where it is: however a take-back moves them, there are as many of each. Those of a
/// player who has left have left with them (CR 800.4a).
#[cfg(debug_assertions)]
fn cards(s: &GameState) -> Vec<(PlayerId, CardId)> {
    let mut cards: Vec<(PlayerId, CardId)> =
        s.zones.iter().flatten().map(|&id| s.obj(id)).filter(|o| !o.token && !o.card_copy).map(|o| (o.owner, o.card)).collect();
    cards.sort_unstable_by_key(|(owner, card)| (owner.0, card.0));
    cards
}

fn truncate(g: &mut Game, since: Since) {
    let t = &mut g.takeback.trail;
    t.runs.truncate(since.runs);
    t.leaves.truncate(since.leaves);
    t.steps.truncate(since.steps);
    t.renewed.truncate(since.renewed);
    t.fixed.truncate(since.fixed);
    t.open.retain(|&r| r < since.runs);
    t.actions.truncate(since.actions);
}

/// Spends mana from `player`'s pool, as `GameState::spend_mana` does; for a mana ability's payment of its own mana cost
/// (`of_mana_ability`), what it took is kept (`Run::spent`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn spend(
    cx: &mut Cx,
    player: PlayerId,
    restriction: Option<ManaRestriction>,
    mana: Mana,
    n: u32,
    pick: ManaPick,
    taken: &mut Vec<ManaTaken>,
    of_mana_ability: bool,
) -> u32 {
    let from = taken.len();
    let got = cx.st().spend_mana(player, restriction, mana, n, pick, taken);
    let t = &mut cx.g.takeback.trail;
    if of_mana_ability && let Some(&run) = t.open.last() {
        let of = |t: &ManaTaken| ManaFrom { player, restriction: t.restriction, source: t.source, kinds: t.kinds, lasts: t.lasts, rider: t.rider, pool: ManaPool::default() };
        t.runs[run].spent.extend(taken[from..].iter().map(|t| (of(t), t.mana, t.n)));
    }
    got
}
