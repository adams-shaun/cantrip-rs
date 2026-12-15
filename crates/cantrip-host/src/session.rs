//! One hosted game: the engine, a handle space and an event stream per seat, and the one question outstanding.
//!
//! The engine asks one question at a time and its request ids are never reused, so a request id is the engine's own: an
//! answer to an old id is `StaleReply`, an answer from the wrong seat `NotYourTurnToAnswer`.
//!
//! # What is published, and when
//!
//! A frame that asks a question is re-run from its start once it is answered, and its log is cut back to where the run
//! began (`Game::answer`); the run makes again, the same, what it had made before the question. So the log is published
//! up to where it can no longer be cut back (`visibility::publishable`): for a spell being announced and paid for, which
//! may be given up whole, the start of the run that is waiting - its entries appear when it completes, which is also what
//! the C# engine tells: nothing about an announcement is told until the spell is paid for; for a resolution waiting on a
//! question, everything before it but an action still under way within it (a spell cast or a cost paid as it resolves).
//! The views say no more than the events: while a run is in progress, every seat but the one answering keeps the view it
//! was last sent, so an opponent sees no spell being announced, no land tapped to pay for it, and nothing when a cast that
//! cannot be paid for is taken back - but the mana abilities activated for it that are not reversed (CR 734.1,
//! `cantrip_rules`' take-back: a card drawn, a Spirit Guide exiled from the hand), which are the game's from then on and
//! told with the next step like anything else.
//!
//! # A question nobody else may know of
//!
//! That a player is asked about miracle says that the card they drew has it (`asked_in_secret`), so no other seat, nor the
//! public, is to tell the question from an ordinary one, wherever the game goes on the same whether or not it is asked:
//!
//! - asked of the seat that gave the last answer (`Session::held`), it is told to nobody else: they are sent nothing, and
//!   that seat looks as though it were still on what it was asked before;
//! - asked of a draw step's own draw (`poses_as_stop`), the draw is told at once and the player is shown to have priority,
//!   which is what one who has stopped in their draw step looks like.
//!
//! And a seat for which nothing has changed as such a question is asked or answered is named in the step's `Silent`, and is
//! sent nothing, not even the same view again: a message more would say that there was one question more.

use std::collections::{HashMap, HashSet};
use std::panic::AssertUnwindSafe;

use cantrip_engine::undo::Undo;
use cantrip_script::{Advance, Expectation, Expected, GameScript, Intent, Scripted};
use cantrip_engine::*;
use serde_json::{Value, json};

use crate::answer::{Untranslatable, payload_of, translate};
use crate::events::{Proto, Teller, Tracker};
use crate::handles::HandleSpace;
use crate::prompt::prompt;
use crate::protocol::*;
use crate::view::*;

/// A refusal, with the code `PhaseRulesHost` maps to its `ErrorCode`.
pub struct Rejection {
    pub code: &'static str,
    pub detail: String,
}

impl Rejection {
    pub fn new(code: &'static str, detail: impl Into<String>) -> Rejection {
        Rejection { code, detail: detail.into() }
    }
}

pub struct Session {
    game: Game,
    names: Vec<String>,
    decklists: Vec<Vec<ObjectView>>,
    /// One handle space per seat, index 0 for seat 1.
    handles: Vec<HandleSpace>,
    tracker: Tracker,
    /// How far through the engine's log everything has been published.
    published: usize,
    /// Game-wide event numbering, shared by every seat's copy of an event.
    sequence: u64,
    conceded: Vec<bool>,
    /// What happened that no engine event says: the answers to the opening's questions.
    told: Vec<Proto>,
    /// What each seat is being shown beyond its zones, as of the last step.
    extra: Vec<HashSet<ObjectId>>,
    /// Of what each seat is being shown, as of the last step, the cards whose face it is shown: those revealed (CR 701.20a)
    /// and those it looked at (CR 701.20e), not what its question names. A face-down permanent among them is shown as what it
    /// really is for as long as that lasts, though it stays face down (CR 701.40g, 701.58g).
    faces: Vec<HashSet<ObjectId>>,
    /// The view each seat was last sent: what a seat other than the one answering keeps while a run is in progress.
    sent: Vec<Option<PlayerView>>,
    /// The seat that gave the last answer, while the question outstanding follows from it: what the others may take it to be
    /// still answering (`Session::held`). None at a table playing a scenario, whose script answers between two steps.
    answered: Option<PlayerId>,
    /// Whether the question the last step asked was a secret one (`asked_in_secret`).
    secret: bool,
    /// The mana abilities that can still be taken back (`cantrip_engine::undo`).
    undoable: Undo<Told>,
    /// A scenario being played at this table (`Session::scenario`), or none for a game dealt from decks.
    scenario: Option<Scenario>,
    /// The game as a viewer who is no player sees it (`PUBLIC`), for an in-person table's shared boards
    /// (docs/in-person.md), or none: nothing of it is worked out unless the game was dealt with it (`Session::show_public`).
    public: Option<PublicSide>,
}

/// The public's side of a game: its own handle space, and the view it was last sent, which it keeps while any seat's run is
/// in progress (`deferred`), since no run is ever its to see.
struct PublicSide {
    handles: HandleSpace,
    sent: Option<PlayerView>,
}

/// A `.cantrip` scenario played at a table (docs/scenarios-in-the-browser.md): the script answers for every seat but the
/// driven ones, and says what a driven seat is meant to answer, which it must. Its runner keeps a game of its own, which
/// the session swaps with the live one for each move (`std::mem::swap`), so each is the one game in turn.
struct Scenario {
    scripted: Scripted,
    driven: Vec<PlayerId>,
    /// The question a driven seat is asked now, and what the script means.
    expected: Option<Expected>,
    /// Checks of what a client shows that came up since the last step, for the driving pages.
    checks: Vec<Expectation>,
    /// How it ended: `Ok` with what the pages are still to judge, or the failure's report.
    verdict: Option<Result<Vec<Expectation>, String>>,
}

/// Whether only its player may know that `request` is asked at all: that it is says what a card only they see is - a card just
/// drawn that has miracle (CR 702.94a), whether to reveal it, and which of its miracle abilities with.
fn asked_in_secret(request: &Request) -> bool {
    match &request.kind {
        RequestKind::May { purpose, .. } => matches!(purpose, Purpose::RevealForMiracle(_)),
        RequestKind::ChooseModes { modes, .. } => modes.iter().any(|label| matches!(label, Label::Miracle(_))),
        _ => false,
    }
}

/// Whether the question outstanding is a secret one that comes of the draw a draw step begins with (CR 504.1), asked of the
/// active player: they have priority in that step once it is answered (CR 504.2), so to everyone else they are shown to have it
/// already. Another player drawing then instead (Notion Thief) is not the one who has priority first.
fn poses_as_stop(game: &Game) -> bool {
    !game.is_over()
        && game.state.turn.step() == Step::Draw
        && game.state.agenda.last().is_some_and(|frame| {
            matches!(frame.kind, FrameKind::BeginStep) && frame.pending.as_ref().is_some_and(|r| r.player == game.state.turn.active && asked_in_secret(r))
        })
}

/// Whether two views say the same.
fn alike(a: &PlayerView, b: &PlayerView) -> bool {
    serde_json::to_value(a).expect("a view serialises") == serde_json::to_value(b).expect("a view serialises")
}

/// What the host keeps beside a mana ability that can be taken back (`cantrip_engine::undo`): what was told of it, and
/// the tracking and handles as they were before it.
struct Told {
    tracker: Tracker,
    /// Each seat's handles: a sacrificed permanent's handle moved to the card in the graveyard, which taking it back
    /// unmakes.
    handles: Vec<HandleSpace>,
    /// The public's handles, when the game has a public view.
    public: Option<HandleSpace>,
    published: usize,
    /// The sequences of the entries told of it.
    told: std::ops::Range<u64>,
}

/// The cards with companion in `sideboard`, in its order, each with whether `deck` - a starting deck, its cards by name -
/// fulfils its condition (CR 702.139a-b, 103.2b), `minimum` being the format's minimum deck size: the rules' own judgement of
/// what a deck could reveal, for the deck editor. A card the engine does not have is refused, as a deal refuses it.
pub fn companions(deck: &[String], sideboard: &[String], minimum: u32) -> Result<Vec<CompanionCheckView>, Rejection> {
    let cards = cards();
    let id = |name: &String| decklist_card(cards, name).map_err(|why| Rejection::new("InvalidSetup", format!("the deck names {name}: {why}")));
    let deck = deck.iter().map(id).collect::<Result<Vec<_>, _>>()?;
    let outside = sideboard.iter().map(id).collect::<Result<Vec<_>, _>>()?;
    let setup = Setup { decks: vec![deck, Vec::new()], sideboards: vec![outside], minimum_deck_size: minimum, shuffle: false, ..Setup::default() };
    let game = Game::new(cards, &setup);
    let player = PlayerId(0);
    let fulfilled = eligible_companions(&game, player);
    Ok(game
        .state
        .zone(Zone::sideboard(player))
        .iter()
        .filter(|&&id| cards.get(game.state.obj(id).card).companion.is_some())
        .map(|&id| CompanionCheckView { card: game.name(id).to_string(), fulfilled: fulfilled.contains(&id) })
        .collect())
}

/// Dealing a game: the seats' names and decks, and the conditions beyond the seed.
pub struct Deal {
    /// Each seat's name, deck (top first) and sideboard: the cards it owns outside the game (CR 100.4, 400.11a).
    pub seats: Vec<(String, Vec<String>, Vec<String>)>,
    /// A Limited game's basic lands, which each sideboard holds any number of (`Setup::basic_lands_outside`).
    pub basic_lands_outside: Vec<String>,
    /// Each seat's companion, chosen as its deck was built (`Setup::companions`), by seat; a seat past the end has none.
    pub companions: Vec<Option<String>>,
    /// Each seat's Commander cards, outside its library and dealt to its command zone.
    pub commanders: Vec<Vec<String>>,
    /// Explicit Commander format switch, never inferred from deck size.
    pub commander: bool,
    /// The format's minimum deck size, as the server says (`Setup::minimum_deck_size`, CR 100.2a-b).
    pub minimum_deck_size: u32,
    pub seed: u64,
    pub shuffle: bool,
    pub first_player: Option<i32>,
    pub chooser: Option<i32>,
    /// What a variant sets of each seat's start (`Setup::variant`), by seat; a seat past the end starts as the format says.
    pub variant: Vec<SeatVariantSpec>,
}

/// What a variant sets of one seat's start, as the server names it (`SeatVariant`): checked as the game is dealt.
#[derive(Clone, Debug, Default)]
pub struct SeatVariantSpec {
    pub starting_life: Option<i32>,
    pub starting_hand_size: Option<i32>,
    pub maximum_hand_size: Option<i32>,
    /// The emblems the seat begins the game with in the command zone, by name: each a definition the engine has with no
    /// card type (CR 902.3, 114.4).
    pub emblems: Vec<String>,
}

/// A seat's variant as the rules take it, or why the deal is refused.
fn seat_variant(owner: &str, spec: &SeatVariantSpec) -> Result<SeatVariant, Rejection> {
    let cards = cards();
    let size = |what: &str, n: Option<i32>, most: u32| -> Result<Option<u32>, Rejection> {
        match n {
            None => Ok(None),
            Some(n) => u32::try_from(n)
                .ok()
                .filter(|&n| n <= most)
                .map(Some)
                .ok_or_else(|| Rejection::new("InvalidSetup", format!("{owner}'s {what} of {n} is not one a game can start with (0 to {most})"))),
        }
    };
    let starting_hand_size = size("starting hand size", spec.starting_hand_size, u32::from(SeatVariant::MOST_STARTING_HAND_SIZE))?
        .map(|n| u8::try_from(n).expect("checked against the most a starting hand may be"));
    let maximum_hand_size = size("maximum hand size", spec.maximum_hand_size, u32::MAX)?;
    let emblems = spec
        .emblems
        .iter()
        .map(|name| emblem_named(cards, name).map_err(|why| Rejection::new("InvalidSetup", format!("{owner}'s emblem: {why}"))))
        .collect::<Result<_, _>>()?;
    Ok(SeatVariant { starting_life: spec.starting_life, starting_hand_size, maximum_hand_size, emblems })
}

impl Session {
    pub fn new(deal: Deal) -> Result<Session, Rejection> {
        Session::prepared(deal, |_| {})
    }

    /// A dealt game, `prepare`d before it begins: a test's way into a position no deal reaches.
    fn prepared(deal: Deal, prepare: impl FnOnce(&mut Game)) -> Result<Session, Rejection> {
        if deal.seats.len() < 2 {
            return Err(Rejection::new("InvalidSetup", "a game needs at least two seats"));
        }
        if deal.seats.len() > MAX_SEATS {
            return Err(Rejection::new("InvalidSetup", format!("a game seats at most {MAX_SEATS}")));
        }
        let cards = cards();
        // Every name is read as the deal reads a decklist (`decklist_card`): a card's, never a part of one or a token's.
        let known = |name: &str, card_name: &str| {
            decklist_card(cards, card_name)
                .map_err(|why| Rejection::new("InvalidSetup", format!("{name}'s deck names {card_name}: {why}")))
        };
        let mut decks = Vec::new();
        let mut sideboards = Vec::new();
        let mut decklists = Vec::new();
        for (name, deck, sideboard) in &deal.seats {
            // A sideboard is the cards the seat owns outside the game (CR 400.11a), which a card may bring in: a card the
            // engine does not have refuses the deal as one in the deck does.
            let mut outside = Vec::new();
            for card_name in sideboard {
                outside.push(decklist_card(cards, card_name).map_err(|why| {
                    Rejection::new("InvalidSetup", format!("{name}'s sideboard names {card_name}: {why}"))
                })?);
            }
            sideboards.push(outside);
            let mut list = Vec::new();
            let mut shown = Vec::new();
            for card_name in deck {
                let front = known(name, card_name)?;
                shown.push(printed(cards.get(front)));
                list.push(front);
            }
            decks.push(list);
            decklists.push(shown);
        }
        // A first player or chooser named is a seat of the deal: one past the last is refused, never dealt (its player has no
        // place at the table) nor taken as no one named.
        let seat_of = |named: Option<i32>, what: &str| {
            named
                .map(|n| {
                    player_at(n)
                        .filter(|p| p.index() < deal.seats.len())
                        .ok_or_else(|| Rejection::new("InvalidSetup", format!("the {what} names seat {n}, which is no seat of the game")))
                })
                .transpose()
        };
        let chooser = seat_of(deal.chooser, "chooser")?;
        let first = seat_of(deal.first_player, "first player")?;
        let opening_chooser = chooser.or(first.filter(|_| !deal.shuffle));
        let basic_lands_outside = deal
            .basic_lands_outside
            .iter()
            .map(|c| decklist_card(cards, c).map_err(|why| Rejection::new("InvalidSetup", format!("the basic lands outside name {c}: {why}"))))
            .collect::<Result<Vec<_>, _>>()?;
        let mut companions = Vec::new();
        for (at, companion) in deal.companions.iter().enumerate() {
            let name = deal.seats.get(at).map_or("", |s| s.0.as_str());
            companions.push(match companion {
                None => None,
                Some(c) => Some(decklist_card(cards, c).map_err(|why| {
                    Rejection::new("InvalidSetup", format!("{name}'s companion is {c}: {why}"))
                })?),
            });
        }
        let mut commanders = Vec::new();
        for (at, names) in deal.commanders.iter().enumerate() {
            let owner = deal.seats.get(at).map_or("seat", |s| s.0.as_str());
            commanders.push(names.iter().map(|name| {
                decklist_card(cards, name).map_err(|why|
                    Rejection::new("InvalidSetup", format!("{owner}'s commanders name {name}: {why}")))
            }).collect::<Result<Vec<_>, _>>()?);
        }
        let mut variant = Vec::new();
        for (at, spec) in deal.variant.iter().enumerate() {
            let owner = deal.seats.get(at).map_or("seat", |s| s.0.as_str());
            variant.push(seat_variant(owner, spec)?);
        }
        let setup = Setup {
            decks,
            sideboards,
            basic_lands_outside,
            companions,
            commanders,
            commander: deal.commander,
            minimum_deck_size: deal.minimum_deck_size,
            seed: deal.seed,
            shuffle: deal.shuffle,
            opening_chooser,
            variant,
            // A table's seats say whether they have auto-mana with their actions (`TakeActionAnswer::manual_mana`).
            manual_mana: Vec::new(),
        };
        let mut game = Game::new(cards, &setup);
        prepare(&mut game);
        game.run();
        let seats = deal.seats.len();
        let mut session = Session {
            tracker: Tracker::new(&game),
            names: deal.seats.iter().map(|(n, _, _)| n.clone()).collect(),
            decklists,
            handles: (0..seats).map(|_| HandleSpace::new()).collect(),
            published: 0,
            sequence: 0,
            conceded: vec![false; seats],
            told: Vec::new(),
            extra: vec![HashSet::new(); seats],
            faces: vec![HashSet::new(); seats],
            sent: vec![None; seats],
            answered: None,
            secret: false,
            undoable: Undo::default(),
            scenario: None,
            public: None,
            game,
        };
        // A first player named outright is not asked: the question is answered as it is posed.
        if let Some(first) = first.filter(|_| chooser.is_none())
            && let Some(request) = session.game.pending().cloned()
            && matches!(request.kind, RequestKind::ChooseStartingPlayer { .. })
        {
            session.game.answer(request.id, request.player, Answer::Player(first)).map_err(|e| Rejection::new("InvalidSetup", e.0))?;
            session.told.push(Proto::StartingPlayer { chooser: request.player, player: first });
        }
        Ok(session)
    }

    /// A table playing the scenario `text`: dealt as the scenario runner deals it, its seats named `names`, the `driven`
    /// seats answered by the table's clients and every other by the script.
    pub fn scenario(text: &str, name: &str, names: Vec<String>, driven: &[i32]) -> Result<Session, Rejection> {
        let script = GameScript::parse(text, name).map_err(|e| Rejection::new("InvalidSetup", format!("{name}: {e}")))?;
        let cards = cards();
        let mut decklists = Vec::new();
        for i in 0..script.decks.len() {
            let mut shown = Vec::new();
            for card_name in script.decklist(i) {
                let id = decklist_card(cards, &card_name)
                    .map_err(|why| Rejection::new("InvalidSetup", format!("{name} names {card_name}: {why}")))?;
                shown.push(printed(cards.get(id)));
            }
            decklists.push(shown);
        }
        let seats = decklists.len();
        // A driven seat is a seat of the scenario: one past the last is refused, never left to the script unsaid.
        let driven = driven
            .iter()
            .map(|&s| {
                player_at(s)
                    .filter(|p| p.index() < seats)
                    .ok_or_else(|| Rejection::new("InvalidSetup", format!("{name} drives seat {s}, which is no seat of the scenario")))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let names: Vec<String> = (0..seats).map(|i| names.get(i).cloned().unwrap_or_else(|| format!("Bot{}", i + 1))).collect();
        let mut scripted = Scripted::deal(script).map_err(|f| Rejection::new("InvalidSetup", f.report))?;
        let game = scripted.game().clone();
        let mut session = Session {
            tracker: Tracker::new(&game),
            names,
            decklists,
            handles: (0..seats).map(|_| HandleSpace::new()).collect(),
            published: 0,
            sequence: 0,
            conceded: vec![false; seats],
            told: Vec::new(),
            extra: vec![HashSet::new(); seats],
            faces: vec![HashSet::new(); seats],
            sent: vec![None; seats],
            answered: None,
            secret: false,
            undoable: Undo::default(),
            scenario: Some(Scenario {
                scripted,
                driven,
                expected: None,
                checks: Vec::new(),
                verdict: None,
            }),
            public: None,
            game,
        };
        session.play_scenario();
        Ok(session)
    }

    /// The game is projected for the public too (`PUBLIC`) from its first step on: each step carries `Public`, its view,
    /// events and the map from its handles to each seat's (docs/host-protocol.md). Said as the game is dealt, before it starts.
    pub fn show_public(&mut self) {
        self.public = Some(PublicSide { handles: HandleSpace::new(), sent: None });
    }

    /// A table for a game already under way: a test's way into a position over cards no deal holds (test cards beside the
    /// engine's). Nothing of it is published yet; its seats are named North, South and on.
    #[cfg(test)]
    fn of_game(game: Game) -> Session {
        let seats = game.state.seats().count();
        Session {
            tracker: Tracker::new(&game),
            names: (0..seats).map(|i| ["North", "South", "East", "West"].get(i).map_or_else(|| format!("Seat {}", i + 1), |n| n.to_string())).collect(),
            decklists: vec![Vec::new(); seats],
            handles: (0..seats).map(|_| HandleSpace::new()).collect(),
            published: 0,
            sequence: 0,
            conceded: vec![false; seats],
            told: Vec::new(),
            extra: vec![HashSet::new(); seats],
            faces: vec![HashSet::new(); seats],
            sent: vec![None; seats],
            answered: None,
            secret: false,
            undoable: Undo::default(),
            scenario: None,
            public: None,
            game,
        }
    }

    /// Plays the scenario on to the next question to a driven seat, gathering the checks of what clients show on the
    /// way, or to its end and its verdict.
    fn play_scenario(&mut self) {
        let Some(scenario) = self.scenario.as_mut() else { return };
        scenario.expected = None;
        let checkpoint_before_script = self.game.checkpoint();
        std::mem::swap(&mut self.game, scenario.scripted.game());
        loop {
            match scenario.scripted.advance(&scenario.driven) {
                Ok(Advance::Ask(expected)) => {
                    scenario.expected = Some(expected);
                    break;
                }
                Ok(Advance::Check(check)) => scenario.checks.push(check),
                Ok(Advance::Done) => {
                    let verdict = scenario.scripted.verdict().map(|_| scenario.scripted.client_expectations()).map_err(|f| f.report);
                    scenario.verdict = Some(verdict);
                    break;
                }
                Err(f) => {
                    scenario.verdict = Some(Err(f.report));
                    break;
                }
            }
        }
        std::mem::swap(&mut self.game, scenario.scripted.game());
        // What the script's own seats answered is not this table's to take back.
        if let Some(expected) = &scenario.expected
            && scenario.scripted.undo_offered(expected.request.player).is_none()
            && !(self.game.checkpoint() == checkpoint_before_script && self.undoable.pending_for(expected.request.player))
        {
            self.undoable.clear();
        }
    }

    /// The scenario's part of a step: what each driven seat is meant to answer, the checks for the pages, and the verdict.
    fn scenario_step(&mut self) -> Option<Value> {
        let scenario = self.scenario.as_mut()?;
        let expected = scenario.expected.as_ref().map(|e| {
            let p = answering(&self.game, &e.request);
            let answer = match &e.intent {
                Intent::Undo => Value::Null,
                Intent::Answer(a) => {
                    serde_json::to_value(payload_of(a, &e.request, &mut self.handles[p.index()], &self.game)).expect("an answer serialises")
                }
            };
            json!({ "Seat": seat(p), "RequestId": e.request.id, "Answer": answer, "Undo": matches!(e.intent, Intent::Undo), "Line": e.line })
        });
        let checks: Vec<Value> = scenario.checks.drain(..).map(|c| json!({ "Line": c.line, "Key": c.key, "Value": c.value })).collect();
        let verdict = scenario.verdict.as_ref().map(|v| match v {
            Ok(client) => json!({
                "Passed": true,
                "Client": client.iter().map(|c| json!({ "Line": c.line, "Key": c.key, "Value": c.value })).collect::<Vec<_>>(),
            }),
            Err(report) => json!({ "Passed": false, "Report": report }),
        });
        Some(json!({ "Expected": expected, "Checks": checks, "Verdict": verdict }))
    }

    /// A driven seat's answer to a scenario's question: given through the script, which fails the scenario if it is not
    /// the answer the script means.
    fn answer_scenario(&mut self, request: &Request, payload: &AnswerPayload) -> Result<Value, Rejection> {
        let undo = matches!(payload, AnswerPayload::TakeActionAnswer(TakeActionAnswer { kind: ActionKindView::UndoManaAbility, .. }));
        let intent = if undo {
            Intent::Undo
        } else {
            Intent::Answer(translate(payload, request, &self.handles[answering(&self.game, request).index()], &self.game).map_err(|e| match e {
                Untranslatable::UnknownHandle(d) => Rejection::new("UnknownHandle", d),
                Untranslatable::Illegal(d) => Rejection::new("IllegalAnswer", d),
            })?)
        };
        let noted = match &intent {
            Intent::Answer(a) => Some(Undo::<Told>::before(&self.game, request.player, a)),
            Intent::Undo => None,
        };
        let kept = noted.as_ref().filter(|n| n.is_mana()).map(|_| self.kept());
        let scenario = self.scenario.as_mut().expect("a scenario");
        std::mem::swap(&mut self.game, scenario.scripted.game());
        let given = scenario.scripted.answered(intent);
        std::mem::swap(&mut self.game, scenario.scripted.game());
        if let Err(f) = given {
            scenario.verdict = Some(Err(f.report));
            scenario.expected = None;
            return Ok(self.step());
        }
        let mut pushed = false;
        if undo {
            // The script's game went back already; the table's handles, tracking and told events follow it.
            if let Some(told) = self.undoable.take_back(&mut self.game, request.player) {
                self.taken_back(told);
            }
        } else if let Some(noted) = noted {
            let kept = kept.map(|mut kept| {
                let first = self.sequence + 1 + self.told.len() as u64;
                kept.told = first..first;
                kept
            });
            pushed = self.undoable.track(&self.game, noted, kept);
        }
        self.play_scenario();
        let step = self.step();
        if pushed && let Some(told) = self.undoable.last_kept() {
            told.told.end = self.sequence + 1;
        }
        Ok(step)
    }

    pub fn decklists(&self) -> HashMap<String, Vec<ObjectView>> {
        self.decklists.iter().enumerate().map(|(i, d)| ((i + 1).to_string(), d.clone())).collect()
    }

    pub fn is_over(&self) -> bool {
        self.game.is_over()
    }

    /// The game being played, as it stands: what the AI recorder copies once it ends.
    pub fn game(&self) -> &Game {
        &self.game
    }

    /// The question outstanding, unless the game is over: what an AI seat beside the table is asked (`cantrip-ai-host`).
    pub fn pending_request(&self) -> Option<Request> {
        self.pending()
    }

    /// `answer` to `request` as its seat's client would send it, in that seat's handles as they stand, which it leaves
    /// as they are; and whether it named an object the seat holds no handle for (which a table would refuse), since the
    /// handles are minted in step with the table's only by what the table does.
    pub fn payload(&self, answer: &Answer, request: &Request) -> (AnswerPayload, bool) {
        let space = &self.handles[request.player.index()];
        let mut scratch = space.clone();
        let payload = payload_of(answer, request, &mut scratch, &self.game);
        (payload, scratch.minted() != space.minted())
    }

    /// The prompt's simplest legal answer to the question outstanding (`PromptPayload::default_answer`), in the seat's
    /// handles, which it leaves as they are: what an AI seat falls back to.
    pub fn default_payload(&self) -> Option<AnswerPayload> {
        let request = self.pending()?;
        let mut scratch = self.handles[request.player.index()].clone();
        prompt(&self.game, &request, &mut scratch).ok().map(|(p, _)| p.default_answer())
    }

    /// The log up to where it can no longer be cut back; a draw step's draw at once, where its player is to look stopped there
    /// (`poses_as_stop`).
    fn publishable(&self) -> usize {
        match self.game.state.agenda.last() {
            Some(frame) if poses_as_stop(&self.game) => (frame.log_kept as usize).min(self.game.log.len()),
            _ => publishable(&self.game),
        }
    }

    /// Whether the question outstanding is told to nobody but its player: a secret one (`asked_in_secret`), about a card no
    /// other seat sees, of the seat that gave the last answer. Nothing that has happened since is told either, until it is
    /// answered: the others still see that seat on the question before.
    fn held(&self) -> bool {
        let Some(request) = self.pending().filter(asked_in_secret) else { return false };
        let (RequestKind::May { source: card, .. } | RequestKind::ChooseModes { source: card, .. }) = request.kind else { return false };
        let s = &self.game.state;
        self.answered == Some(answering(&self.game, &request))
            && !s.seats().any(|p| !s.sees_as(p, request.player) && observable(&self.game, p, &HashSet::new()).contains(&card))
    }

    /// Whether `viewer` keeps the view it was last sent: what it would see now waits on the question outstanding.
    fn waits(&self, viewer: PlayerId) -> bool {
        if self.held() {
            return self.game.pending().is_some_and(|r| !self.game.state.sees_as(viewer, r.player));
        }
        !poses_as_stop(&self.game) && deferred(&self.game, viewer)
    }

    /// `view` as `viewer` is sent it: in it, the player a secret question poses as a stop of (`poses_as_stop`) has priority.
    fn posed(&self, viewer: PlayerId, mut view: PlayerView) -> PlayerView {
        if poses_as_stop(&self.game)
            && let Some(request) = self.game.pending().filter(|r| !self.game.state.sees_as(viewer, r.player))
        {
            view.priority_player = seat(request.player);
        }
        view
    }

    fn pending(&self) -> Option<Request> {
        if self.game.is_over() { None } else { self.game.pending().cloned() }
    }

    fn view_for(&mut self, p: PlayerId, mentioned: &HashSet<ObjectId>) -> PlayerView {
        // A run in progress is the answering player's alone (see the module doc).
        if self.waits(p)
            && let Some(sent) = &self.sent[p.index()]
        {
            return sent.clone();
        }
        let extra = self.extra[p.index()].clone();
        let faces = self.faces[p.index()].clone();
        let view = player_view(&self.game, p, &mut self.handles[p.index()], &self.names, &self.conceded, &extra, &faces, mentioned);
        let view = self.posed(p, view);
        self.sent[p.index()] = Some(view.clone());
        view
    }

    pub fn view(&mut self, seat_number: i32) -> Result<PlayerView, Rejection> {
        let p = player_at(seat_number).filter(|p| p.index() < self.names.len()).ok_or_else(|| Rejection::new("InvalidSetup", "no such seat"))?;
        Ok(self.view_for(p, &HashSet::new()))
    }

    /// Everything one advance of the game produced: the events since the last step as each seat hears them, each seat's
    /// view, and the question outstanding.
    pub fn step(&mut self) -> Value {
        let from = self.published.min(self.game.log.len());
        let held = self.held();
        let bound = if held { from } else { self.publishable().max(from) };
        let records: Vec<Record> = self.game.log[from..bound].to_vec();
        self.published = bound;
        let mut protos = std::mem::take(&mut self.told);
        let next = self.sequence + 1 + protos.len() as u64;
        if !held {
            protos.extend(self.tracker.collect(&self.game, &records, next));
        }

        let pending = self.pending();
        // A step that asks or follows a secret question: a seat it changes nothing for is not to learn that there was one.
        let secret = pending.as_ref().is_some_and(asked_in_secret);
        let hushed = std::mem::replace(&mut self.secret, secret) || secret;
        let unaware = |game: &Game, p: PlayerId| hushed && pending.as_ref().is_some_and(|r| !game.state.sees_as(p, r.player));
        let mut silent: Vec<i32> = Vec::new();
        let revealed: HashSet<ObjectId> = protos
            .iter()
            .flat_map(|p| match p {
                Proto::Revealed { cards, .. } => cards.clone(),
                _ => Vec::new(),
            })
            .collect();
        let seats: Vec<PlayerId> = self.game.state.seats().collect();
        for &p in &seats {
            let mut faces = revealed.clone();
            // Cards a player looked at are shown to that player alone, and to the player controlling them (CR 724.4).
            for proto in &protos {
                if let Proto::Looked { player, cards } = proto
                    && self.game.state.sees_as(p, *player)
                {
                    faces.extend(cards.iter().copied());
                }
            }
            let mut extra = faces.clone();
            self.faces[p.index()] = faces;
            // What a request names is shown to the player it is asked of, and to the player answering it for them.
            if let Some(request) = pending.as_ref().filter(|r| self.game.state.sees_as(p, r.player)) {
                extra.extend(request_objects(request));
            }
            self.extra[p.index()] = extra;
        }

        let base = self.sequence;
        let mut views: HashMap<String, PlayerView> = HashMap::new();
        let mut seat_events: HashMap<String, Vec<Value>> = HashMap::new();
        for &p in &seats {
            let extra = self.extra[p.index()].clone();
            let mut teller = Teller { game: &self.game, viewer: p, handles: &mut self.handles[p.index()], extra: &extra, mentioned: HashSet::new() };
            let mut numbered = Vec::new();
            for (i, event) in teller.tell_all(&protos) {
                let mut value = serde_json::to_value(&event).expect("an event serialises");
                if let Value::Object(map) = &mut value {
                    map.insert("Sequence".into(), json!(base + 1 + i as u64));
                }
                numbered.push(value);
            }
            let mentioned = teller.mentioned;
            let before = if numbered.is_empty() && unaware(&self.game, p) { self.sent[p.index()].clone() } else { None };
            let view = self.view_for(p, &mentioned);
            if before.is_some_and(|before| alike(&before, &view)) {
                silent.push(seat(p));
            }
            seat_events.insert(seat(p).to_string(), numbered);
            views.insert(seat(p).to_string(), view);
        }
        let public_unaware = unaware(&self.game, PUBLIC);
        let public = self.public_step(&protos, &revealed, base, public_unaware);
        self.sequence = base + protos.len() as u64;

        let mut requests = Vec::new();
        if let Some(request) = pending {
            // Asked of its player, answered by the seat controlling them (CR 724.5), in that seat's handles.
            let answering = answering(&self.game, &request);
            let index = answering.index();
            let undo = self.undoable.offered(request.player);
            match prompt(&self.game, &request, &mut self.handles[index]) {
                Ok((mut payload, may_cancel)) => {
                    if let Some(source) = undo
                        && let PromptPayload::PriorityPromptMessage(PriorityPrompt { options, .. })
                        | PromptPayload::PayCostsPromptMessage(PayCostsPrompt { options, .. }) = &mut payload
                    {
                        options.push(ActionOptionMessage::new(ActionKindView::UndoManaAbility, self.handles[index].handle(source)));
                    }
                    requests.push(json!({
                    "RequestId": request.id,
                    "Seat": seat(answering),
                    "ForSeat": seat(request.player),
                    "Prompt": payload,
                    "MayCancel": may_cancel,
                    }));
                }
                Err(why) => eprintln!("cantrip-native-host: cannot relay {:?}: {why}", request.kind),
            }
        }

        let (outcome, winning_team) = match self.game.state.outcome {
            Outcome::InProgress => (GameOutcomeView::InProgress, 0),
            Outcome::Draw => (GameOutcomeView::Draw, 0),
            Outcome::Won(p) => (GameOutcomeView::TeamWon, seat(p)),
        };
        let mut step = json!({
            "Requests": requests,
            "Views": views,
            "Events": seat_events,
            "Finished": self.game.is_over(),
            "Outcome": outcome,
            "WinningTeam": winning_team,
        });
        if !silent.is_empty() {
            step["Silent"] = json!(silent);
        }
        if let Some(scenario) = self.scenario_step() {
            step["Scenario"] = scenario;
        }
        if let Some(public) = public {
            step["Public"] = public;
        }
        step
    }

    /// The public's part of a step, when the game has a public view: what it is told of `protos` (numbered from `base` as
    /// every seat's copy is), its view - the one it was last sent while any seat's run is in progress, as no run is its to
    /// see - and, by seat, each of its handles for an object that seat names by a handle of its own now, with that handle.
    /// It is shown what was revealed (`revealed`) and nothing else: no look, no request names anything to it. `Silent` when
    /// nothing is new for it at a step that says so of a seat (`unaware`: one that asks or follows a secret question).
    fn public_step(&mut self, protos: &[Proto], revealed: &HashSet<ObjectId>, base: u64, unaware: bool) -> Option<Value> {
        let waits = self.waits(PUBLIC);
        let side = self.public.as_mut()?;
        let mut teller = Teller { game: &self.game, viewer: PUBLIC, handles: &mut side.handles, extra: revealed, mentioned: HashSet::new() };
        let mut events = Vec::new();
        for (i, event) in teller.tell_all(protos) {
            let mut value = serde_json::to_value(&event).expect("an event serialises");
            if let Value::Object(map) = &mut value {
                map.insert("Sequence".into(), json!(base + 1 + i as u64));
            }
            events.push(value);
        }
        let mentioned = teller.mentioned;
        let before = if unaware && events.is_empty() { side.sent.clone() } else { None };
        let view = match &side.sent {
            Some(sent) if waits => sent.clone(),
            _ => {
                let view = player_view(&self.game, PUBLIC, &mut side.handles, &self.names, &self.conceded, revealed, revealed, &mentioned);
                let view = self.posed(PUBLIC, view);
                self.public.as_mut()?.sent = Some(view.clone());
                view
            }
        };
        let silent = before.is_some_and(|before| alike(&before, &view));
        let side = self.public.as_ref()?;
        let s = &self.game.state;
        let entries = stack_entries(s);
        let named = side.handles.named();
        let mut map = serde_json::Map::new();
        for p in s.seats() {
            let space = &self.handles[p.index()];
            let pairs: Vec<Value> = named
                .iter()
                .filter(|&&(_, id)| {
                    if is_ability_key(id) { entries.iter().any(|e| e.key() == id) } else { id.index() < s.objects.len() && live(s, id) }
                })
                .filter_map(|&(public, id)| {
                    let theirs = space.existing(id);
                    (!theirs.is_none() && space.object(theirs) == Some(id)).then(|| json!([public.0, theirs.0]))
                })
                .collect();
            map.insert(seat(p).to_string(), Value::Array(pairs));
        }
        let mut public = json!({ "View": view, "Events": events, "Handles": map });
        if silent {
            public["Silent"] = json!(true);
        }
        Some(public)
    }

    pub fn answer(&mut self, request_id: u32, seat_number: i32, payload: &AnswerPayload) -> Result<Value, Rejection> {
        let Some(request) = self.pending() else {
            return Err(Rejection::new("StaleReply", format!("request {request_id} is not outstanding")));
        };
        if request.id != request_id {
            return Err(Rejection::new("StaleReply", format!("request {request_id} is not outstanding")));
        }
        if seat(answering(&self.game, &request)) != seat_number {
            return Err(Rejection::new("NotYourTurnToAnswer", format!("request {request_id} belongs to seat {}", seat(answering(&self.game, &request)))));
        }
        if self.scenario.is_some() {
            return self.answer_scenario(&request, payload);
        }
        if let AnswerPayload::TakeActionAnswer(TakeActionAnswer { kind: ActionKindView::UndoManaAbility, .. }) = payload {
            self.answered = None;
            return self.undo(request.player);
        }
        let by = answering(&self.game, &request);
        let answer = translate(payload, &request, &self.handles[answering(&self.game, &request).index()], &self.game).map_err(|e| match e {
            Untranslatable::UnknownHandle(d) => Rejection::new("UnknownHandle", d),
            Untranslatable::Illegal(d) => Rejection::new("IllegalAnswer", d),
        })?;

        let noted = Undo::<Told>::before(&self.game, request.player, &answer);
        let kept = noted.is_mana().then(|| self.kept());
        let before = self.game.clone();
        let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| self.game.answer(request.id, request.player, answer.clone())));
        match outcome {
            Ok(Ok(())) => {}
            Ok(Err(Rejected(why))) => return Err(Rejection::new("IllegalAnswer", why)),
            Err(_) => {
                self.game = before;
                self.undoable.clear();
                return Err(Rejection::new("IllegalAnswer", "the engine failed on that answer; the game is as it was"));
            }
        }
        self.answered = Some(by);
        let kept = kept.map(|mut kept| {
            let first = self.sequence + 1 + self.told.len() as u64;
            kept.told = first..first;
            kept
        });
        if self.undoable.track(&self.game, noted, kept) {
            let step = self.step();
            if let Some(told) = self.undoable.last_kept() {
                told.told.end = self.sequence + 1;
            }
            return Ok(step);
        }
        match (&request.kind, &answer) {
            (RequestKind::ChooseStartingPlayer { .. }, Answer::Player(first)) => {
                self.told.push(Proto::StartingPlayer { chooser: request.player, player: *first });
            }
            (RequestKind::Mulligan { mulligans }, Answer::Yes) => {
                self.told.push(Proto::Mulligan { player: request.player, count: i32::from(*mulligans) + 1 });
            }
            (RequestKind::Mulligan { mulligans }, _) => {
                let size = i32::from(self.game.state.player(request.player).starting_hand_size);
                self.told.push(Proto::Kept { player: request.player, cards: size - i32::from(counted_mulligans(&self.game.state, *mulligans)) });
            }
            _ => {}
        }
        Ok(self.step())
    }

    /// What the rule of the outstanding question, a choice of cards or a library search (or a cost's tapping for power,
    /// collecting evidence or crafting), says of the cards `selected` so far, as the seat's handles name them: whether they are
    /// an answer (`Complete`) and which further cards may be added (`Addable`). The client asks it as its player picks; the
    /// game does not move, and the answer itself is still checked when it is given.
    pub fn check(&mut self, request_id: u32, seat_number: i32, selected: &[ViewHandle]) -> Result<Value, Rejection> {
        let Some(request) = self.pending().filter(|r| r.id == request_id) else {
            return Err(Rejection::new("StaleReply", format!("request {request_id} is not outstanding")));
        };
        if seat(answering(&self.game, &request)) != seat_number {
            return Err(Rejection::new("NotYourTurnToAnswer", format!("request {request_id} belongs to seat {}", seat(answering(&self.game, &request)))));
        }
        let space = &mut self.handles[answering(&self.game, &request).index()];
        let mut ids = Vec::with_capacity(selected.len());
        for &h in selected {
            match space.object(h) {
                Some(id) if id.index() < self.game.state.objects.len() => ids.push(id),
                _ => return Err(Rejection::new("UnknownHandle", format!("handle {} names nothing this seat can see", h.0))),
            }
        }
        match crate::prompt::verdict_of(&self.game, &request, &ids, space) {
            Some(verdict) => Ok(json!({ "Complete": verdict.complete, "Addable": verdict.addable })),
            None => Err(Rejection::new("IllegalAnswer", format!("request {request_id} is not a choice of cards"))),
        }
    }

    /// Which options of the outstanding priority `request_id` look payable to its seat (`looks_payable`, the naive guess: each
    /// part of the cost judged once against what there is now, CR 118.3), by the option ids the prompt numbered them with
    /// (`OptionId`): what a client lights up. Every play the rules let be begun is offered whatever it costs; this gates
    /// nothing, and the game does not move.
    pub fn check_payable(&mut self, request_id: u32, seat_number: i32) -> Result<Value, Rejection> {
        let request = self.outstanding_for(request_id, seat_number)?;
        let RequestKind::Priority { options } = &request.kind else {
            return Err(Rejection::new("IllegalAnswer", format!("request {request_id} is not a priority")));
        };
        let advice = Advice::new(&self.game);
        let payable: Vec<i32> =
            options.iter().enumerate().filter(|(_, o)| looks_payable(&advice, request.player, o)).map(|(i, _)| i as i32 + 1).collect();
        Ok(json!({ "Payable": payable }))
    }

    /// What the rules make of the declaration of blockers `blocks`, as the seat's handles name them, for the outstanding
    /// declaration (CR 509.1a-d, `BlockRequirements::judge`): whether it may be declared as it is (`Complete`), why not
    /// (`Issue`), what it costs (`Cost`) and the blocks some legal declaration extending it has (`Addable`). The client asks
    /// it as its player declares; the game does not move, and the answer itself is still checked when it is given.
    pub fn check_blocks(&mut self, request_id: u32, seat_number: i32, blocks: &[crate::protocol::BlockMessage]) -> Result<Value, Rejection> {
        let request = self.outstanding_for(request_id, seat_number)?;
        let RequestKind::DeclareBlockers { allowed, .. } = &request.kind else {
            return Err(Rejection::new("IllegalAnswer", format!("request {request_id} is not a declaration of blockers")));
        };
        // More blocks than there are blocks to make is no declaration: refused before anything is judged.
        if blocks.len() > allowed.len() {
            return Err(Rejection::new("IllegalAnswer", format!("{} blocks, of {} that may be made", blocks.len(), allowed.len())));
        }
        let payload = AnswerPayload::BlockersDeclaredAnswer(crate::protocol::BlockersDeclaredAnswer { blocks: blocks.to_vec() });
        let Answer::Block(pairs) = self.translated(&request, &payload)? else {
            return Err(Rejection::new("IllegalAnswer", format!("request {request_id} is not a declaration of blockers")));
        };
        let space = &mut self.handles[answering(&self.game, &request).index()];
        let verdict = crate::prompt::blocks_verdict_of(&request, &pairs, space)
            .ok_or_else(|| Rejection::new("IllegalAnswer", format!("request {request_id} is not a declaration of blockers")))?;
        serde_json::to_value(verdict).map_err(|e| Rejection::new("IllegalAnswer", format!("the verdict does not serialize: {e}")))
    }

    /// What the rules make of the declaration of attackers `attacks`, as the seat's handles name them, for the outstanding
    /// declaration (CR 508.1a-d, `AttackRules::judge`): whether it may be declared as it is, why not, what it costs and the
    /// attacks some legal declaration extending it has; and where it costs mana, whether the mana there is could pay it, with
    /// its attackers that attacking taps tapped (`prompt::with_attack_payment`). Nothing advances.
    pub fn check_attacks(&mut self, request_id: u32, seat_number: i32, attacks: &[crate::protocol::AttackMessage]) -> Result<Value, Rejection> {
        let request = self.outstanding_for(request_id, seat_number)?;
        let RequestKind::DeclareAttackers { eligible, players, planeswalkers, battles, .. } = &request.kind else {
            return Err(Rejection::new("IllegalAnswer", format!("request {request_id} is not a declaration of attackers")));
        };
        // More attacks than creatures that may attack is no declaration: refused before anything is judged.
        if attacks.len() > eligible.len() || (players.is_empty() && planeswalkers.is_empty() && battles.is_empty() && !attacks.is_empty()) {
            return Err(Rejection::new("IllegalAnswer", format!("{} attacks, of {} creatures that may attack", attacks.len(), eligible.len())));
        }
        let payload = AnswerPayload::AttackersDeclaredAnswer(crate::protocol::AttackersDeclaredAnswer { attacks: attacks.to_vec() });
        let Answer::Attack(pairs) = self.translated(&request, &payload)? else {
            return Err(Rejection::new("IllegalAnswer", format!("request {request_id} is not a declaration of attackers")));
        };
        let space = &mut self.handles[answering(&self.game, &request).index()];
        let mut verdict = crate::prompt::attacks_verdict_of(&self.game, &request, &pairs, space)
            .ok_or_else(|| Rejection::new("IllegalAnswer", format!("request {request_id} is not a declaration of attackers")))?;
        // Whether its mana could be paid, read with its attackers tapped (CR 508.1f-j): the answer a seat that keeps its attacks
        // within its mana declares only on.
        crate::prompt::with_attack_payment(&mut self.game, &pairs, &mut verdict);
        serde_json::to_value(verdict).map_err(|e| Rejection::new("IllegalAnswer", format!("the verdict does not serialize: {e}")))
    }

    /// The outstanding request `request_id`, which must be the seat's.
    fn outstanding_for(&self, request_id: u32, seat_number: i32) -> Result<Request, Rejection> {
        let Some(request) = self.pending().filter(|r| r.id == request_id) else {
            return Err(Rejection::new("StaleReply", format!("request {request_id} is not outstanding")));
        };
        if seat(answering(&self.game, &request)) != seat_number {
            return Err(Rejection::new("NotYourTurnToAnswer", format!("request {request_id} belongs to seat {}", seat(answering(&self.game, &request)))));
        }
        Ok(request)
    }

    /// `payload` as the engine's answer to `request`, in the asked seat's handles.
    fn translated(&self, request: &Request, payload: &AnswerPayload) -> Result<Answer, Rejection> {
        translate(payload, request, &self.handles[answering(&self.game, request).index()], &self.game).map_err(|e| match e {
            Untranslatable::UnknownHandle(d) => Rejection::new("UnknownHandle", d),
            Untranslatable::Illegal(d) => Rejection::new("IllegalAnswer", d),
        })
    }

    /// The seat gives up: it loses, and the game ends if one side is left.
    /// Takes back the latest mana ability `player` activated: the game goes back to the node it was activated at, by
    /// the tree (`Game::goto`), and what was told of it is retracted.
    fn undo(&mut self, player: PlayerId) -> Result<Value, Rejection> {
        let Some(told) = self.undoable.take_back(&mut self.game, player) else {
            return Err(Rejection::new("IllegalAnswer", "there is no mana ability to take back"));
        };
        self.taken_back(told);
        Ok(self.step())
    }

    /// What a mana ability that can be taken back keeps of the table as it was before it (`Told`), its told entries still
    /// to be counted.
    fn kept(&self) -> Told {
        Told {
            tracker: self.tracker.clone(),
            handles: self.handles.clone(),
            public: self.public.as_ref().map(|p| p.handles.clone()),
            published: self.published,
            told: 0..0,
        }
    }

    /// The table goes back to what a mana ability taken back kept of it: the tracking, every seat's handles and the public's,
    /// and how far the log was published; what was told of it is retracted.
    fn taken_back(&mut self, told: Told) {
        self.tracker = told.tracker;
        for (space, earlier) in self.handles.iter_mut().zip(told.handles) {
            space.restore(earlier);
        }
        if let (Some(public), Some(earlier)) = (self.public.as_mut(), told.public) {
            public.handles.restore(earlier);
        }
        self.published = told.published;
        if !told.told.is_empty() {
            self.told.push(Proto::Retracted { sequences: told.told.collect() });
        }
    }

    /// The game ends from outside its rules (`Game::end`): won by the seat `winner`, or a draw for none - a draw the players
    /// agreed to, a match clock run out. What its end reveals (CR 708.9) is told with it.
    pub fn end(&mut self, winner: Option<i32>) -> Result<Value, Rejection> {
        if self.game.is_over() {
            return Err(Rejection::new("IllegalAnswer", "the game is over"));
        }
        let outcome = match winner {
            None => Outcome::Draw,
            Some(seat_number) => Outcome::Won(
                player_at(seat_number)
                    .filter(|p| p.index() < self.names.len() && !self.game.state.player(*p).lost)
                    .ok_or_else(|| Rejection::new("IllegalAnswer", "no such seat in the game"))?,
            ),
        };
        self.undoable.clear();
        self.game.end(outcome);
        Ok(self.step())
    }

    pub fn concede(&mut self, seat_number: i32) -> Result<Value, Rejection> {
        let p = player_at(seat_number).filter(|p| p.index() < self.names.len()).ok_or_else(|| Rejection::new("NotYourTurnToAnswer", "no such seat"))?;
        if self.game.is_over() {
            return Err(Rejection::new("IllegalAnswer", "the game is over"));
        }
        self.conceded[p.index()] = true;
        self.undoable.clear();
        // The engine's own leaving (CR 104.3a, 800.4a): the monarch and the initiative pass on, the seat's objects leave, and the
        // game ends with one player left.
        self.told.extend(self.tracker.conceded(p));
        self.game.concede(p);
        // Whatever is asked now, the same question asked again included, follows the concession and no answer.
        self.answered = None;
        Ok(self.step())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The actual host boundary shares continuous reveal with every seat and the
    /// public, while keeping the rest of every library closed (CR 401.2, 701.20a).
    #[test]
    fn continuous_library_top_is_public_and_source_loss_restores_hidden_information() {
        for (name, text, expected) in [
            ("revealed", include_str!("../../../scenarios/benjamin-sisko-besieged-reveals-only-your-current-top-to-every-opponent.cantrip"), Some("Grizzly Bears")),
            ("source-lost", include_str!("../../../scenarios/benjamin-sisko-besieged-sacrificing-source-hides-the-top-immediately.cantrip"), None),
        ] {
            let scripted = Session::scenario(text, name, Vec::new(), &[]).ok().unwrap();
            assert!(scripted.scenario.as_ref().unwrap().verdict.as_ref().unwrap().is_ok());
            let mut session = Session::of_game(scripted.game);
            session.show_public();
            let step = session.step();
            let mut views: Vec<&Value> = step["Views"].as_object().unwrap().values().collect();
            views.push(&step["Public"]["View"]);
            for view in views {
                let library: Vec<&Value> = view["Objects"].as_array().unwrap().iter().filter(|o| o["Zone"] == "Library").collect();
                assert_eq!(library.len(), usize::from(expected.is_some()), "{name}: {view}");
                if let Some(expected) = expected {
                    assert_eq!(library[0]["Name"], expected);
                    assert_eq!(library[0]["ZoneOwner"], 1);
                }
                assert!(view["Zones"].as_array().unwrap().iter().filter(|z| z["Kind"] == "Library").all(|z| {
                    z["ContentsVisible"] == false && z["Contents"].as_array().unwrap().is_empty()
                }), "continuous reveal must not open the whole library");
            }
        }
    }

    /// New tops are hidden from the paying player, opponents and public until
    /// announcement completes (CR 401.5), including a view built mid-payment.
    #[test]
    fn a_library_casts_new_top_is_hidden_in_every_host_projection_while_paying() {
        let original = include_str!("../../../scenarios/benjamin-sisko-besieged-new-top-is-hidden-while-paying-and-cancel-restores-it.cantrip");
        let prefix = original.split("Bot1.Cancel").next().unwrap();
        let text = format!("{prefix}[Handover Bot1.PayCost]\n");
        let scripted = Session::scenario(&text, "payment", Vec::new(), &[]).ok().unwrap();
        assert!(matches!(scripted.game.pending().unwrap().kind, RequestKind::PayCosts { .. }));
        let mut session = Session::of_game(scripted.game);
        session.show_public();
        let step = session.step();
        for view in step["Views"].as_object().unwrap().values().chain(std::iter::once(&step["Public"]["View"])) {
            assert!(!view["Objects"].as_array().unwrap().iter().any(|o| o["Zone"] == "Library"), "new top leaked during payment: {view}");
        }
    }

    /// Plays the scenario `text` at a table with a public view, Bot1 driven by the answers the steps say the script means:
    /// every step the table made, the last with the verdict.
    fn steps_at_a_table(text: &str) -> Vec<Value> {
        let mut session = Session::scenario(text, "told", Vec::new(), &[1]).ok().unwrap();
        session.show_public();
        let mut steps = vec![session.step()];
        for _ in 0..1_000 {
            let step = steps.last().unwrap();
            let scenario = &step["Scenario"];
            if !scenario["Verdict"].is_null() {
                return steps;
            }
            let expected = &scenario["Expected"];
            let answer: AnswerPayload = serde_json::from_value(expected["Answer"].clone()).unwrap();
            let id = expected["RequestId"].as_u64().unwrap() as u32;
            let seat = expected["Seat"].as_i64().unwrap() as i32;
            steps.push(session.answer(id, seat, &answer).ok().unwrap());
        }
        panic!("the scenario went on too long at the table");
    }

    /// Every event each seat and the public were told in `steps`, by seat ("0" the public's).
    fn heard_in(steps: &[Value]) -> HashMap<String, Vec<Value>> {
        let mut heard: HashMap<String, Vec<Value>> = HashMap::new();
        for step in steps {
            for (seat, list) in step["Events"].as_object().unwrap() {
                heard.entry(seat.clone()).or_default().extend(list.as_array().unwrap().iter().cloned());
            }
            heard.entry("0".into()).or_default().extend(step["Public"]["Events"].as_array().unwrap().iter().cloned());
        }
        heard
    }

    /// Plays the scenario `text` at a table (`steps_at_a_table`): every event each seat and the public were told, by seat
    /// ("0" the public's), with the verdict.
    fn told_at_a_table(text: &str) -> (HashMap<String, Vec<Value>>, Value) {
        let steps = steps_at_a_table(text);
        let verdict = steps.last().unwrap()["Scenario"]["Verdict"].clone();
        (heard_in(&steps), verdict)
    }

    /// The names of the objects a view shows in a zone, `owner`'s for a zone of a player's, sorted.
    fn names_in(view: &Value, zone: &str, owner: i64) -> Vec<String> {
        let mut names: Vec<String> = view["Objects"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["Zone"] == zone && (owner == 0 || o["ZoneOwner"] == owner))
            .map(|o| o["Name"].as_str().unwrap().to_string())
            .collect();
        names.sort();
        names
    }

    /// The name a view gives the object `handle` names, if it shows it.
    fn name_of(view: &Value, handle: &Value) -> Option<String> {
        view["Objects"].as_array().unwrap().iter().find(|o| &o["Handle"] == handle).and_then(|o| o["Name"].as_str()).map(str::to_string)
    }

    /// While a resolution waits on its player's choice, what it did before the question can no longer be taken back (CR
    /// 608.2): a seat Revelation shows the player's hand to (CR 701.20a, 400.2), and the public, see the cards the resolution
    /// drew into it at once - in the view, and told by name as they arrive - not only once the player has chosen.
    /// Brainstorm's three draws, Sylvan Library's two.
    #[test]
    fn a_resolution_waiting_on_its_player_shows_the_cards_it_drew_into_a_revealed_hand() {
        for (name, text, spell, hand, drawn) in [
            (
                "brainstorm",
                include_str!("../../../scenarios/brainstorm-under-revelation-shows-the-two-cards-leave-the-hand-but-not-their-order-on-top.cantrip"),
                "Brainstorm",
                &["Island", "Mountain", "Plains", "Swamp", "Swamp", "Swamp"][..],
                &["Island", "Swamp", "Swamp"][..],
            ),
            (
                "sylvan library",
                include_str!("../../../scenarios/sylvan-library-under-revelation-shows-which-cards-go-back-but-not-their-order.cantrip"),
                "Sylvan Library",
                &["Island", "Mountain", "Plains", "Swamp", "Swamp"][..],
                &["Mountain", "Plains"][..],
            ),
        ] {
            let steps = steps_at_a_table(text);
            assert_eq!(steps.last().unwrap()["Scenario"]["Verdict"]["Passed"], true, "{name}");
            // Bot1 asked which cards of its hand it chooses, the resolution part way through.
            let at = steps
                .iter()
                .position(|step| {
                    step["Requests"].as_array().unwrap().iter().any(|r| {
                        r["Seat"] == 1
                            && matches!(serde_json::from_value::<PromptPayload>(r["Prompt"].clone()), Ok(PromptPayload::ChooseCardsPromptMessage(_)))
                    })
                })
                .unwrap_or_else(|| panic!("{name}: Bot1 is asked to choose cards"));
            let heard = heard_in(&steps[..=at]);
            for (viewer, view) in [("Bot2", &steps[at]["Views"]["2"]), ("the public", &steps[at]["Public"]["View"])] {
                assert_eq!(names_in(view, "Hand", 1), hand, "{name}: {viewer} sees the cards drawn in Bot1's hand while it chooses");
                // The resolution is under way: what it resolves is still where it was.
                let resolving = names_in(view, "Stack", 0).contains(&spell.to_string()) || names_in(view, "Battlefield", 0).contains(&spell.to_string());
                assert!(resolving, "{name}: {viewer} sees {spell} still resolving");
                // The draws of the resolution, the last ones told into Bot1's hand, each naming a card the view shows there.
                let events = &heard[if viewer == "Bot2" { "2" } else { "0" }];
                let draws: Vec<&Value> = events
                    .iter()
                    .filter(|e| e["$type"] == "ObjectMovedEvent" && e["From"] == "Library" && e["To"] == "Hand" && e["ToOwner"] == 1)
                    .collect();
                let mut arrived: Vec<String> = draws[draws.len().saturating_sub(drawn.len())..]
                    .iter()
                    .map(|e| name_of(view, &e["Object"]).unwrap_or_else(|| panic!("{name}: {viewer} is told an unnamed card arrives: {e}")))
                    .collect();
                arrived.sort();
                assert_eq!(arrived, drawn, "{name}: {viewer} is told the cards drawn, by name, as they arrive");
            }
            // The question is the resolution's own, which nothing gives up.
            assert_eq!(steps[at]["Requests"][0]["MayCancel"], false, "{name}");
        }
    }

    /// A spell being cast is the caster's alone until it is cast (CR 601.2, 601.2i): while its player is asked something in
    /// the middle of it - announcing and paying a spell cast at priority, or a spell cast as a resolution goes on (Emergent
    /// Ultimatum's free spell, CR 608.2g) - every other seat and the public keep the view they were last sent, which shows no
    /// spell on the stack, and a cast given up is never told to them at all (CR 734.1).
    #[test]
    fn a_spell_being_cast_is_held_from_other_seats_and_one_given_up_is_never_told() {
        for (name, text, spell) in [
            (
                "force of will",
                include_str!("../../../scenarios/force-of-will-cancelled-after-the-blue-card-is-chosen-leaves-it-in-hand-and-a-committed-cast-exiles-it.cantrip"),
                "Force of Will",
            ),
            ("emergent ultimatum", include_str!("../../../scenarios/emergent-ultimatum-cancel-cast.cantrip"), "Shock"),
        ] {
            let steps = steps_at_a_table(text);
            assert_eq!(steps.last().unwrap()["Scenario"]["Verdict"]["Passed"], true, "{name}");
            let mut announcing = 0;
            for (i, step) in steps.iter().enumerate() {
                if !names_in(&step["Views"]["1"], "Stack", 0).contains(&spell.to_string()) || step["Requests"][0]["MayCancel"] != true {
                    continue;
                }
                announcing += 1;
                for (viewer, view) in [("Bot2", &step["Views"]["2"]), ("the public", &step["Public"]["View"])] {
                    assert!(!names_in(view, "Stack", 0).contains(&spell.to_string()), "{name}: {viewer} sees no {spell} being cast");
                    let before = if viewer == "Bot2" { &steps[i - 1]["Views"]["2"] } else { &steps[i - 1]["Public"]["View"] };
                    assert_eq!(view, before, "{name}: {viewer} keeps the view it was last sent");
                }
                for events in [&step["Events"]["2"], &step["Public"]["Events"]] {
                    assert!(!events.as_array().unwrap().iter().any(|e| e["$type"] == "SpellCastEvent" || e["To"] == "Stack"), "{name}: {events}");
                }
            }
            assert!(announcing > 0, "{name}: Bot1 is asked while casting {spell}");
            // Force of Will is cast once of the two times it is begun, Shock never: so the other seats are told.
            let casts = if spell == "Force of Will" { 1 } else { 0 };
            let heard = heard_in(&steps);
            let last = steps.last().unwrap();
            for (seat, view) in [("2", &last["Views"]["2"]), ("0", &last["Public"]["View"])] {
                let handles: Vec<&Value> = view["Objects"].as_array().unwrap().iter().filter(|o| o["Name"] == spell).map(|o| &o["Handle"]).collect();
                assert!(!handles.is_empty(), "{name}: seat {seat} sees where {spell} ended");
                let told = heard[seat].iter().filter(|e| e["$type"] == "ObjectMovedEvent" && e["To"] == "Stack" && handles.contains(&&e["Object"])).count();
                assert_eq!(told, casts, "{name}: seat {seat} is told {spell} went on the stack only as often as it was cast");
            }
        }
    }

    /// Cubwarden mutates over Ornithopter, and Unexpectedly Absent puts the merged permanent on top of its owner's library: both
    /// cards, in the order Bot1 arranges and doesn't reveal (CR 731.3a).
    const MERGED_INTO_A_LIBRARY: &str = "[Bot1 Deck]
Black Lotus
Mox Pearl
Ornithopter
Cubwarden
Plains
Plains
Unexpectedly Absent
Island x2

[Bot2 Deck]
Island x20

[Actions]
Bot1.Hand.Plains.Play
Bot1.Hand.Black Lotus.Cast
Bot1.Hand.Mox Pearl.Cast
Bot1.Hand.Ornithopter.Cast
Bot1.Battlefield.Black Lotus.Activate(Color: White)
Bot1.Battlefield.Mox Pearl.Activate
Bot1.Hand.Cubwarden.Cast(Ornithopter; Ability: Mutate)
Bot1.Pass
Bot1.Modes(1)
Bot1.Pass
[T3 Bot1.Main1]
Bot1.Battlefield.Plains.Activate
Bot1.Battlefield.Mox Pearl.Activate
Bot1.Hand.Unexpectedly Absent.Cast(Cubwarden; X: 0)
Bot1.Arrange(Ornithopter; Cubwarden)

[Expect]
Bot1.Library = Ornithopter; Cubwarden; Island
";

    /// Each card a merged permanent became (CR 731.3) has a handle of its own for every seat and the public, in every zone it
    /// goes to, so that a question offering both is answered with the card picked: what the view calls the card under the
    /// handle of each answer is the card the script names. Cards ordered from a graveyard, chosen in exile, chosen on the
    /// battlefield for an Aura, cast from exile, arranged on a library, and a melded pair's.
    #[test]
    fn each_card_a_merged_permanent_became_is_offered_and_answered_as_itself() {
        for (name, text, pair, picked) in [
            (
                "fell horseman",
                include_str!("../../../scenarios/fell-horseman-puts-both-cards-of-a-mutated-creature-on-the-bottom-in-its-owners-order.cantrip"),
                ["Fell Horseman", "Cubwarden"],
                &["Fell Horseman", "Cubwarden"][..],
            ),
            (
                "etrata",
                include_str!("../../../scenarios/etrata-deadly-fugitive-may-cast-both-cards-of-a-mutated-face-down-instant.cantrip"),
                ["Lightning Bolt", "Cubwarden"],
                &["Lightning Bolt", "Cubwarden"],
            ),
            (
                "tawnos's coffin",
                include_str!("../../../scenarios/tawnoss-coffin-auras-owners-choose-their-hosts-active-player-first.cantrip"),
                ["Ornithopter", "Cubwarden"],
                &["Cubwarden"],
            ),
            (
                "norin",
                include_str!("../../../scenarios/norin-swift-survivalist-lets-you-play-both-cards-of-a-mutated-creature-it-exiles.cantrip"),
                ["Ornithopter", "Cubwarden"],
                &["Ornithopter", "Cubwarden"],
            ),
            ("unexpectedly absent", MERGED_INTO_A_LIBRARY, ["Ornithopter", "Cubwarden"], &["Ornithopter", "Cubwarden"]),
            (
                "brisela",
                include_str!("../../../scenarios/brisela-voice-of-nightmares-destroyed-puts-both-its-cards-into-the-graveyard.cantrip"),
                ["Gisela, the Broken Blade", "Bruna, the Fading Light"],
                &[],
            ),
        ] {
            let steps = steps_at_a_table(text);
            assert_eq!(steps.last().unwrap()["Scenario"]["Verdict"]["Passed"], true, "{name}: {}", steps.last().unwrap()["Scenario"]["Verdict"]);
            // What Bot1 answers once the merged permanent has left the battlefield: the cards it picks, and those it casts from exile.
            let mut answered = Vec::new();
            for step in &steps {
                for view in step["Views"].as_object().unwrap().values().chain([&step["Public"]["View"]]) {
                    let handles: Vec<i64> = view["Objects"].as_array().unwrap().iter().map(|o| o["Handle"].as_i64().unwrap()).collect();
                    assert_eq!(handles.iter().collect::<HashSet<_>>().len(), handles.len(), "{name}: two objects under one handle: {view}");
                }
                let view = &step["Views"]["1"];
                let shown = |name: &str| view["Objects"].as_array().unwrap().iter().any(|o| o["Name"] == name && o["Zone"] != "Hand");
                let Ok(answer) = serde_json::from_value::<AnswerPayload>(step["Scenario"]["Expected"]["Answer"].clone()) else { continue };
                let cards = match answer {
                    AnswerPayload::CardsChosenAnswer(a) => a.cards,
                    AnswerPayload::CardsDistributedAnswer(a) => a.placements.concat(),
                    AnswerPayload::TakeActionAnswer(a) if a.kind == ActionKindView::CastSpell => vec![a.source],
                    _ => continue,
                };
                if pair.iter().all(|card| shown(card)) || answered.len() == 1 {
                    answered.extend(cards.iter().filter_map(|h| name_of(view, &json!(h.0))).filter(|card| pair.contains(&card.as_str())));
                }
            }
            assert_eq!(answered, picked, "{name}: the cards Bot1's view shows under the handles it answers with");
        }
    }

    /// Cards a move puts on top of a library together go there in the order their owner arranges, which they don't reveal
    /// (CR 401.4). A seat that sees which cards go - from a hand Revelation shows it (CR 701.20a), from a graveyard, from a
    /// graveyard the same resolution milled them into - is told exactly the same whichever order the owner chose: the same
    /// events, under the same numbers, naming the cards by the same handles; so is the public. The owner is told the order
    /// it chose.
    #[test]
    fn cards_put_on_a_library_together_are_told_to_another_seat_in_no_order_of_their_owners() {
        let brainstorm = include_str!("../../../scenarios/brainstorm-under-revelation-shows-the-two-cards-leave-the-hand-but-not-their-order-on-top.cantrip");
        // Brainstorm putting back a card it drew itself, which Bot2 was told of by name while Bot1 chose (the handle minted
        // within the resolution), beside one Bot1 held before: its expectations of where the cards went left out.
        let drawn_back = brainstorm.split("[Expect]").next().unwrap().replace("Bot1.Choose(Mountain; Plains)", "Bot1.Choose(Island; Swamp)");
        for (name, text, chosen, other) in [
            ("brainstorm", brainstorm, "Bot1.Choose(Mountain; Plains)", "Bot1.Choose(Plains; Mountain)"),
            ("brainstorm putting back a card it drew", drawn_back.as_str(), "Bot1.Choose(Island; Swamp)", "Bot1.Choose(Swamp; Island)"),
            (
                "sylvan library",
                include_str!("../../../scenarios/sylvan-library-under-revelation-shows-which-cards-go-back-but-not-their-order.cantrip"),
                "Bot1.Arrange(Island; Mountain)",
                "Bot1.Arrange(Mountain; Island)",
            ),
            (
                "doomsday",
                include_str!("../../../scenarios/doomsday-shows-which-graveyard-cards-go-on-top-but-not-their-order.cantrip"),
                "Bot1.Choose(Counterspell; Dark Ritual; Mana Leak; Black Lotus; Lightning Bolt)",
                "Bot1.Choose(Counterspell; Black Lotus; Mana Leak; Dark Ritual; Lightning Bolt)",
            ),
            // Milled and put back by one resolution, told in one step: the cards are first seen in the step itself.
            (
                "stillness in motion",
                include_str!("../../../scenarios/stillness-in-motion-puts-back-all-it-can-when-the-graveyard-has-fewer-than-five.cantrip"),
                "Bot1.Arrange(Shock; Giant Growth; Lightning Bolt)",
                "Bot1.Arrange(Lightning Bolt; Shock; Giant Growth)",
            ),
            // The two cards of a permanent mutated with, from the graveyard they were seen to go to together.
            (
                "fell horseman",
                include_str!("../../../scenarios/fell-horseman-puts-both-cards-of-a-mutated-creature-on-the-bottom-in-its-owners-order.cantrip"),
                "Bot1.Arrange(Fell Horseman; Cubwarden)",
                "Bot1.Arrange(Cubwarden; Fell Horseman)",
            ),
        ] {
            let (told, verdict) = told_at_a_table(text);
            assert_eq!(verdict["Passed"], true, "{name}: {verdict}");
            // The other order, its expectations of where the cards went left out.
            let swapped = text.split("[Expect]").next().unwrap().replace(chosen, other);
            assert!(swapped.contains(other), "{name}: the scenario says {chosen}");
            let (told_other, verdict) = told_at_a_table(&swapped);
            assert_eq!(verdict["Passed"], true, "{name}: {verdict}");
            // Bot2 is told the cards go, naming those it knew.
            let named_to_library = |events: &[Value]| {
                events.iter().filter(|e| e["$type"] == "ObjectMovedEvent" && e["To"] == "Library" && e["Object"] != 0).count()
            };
            assert!(named_to_library(&told["2"]) >= 1, "{name}: Bot2 is told which cards go: {:?}", told["2"]);
            assert_eq!(told["2"], told_other["2"], "{name}: Bot2 is told the same whichever order Bot1 chose");
            assert_eq!(told["0"], told_other["0"], "{name}: the public is told the same whichever order Bot1 chose");
            assert_ne!(told["1"], told_other["1"], "{name}: Bot1 is told the order it chose");
        }
    }

    /// The cards of a merged permanent put into its owner's library, which the owner orders and doesn't reveal (CR 731.3a): every
    /// other seat and the public are told the same whichever order was chosen - the permanent seen on the battlefield went there,
    /// and another card, which no handle follows into the library.
    #[test]
    fn a_merged_permanents_cards_put_into_a_library_are_told_to_another_seat_in_no_order_of_their_owners() {
        let (told, verdict) = told_at_a_table(MERGED_INTO_A_LIBRARY);
        assert_eq!(verdict["Passed"], true, "{verdict}");
        let swapped = MERGED_INTO_A_LIBRARY.replace("Ornithopter; Cubwarden", "Cubwarden; Ornithopter");
        let (told_other, verdict) = told_at_a_table(&swapped);
        assert_eq!(verdict["Passed"], true, "{verdict}");
        for seat in ["2", "0"] {
            assert_eq!(told[seat], told_other[seat], "seat {seat} is told the same whichever order Bot1 chose");
            let gone: Vec<bool> =
                told[seat].iter().filter(|e| e["$type"] == "ObjectMovedEvent" && e["To"] == "Library").map(|e| e["Object"] != 0).collect();
            assert_eq!(gone, [true, false], "seat {seat} is told the permanent went, and a card with it");
        }
    }

    /// A face-down merged permanent put into its owner's library is revealed as it moves (CR 708.9), and the order its cards are put
    /// there in is not (CR 731.3a): every other seat and the public are told of both cards, each by a handle of its own that names
    /// it while it is shown, and the same whichever order was chosen.
    #[test]
    fn a_face_down_merged_permanent_put_into_a_library_is_told_by_its_cards_but_not_their_order() {
        let text = "[Bot1 Deck]
Mox Pearl
Mox Sapphire
Mox Ruby
Vengeful Creeper
Black Lotus
Cubwarden
Unexpectedly Absent
Plains
Island x2

[Bot2 Deck]
Island x20

[Actions]
Bot1.Hand.Mox Pearl.Cast
Bot1.Hand.Mox Sapphire.Cast
Bot1.Hand.Mox Ruby.Cast
Bot1.Battlefield.Mox Pearl.Activate
Bot1.Battlefield.Mox Sapphire.Activate
Bot1.Battlefield.Mox Ruby.Activate
Bot1.Hand.Vengeful Creeper.Cast(Ability: Disguise)
[T3 Bot1.Main1]
Bot1.Hand.Plains.Play
Bot1.Hand.Black Lotus.Cast
Bot1.Battlefield.Black Lotus.Activate(Color: White)
Bot1.Battlefield.Mox Ruby.Activate
Bot1.Hand.Cubwarden.Cast(Bot1.Battlefield.#1; Ability: Mutate)
Bot1.Pass
Bot1.Modes(2)
Bot1.Pass
Bot1.Battlefield.Plains.Activate
Bot1.Battlefield.Mox Pearl.Activate
Bot1.Hand.Unexpectedly Absent.Cast(Bot1.Battlefield.#1; X: 0)
Bot1.Arrange(Vengeful Creeper; Cubwarden)

[Expect]
Bot1.Library = Vengeful Creeper; Cubwarden; Island; Island
";
        let steps = steps_at_a_table(text);
        assert_eq!(steps.last().unwrap()["Scenario"]["Verdict"]["Passed"], true, "{}", steps.last().unwrap()["Scenario"]["Verdict"]);
        let swapped = text.replace("Vengeful Creeper; Cubwarden", "Cubwarden; Vengeful Creeper");
        let (told_other, verdict) = told_at_a_table(&swapped);
        assert_eq!(verdict["Passed"], true, "{verdict}");
        let told = heard_in(&steps);
        for seat in ["2", "0"] {
            assert_eq!(told[seat], told_other[seat], "seat {seat} is told the same whichever order Bot1 chose");
            let side = |step: &Value, what: &str| if seat == "0" { step["Public"][what].clone() } else { step[if what == "View" { "Views" } else { what }][seat].clone() };
            let (view, gone) = steps
                .iter()
                .find_map(|step| {
                    let events = side(step, "Events");
                    let gone: Vec<Value> = events.as_array().unwrap().iter().filter(|e| e["$type"] == "ObjectMovedEvent" && e["To"] == "Library").map(|e| e["Object"].clone()).collect();
                    (!gone.is_empty()).then(|| (side(step, "View"), gone))
                })
                .unwrap_or_else(|| panic!("seat {seat} is told of the move"));
            let mut names: Vec<Option<String>> = gone.iter().map(|handle| name_of(&view, handle)).collect();
            names.sort();
            assert_eq!(names, [Some("Cubwarden".to_string()), Some("Vengeful Creeper".to_string())], "seat {seat}");
        }
    }

    /// A card of a merged permanent returned to its owner's hand and cast again is one no other seat can tell was the permanent, or
    /// under it (CR 400.2, 400.7): to them and the public it arrives under a handle they were never shown, whether it was the
    /// permanent's topmost card, with which its handle went, or not.
    #[test]
    fn a_merged_permanents_card_cast_again_from_the_hand_is_under_a_handle_never_shown_before() {
        for (name, mode) in [("under Cubwarden", "Bot1.Modes(1)"), ("over Cubwarden", "Bot1.Modes(2)")] {
            let text = "[Bot1 Deck]
Black Lotus
Mox Pearl
Ornithopter
Cubwarden
Mox Sapphire
Unsummon
Plains
Island x5

[Bot2 Deck]
Island x20

[Actions]
Bot1.Hand.Black Lotus.Cast
Bot1.Hand.Mox Pearl.Cast
Bot1.Hand.Mox Sapphire.Cast
Bot1.Hand.Ornithopter.Cast
Bot1.Battlefield.Black Lotus.Activate(Color: White)
Bot1.Battlefield.Mox Pearl.Activate
Bot1.Hand.Cubwarden.Cast(Ornithopter; Ability: Mutate)
Bot1.Pass
MODE
Bot1.Pass
Bot1.Battlefield.Mox Sapphire.Activate
Bot1.Hand.Unsummon.Cast(Bot1.Battlefield.MERGED)
Bot1.Hand.Ornithopter.Cast

[Expect]
Bot1.Battlefield.Ornithopter.Power = 0
"
            .replace("MODE", mode)
            .replace("MERGED", if mode.ends_with("(1)") { "Cubwarden" } else { "Ornithopter" });
            let steps = steps_at_a_table(&text);
            assert_eq!(steps.last().unwrap()["Scenario"]["Verdict"]["Passed"], true, "{name}: {}", steps.last().unwrap()["Scenario"]["Verdict"]);
            for seat in ["2", "0"] {
                let side = |step: &Value, what: &str| if seat == "0" { step["Public"][what].clone() } else { step[if what == "View" { "Views" } else { what }][seat].clone() };
                let back = steps
                    .iter()
                    .position(|step| side(step, "Events").as_array().unwrap().iter().any(|e| e["From"] == "Battlefield" && e["To"] == "Hand"))
                    .unwrap_or_else(|| panic!("{name}: seat {seat} is told of the return"));
                let mut before: HashSet<i64> = HashSet::new();
                for step in &steps[..=back] {
                    before.extend(side(step, "View")["Objects"].as_array().unwrap().iter().map(|o| o["Handle"].as_i64().unwrap()));
                    before.extend(side(step, "Events").as_array().unwrap().iter().filter_map(|e| e["Object"].as_i64()));
                }
                let last = side(steps.last().unwrap(), "View");
                let again = last["Objects"].as_array().unwrap().iter().find(|o| o["Name"] == "Ornithopter" && o["Zone"] == "Battlefield").unwrap();
                assert!(!before.contains(&again["Handle"].as_i64().unwrap()), "{name}: seat {seat} was shown the handle of the card cast again");
            }
        }
    }

    /// A merged permanent returned to its owner's hand, its commander card going to the command zone instead (CR 903.9b-c): the
    /// other seat and the public are told each card's move under a handle that names that card. The permanent's handle goes with
    /// its topmost card, wherever that is, and the card put into the hand is none they can name, never the commander.
    #[test]
    fn the_cards_of_a_merged_permanent_going_to_two_zones_are_told_each_as_itself() {
        for (name, text, commander_on_top) in [
            ("on top", include_str!("../../../scenarios/arcane-signet-merged-commander-1-bounces-only-its-physical-card-to-command.cantrip"), true),
            ("underneath", include_str!("../../../scenarios/arcane-signet-merged-commander-2-bounces-only-its-physical-card-to-command.cantrip"), false),
        ] {
            let steps = steps_at_a_table(text);
            assert_eq!(steps.last().unwrap()["Scenario"]["Verdict"]["Passed"], true, "{name}");
            for seat in ["2", "0"] {
                let side = |step: &Value, what: &str, key: &str| if seat == "0" { step["Public"][what].clone() } else { step[key][seat].clone() };
                let (at, events) = steps
                    .iter()
                    .enumerate()
                    .map(|(i, step)| (i, side(step, "Events", "Events")))
                    .find(|(_, events)| events.as_array().unwrap().iter().any(|e| e["From"] == "Battlefield" && e["To"] == "Command"))
                    .unwrap_or_else(|| panic!("{name}: seat {seat} is told the commander goes to the command zone"));
                let (before, after) = (side(&steps[at - 1], "View", "Views"), side(&steps[at], "View", "Views"));
                let merged = if commander_on_top { "Snapdax, Apex of the Hunt" } else { "Ornithopter" };
                let permanent = before["Objects"].as_array().unwrap().iter().find(|o| o["Name"] == merged && o["Zone"] == "Battlefield").unwrap()["Handle"].clone();
                let told = |to: &str| events.as_array().unwrap().iter().find(|e| e["From"] == "Battlefield" && e["To"] == to).unwrap()["Object"].clone();
                let (commander, other) = (told("Command"), told("Hand"));
                assert_eq!(name_of(&after, &commander).as_deref(), Some("Snapdax, Apex of the Hunt"), "{name}: seat {seat}");
                assert_eq!(commander == permanent, commander_on_top, "{name}: seat {seat}: the permanent's handle goes with its topmost card");
                assert_eq!(other, if commander_on_top { json!(0) } else { permanent }, "{name}: seat {seat}: what is told of the card put into the hand");
            }
        }
    }

    /// Plays both seats from the prompts alone, as the bot of `tests/stdio_game.rs` does, until `done` has seen
    /// what it is looking for in the events some seat was told. Returns every event each seat heard.
    fn play_until(session: &mut Session, done: impl Fn(&[Value]) -> bool) -> HashMap<String, Vec<Value>> {
        let mut heard: HashMap<String, Vec<Value>> = HashMap::new();
        let mut step = session.step();
        // A spell the bot cannot pay for is given up on until the next step of the turn, not tried again at once.
        let mut allow_cast = true;
        for _ in 0..2_000 {
            for (seat, list) in step["Events"].as_object().unwrap() {
                heard.entry(seat.clone()).or_default().extend(list.as_array().unwrap().iter().cloned());
            }
            if heard.values().any(|events| done(events)) {
                return heard;
            }
            assert!(!step["Finished"].as_bool().unwrap(), "the game ended first: {heard:?}");
            let request = &step["Requests"][0];
            let prompt: PromptPayload = serde_json::from_value(request["Prompt"].clone()).unwrap();
            let seat = request["Seat"].as_i64().unwrap() as i32;
            let id = request["RequestId"].as_u64().unwrap() as u32;
            if step["Events"].as_object().unwrap().values().any(|list| !of_type(list.as_array().unwrap(), "StepBeganEvent").is_empty()) {
                allow_cast = true;
            }
            let answer = choose(&prompt, &mut allow_cast);
            step = match session.answer(id, seat, &answer) {
                Ok(step) => step,
                Err(_) => session.answer(id, seat, &prompt.default_answer()).ok().expect("the default answer is taken"),
            };
        }
        let kinds: Vec<&str> = heard["1"].iter().map(|e| e["$type"].as_str().unwrap()).collect();
        panic!("the awaited event never came; last events {:?}; pending {}", &kinds[kinds.len().saturating_sub(12)..], step["Requests"][0]["Prompt"]);
    }

    fn choose(prompt: &PromptPayload, allow_cast: &mut bool) -> AnswerPayload {
        match prompt {
            PromptPayload::PriorityPromptMessage(p) => {
                // What a client lights up: every play is offered whatever it costs, and says whether it looks payable.
                let pick = |kind: ActionKindView, quiet: bool| p.options.iter().find(|o| o.affordable && o.kind == kind && (!quiet || !AutoMana::is(o)));
                match pick(ActionKindView::PlayLand, false).or(pick(ActionKindView::CastSpell, false).filter(|_| *allow_cast)).or(pick(ActionKindView::ActivateAbility, true)) {
                    Some(o) => AnswerPayload::TakeActionAnswer(TakeActionAnswer::take(o)),
                    None => AnswerPayload::PassAnswer(PassAnswer {}),
                }
            }
            PromptPayload::PayCostsPromptMessage(p) => {
                let pick = |kind: ActionKindView| p.options.iter().find(|o| o.kind == kind);
                if let Some(o) = p.options.iter().find(|o| AutoMana::is(o) && o.source != p.spell) {
                    let mut answer = TakeActionAnswer::take(o);
                    answer.color = o.color_choices.first().copied();
                    return AnswerPayload::TakeActionAnswer(answer);
                }
                if let Some(o) = pick(ActionKindView::ConfirmCasting) {
                    return AnswerPayload::TakeActionAnswer(TakeActionAnswer::take(o));
                }
                if let Some(o) = pick(ActionKindView::AssignMana) {
                    *allow_cast = false;
                    return AnswerPayload::TakeActionAnswer(TakeActionAnswer::take(o));
                }
                *allow_cast = false;
                prompt.default_answer()
            }
            other => other.default_answer(),
        }
    }

    fn deal(first: &[&str], filler: &str, count: usize) -> Deal {
        let deck = |top: &[&str]| top.iter().map(|c| c.to_string()).chain(std::iter::repeat_n(filler.to_string(), count)).collect::<Vec<_>>();
        Deal { seats: vec![("North".into(), deck(first), Vec::new()), ("South".into(), deck(&[]), Vec::new())], basic_lands_outside: Vec::new(), companions: Vec::new(), commanders: Vec::new(), commander: false, minimum_deck_size: 60, seed: 1, shuffle: false, first_player: Some(1), chooser: None, variant: Vec::new() }
    }

    /// A table's deal reads its decks as every deal does (`decklist_card`): a deck listing a meld pair's back face, an
    /// Adventure or a token is refused (CR 713.1b, 716.2c, 201.4), saying what the name is; a split card's half deals the
    /// card (CR 709.4a), and a double-faced card's back face the card front up.
    #[test]
    fn a_deck_listing_a_part_of_a_card_or_a_token_is_refused() {
        for (name, says) in [
            ("Ragnarok, Divine Deliverance", "combined back face"),
            ("Stomp", "Adventure of Bonecrusher Giant"),
            ("Undercity", "dungeon card"),
        ] {
            let refused = Session::new(deal(&[name], "Forest", 59)).err().expect(name);
            assert!(refused.code == "InvalidSetup" && refused.detail.contains(name) && refused.detail.contains(says), "{name}: {}", refused.detail);
        }
        let mut sideboard = deal(&[], "Forest", 60);
        sideboard.seats[0].2.push("Ragnarok, Divine Deliverance".into());
        assert!(Session::new(sideboard).err().is_some_and(|r| r.detail.contains("combined back face")));
        let session = Session::new(deal(&["Bedazzle", "Revealing Eye"], "Forest", 58)).ok().expect("dealt");
        let state = &session.game.state;
        let held = state.zone(Zone::library(PlayerId(0))).iter().chain(state.zone(Zone::hand(PlayerId(0))));
        let names: Vec<&str> = held.map(|&c| session.game.name(c)).collect();
        assert!(names.contains(&"Bedeck // Bedazzle") && names.contains(&"Concealing Curtains"), "{names:?}");
    }

    /// North's deck, in order, in a game with a public view, North first and so with no draw on turn one; `also` is on the
    /// battlefield under South from the start.
    fn drawing(top: &[&str], also: &[&str]) -> Session {
        let mut session = Session::prepared(deal(top, "Island", 40), |game| {
            for name in also {
                let card = game.cards.find(name).expect("a card");
                let id = game.state.push_obj(Obj::new(card, PlayerId(1), Zone::BATTLEFIELD));
                game.state.zone_push(Zone::BATTLEFIELD, id);
            }
        })
        .ok()
        .unwrap();
        session.show_public();
        session
    }

    /// The question outstanding answered, priority passed and any other with its simplest answer, until one `there` says.
    fn play_to(session: &mut Session, step: Value, there: impl Fn(&Game, &Request) -> bool) -> Value {
        let mut step = step;
        for _ in 0..200 {
            let request = session.pending_request().expect("a question");
            if there(&session.game, &request) {
                return step;
            }
            let payload = match &request.kind {
                RequestKind::Priority { .. } => AnswerPayload::PassAnswer(PassAnswer {}),
                _ => session.default_payload().unwrap(),
            };
            step = session.answer(request.id, seat(answering(&session.game, &request)), &payload).ok().unwrap();
        }
        panic!("the question never came: {}", step["Requests"][0]);
    }

    fn give(session: &mut Session, answer: Answer) -> Value {
        let request = session.pending_request().expect("a question");
        let (payload, _) = session.payload(&answer, &request);
        session.answer(request.id, seat(answering(&session.game, &request)), &payload).ok().unwrap()
    }

    const SEVEN: [&str; 7] = ["Island"; 7];

    /// CR 702.94a: North, asked as it draws for its turn whether to reveal a miracle card, is to South and to the public as it
    /// would be with priority in its draw step: the same views and events then, and nothing more once it has said no.
    #[test]
    fn a_miracle_question_of_the_turns_draw_looks_like_a_stop_in_the_draw_step() {
        let mut stopped = drawing(&[&SEVEN[..], &["Island"]].concat(), &[]);
        let first = stopped.step();
        let at_stop = play_to(&mut stopped, first, |g, r| g.state.turn.number == 3 && g.state.turn.step() == Step::Draw && matches!(r.kind, RequestKind::Priority { .. }));
        let mut asked = drawing(&[&SEVEN[..], &["Reforge the Soul"]].concat(), &[]);
        let first = asked.step();
        let at_question = play_to(&mut asked, first, |_, r| asked_in_secret(r));
        assert_eq!(at_question["Views"]["2"], at_stop["Views"]["2"]);
        assert_eq!(at_question["Events"]["2"], at_stop["Events"]["2"]);
        assert_eq!(at_question["Public"], at_stop["Public"]);
        assert_eq!(at_question["Views"]["2"]["PriorityPlayer"], 1);
        assert_eq!(at_question["Views"]["1"]["PriorityPlayer"], 0, "North is told the truth");
        assert!(at_question["Silent"].is_null() && at_question["Public"]["Silent"].is_null());

        let kept = give(&mut asked, Answer::No);
        assert!(matches!(asked.pending_request().unwrap().kind, RequestKind::Priority { .. }));
        assert_eq!(kept["Silent"], json!([2]), "South is sent nothing");
        assert_eq!(kept["Public"]["Silent"], true);
        let (after, passed) = (give(&mut asked, Answer::Pass), give(&mut stopped, Answer::Pass));
        for what in ["Views", "Events"] {
            assert_eq!(after[what]["2"], passed[what]["2"], "{what}");
        }
        assert_eq!(after["Public"], passed["Public"]);
        assert!(after["Silent"].is_null());
    }

    /// North draws two cards for its turn (Thought Reflection) and is asked about the first; the second South draws instead
    /// (Notion Thief), and is asked about it too. South has no priority to be shown with in North's draw step (CR 504.2): North
    /// keeps the view it had.
    #[test]
    fn a_player_drawing_in_anothers_draw_step_is_not_shown_to_have_priority() {
        let mut session = Session::prepared(deal(&[], "Reforge the Soul", 60), |game| {
            for (name, owner) in [("Thought Reflection", 0), ("Notion Thief", 1)] {
                let card = game.cards.find(name).expect("a card");
                let id = game.state.push_obj(Obj::new(card, PlayerId(owner), Zone::BATTLEFIELD));
                game.state.zone_push(Zone::BATTLEFIELD, id);
            }
        })
        .ok()
        .unwrap();
        let first = session.step();
        let north = play_to(&mut session, first, |g, r| g.state.turn.number == 3 && asked_in_secret(r));
        assert_eq!((&north["Requests"][0]["Seat"], &north["Views"]["2"]["PriorityPlayer"]), (&json!(1), &json!(1)));
        let south = give(&mut session, Answer::No);
        assert!(asked_in_secret(&session.pending_request().unwrap()));
        assert_eq!((&south["Requests"][0]["Seat"], &south["Views"]["2"]["PriorityPlayer"]), (&json!(2), &json!(0)));
        assert_eq!((&south["Views"]["1"], &south["Silent"]), (&north["Views"]["1"], &json!([1])));
        let kept = give(&mut session, Answer::No);
        assert_eq!(kept["Views"]["1"]["PriorityPlayer"], 1);
        assert_eq!(of_type(kept["Events"]["1"].as_array().unwrap(), "ObjectMovedEvent").len(), 1, "North's own draw was told before");
    }

    /// Three seats, South's deck with a miracle card as its first draw (turn 2).
    fn three_seats() -> Deal {
        let mut dealt = deal(&[], "Island", 60);
        dealt.seats.push(("East".into(), dealt.seats[0].1.clone(), Vec::new()));
        dealt.seats[1].1[7] = "Reforge the Soul".into();
        dealt
    }

    /// CR 724.5: South's question in a turn another seat controls goes to that seat. Asked of East, who hadn't answered last, it
    /// looks to North like South's stop; asked of North, who passed last, it is told to East no more than North's thinking is.
    /// Either way South has priority once it is answered, and its draw is told once.
    #[test]
    fn a_miracle_question_answered_by_the_seat_controlling_the_turn_is_hidden_from_the_third() {
        for (controller, third, told_at_once) in [(2, "1", true), (0, "3", false)] {
            let mut session = Session::prepared(three_seats(), |game| {
                let source = game.state.zone(Zone::library(PlayerId(controller)))[0];
                let timestamp = game.state.timestamp();
                game.state.effect_push(ContinuousEffect {
                    source,
                    controller: PlayerId(controller),
                    timestamp,
                    affected: source,
                    kind: EffectKind::ControlNext { player: PlayerId(1), window: ControlWindow::Turn { then_extra_turn: false } },
                    duration: Duration::Indefinite,
                    words: Words::NONE,
                });
            })
            .ok()
            .unwrap();
            let first = session.step();
            let asked = play_to(&mut session, first, |_, r| asked_in_secret(r));
            assert_eq!((&asked["Requests"][0]["Seat"], &asked["Requests"][0]["ForSeat"]), (&json!(controller + 1), &json!(2)));
            let kept = give(&mut session, Answer::No);
            let draws = |step: &Value| of_type(step["Events"][third].as_array().unwrap(), "ObjectMovedEvent").len();
            assert_eq!((draws(&asked), draws(&kept)), if told_at_once { (1, 0) } else { (0, 1) });
            let (silent, shown) = if told_at_once { (&kept, &asked) } else { (&asked, &kept) };
            assert_eq!(silent["Silent"], json!([third.parse::<i32>().unwrap()]), "South sees what the seat controlling it does");
            assert_eq!((&shown["Views"][third]["PriorityPlayer"], &shown["Views"][third]["Step"]), (&json!(2), &json!("Draw")));
        }
    }

    /// A player who leaves as another is asked (CR 800.4a) is told to have left at once, the question asked again, and the draw
    /// told before it is not told again.
    #[test]
    fn a_seat_leaving_during_a_miracle_question_is_told_at_once() {
        let mut session = Session::prepared(three_seats(), |_| {}).ok().unwrap();
        let first = session.step();
        let asked = play_to(&mut session, first, |_, r| asked_in_secret(r));
        // Nor is it held for following South's own answer: it follows the concession now.
        session.answered = Some(PlayerId(1));
        let left = session.concede(3).ok().unwrap();
        assert!(asked_in_secret(&session.pending_request().unwrap()) && left["Silent"].is_null());
        assert_ne!(left["Requests"][0]["RequestId"], asked["Requests"][0]["RequestId"]);
        assert_eq!((&left["Views"]["1"]["Players"][2]["Status"], &left["Views"]["1"]["PriorityPlayer"]), (&json!("Conceded"), &json!(2)));
        let kept = give(&mut session, Answer::No);
        assert_eq!(kept["Silent"], json!([1, 3]));
        let draws = |step: &Value| of_type(step["Events"]["1"].as_array().unwrap(), "ObjectMovedEvent").len();
        assert_eq!((draws(&asked), draws(&left), draws(&kept)), (1, 0, 0));
    }

    /// What the draw triggered goes on the stack once the question is answered (CR 603.3b), and is told then: a step with
    /// something new for a seat is never silent for it.
    #[test]
    fn a_trigger_of_the_draw_is_told_once_the_miracle_question_is_answered() {
        let mut session = drawing(&[&SEVEN[..], &["Reforge the Soul"]].concat(), &["Sheoldred, the Apocalypse"]);
        let first = session.step();
        let at_question = play_to(&mut session, first, |_, r| asked_in_secret(r));
        assert!(of_type(at_question["Events"]["2"].as_array().unwrap(), "AbilityActivatedEvent").is_empty());
        let kept = give(&mut session, Answer::No);
        assert!(kept["Silent"].is_null() && kept["Public"]["Silent"].is_null());
        for told in [&kept["Events"]["2"], &kept["Public"]["Events"]] {
            assert_eq!(of_type(told.as_array().unwrap(), "AbilityActivatedEvent").len(), 1, "{told}");
        }
    }

    /// North casts Opt in South's upkeep, keeps the card on top and draws it: a miracle card, so it is asked. South and the
    /// public are told nothing, North still looking busy with its scry - but with Revelation on the battlefield, which shows
    /// every hand (CR 701.20a, 400.2), the card is told as it is drawn: it is no secret what it is.
    #[test]
    fn a_miracle_question_after_another_of_the_same_seat_is_told_to_nobody() {
        for (also, open) in [(&[][..], false), (&["Revelation"][..], true)] {
            let mut session = drawing(&["Opt", "Island", "Island", "Island", "Island", "Island", "Island", "Reforge the Soul"], also);
            let first = session.step();
            let main = |turn: u32, step: Step| move |g: &Game, r: &Request| {
                g.state.turn.number == turn && g.state.turn.step() == step && r.player == PlayerId(0) && matches!(r.kind, RequestKind::Priority { .. })
            };
            play_to(&mut session, first, main(1, Step::PrecombatMain));
            let act = |session: &Session, kind: ActionKind, name: &str| {
                let request = session.pending_request().unwrap();
                let (RequestKind::Priority { options } | RequestKind::PayCosts { options, .. }) = &request.kind else { panic!("{:?}", request.kind) };
                let option = options.iter().find(|o| o.kind == kind && o.source.is_some_and(|s| session.game.name(s) == name));
                Answer::Act(Action::of(option.unwrap_or_else(|| panic!("no {kind:?} of {name}: {options:?}"))))
            };
            let land = act(&session, ActionKind::PlayLand, "Island");
            let step = give(&mut session, land);
            play_to(&mut session, step, main(2, Step::Upkeep));
            let opt = act(&session, ActionKind::CastSpell, "Opt");
            let mut step = give(&mut session, opt);
            while let RequestKind::PayCosts { options, .. } = session.pending_request().unwrap().kind {
                let option = options.iter().find(|o| o.kind == ActionKind::ActivateAbility).or(options.iter().find(|o| o.kind == ActionKind::ConfirmCasting));
                step = give(&mut session, Answer::Act(Action::of(option.expect("a way to pay"))));
            }
            let scry = play_to(&mut session, step, |_, r| !matches!(r.kind, RequestKind::Priority { .. }));
            let request = session.pending_request().unwrap();
            let PromptPayload::DistributeCardsPromptMessage(prompt) = serde_json::from_value(scry["Requests"][0]["Prompt"].clone()).unwrap() else { panic!("{:?}", request.kind) };
            let top = prompt.destinations.iter().map(|d| if d.kind == CardDestinationKindView::LibraryTop { prompt.cards.clone() } else { Vec::new() }).collect();
            let asked = session.answer(request.id, 1, &AnswerPayload::CardsDistributedAnswer(CardsDistributedAnswer { placements: top, shuffle: false })).ok().unwrap();
            assert!(asked_in_secret(&session.pending_request().unwrap()), "{asked}");

            let shown = |step: &Value| step["Views"]["2"]["Objects"].as_array().unwrap().iter().any(|o| o["Name"] == "Reforge the Soul");
            if open {
                assert!(asked["Silent"].is_null() && shown(&asked), "the hand is open: {asked}");
                continue;
            }
            assert_eq!(asked["Silent"], json!([2]));
            assert_eq!(asked["Public"]["Silent"], true);
            assert_eq!(asked["Views"]["2"], scry["Views"]["2"]);
            assert_eq!(serde_json::to_value(session.view(2).ok().unwrap()).unwrap(), scry["Views"]["2"], "nor is a seat brought back told");
            assert!(asked["Events"]["2"].as_array().unwrap().is_empty());
            let kept = give(&mut session, Answer::No);
            assert!(kept["Silent"].is_null());
            let told = kept["Events"]["2"].as_array().unwrap();
            assert_eq!((of_type(told, "ScriedEvent").len(), of_type(told, "ObjectMovedEvent").len()), (1, 2), "the scry, the draw, and Opt to its graveyard: {told:?}");
            assert!(!shown(&kept));
        }
    }

    /// A game whose South is controlled by North during South's next turn (CR 724.1): the effect put in place before the
    /// game begins, as no card here makes it.
    fn controlled_south() -> Session {
        let (north, south) = (PlayerId(0), PlayerId(1));
        Session::prepared(deal(&[], "Forest", 30), |game| {
            let source = game.state.zone(Zone::library(north))[0];
            let timestamp = game.state.timestamp();
            game.state.effect_push(ContinuousEffect {
                source,
                controller: north,
                timestamp,
                affected: source,
                kind: EffectKind::ControlNext { player: south, window: ControlWindow::Turn { then_extra_turn: false } },
                duration: Duration::Indefinite,
                words: Words::NONE,
            });
        })
        .ok()
        .unwrap()
    }

    /// CR 724.5, 724.4: every question of South's in its controlled turn goes to seat 1 with `ForSeat` 2, in seat 1's handles,
    /// and seat 2 answering it is refused; seat 1 sees South's hand then, and both views say who controls South. Before and
    /// after that turn, South answers for itself and its hand is its own.
    #[test]
    fn a_controlled_players_questions_go_to_the_seat_controlling_them() {
        let south = PlayerId(1);
        let mut session = controlled_south();
        let mut step = session.step();
        let mut allow_cast = true;
        let mut controlled = 0;
        let hand_of = |view: &Value, owner: i64| {
            view["Zones"].as_array().unwrap().iter().find(|z| z["Kind"] == "Hand" && z["Owner"] == owner).unwrap()["Contents"].as_array().unwrap().len()
        };
        for _ in 0..2_000 {
            let turn = session.game.state.turn.number;
            if turn == 3 {
                break;
            }
            let r = step["Requests"][0].clone();
            let (id, seat, for_seat) = (r["RequestId"].as_u64().unwrap() as u32, r["Seat"].as_i64().unwrap() as i32, r["ForSeat"].as_i64().unwrap());
            let prompt: PromptPayload = serde_json::from_value(r["Prompt"].clone()).unwrap();
            let south_controlled = turn == 2;
            if for_seat == 2 {
                assert_eq!(seat, if south_controlled { 1 } else { 2 }, "turn {turn}: South's question goes to {seat}");
            } else {
                assert_eq!(seat, for_seat as i32, "North answers its own");
            }
            let shown = |seat: &str| step["Views"][seat]["Players"][1]["ControlledBy"].as_i64().unwrap();
            if south_controlled {
                controlled += 1;
                assert_eq!((shown("1"), shown("2")), (1, 1));
                assert_eq!(hand_of(&step["Views"]["1"], 2), session.game.state.zone(Zone::hand(south)).len(), "North sees South's hand");
                if for_seat == 2 {
                    let refused = session.answer(id, 2, &prompt.default_answer());
                    assert!(refused.is_err_and(|r| r.code == "NotYourTurnToAnswer"));
                }
            } else {
                assert_eq!((shown("1"), shown("2")), (0, 0));
                assert_eq!(hand_of(&step["Views"]["1"], 2), 0, "turn {turn}: South's hand is South's");
            }
            let answer = choose(&prompt, &mut allow_cast);
            step = match session.answer(id, seat, &answer) {
                Ok(step) => step,
                Err(_) => session.answer(id, seat, &prompt.default_answer()).ok().expect("the default answer is taken"),
            };
        }
        assert!(controlled > 0, "South's turn was played");
        assert_eq!(session.game.state.player_controller(south), south);
    }

    /// CR 724.6: a controlled player may concede, and the controller can't concede for them: seat 2 concedes during its
    /// controlled turn and loses.
    #[test]
    fn a_controlled_player_concedes_for_themselves() {
        let (north, south) = (PlayerId(0), PlayerId(1));
        let mut session = controlled_south();
        let mut step = session.step();
        let mut allow_cast = true;
        while session.game.state.player_controller(south) != north {
            let r = step["Requests"][0].clone();
            let (id, seat) = (r["RequestId"].as_u64().unwrap() as u32, r["Seat"].as_i64().unwrap() as i32);
            let prompt: PromptPayload = serde_json::from_value(r["Prompt"].clone()).unwrap();
            step = session.answer(id, seat, &choose(&prompt, &mut allow_cast)).ok().unwrap();
        }
        let over = session.concede(2).ok().unwrap();
        assert_eq!(over["Outcome"], "TeamWon");
        assert_eq!(over["WinningTeam"], 1);
    }

    /// A game deals as many seats as a set of seats holds (`MAX_SEATS`, a bit each in `Obj::seen_by`): eight are dealt,
    /// nine refused.
    #[test]
    fn a_deal_of_more_seats_than_a_game_holds_is_refused() {
        let seats = |n: usize| Deal { seats: (0..n).map(|i| (format!("Seat {i}"), vec!["Forest".to_string(); 20], Vec::new())).collect(), ..deal(&[], "Forest", 20) };
        assert!(Session::new(seats(MAX_SEATS)).is_ok());
        assert!(Session::new(seats(MAX_SEATS + 1)).is_err_and(|r| r.code == "InvalidSetup"));
    }

    fn of_type<'a>(events: &'a [Value], kind: &str) -> Vec<&'a Value> {
        events.iter().filter(|e| e["$type"] == kind).collect()
    }

    /// CR 708.9: the face-down permanents and spells revealed as their owner leaves the game (a game of three that goes on)
    /// and at the end of the game (a duel a concession ends) reach every seat as a `CardsRevealedEvent` by their owner, before
    /// the game's end is told, each naming an object the seat's view says is what it really is - a face-down card the seat
    /// may now look at, though one that left with its owner has ceased to exist.
    #[test]
    fn face_down_cards_revealed_as_their_owner_leaves_and_at_the_end_reach_every_seat() {
        for (name, text, seats, over) in [
            (
                "leaves",
                include_str!("../../../scenarios/face-down-cards-are-revealed-as-their-owner-concedes-a-game-of-three.cantrip"),
                ["1", "2", "3"].as_slice(),
                false,
            ),
            ("ends", include_str!("../../../scenarios/face-down-cards-are-revealed-at-the-end-of-the-game.cantrip"), ["1", "2"].as_slice(), true),
            // The game ends with the cast's frame still waiting on its payment: what ended it is published all the same.
            (
                "ends mid-cast",
                include_str!("../../../scenarios/a-face-down-spell-being-cast-is-revealed-when-a-concession-ends-the-game.cantrip"),
                ["1", "2"].as_slice(),
                true,
            ),
        ] {
            let mut session = Session::scenario(text, name, Vec::new(), &[]).ok().unwrap();
            let step = session.step();
            assert_eq!(step["Scenario"]["Verdict"]["Passed"], true, "{name}: {step}");
            assert_eq!(step["Finished"], over, "{name}");
            for &seat in seats {
                let events = step["Events"][seat].as_array().unwrap();
                let revealed = of_type(events, "CardsRevealedEvent");
                let objects = step["Views"][seat]["Objects"].as_array().unwrap();
                let mut names: Vec<&str> = revealed
                    .iter()
                    .flat_map(|e| e["Cards"].as_array().unwrap())
                    .map(|handle| {
                        let object = objects.iter().find(|o| &o["Handle"] == handle).unwrap_or_else(|| panic!("{name}: seat {seat}: {handle} is in the view"));
                        assert_eq!(object["Known"], true, "{name}: seat {seat}: {object}");
                        assert_eq!(object["FaceDown"], true, "{name}: seat {seat}: {object}");
                        object["FaceDownName"].as_str().unwrap()
                    })
                    .collect();
                names.sort();
                assert_eq!(names, ["Abzan Guide", "Bolrac-Clan Basher"], "{name}: seat {seat}");
                assert!(revealed.iter().all(|e| e["Player"] == 1), "{name}: seat {seat}");
                if over {
                    let ended = of_type(events, "GameEndedEvent");
                    assert_eq!(ended.len(), 1, "{name}: seat {seat}");
                    assert!(revealed.iter().all(|e| e["Sequence"].as_u64() < ended[0]["Sequence"].as_u64()), "{name}: seat {seat}");
                }
            }
        }
    }

    /// A game ended from outside its rules (`Session::end`: a draw agreed to, a match clock) ends as every game does: the
    /// face-down permanent on the battlefield is revealed by its owner (CR 708.9) to every seat, with the game's end.
    #[test]
    fn a_game_ended_from_outside_its_rules_reveals_its_face_down_permanents() {
        let text = "[Bot1 Deck]\nAbzan Guide\nMox Pearl\nMox Jet\nMox Emerald\nIsland x16\n\n[Bot2 Deck]\nIsland x20\n\n[Actions]\n\
                    Bot1.Hand.Mox Pearl.Cast\nBot1.Pass\nBot1.Hand.Mox Jet.Cast\nBot1.Pass\nBot1.Hand.Mox Emerald.Cast\nBot1.Pass\n\
                    Bot1.Battlefield.Mox Pearl.Activate\nBot1.Battlefield.Mox Jet.Activate\nBot1.Battlefield.Mox Emerald.Activate\n\
                    Bot1.Hand.Abzan Guide.Cast(Ability: Morph)\nBot1.Pass\nBot2.Pass\n\n[Expect]\nBot1.Battlefield..FaceDownName = Abzan Guide\n";
        for winner in [None, Some(2)] {
            let mut session = Session::scenario(text, "ended", Vec::new(), &[]).ok().unwrap();
            let step = session.step();
            assert_eq!(step["Scenario"]["Verdict"]["Passed"], true, "{step}");
            assert_eq!(step["Finished"], false);
            let step = session.end(winner).ok().unwrap();
            assert_eq!(step["Finished"], true, "{winner:?}");
            assert_eq!(step["Outcome"], if winner.is_some() { "TeamWon" } else { "Draw" }, "{winner:?}");
            for seat in ["1", "2"] {
                let events = step["Events"][seat].as_array().unwrap();
                let revealed = of_type(events, "CardsRevealedEvent");
                assert_eq!(revealed.len(), 1, "{winner:?}: seat {seat}: {events:?}");
                assert_eq!(revealed[0]["Player"], 1);
                let handle = &revealed[0]["Cards"][0];
                let objects = step["Views"][seat]["Objects"].as_array().unwrap();
                let object = objects.iter().find(|o| &o["Handle"] == handle).expect("the revealed card is in the view");
                assert_eq!((object["Known"].clone(), object["FaceDownName"].clone()), (Value::Bool(true), json!("Abzan Guide")), "{winner:?}: seat {seat}");
                assert_eq!(of_type(events, "GameEndedEvent").len(), 1, "{winner:?}: seat {seat}");
            }
            assert!(session.end(None).is_err(), "a game over is not ended again");
        }
    }

    /// "Turn target face-down permanent face up." No printed card the engine has turns a permanent face up as an effect (Break
    /// Open does), so a test card does here, beside every card the engine has.
    fn unveil(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
        if let Target::Object(id) = item.target(0) {
            g.turn_face_up(id, item.controller);
        }
        Ok(())
    }

    fn face_down_permanent(q: &dyn Query, _: &Asker, t: Target) -> bool {
        matches!(t, Target::Object(id) if q.is_on_battlefield(id) && q.obj(id).face_down)
    }

    static UNVEIL: CardDef =
        CardDef { name: "Probe Unveil", types: TypeSet::of(&[CardType::Instant]), spell: spell(&[target(face_down_permanent)], unveil), ..CardDef::BLANK };

    /// North casts three Moxen and Cryptic Coat, which cloaks the Lightning Bolt on top of its library, then Probe Unveil at the
    /// cloaked Bolt, at a table once the Unveil is on the stack. The Bolt's permanent.
    fn unveiling_a_cloaked_bolt() -> (Session, ObjectId) {
        let table: &'static CardTable = Box::leak(Box::new(CardTable::new(cards().cards.iter().copied().chain([&UNVEIL]))));
        let names = |list: &[&str]| -> Vec<CardId> { list.iter().map(|n| table.find(n).unwrap_or_else(|| panic!("no card {n}"))).collect() };
        let mut north = names(&["Mox Sapphire", "Mox Sapphire", "Mox Sapphire", "Cryptic Coat", "Probe Unveil", "Island", "Island", "Lightning Bolt"]);
        north.extend(names(&["Island"; 12]));
        // South holds an Unveil of its own: from the reveal on, its questions name the cloaked Bolt as a target it may choose.
        let mut south = names(&["Probe Unveil"]);
        south.extend(names(&["Island"; 19]));
        let mut game = Game::new(table, &Setup { decks: vec![north, south], seed: 1, shuffle: false, opening_chooser: None, ..Default::default() });
        let mut casts = ["Mox Sapphire", "Mox Sapphire", "Mox Sapphire", "Cryptic Coat"].into_iter().peekable();
        let cloaked = |game: &Game| game.state.battlefield().iter().copied().find(|&id| game.state.obj(id).face_down);
        for _ in 0..200 {
            game.run();
            if game.state.stack.last().is_some_and(|item| game.name(item.object) == "Probe Unveil") {
                let bolt = cloaked(&game).expect("the cloaked Bolt");
                assert_eq!(game.cards.get(game.state.obj(bolt).card).name, "Lightning Bolt");
                return (Session::of_game(game), bolt);
            }
            let request = game.pending().cloned().expect("the game goes on");
            let answer = match &request.kind {
                RequestKind::Priority { options } if request.player == PlayerId(0) => {
                    let named = |name: &str| options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source.is_some_and(|s| game.name(s) == name));
                    if let Some(option) = casts.peek().and_then(|&name| named(name)) {
                        casts.next();
                        Answer::Act(Action::of(option))
                    } else if let (Some(permanent), true) = (cloaked(&game), game.state.stack.is_empty()) {
                        let mut action = Action::of(named("Probe Unveil").expect("the Unveil"));
                        action.targets = vec![Target::Object(permanent)];
                        Answer::Act(action)
                    } else {
                        Answer::Pass
                    }
                }
                RequestKind::PayCosts { options, .. } => {
                    let mox = options.iter().find(|o| o.kind == ActionKind::ActivateAbility && o.source.is_some_and(|s| game.name(s) == "Mox Sapphire"));
                    let confirm = options.iter().find(|o| o.kind == ActionKind::ConfirmCasting);
                    Answer::Act(Action::of(mox.or(confirm).expect("a Mox to pay with, or the payment to confirm")))
                }
                RequestKind::ChooseCostPayment { .. } => Answer::CostPayment(0),
                RequestKind::Priority { .. } => Answer::Pass,
                other => panic!("unexpected question {other:?}"),
            };
            game.answer(request.id, request.player, answer).unwrap();
        }
        panic!("Probe Unveil was never cast");
    }

    /// The seat's view of the object a handle names.
    fn object_in<'a>(step: &'a Value, seat: &str, handle: &Value) -> &'a Value {
        let objects = step["Views"][seat]["Objects"].as_array().unwrap();
        objects.iter().find(|o| &o["Handle"] == handle).unwrap_or_else(|| panic!("seat {seat}: {handle} is in the view"))
    }

    /// CR 701.58g, 701.20a, 708.5: a cloaked instant an effect would turn face up is revealed by its controller and left face
    /// down. Every seat is shown it: each seat's `CardsRevealedEvent` names an object its view says is the Bolt, face down.
    /// The reveal over, the opponent may no longer look at the face-down permanent its controller still may, though the
    /// question it is asked then names it (a target its Unveil may choose): a question shows what it names, not its face.
    #[test]
    fn a_cloaked_instant_an_effect_would_turn_up_is_shown_to_every_seat_and_stays_face_down() {
        let (mut session, bolt) = unveiling_a_cloaked_bolt();
        let mut step = session.step();
        let mut passes = 0;
        while of_type(step["Events"]["2"].as_array().unwrap(), "CardsRevealedEvent").is_empty() {
            passes += 1;
            assert!(passes < 5, "the Bolt was never revealed: {step}");
            let request = session.pending_request().expect("a question");
            let (payload, _) = session.payload(&Answer::Pass, &request);
            step = session.answer(request.id, seat(session.game.state.player_controller(request.player)), &payload).ok().unwrap();
        }
        assert!(session.game.state.obj(bolt).face_down, "the Bolt stays face down");
        for seat in ["1", "2"] {
            let revealed = of_type(step["Events"][seat].as_array().unwrap(), "CardsRevealedEvent");
            assert_eq!(revealed.len(), 1, "seat {seat}");
            assert_eq!(revealed[0]["Player"], 1, "seat {seat}");
            let object = object_in(&step, seat, &revealed[0]["Cards"][0]);
            assert_eq!(object["FaceDown"], true, "seat {seat}: {object}");
            assert_eq!(object["Known"], true, "seat {seat}: {object}");
            assert_eq!(object["FaceDownName"], "Lightning Bolt", "seat {seat}: {object}");
            assert_eq!(object["Zone"], "Battlefield", "seat {seat}: {object}");
        }

        // The next step, with the reveal over: the opponent's view no longer says what it is; its controller's does.
        let request = session.pending_request().expect("a question");
        let (payload, _) = session.payload(&Answer::Pass, &request);
        let after = session.answer(request.id, seat(request.player), &payload).ok().unwrap();
        assert_eq!(after["Requests"][0]["Seat"], 2, "South is asked: {after}");
        assert!(request_objects(&session.pending_request().unwrap()).contains(&bolt), "South's question names the Bolt");
        for (seat, known) in [("1", true), ("2", false)] {
            let handle = json!(session.handles[seat.parse::<usize>().unwrap() - 1].existing(bolt));
            let object = object_in(&after, seat, &handle);
            assert_eq!(object["FaceDown"], true, "seat {seat}: {object}");
            assert_eq!(object["Known"], known, "seat {seat}: {object}");
            assert_eq!(object["FaceDownName"], if known { "Lightning Bolt" } else { "" }, "seat {seat}: {object}");
        }
    }

    /// Created events and object views publish the actual characteristic name, not the token definition's name
    /// (CR 111.4, 612.2a, 707.2). The existing scenarios force changed creating text, copies, and an explicit name.
    #[test]
    fn token_names_in_events_and_views_match_the_created_characteristics() {
        for (name, text, token, count) in [
            ("compound-name", include_str!("../../../scenarios/compound-token-name-follows-text-changing-its-creating-spell.cantrip"), "Tentacle Soldier Token", 1),
            ("compound-copy", include_str!("../../../scenarios/compound-token-name-copy-keeps-creating-text-not-later-subtype.cantrip"), "Tentacle Soldier Token", 3),
            ("explicit-name", include_str!("../../../scenarios/explicit-token-name-stays-literal-when-creating-types-change.cantrip"), "Ajani's Pridemate", 1),
        ] {
            let mut session = Session::scenario(text, name, Vec::new(), &[]).ok().unwrap();
            let step = session.step();
            assert_eq!(step["Scenario"]["Verdict"]["Passed"], true, "{name}: {step}");
            for seat in ["1", "2"] {
                let events = of_type(step["Events"][seat].as_array().unwrap(), "TokenCreatedEvent");
                assert_eq!(events.len(), count, "{name}: seat {seat}");
                assert!(events.iter().all(|e| e["Name"] == token), "{name}: {events:?}");
                let objects = step["Views"][seat]["Objects"].as_array().unwrap();
                assert_eq!(objects.iter().filter(|o| o["Name"] == token && o["Kind"] == "Token").count(), count, "{name}: seat {seat}");
            }
        }
    }

    /// `CheckPayable` names the options of each priority that look payable (`looks_payable`): those its prompt says are
    /// `affordable`, by their option ids, as lands are played.
    #[test]
    fn check_payable_names_the_options_that_look_payable() {
        let mut session = Session::new(deal(&["Llanowar Elves"], "Forest", 19)).ok().unwrap();
        let mut step = session.step();
        let mut checked = 0;
        for _ in 0..200 {
            let r = &step["Requests"][0];
            let prompt: PromptPayload = serde_json::from_value(r["Prompt"].clone()).unwrap();
            let (id, seat) = (r["RequestId"].as_u64().unwrap() as u32, r["Seat"].as_i64().unwrap() as i32);
            let answer = match prompt {
                PromptPayload::PriorityPromptMessage(p) => {
                    let payable = session.check_payable(id, seat).ok().unwrap();
                    let said: Vec<i32> = p.options.iter().filter(|o| o.affordable).map(|o| o.option_id).collect();
                    assert_eq!(payable["Payable"], json!(said));
                    checked += 1;
                    match p.options.iter().find(|o| o.kind == ActionKindView::PlayLand) {
                        Some(land) => AnswerPayload::TakeActionAnswer(TakeActionAnswer::take(land)),
                        None => AnswerPayload::PassAnswer(PassAnswer {}),
                    }
                }
                other => other.default_answer(),
            };
            step = session.answer(id, seat, &answer).ok().unwrap();
        }
        assert!(checked > 20, "priorities were checked: {checked}");
    }

    /// A mana ability is taken back: the game returns to before it, the land untapped and its mana gone, and nothing
    /// more is offered to take back. One that finishes paying for a spell is not offered: the spell is cast.
    #[test]
    fn a_mana_ability_is_taken_back() {
        let mut session = Session::new(deal(&["Llanowar Elves"], "Forest", 19)).ok().unwrap();
        let mut step = session.step();
        let mut allow_cast = true;
        let request = |step: &Value| {
            let r = &step["Requests"][0];
            let prompt: PromptPayload = serde_json::from_value(r["Prompt"].clone()).unwrap();
            (r["RequestId"].as_u64().unwrap() as u32, r["Seat"].as_i64().unwrap() as i32, prompt)
        };
        let options = |prompt: &PromptPayload| match prompt {
            PromptPayload::PriorityPromptMessage(p) => p.options.clone(),
            PromptPayload::PayCostsPromptMessage(p) => p.options.clone(),
            _ => Vec::new(),
        };
        let mana = |prompt: &PromptPayload| options(prompt).into_iter().find(|o| o.kind == ActionKindView::ActivateAbility && !o.produces.is_empty());
        let undo = |prompt: &PromptPayload| options(prompt).into_iter().find(|o| o.kind == ActionKindView::UndoManaAbility);
        let take = |o: &ActionOptionMessage| AnswerPayload::TakeActionAnswer(TakeActionAnswer::take(o));
        let mut taken_back = false;
        for _ in 0..2_000 {
            let (id, seat, prompt) = request(&step);
            if !taken_back
                && matches!(prompt, PromptPayload::PriorityPromptMessage(_))
                && let Some(forest) = mana(&prompt)
            {
                let tapped = session.answer(id, seat, &take(&forest)).ok().unwrap();
                let (id, seat, prompt) = request(&tapped);
                assert!(mana(&prompt).is_none(), "the Forest is tapped: {prompt:?}");
                let green = |step: &Value| step["Views"]["1"]["Players"].as_array().unwrap().iter().map(|p| p["Mana"][4].as_i64().unwrap()).sum::<i64>();
                assert_eq!(green(&tapped), 1, "the Forest's mana is in the pool");
                let back = undo(&prompt).expect("Undo is offered");
                assert_eq!(back.source, forest.source, "on the Forest");

                step = session.answer(id, seat, &take(&back)).ok().unwrap();
                let (_, _, prompt) = request(&step);
                assert_eq!(mana(&prompt).map(|o| o.source), Some(forest.source), "the Forest is untapped");
                assert!(undo(&prompt).is_none(), "nothing more to take back");
                let pools: Vec<&Value> = step["Views"]["1"]["Players"].as_array().unwrap().iter().map(|p| &p["Mana"]).collect();
                assert!(pools.iter().all(|pool| pool.as_array().unwrap().iter().all(|n| n == 0)), "its mana is gone: {pools:?}");
                taken_back = true;
                continue;
            }
            if let PromptPayload::PayCostsPromptMessage(_) = &prompt
                && let Some(forest) = mana(&prompt)
            {
                step = session.answer(id, seat, &take(&forest)).ok().unwrap();
                let (_, _, prompt) = request(&step);
                assert!(undo(&prompt).is_none(), "the spell is cast, and its mana not taken back: {prompt:?}");
                assert!(taken_back);
                return;
            }
            let answer = choose(&prompt, &mut allow_cast);
            step = match session.answer(id, seat, &answer) {
                Ok(step) => step,
                Err(_) => session.answer(id, seat, &prompt.default_answer()).ok().expect("the default answer is taken"),
            };
        }
        panic!("Llanowar Elves was never paid for");
    }

    #[test]
    fn a_paid_mana_ability_retracts_all_its_intermediate_events_when_undone() {
        let text = include_str!("../../../scenarios/crystal-grotto-paid-from-the-pool-is-taken-back-and-so-is-the-island-that-paid-it.cantrip");
        let mut session = Session::scenario(text, "grotto-undo", Vec::new(), &[1]).ok().unwrap();
        let mut step = session.step();
        let mut retracted = false;
        let mut activation_sequences = std::collections::BTreeSet::new();
        for _ in 0..200 {
            if let Some(passed) = step["Scenario"]["Verdict"]["Passed"].as_bool() {
                assert!(passed, "{step}");
                assert!(retracted, "taking back the activation retracts its published events");
                return;
            }
            let expected = &step["Scenario"]["Expected"];
            let req = &step["Requests"][0];
            let id = req["RequestId"].as_u64().unwrap() as u32;
            let seat = req["Seat"].as_i64().unwrap() as i32;
            let line = expected["Line"].as_str().unwrap_or("").to_string();
            let is_undo = expected["Undo"] == true;
            let payload = if is_undo {
                let option = options_of(&step).into_iter().find(|o| o.kind == ActionKindView::UndoManaAbility).unwrap_or_else(|| panic!("undo offered: {step}"));
                AnswerPayload::TakeActionAnswer(TakeActionAnswer::take(&option))
            } else {
                serde_json::from_value(expected["Answer"].clone()).unwrap()
            };
            step = session.answer(id, seat, &payload).ok().unwrap();
            let events = step["Events"]["1"].as_array().unwrap();
            if line.contains("Bot1.Battlefield.Crystal Grotto.Activate") || line.contains("Bot1.Choose(Pay mana)") {
                activation_sequences.extend(events.iter().filter_map(|event| event["Sequence"].as_i64()));
            }
            if is_undo && !retracted {
                let undo = events.iter().find(|event| event["$type"] == "EventsRetractedEvent").expect("retraction event");
                let sequences: std::collections::BTreeSet<i64> = undo["Sequences"].as_array().unwrap().iter().filter_map(Value::as_i64).collect();
                assert!(!activation_sequences.is_empty(), "activation published events");
                assert!(activation_sequences.is_subset(&sequences), "all activation events were retracted: {activation_sequences:?} vs {sequences:?}");
                retracted = true;
            }
        }
        panic!("scenario did not finish: {step}");
    }

    /// Plays on until seat 1 may activate a mana ability of the permanent named `name` with priority, activates it for
    /// green, and returns that option and the step after it.
    fn activate_mana_of(session: &mut Session, name: &str) -> (ActionOptionMessage, Value) {
        let mut step = session.step();
        let mut allow_cast = true;
        for _ in 0..2_000 {
            let r = &step["Requests"][0];
            assert!(!r.is_null(), "{name}'s mana ability was never offered before the game ended");
            let prompt: PromptPayload = serde_json::from_value(r["Prompt"].clone()).unwrap();
            let (id, seat) = (r["RequestId"].as_u64().unwrap() as u32, r["Seat"].as_i64().unwrap() as i32);
            let named = |h: ViewHandle| step["Views"]["1"]["Objects"].as_array().unwrap().iter().any(|o| o["Handle"] == json!(h) && o["Name"] == name);
            if seat == 1
                && let PromptPayload::PriorityPromptMessage(p) = &prompt
                && let Some(mana) = p.options.iter().find(|o| o.affordable && AutoMana::is(o) && named(o.source))
            {
                let mut answer = TakeActionAnswer::take(mana);
                answer.color = mana.color_choices.contains(&ColorView::Green).then_some(ColorView::Green);
                let mut after = session.answer(id, seat, &AnswerPayload::TakeActionAnswer(answer)).ok().unwrap();
                for _ in 0..100 {
                    let r = &after["Requests"][0];
                    let prompt: PromptPayload = serde_json::from_value(r["Prompt"].clone()).unwrap();
                    if matches!(prompt, PromptPayload::PriorityPromptMessage(_)) { return (mana.clone(), after); }
                    let (id, seat) = (r["RequestId"].as_u64().unwrap() as u32, r["Seat"].as_i64().unwrap() as i32);
                    let answer = choose(&prompt, &mut allow_cast);
                    after = session.answer(id, seat, &answer).unwrap_or_else(|e| panic!("{name}: {prompt:?}: {}", e.detail));
                }
                panic!("{name}'s activation did not finish");
            }
            let answer = match &prompt {
                PromptPayload::MayPromptMessage(_) if seat == 1 => AnswerPayload::MayChosenAnswer(MayChosenAnswer { accept: true }),
                _ => choose(&prompt, &mut allow_cast),
            };
            step = match session.answer(id, seat, &answer) {
                Ok(step) => step,
                Err(_) => session.answer(id, seat, &prompt.default_answer()).ok().expect("the default answer is taken"),
            };
        }
        panic!("{name}'s mana ability was never offered");
    }

    struct AutoMana;
    impl AutoMana {
        fn is(o: &ActionOptionMessage) -> bool {
            o.kind == ActionKindView::ActivateAbility && (!o.produces.is_empty() || o.produces_of_any_one_color > 0)
        }
    }

    /// Activates `name`'s mana ability and takes it back: offered, its green gone after, and the permanent on the
    /// battlefield under the handle it had, its ability offered again.
    fn takes_back(top: &[&str], filler: &str, name: &str) {
        let mut session = Session::new(deal(top, filler, 20 - top.len())).ok().unwrap();
        let (used, after) = activate_mana_of(&mut session, name);
        assert_eq!(green_in_pool(&after), 1, "{name}: its mana is in the pool");
        let undo = options_of(&after).into_iter().find(|o| o.kind == ActionKindView::UndoManaAbility).unwrap_or_else(|| panic!("{name}: Undo is offered"));
        assert_eq!(undo.source, used.source, "{name}: on it");

        let r = &after["Requests"][0];
        let (id, seat) = (r["RequestId"].as_u64().unwrap() as u32, r["Seat"].as_i64().unwrap() as i32);
        let undone = session.answer(id, seat, &AnswerPayload::TakeActionAnswer(TakeActionAnswer::take(&undo))).ok().unwrap();
        assert_eq!(green_in_pool(&undone), 0, "{name}: its mana is gone");
        assert_eq!(zone_of(&undone, used.source), json!("Battlefield"), "{name}: back, under the handle it had");
        assert!(options_of(&undone).iter().any(|o| o.source == used.source && AutoMana::is(o)), "{name}: and can be used again");
        assert!(!options_of(&undone).iter().any(|o| o.kind == ActionKindView::UndoManaAbility), "{name}: nothing more to take back");
    }

    #[test]
    fn sacrificed_and_spent_mana_artifacts_are_taken_back() {
        takes_back(&["Lotus Petal"], "Forest", "Lotus Petal");
        takes_back(&["Pentad Prism"], "Forest", "Pentad Prism");
        // Generous Plunderer makes the Treasure in its controller's upkeep.
        takes_back(&["Generous Plunderer"], "Mountain", "Treasure Token");
    }

    /// Chromatic Star is not taken back: going to the graveyard, it draws a card.
    #[test]
    fn chromatic_star_is_not_taken_back() {
        let mut session = Session::new(deal(&["Chromatic Star"], "Forest", 19)).ok().unwrap();
        let (_, mut step) = activate_mana_of(&mut session, "Chromatic Star");
        // Its {1} is paid with a Forest; until then nothing has happened, and the activation may be taken back.
        let mut allow_cast = false;
        loop {
            let r = &step["Requests"][0];
            let prompt: PromptPayload = serde_json::from_value(r["Prompt"].clone()).unwrap();
            if !matches!(prompt, PromptPayload::PayCostsPromptMessage(_)) {
                break;
            }
            let (id, seat) = (r["RequestId"].as_u64().unwrap() as u32, r["Seat"].as_i64().unwrap() as i32);
            step = session.answer(id, seat, &choose(&prompt, &mut allow_cast)).ok().unwrap();
        }
        assert_eq!(green_in_pool(&step), 1, "the Star's mana");
        assert!(!options_of(&step).iter().any(|o| o.kind == ActionKindView::UndoManaAbility), "no Undo");
    }

    /// A preparation card's prepare spell is printed on it (CR 723.2a): its view carries it, as printed, for the client to
    /// hold up beside the card as it does a double-faced card's back; a card with none carries none.
    #[test]
    fn a_preparation_card_shows_its_prepare_spell() {
        let mut session = Session::new(deal(&["Emeritus of Abundance"], "Forest", 30)).ok().unwrap();
        let mine = session.view(1).ok().unwrap();
        let emeritus = mine.objects.iter().find(|o| o.name == "Emeritus of Abundance").unwrap();
        let spell = emeritus.prepare_spell.as_deref().unwrap();
        assert_eq!(spell.name, "Regrowth");
        assert_eq!(spell.oracle_text, "Return target card from your graveyard to your hand.");
        assert!(mine.objects.iter().filter(|o| o.name == "Forest").all(|o| o.prepare_spell.is_none()));
    }

    /// A seat's sideboard is the cards it owns outside the game (CR 400.11a): its owner sees what is in it, the other seat
    /// only how many, and neither sees the other's cards among the objects of the view.
    #[test]
    fn a_sideboard_is_shown_to_its_owner_alone() {
        let mut dealt = deal(&[], "Island", 20);
        dealt.seats[0].2 = vec!["Lightning Bolt".into(), "Counterspell".into()];
        let mut session = Session::new(dealt).ok().unwrap();
        let sideboard = |view: &PlayerView, owner: i32| {
            view.zones.iter().find(|z| z.kind == Some(ZoneKindView::Sideboard) && z.owner == owner).cloned().unwrap()
        };
        let names = |view: &PlayerView, zone: &ZoneView| -> Vec<String> {
            zone.contents.iter().map(|h| view.objects.iter().find(|o| o.handle == *h).unwrap().name.clone()).collect()
        };
        let mine = session.view(1).ok().unwrap();
        let shown = sideboard(&mine, 1);
        assert!(shown.contents_visible);
        assert_eq!(names(&mine, &shown), ["Lightning Bolt", "Counterspell"]);
        let theirs = session.view(2).ok().unwrap();
        let hidden = sideboard(&theirs, 1);
        assert_eq!(hidden.count, 2);
        assert!(!hidden.contents_visible && hidden.contents.is_empty());
        assert!(!theirs.objects.iter().any(|o| o.name == "Lightning Bolt" || o.name == "Counterspell"));
        assert_eq!(sideboard(&theirs, 2).count, 0);
    }

    /// Companion (CR 103.2b, 702.139a, 116.2g): North chose Lurrus of the Dream-Den as its companion at deck building, and
    /// its deck - a Black Lotus and Islands - fulfils its condition, so it is revealed before the game with nothing asked: South
    /// sees it in North's sideboard, alone of it. Once the Lotus is out North's `TakeCompanion` for {3} looks payable, and taking
    /// it puts Lurrus into North's hand; it is offered no more.
    #[test]
    fn a_revealed_companion_is_shown_to_both_seats_and_taken_for_three() {
        let mut dealt = deal(&["Black Lotus"], "Island", 30);
        dealt.seats[0].2 = vec!["Lightning Bolt".into()];
        dealt.companions = vec![Some("Lurrus of the Dream-Den".into())];
        let mut session = Session::new(dealt).ok().unwrap();
        let sideboard = |view: &PlayerView| view.zones.iter().find(|z| z.kind == Some(ZoneKindView::Sideboard) && z.owner == 1).cloned().unwrap();
        let name_of = |view: &PlayerView, h: ViewHandle| view.objects.iter().find(|o| o.handle == h).map(|o| o.name.clone());
        let mut step = session.step();
        let (mut taken, mut allow_cast) = (false, true);
        for _ in 0..200 {
            let r = &step["Requests"][0];
            let prompt: PromptPayload = serde_json::from_value(r["Prompt"].clone()).unwrap();
            let (id, seat) = (r["RequestId"].as_u64().unwrap() as u32, r["Seat"].as_i64().unwrap() as i32);
            assert!(!matches!(prompt, PromptPayload::ChooseCardsPromptMessage(_)), "nothing is asked of a companion");
            let answer = match &prompt {
                PromptPayload::PriorityPromptMessage(p) if seat == 1 && p.options.iter().any(|o| o.kind == ActionKindView::TakeCompanion && o.affordable) => {
                    assert!(!taken, "offered only once");
                    let take = p.options.iter().find(|o| o.kind == ActionKindView::TakeCompanion).unwrap();
                    assert_eq!(take.description, "{3}: Put Lurrus of the Dream-Den in hand.");
                    // South sees the revealed card in North's sideboard, and nothing else of it.
                    let south = session.view(2).ok().unwrap();
                    let theirs = sideboard(&south);
                    assert_eq!((theirs.count, theirs.contents_visible), (2, false));
                    assert_eq!(theirs.contents.iter().map(|&h| name_of(&south, h)).collect::<Vec<_>>(), [Some("Lurrus of the Dream-Den".to_string())]);
                    assert!(!south.objects.iter().any(|o| o.name == "Lightning Bolt"));
                    taken = true;
                    AnswerPayload::TakeActionAnswer(TakeActionAnswer::take(take))
                }
                PromptPayload::PriorityPromptMessage(_) if taken && seat == 1 => break,
                // The {3} is paid with the Lotus's three mana.
                PromptPayload::PayCostsPromptMessage(p) if taken && let Some(lotus) = p.options.iter().find(|o| o.produces_of_any_one_color == 3) => {
                    let mut answer = TakeActionAnswer::take(lotus);
                    answer.color = Some(ColorView::Blue);
                    AnswerPayload::TakeActionAnswer(answer)
                }
                _ => choose(&prompt, &mut allow_cast),
            };
            step = match session.answer(id, seat, &answer) {
                Ok(step) => step,
                Err(_) => session.answer(id, seat, &prompt.default_answer()).ok().expect("the default answer is taken"),
            };
        }
        assert!(taken, "the companion was never offered");
        let north = session.view(1).ok().unwrap();
        let hand = north.zones.iter().find(|z| z.kind == Some(ZoneKindView::Hand) && z.owner == 1).unwrap();
        assert!(hand.contents.iter().any(|&h| name_of(&north, h).as_deref() == Some("Lurrus of the Dream-Den")), "in North's hand");
        assert_eq!(sideboard(&north).count, 1, "the Lightning Bolt is left outside the game");
        let south = session.view(2).ok().unwrap();
        assert!(sideboard(&south).contents.is_empty(), "nothing of North's sideboard is shown any more");
    }

    /// A companion whose condition the deck does not fulfil - a Lurrus of the deck's own is a permanent card with mana value
    /// 3 - is not revealed (CR 103.2b): South sees North's sideboard closed with nothing in it, and North is never offered it.
    #[test]
    fn an_unfulfilled_companion_is_a_hidden_sideboard_card() {
        let mut dealt = deal(&["Black Lotus", "Lurrus of the Dream-Den"], "Island", 30);
        dealt.companions = vec![Some("Lurrus of the Dream-Den".into())];
        let mut session = Session::new(dealt).ok().unwrap();
        let south = session.view(2).ok().unwrap();
        let theirs = south.zones.iter().find(|z| z.kind == Some(ZoneKindView::Sideboard) && z.owner == 1).unwrap();
        assert_eq!((theirs.count, theirs.contents.len()), (1, 0));
        assert!(!south.objects.iter().any(|o| o.name == "Lurrus of the Dream-Den" && o.zone == Some(ZoneKindView::Sideboard)));
        let step = session.step();
        assert!(!options_of(&step).iter().any(|o| o.kind == ActionKindView::TakeCompanion));
    }

    /// The server's question before it deals a deck with a companion (CR 702.139a): which cards with companion in the sideboard the deck fulfils the condition
    /// of, judged by the cards' own conditions. A Lightning Bolt has no companion and is not listed; a deck of Islands fulfils
    /// Lurrus of the Dream-Den's, one with a Lurrus of its own (a permanent card with mana value 3) does not.
    #[test]
    fn the_server_is_told_which_companions_a_deck_fulfils() {
        let islands = |extra: &[&str]| extra.iter().map(|c| c.to_string()).chain(std::iter::repeat_n("Island".to_string(), 60)).collect::<Vec<_>>();
        let sideboard = vec!["Lightning Bolt".to_string(), "Lurrus of the Dream-Den".to_string()];
        let lurrus = |fulfilled| vec![CompanionCheckView { card: "Lurrus of the Dream-Den".into(), fulfilled }];
        assert_eq!(companions(&islands(&[]), &sideboard, 60).ok().unwrap(), lurrus(true));
        assert_eq!(companions(&islands(&["Lurrus of the Dream-Den"]), &sideboard, 60).ok().unwrap(), lurrus(false));
        assert!(companions(&islands(&[]), &["No Such Card".to_string()], 60).is_err());
        // Yorion, Sky Nomad's condition names the minimum deck size: eighty cards are twenty more than Constructed's sixty, and
        // never twenty more than Commander's hundred.
        let yorion = |fulfilled| vec![CompanionCheckView { card: "Yorion, Sky Nomad".into(), fulfilled }];
        let eighty = islands(&[]).into_iter().chain(std::iter::repeat_n("Island".to_string(), 20)).collect::<Vec<_>>();
        assert_eq!(companions(&eighty, &["Yorion, Sky Nomad".to_string()], 60).ok().unwrap(), yorion(true));
        assert_eq!(companions(&eighty[1..], &["Yorion, Sky Nomad".to_string()], 60).ok().unwrap(), yorion(false));
        assert_eq!(companions(&eighty, &["Yorion, Sky Nomad".to_string()], 100).ok().unwrap(), yorion(false));
    }

    /// A sideboard naming a card the engine does not have refuses the deal, as a deck naming one does: a card that brings a
    /// card in from outside the game chooses among the whole sideboard (CR 400.11a).
    #[test]
    fn a_sideboard_card_the_engine_does_not_have_refuses_the_deal() {
        let mut dealt = deal(&[], "Island", 20);
        dealt.seats[1].2 = vec!["No Such Card".into(), "Shock".into()];
        let refused = Session::new(dealt).err().unwrap();
        assert!(refused.detail.contains("sideboard names No Such Card"), "{}", refused.detail);
    }

    fn options_of(step: &Value) -> Vec<ActionOptionMessage> {
        match serde_json::from_value::<PromptPayload>(step["Requests"][0]["Prompt"].clone()).unwrap() {
            PromptPayload::PriorityPromptMessage(p) => p.options,
            PromptPayload::PayCostsPromptMessage(p) => p.options,
            _ => Vec::new(),
        }
    }

    fn zone_of(step: &Value, handle: ViewHandle) -> Value {
        step["Views"]["1"]["Objects"].as_array().unwrap().iter().find(|o| o["Handle"] == json!(handle)).map_or(Value::Null, |o| o["Zone"].clone())
    }

    fn green_in_pool(step: &Value) -> i64 {
        step["Views"]["1"]["Players"].as_array().unwrap().iter().map(|p| p["Mana"][4].as_i64().unwrap()).sum()
    }

    /// Black Lotus is taken back: sacrificed, it is on the battlefield again under the handle it had, its mana gone.
    #[test]
    fn a_sacrificed_black_lotus_is_taken_back() {
        let mut session = Session::new(deal(&["Black Lotus"], "Forest", 19)).ok().unwrap();
        let (lotus, after) = activate_mana_of(&mut session, "Black Lotus");
        assert_eq!(green_in_pool(&after), 3);
        assert_ne!(zone_of(&after, lotus.source), json!("Battlefield"), "sacrificed");
        let undo = options_of(&after).into_iter().find(|o| o.kind == ActionKindView::UndoManaAbility).expect("Undo is offered");

        let r = &after["Requests"][0];
        let (id, seat) = (r["RequestId"].as_u64().unwrap() as u32, r["Seat"].as_i64().unwrap() as i32);
        let undone = session.answer(id, seat, &AnswerPayload::TakeActionAnswer(TakeActionAnswer::take(&undo))).ok().unwrap();
        assert_eq!(green_in_pool(&undone), 0, "its mana is gone");
        assert_eq!(zone_of(&undone, lotus.source), json!("Battlefield"), "back, under the handle it had");
        assert!(options_of(&undone).iter().any(|o| o.source == lotus.source && o.produces_of_any_one_color == 3), "and can be used again");
    }

    /// Lion's Eye Diamond is never taken back: its cost discards the hand, and what was in it has been seen.
    #[test]
    fn lions_eye_diamond_is_not_taken_back() {
        let mut session = Session::new(deal(&["Lion's Eye Diamond"], "Forest", 19)).ok().unwrap();
        let (_, after) = activate_mana_of(&mut session, "Lion's Eye Diamond");
        assert_eq!(green_in_pool(&after), 3);
        assert!(!options_of(&after).iter().any(|o| o.kind == ActionKindView::UndoManaAbility), "no Undo");
    }

    /// A mana ability whose cost is its own {T} names no permanent to tap: `Tap` is for a tap cost paid by a permanent
    /// of the player's choosing, and the client asks for one on the board when it is set - a Forest or a Gleemox
    /// clicked to pay for a spell would ask which permanent to tap, offering only itself.
    #[test]
    fn a_mana_ability_tapping_itself_names_no_permanent_to_tap() {
        let mut session = Session::new(deal(&["Gleemox", "Llanowar Elves"], "Forest", 18)).ok().unwrap();
        let mut step = session.step();
        let mut allow_cast = true;
        let mut checked = 0;
        for _ in 0..2_000 {
            let request = &step["Requests"][0];
            let prompt: PromptPayload = serde_json::from_value(request["Prompt"].clone()).unwrap();
            if let PromptPayload::PayCostsPromptMessage(p) = &prompt {
                for o in p.options.iter().filter(|o| o.kind == ActionKindView::ActivateAbility && !o.produces.is_empty() || o.produces_of_any_one_color > 0) {
                    assert_eq!(o.tap, None, "{}", o.description);
                    checked += 1;
                }
                if checked >= 2 {
                    return;
                }
            }
            let (id, seat) = (request["RequestId"].as_u64().unwrap() as u32, request["Seat"].as_i64().unwrap() as i32);
            let answer = choose(&prompt, &mut allow_cast);
            step = match session.answer(id, seat, &answer) {
                Ok(step) => step,
                Err(_) => session.answer(id, seat, &prompt.default_answer()).ok().expect("the default answer is taken"),
            };
        }
        panic!("no cost was paid with both mana sources on offer");
    }

    #[test]
    fn a_forced_coin_flip_reaches_every_seat() {
        for (face, won) in [(1u8, true), (2, false)] {
            let mut session = Session::new(deal(&["Mana Crypt"], "Plains", 19)).ok().unwrap();
            session.game.state.force_rolls(&[face]);
            let heard = play_until(&mut session, |events| !of_type(events, "CoinFlippedEvent").is_empty());
            for seat in ["1", "2"] {
                let flips = of_type(&heard[seat], "CoinFlippedEvent");
                assert_eq!(flips.len(), 1, "seat {seat}");
                assert_eq!((flips[0]["Player"].as_i64(), flips[0]["Won"].as_bool()), (Some(1), Some(won)), "seat {seat}");
            }
        }
    }

    /// What an ability did is the entries from its `First` up to its resolution, and nothing it did not make: Mana
    /// Crypt's trigger flipped a coin and took life, and the step, the draw and the trigger itself came before it.
    #[test]
    fn a_resolved_ability_owns_only_the_entries_its_effect_made() {
        let mut session = Session::new(deal(&["Mana Crypt"], "Plains", 19)).ok().unwrap();
        session.game.state.force_rolls(&[2]);
        let heard = play_until(&mut session, |events| {
            let flipped = events.iter().position(|e| e["$type"] == "CoinFlippedEvent");
            flipped.is_some_and(|at| events[at..].iter().any(|e| e["$type"] == "AbilityResolvedEvent"))
        });
        for seat in ["1", "2"] {
            let events = &heard[seat];
            let resolved = events.iter().find(|e| e["$type"] == "AbilityResolvedEvent").unwrap();
            let (first, at) = (resolved["First"].as_u64().unwrap(), resolved["Sequence"].as_u64().unwrap());
            let made: Vec<&str> = events
                .iter()
                .filter(|e| (first..at).contains(&e["Sequence"].as_u64().unwrap()))
                .map(|e| e["$type"].as_str().unwrap())
                .collect();
            assert_eq!(made, ["CoinFlippedEvent", "LifeChangedEvent"], "seat {seat}");
        }
    }

    #[test]
    fn a_forced_die_roll_reaches_every_seat() {
        let top = ["Mox Ruby", "Mox Pearl", "Mox Jet", "Sol Ring", "Comet, Stellar Pup"];
        let mut session = Session::new(deal(&top, "Island", 20)).ok().unwrap();
        session.game.state.force_rolls(&[2]);
        let heard = play_until(&mut session, |events| !of_type(events, "DieRolledEvent").is_empty());
        for seat in ["1", "2"] {
            let rolls = of_type(&heard[seat], "DieRolledEvent");
            assert_eq!(rolls.len(), 1, "seat {seat}");
            assert_eq!((rolls[0]["Player"].as_i64(), rolls[0]["Sides"].as_i64(), rolls[0]["Result"].as_i64()), (Some(1), Some(6), Some(2)), "seat {seat}");
        }
    }

    /// A seat number no player of the game has is no seat: a view, a concession and a win asked for it are refused, never
    /// another seat's - 257 is not seat 1, whose hand that view would show (#3325) - nor the public's (256).
    #[test]
    fn a_seat_the_game_has_not_is_refused_for_a_view_a_concession_and_a_win() {
        let mut session = Session::new(deal(&["Lightning Bolt"], "Mountain", 19)).ok().unwrap();
        session.step();
        assert_eq!(session.view(1).ok().map(|v| v.viewer), Some(1));
        for seat in [0, -1, 3, 255, 256, 257, 258, i32::MIN, i32::MAX] {
            assert!(session.view(seat).is_err(), "a view for seat {seat}");
            assert!(session.concede(seat).is_err(), "seat {seat} conceding");
            assert!(session.end(Some(seat)).is_err(), "a win for seat {seat}");
        }
        assert!(!session.is_over());
    }

    /// A deal's first player or chooser that is no seat of the game is refused: seat 3 of two is not dealt (unshuffled, it
    /// went first and the engine failed on a player with no place), nor is 257 seat 1 or no one named.
    #[test]
    fn a_first_player_or_chooser_the_game_has_not_is_refused() {
        for shuffle in [false, true] {
            for seat in [0, -1, 3, 256, 257, i32::MAX] {
                for chooser in [false, true] {
                    let mut dealt = deal(&[], "Forest", 20);
                    dealt.shuffle = shuffle;
                    (dealt.first_player, dealt.chooser) = if chooser { (None, Some(seat)) } else { (Some(seat), None) };
                    let refused = Session::new(dealt).err().map(|r| r.code);
                    assert_eq!(refused, Some("InvalidSetup"),"seat {seat}, chooser {chooser}, shuffled {shuffle}");
                }
            }
        }
        let mut dealt = deal(&[], "Forest", 20);
        dealt.first_player = Some(2);
        let mut session = Session::new(dealt).ok().unwrap();
        assert_eq!(session.step()["Requests"][0]["Seat"], 2, "seat 2 goes first");
    }

    /// A scenario's driven seat that is no seat of it is refused, never dropped (its questions left to the script): 257 is not
    /// seat 1, nor 4 a seat of this scenario's three.
    #[test]
    fn a_driven_seat_the_scenario_has_not_is_refused() {
        let text = include_str!("../../../scenarios/benjamin-sisko-besieged-reveals-only-your-current-top-to-every-opponent.cantrip");
        for seat in [0, -1, 4, 256, 257, i32::MIN] {
            let refused = Session::scenario(text, "driven", Vec::new(), &[1, seat]).err().map(|r| r.code);
            assert_eq!(refused, Some("InvalidSetup"), "seat {seat}");
        }
        let Ok(session) = Session::scenario(text, "driven", Vec::new(), &[1, 3]) else { panic!("seats 1 and 3 are driven") };
        assert_eq!(session.scenario.as_ref().map(|s| s.driven.clone()), Some(vec![PlayerId(0), PlayerId(2)]));
    }
}
