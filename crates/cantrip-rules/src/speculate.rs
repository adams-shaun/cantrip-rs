//! Speculative resolution (CR 608.2): what a spell or ability on the stack would do if it resolved now, as it is and
//! wherever it is on the stack (`Query::speculate_resolution`). Equinox's "counter target spell if it would destroy a land
//! you control" asks it; its rulings ask whether the spell would destroy one "if it resolved right then", whatever choices
//! or chances its resolution meets.
//!
//! The object is resolved, by the engine's own runs (`Game::run`, `Game::answer`), on a hidden copy of the game
//! (`Game::hypothetical`): a frame resolving it is put on top of the copy's agenda, over a sentinel frame that waits on
//! a question no one answers, so the copy's run stops once the resolution is done - before state-based actions and before
//! any triggered ability is put on the stack (CR 704.3, 603.3), which is where the resolution ends - and never goes on to
//! the rest of the game. Every question the resolution asks branches the search: each legal answer
//! (`mana::yields::answers_to_try`, each checked by `validate::check`) is a branch, the answers given so far replayed the way
//! the engine replays a frame's run. Every chance event branches it too: a die, a coin, a random choice gives each outcome
//! in turn (`mana::yields::HypotheticalChance`, which the mana-capability judge shares), and a shuffle gives each order that what
//! the resolution goes on to do could tell apart (`shuffle`). Each branch played to the end of the resolution is an
//! outcome, handed to the visitor; its `Break` ends the search.
//!
//! The search is depth first: a question's answers are tried in the order `answers_to_try` lists them, each followed to
//! every outcome below it before the next is tried. They are produced lot by lot as the search reaches them (`offer`), so
//! a visitor that breaks off early costs only the answers it reached, however many a question could have.
//!
//! Nothing of it reaches the game: the copy is the only thing played on and is thrown away, its questions are asked of
//! no one, its records are its own, its chance comes from no generator, and the reads of the past its runs make are
//! counted for the game's run as one (`take_reads`). The cost falls only on a game that asks it: nothing on the engine's
//! paths runs unless a card asks.

use std::ops::ControlFlow;

use cantrip_api::{Event, Speculated, Speculation};
use cantrip_state::*;

use crate::mana::yields::{answers_to_try, HypotheticalChance};
use crate::{Cx, Game};

/// More work than this is not done (KI-179): a run of the resolution and each answer it is given count one, as each answer
/// plays the run again from its start; answers not yet reached count nothing. Past it, the outcomes found stand and the
/// speculation is `Unjudged` unless one broke off; with `CANTRIP_VERIFY` it panics, naming the object, so a scenario reaching it fails.
const MOST_WORK: usize = 1 << 18;

/// A run of a frame, as the chance operations made in it are known by: the frame, where the journal stood as the run began
/// and how many answers it had been given (a run redone after an answer has one more), and whether its frame goes on in
/// stages (a stage goes on from the one before it rather than redoing it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Run {
    frame: usize,
    mark: u32,
    answers: usize,
    staged: bool,
}

impl Run {
    pub(crate) fn of(cx: &Cx) -> Run {
        match cx.g.state.agenda.get(cx.frame) {
            Some(f) => Run { frame: cx.frame, mark: f.mark, answers: f.answers.len(), staged: f.staged },
            None => Run { frame: cx.frame, mark: 0, answers: 0, staged: false },
        }
    }
}

/// A chance operation, or a shuffle, by its place: its frame, its place among the operations of that kind in the frame's run,
/// and whether it is a shuffle.
type Key = (usize, u32, bool);

/// Where a frame's run has got to: the operations it has made so far.
#[derive(Clone, Debug)]
struct Counted {
    run: Run,
    calls: u32,
    shuffles: u32,
}

/// A shuffle made in a branch: the order it left, the history's length then, how many answers the branch had been given and
/// how many chance outcomes chosen, and the places in its order the branch chose (the rest left as they were).
#[derive(Clone, Debug)]
struct Shuffled {
    key: Key,
    order: Vec<ObjectId>,
    log_at: usize,
    fed: usize,
    route_at: usize,
    chosen: Vec<u32>,
}

/// What a speculative resolution's chance keeps beside its outcomes (`HypotheticalChance::probing`).
#[derive(Clone, Debug, Default)]
pub(crate) struct Probing {
    /// The operations met, in the order first met: the outcome of the nth is the route's nth.
    keys: Vec<Key>,
    counted: Vec<Counted>,
    /// How many answers the branch had been given when the run under way began.
    pub(crate) fed: usize,
    /// The places of each shuffle's order this branch chooses (`shuffle`).
    places: Vec<(Key, Vec<u32>)>,
    shuffled: Vec<Shuffled>,
}

impl Probing {
    fn counted(&mut self, run: Run) -> &mut Counted {
        let at = match self.counted.iter().position(|c| c.run.frame == run.frame) {
            Some(at) => at,
            None => {
                self.counted.push(Counted { run, calls: 0, shuffles: 0 });
                self.counted.len() - 1
            }
        };
        let counted = &mut self.counted[at];
        if counted.run != run {
            // A run redone from its start meets its operations again; a stage goes on from the stage before.
            if !run.staged {
                counted.calls = 0;
                counted.shuffles = 0;
            }
            counted.run = run;
        }
        counted
    }

    /// The next chance operation of `run`.
    pub(crate) fn call_key(&mut self, run: Run) -> Key {
        let counted = self.counted(run);
        let key = (run.frame, counted.calls, false);
        counted.calls += 1;
        key
    }

    /// Where `key` was first met, if it was; otherwise it is met now, the newest.
    pub(crate) fn met(&mut self, key: Key) -> Option<usize> {
        let at = self.keys.iter().position(|&k| k == key);
        if at.is_none() {
            self.keys.push(key);
        }
        at
    }
}

/// A shuffle in a speculative resolution (CR 701.24a): the places of the new order that what the resolution goes on to do
/// tells apart are chosen, each among every card not yet placed (`HypotheticalChance`), and the others keep the cards
/// left in the order they had. Which places those are is found as the branch goes: a record after the shuffle that names a
/// card of it, or the question asked at the end of the branch naming one, reads its place (a draw, a reveal, a look, a
/// card moved out of the library: every way of learning a hidden card is an event, docs/engine-design.md, "Visibility is
/// derived"); a branch that read a place it did not choose is played again choosing it (`unchosen`). A search, shown the
/// whole library at once, reads no place. So the outcomes are every order, each told apart from the others only by what
/// was read of it.
pub(crate) fn shuffle(cx: &mut Cx, zone: Zone) {
    let cards = cx.s().zone(zone).to_vec();
    let run = Run::of(cx);
    let Some(chance) = cx.g.hypothetical_chance.as_mut() else { return };
    let route_at = chance.chosen_len();
    let Some(probing) = chance.probing.as_mut() else { return };
    let counted = probing.counted(run);
    let key = (run.frame, counted.shuffles, true);
    counted.shuffles += 1;
    let fed = probing.fed;
    let mut chosen: Vec<u32> = probing.places.iter().find(|(k, _)| *k == key).map(|(_, p)| p.clone()).unwrap_or_default();
    chosen.retain(|&p| (p as usize) < cards.len());
    let mut left = cards.clone();
    let mut order: Vec<Option<ObjectId>> = vec![None; cards.len()];
    for &place in &chosen {
        let pick = cx.random_below(count_u32(left.len())) as usize;
        if pick < left.len() {
            order[place as usize] = Some(left.remove(pick));
        }
    }
    let mut left = left.into_iter();
    let order: Vec<ObjectId> = order.into_iter().filter_map(|o| o.or_else(|| left.next())).collect();
    for &id in &cards {
        cx.st().zone_remove(zone, id);
    }
    for &id in &order {
        cx.st().zone_push(zone, id);
    }
    let log_at = cx.g.log.len();
    let Some(probing) = cx.g.hypothetical_chance.as_mut().and_then(|c| c.probing.as_mut()) else { return };
    // A run redone makes the shuffle again: where it was first made is where a branch choosing more of it begins.
    match probing.shuffled.iter_mut().find(|s| s.key == key) {
        Some(s) => {
            s.order = order;
            s.log_at = log_at;
        }
        None => probing.shuffled.push(Shuffled { key, order, log_at, fed, route_at, chosen }),
    }
}

/// Whether a speculative resolution is under way in which nothing can read the order of a graveyard (CR 404.3): the rules
/// let the owner of cards put into a graveyard together arrange them only so that what reads that order can be served
/// (`ops::arrange_graveyards`), and what reads it - Corpse Dance's "top creature card", Nether Shadow's "three or more
/// creature cards above it" - reads it as its own spell resolves or as its own triggered ability does, from the graveyard.
/// A speculation runs no trigger and resolves only its object, so unless that object reads the order, every arrangement
/// goes the same way to the end of the resolution: they are one outcome, its cards in the order they arrived, as the
/// shuffles the resolution goes on without reading are (`shuffle`).
pub(crate) fn graveyard_order_unread(cx: &Cx) -> bool {
    if !cx.g.hypothetical_chance.as_ref().is_some_and(|c| c.probing.is_some()) {
        return false;
    }
    let cards = cx.cards();
    let reads = |o: &Obj| cards.get(o.card).reads_graveyard_order || cards.get(cards.current(o)).reads_graveyard_order;
    let resolving = cx.g.state.agenda.iter().filter_map(|f| match f.kind { FrameKind::Resolve { serial } => Some(serial), _ => None }).last();
    let object = resolving.and_then(|serial| cx.s().stack.iter().chain(&cx.s().left_stack).find(|i| i.serial == serial)).map(|i| i.object);
    !object.is_some_and(|id| reads(cx.s().obj(id)))
}

/// The first shuffle of the branch whose order was read at a place it did not choose (`shuffle`): how many answers and
/// chance outcomes the branch had then, the shuffle, and every place it is to choose.
fn unchosen(copy: &Game, probing: &Probing) -> Option<(usize, usize, Key, Vec<u32>)> {
    let mut asked: Vec<ObjectId> = Vec::new();
    if let Some(request) = copy.state.agenda.last().and_then(|f| f.pending.as_ref()) {
        request.kind.objects(&mut |id| asked.push(id));
    }
    for s in &probing.shuffled {
        if s.log_at > copy.log.len() {
            continue;
        }
        let mut read: Vec<u32> = Vec::new();
        let records = &copy.log[s.log_at..];
        let mut i = 0;
        while i < records.len() {
            // What a search shows is the whole library at once: no place of it.
            if let Event::Shown { player, .. } = records[i].event {
                let shown: Vec<ObjectId> = records[i..].iter()
                    .map_while(|r| match r.event { Event::Shown { player: p, card } if p == player => Some(card), _ => None })
                    .collect();
                if s.order.iter().all(|c| shown.contains(c)) {
                    i += shown.len();
                    continue;
                }
            }
            for (place, &card) in s.order.iter().enumerate() {
                if records[i].event.is_about(card) {
                    read.push(count_u32(place));
                }
            }
            i += 1;
        }
        if !s.order.iter().all(|c| asked.contains(c)) {
            for (place, card) in s.order.iter().enumerate() {
                if asked.contains(card) {
                    read.push(count_u32(place));
                }
            }
        }
        let mut places = s.chosen.clone();
        let before = places.len();
        for place in read {
            if !places.contains(&place) {
                places.push(place);
            }
        }
        if places.len() > before {
            places.sort_unstable();
            return Some((s.fed, s.route_at, s.key, places));
        }
    }
    None
}

/// One way of playing the resolution: the answers given in order, the chance outcomes in the order their operations are
/// met, and the places of each shuffle chosen.
#[derive(Clone, Debug, Default)]
struct Branch {
    answers: Vec<(PlayerId, Answer)>,
    route: Vec<u32>,
    places: Vec<(Key, Vec<u32>)>,
}

/// How many of a question's answers are offered the first time the search meets it; each later lot is as many again as all
/// those before it, so the answers are produced in a number of lots that grows only as the logarithm of those tried.
const FIRST_ANSWERS: usize = 16;

/// The answers to a question the search has still to try, produced lot by lot as it reaches them (`offer`): `branch` the
/// way that reaches the question, `route` the chance outcomes chosen along it, the first `offered` of the answers
/// `answers_to_try` lists already given their own ways, whether that list has been given whole (`all`), and whether
/// cancelling, tried last, is still to come.
#[derive(Clone, Debug)]
struct Rest {
    branch: Branch,
    route: Vec<u32>,
    offered: usize,
    all: bool,
    cancel: bool,
}

/// What the search has still to follow: a way to play, or the rest of a question's answers.
enum Waiting {
    Way(Branch),
    Rest(Rest),
}

/// The next lot of `rest`'s answers to `request`, which `copy` is waiting on: each one `validate::check` accepts becomes a way
/// to follow, the first offered followed first, and what is left of the list waits under them for its turn.
fn offer(copy: &Game, request: &Request, mut rest: Rest, waiting: &mut Vec<Waiting>) -> Result<(), String> {
    let mut answers = Vec::new();
    if !rest.all {
        let (listed, all) = answers_to_try(copy.cards, &request.kind, true, rest.offered + rest.offered.max(FIRST_ANSWERS))?;
        answers.extend(listed.into_iter().skip(rest.offered));
        rest.offered += answers.len();
        rest.all = all;
    }
    if rest.all && rest.cancel {
        answers.push(Answer::Cancel);
        rest.cancel = false;
    }
    let ways: Vec<Branch> = answers.into_iter().filter(|answer| crate::validate::check(copy, request, answer).is_ok()).map(|answer| {
        let mut answers = rest.branch.answers.clone();
        answers.push((request.player, answer));
        Branch { answers, route: rest.route.clone(), places: rest.branch.places.clone() }
    }).collect();
    if !rest.all || rest.cancel {
        waiting.push(Waiting::Rest(rest));
    }
    // Tried first is the first offered: pushed last.
    waiting.extend(ways.into_iter().rev().map(Waiting::Way));
    Ok(())
}

/// `Query::speculate_resolution` of a game: see the module.
pub(crate) fn speculate(game: &Game, item: Target, settled: &dyn Fn(&Speculated<'_>) -> bool, visit: &mut dyn FnMut(&Speculated<'_>) -> ControlFlow<()>) -> Speculation<()> {
    let serial = match item {
        Target::Object(id) => game.state.stack.iter().find(|i| i.kind == StackKind::Spell && i.object == id).map(|i| i.serial),
        Target::Ability(serial) => game.state.stack.iter().find(|i| i.serial == serial && i.kind != StackKind::Spell).map(|i| i.serial),
        _ => None,
    };
    let Some(serial) = serial else { return Speculation::NotOnStack };
    // The copy's runs count their reads of the past afresh (`Game::run`); the game's run under way keeps its own, and the
    // speculation is one more: what it answers may have asked the past.
    let reads = cantrip_api::history::take_reads();
    let came = explore(game, serial, settled, visit);
    cantrip_api::history::take_reads();
    for _ in 0..=reads {
        cantrip_api::history::note_read();
    }
    came
}

fn explore(game: &Game, serial: u32, settled: &dyn Fn(&Speculated<'_>) -> bool, visit: &mut dyn FnMut(&Speculated<'_>) -> ControlFlow<()>) -> Speculation<()> {
    let mut copy = game.hypothetical();
    // The copy is played back to here before each branch: nothing it does is forgotten from its journal.
    copy.state.journal.holds += 1;
    let base = copy.state.mark();
    let base_log = copy.log.len();
    let sentinel = copy.state.agenda.len();
    let gap = |why: String| {
        if crate::layers::verifying() {
            panic!("what the stack object {serial} would do if it resolved (CR 608.2) can't be judged: {why}");
        }
    };
    // Payments already met: the answers given before the payment began, and the position, with the question it waits on.
    let mut met: std::collections::HashSet<(u64, u64)> = std::collections::HashSet::new();
    let mut waiting = vec![Waiting::Way(Branch::default())];
    let mut work = 0usize;
    while let Some(next) = waiting.pop() {
        // The rest of a question's answers plays the way to that question again, to offer the next lot of them there.
        let (branch, rest) = match next {
            Waiting::Way(branch) => (branch, None),
            Waiting::Rest(rest) => (rest.branch.clone(), Some(rest)),
        };
        work += 1 + branch.answers.len();
        if work > MOST_WORK {
            gap(format!("more than {MOST_WORK} runs and answers"));
            return Speculation::Unjudged;
        }
        copy.state.rollback(base);
        copy.log.truncate(base_log);
        copy.tree = crate::tree::Tree::new();
        copy.at = crate::tree::NodeId::ROOT;
        // The sentinel waits on a question no one answers: the copy's run stops there once the resolution is done.
        let mut stop = Frame::new(FrameKind::Settle);
        let id = copy.state.request_id();
        stop.pending = Some(Request { id, player: PlayerId(0), kind: RequestKind::May { source: ObjectId::NONE, purpose: Purpose::Band }, may_cancel: false, words: None });
        copy.state.frame_push(stop);
        copy.state.frame_push(Frame::new(FrameKind::Resolve { serial }));
        copy.hypothetical_chance = Some(HypotheticalChance::probing(branch.route.clone(), Probing { places: branch.places.clone(), ..Probing::default() }));
        copy.run();
        let mut given: Vec<(PlayerId, Answer, Option<RequestKind>)> = Vec::new();
        let mut lost = false;
        for (player, answer) in &branch.answers {
            let Some(request) = copy.state.agenda.last().and_then(|f| f.pending.clone()) else { lost = true; break };
            if copy.state.agenda.len() <= sentinel + 1 || request.player != *player {
                lost = true;
                break;
            }
            if let Some(probing) = copy.hypothetical_chance.as_mut().and_then(|c| c.probing.as_mut()) {
                probing.fed = given.len() + 1;
            }
            if copy.answer(request.id, *player, answer.clone()).is_err() {
                lost = true;
                break;
            }
            given.push((*player, answer.clone(), Some(request.kind)));
        }
        if lost {
            // A replay that does not meet the questions it met before can't be: the engine's runs are deterministic.
            gap("a branch replayed differently".to_string());
            return Speculation::Unjudged;
        }
        let Some(chance) = copy.hypothetical_chance.take() else { continue };
        if let Some(rest) = rest {
            // Met again: what its first meeting found - other chance outcomes, a shuffle read, a payment met before - stands.
            let Some(request) = copy.state.agenda.last().and_then(|f| f.pending.clone()) else {
                gap("a branch replayed differently".to_string());
                return Speculation::Unjudged;
            };
            if let Err(why) = offer(&copy, &request, rest, &mut waiting) {
                gap(why);
                return Speculation::Unjudged;
            }
            continue;
        }
        let Some(probing) = chance.probing.as_deref() else { continue };
        // A shuffle read where the branch chose nothing: the branch is played again choosing it, and what it found since
        // the shuffle is dropped.
        if let Some((fed, route_at, key, places)) = unchosen(&copy, probing) {
            for (used, route) in chance.alternatives.iter().filter(|(_, r)| r.len() <= route_at) {
                waiting.push(Waiting::Way(Branch { answers: branch.answers[..(*used).min(branch.answers.len())].to_vec(), route: route.clone(), places: branch.places.clone() }));
            }
            let mut again = branch.places.clone();
            again.retain(|(k, _)| *k != key);
            again.push((key, places));
            waiting.push(Waiting::Way(Branch {
                answers: branch.answers[..fed.min(branch.answers.len())].to_vec(),
                route: chance.chosen()[..route_at.min(chance.chosen_len())].to_vec(),
                places: again,
            }));
            continue;
        }
        for (used, route) in &chance.alternatives {
            waiting.push(Waiting::Way(Branch { answers: branch.answers[..(*used).min(branch.answers.len())].to_vec(), route: route.clone(), places: branch.places.clone() }));
        }
        let done = copy.state.is_over() || copy.state.agenda.len() == sentinel + 1;
        let outcome = Speculated { game: &copy, records: &copy.log[base_log..], ended: done };
        if done || settled(&outcome) {
            if visit(&outcome).is_break() {
                return Speculation::Decided(());
            }
            continue;
        }
        let Some(request) = copy.state.agenda.last().and_then(|f| f.pending.clone()) else {
            gap("the resolution stopped without a question".to_string());
            return Speculation::Unjudged;
        };
        // A payment met again in the same position, after the same answers before it began, goes the same way from here:
        // the order of mana abilities activated, an X raised and lowered again, an activation taken back (CR 605.3a, 734.1).
        // Its asks are told from another payment's of the same source and subject (Thrull Wizard's {B}, then its {3}) by the
        // payment's own question, which stays the same at every ask even where its words change with what a mana ability
        // did (`payment`, `Wording`): an answer to an earlier payment is an answer before this one began, never part of it.
        if let RequestKind::UnlessPays { source, subject, payment, .. } = &request.kind {
            let same = |kind: &Option<RequestKind>| matches!(kind, Some(RequestKind::UnlessPays { source: s, subject: t, payment: p, .. })
                if s == source && t == subject && std::ptr::eq(*p, *payment));
            let began = given.iter().rposition(|(_, _, kind)| !same(kind)).map_or(0, |at| at + 1);
            // The chance outcomes met so far are replayed by every run from here, as the answers before the payment are.
            let before = hash_of(&(&branch.answers[..began], chance.chosen()));
            let position = payment_position(&mut copy);
            if !met.insert((before, position)) {
                continue;
            }
        }
        let rest = Rest { branch: branch.clone(), route: chance.chosen().to_vec(), offered: 0, all: false, cancel: request.may_cancel };
        if let Err(why) = offer(&copy, &request, rest, &mut waiting) {
            gap(why);
            return Speculation::Unjudged;
        }
    }
    Speculation::Undecided
}

/// The position `copy` waits at a payment's question in, without the answers its top frame took to reach it, its pool as the set
/// it is (CR 106.4: a pool has no order; which of its mana pays is the payer's to say wherever the rules tell it apart,
/// `mana_told_apart`): what a payment goes on from, the answers given before it began aside.
fn payment_position(copy: &mut Game) -> u64 {
    let top = copy.state.agenda.len() - 1;
    let answers = std::mem::take(&mut copy.state.agenda[top].answers);
    let pool = std::mem::take(&mut copy.state.mana_from);
    let mut units: Vec<u64> = pool.iter().map(hash_of).collect();
    units.sort_unstable();
    let position = hash_of(&(&copy.state, units));
    copy.state.mana_from = pool;
    copy.state.agenda[top].answers = answers;
    position
}

fn hash_of<T: std::hash::Hash + ?Sized>(value: &T) -> u64 {
    use std::hash::Hasher;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// A cast an effect makes as it resolves, tried on a hidden copy of the game (`Game::cast_trial`, `cantrip_api::CastTrial`):
/// the copy, made once and played back to where it was made before each try, nothing it does forgotten from its journal; the
/// stack item resolving, in whose resolution the cast is made (a frame resolving it, above the copy's own, makes it); and what
/// the call the trial was made in was reading, which each try begins with again. Nothing of it reaches the game: its questions
/// are answered by the answers each try is given, and are asked of no one.
pub(crate) struct Trial {
    copy: Game,
    base: Mark,
    base_log: usize,
    serial: Option<u32>,
    card: ObjectId,
    terms: cantrip_api::CastTerms,
    own_text: bool,
    effect_words: Option<(ObjectId, Words, u32)>,
    check: crate::StateCheck,
}

/// `Game::cast_trial` of the game `cx` runs in.
pub(crate) fn cast_trial(cx: &Cx, card: ObjectId, terms: cantrip_api::CastTerms) -> Trial {
    let mut copy = cx.g.hypothetical();
    copy.state.journal.holds += 1;
    let base = copy.state.mark();
    let base_log = copy.log.len();
    Trial {
        copy,
        base,
        base_log,
        serial: cx.resolving().map(|i| i.serial),
        card,
        terms,
        own_text: cx.g.own_text.get(),
        effect_words: cx.g.effect_words.get(),
        check: cx.g.check,
    }
}

impl cantrip_api::CastTrial for Trial {
    fn try_answers(&mut self, answers: &[Answer], budget: usize) -> cantrip_api::Tried {
        use cantrip_api::Tried;
        // Outside a resolution there is no cast an effect makes.
        let Some(serial) = self.serial else { return Tried::Failed };
        let copy = &mut self.copy;
        copy.state.rollback(self.base);
        copy.log.truncate(self.base_log);
        copy.hypothetical_again(self.own_text, self.effect_words, self.check);
        let mut frame = Frame::new(FrameKind::Resolve { serial });
        frame.answers = answers.iter().cloned().map(|a| (None, a)).collect();
        copy.state.frame_push(frame);
        let at = copy.state.agenda.len() - 1;
        copy.hypothetical_chance = Some(HypotheticalChance::new(Vec::new()));
        // Given up or not, it is tried as the caster makes it: one they may give up, made once.
        let terms = cantrip_api::CastTerms { if_able: false, ..self.terms };
        let made = {
            let mut run = Cx { g: copy, frame: at, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
            crate::cast::cast_during_resolution(&mut run, self.card, terms)
        };
        // Chance is no answer to try: what the cast comes to then is not the caster's to choose.
        if copy.hypothetical_chance.take().is_none_or(|c| c.chosen_len() > 0 || !c.alternatives.is_empty()) {
            return Tried::Unjudged;
        }
        match made {
            Ok(true) => Tried::Cast,
            Err(crate::Stop::Suspend) => {
                let Some(request) = copy.state.agenda.get(at).and_then(|f| f.pending.clone()) else { return Tried::Unjudged };
                // Whether a cast can be made never turns on the order of a set chosen for it.
                match answers_to_try(copy.cards, &request.kind, false, budget) {
                    Ok((listed, all)) => {
                        let answers = listed.into_iter().filter(|a| crate::validate::check(copy, &request, a).is_ok()).collect();
                        let position = payment_position(copy);
                        Tried::Asks { request, answers, all, position }
                    }
                    Err(_) => Tried::Unjudged,
                }
            }
            _ => Tried::Failed,
        }
    }
}
