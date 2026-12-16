# The rules engine: design

Status 2026-10-15. The engine is Rust, the Cargo workspace at the repository root (`Cargo.toml`, `crates/`). Every card
in content is ported (841 cards); 1253 of the 1257 scenarios in `scenarios/` pass and none fails (the other four name
cards that are not in content). It answers in about 5 us per decision, against the old C# engine's 261 us. The server
plays every game on it, through `IRulesHost`, and the C# engine is gone. Next is step 6 of the plan: Python bindings
and the AI work.

Card behavior is per-card code. Everything above the rules is C# under `dotnet/`: the server, events, the Discord
bot, the web client and the protocol. They reach the engine through `IRulesHost`, implemented by the
`cantrip-native-host` sidecar.

The reason for the rewrite is total compute. The AI work in [ai-player-design.md](ai-player-design.md) will run
millions of simulated games, most of them inside search. A rewrite is paid once; a slower engine is paid on every run.

## Goals

- **Throughput.** Steps per second, legal-move enumeration, and above all the cost of reaching another position, so
  that search can branch anywhere.
- **Branch anywhere.** Search can move to any decision, including a prompt in the middle of a resolution.
- **Per-card code.** A card's own conditions, values and sequencing stay in that card's code (CLAUDE.md, "bricks,
  and what is built with them"). Nothing about one card goes into a central switch.
- **Two ways in.** One is the server, through `IRulesHost`. The other is Python, in-process, for training: batches of
  games, step, branch, encode.

Not goals: compiling cards at runtime (cards are compiled with the engine); running the rules on a GPU (see the AI
design: rules diverge per card and the state has no fixed size); parsing Oracle text.

## What the C# engine cost

A read of the C# engine (2026-10-14) found five costs that came from its design, not its language, so a port that
kept the design would have kept them:

| Cost | Where it was |
| --- | --- |
| A full deep copy of the game on every batch of zone changes | `ZoneChanger.cs` (`StateGraph.Clone`, reflection-driven) |
| Every card's characteristics recomputed after almost any change, each recompute applying the layers twice to verify | `LayerEngine.cs` (`CharacteristicsCache`), invalidated from ~157 places |
| A paused game could not be copied: a prompt was a suspended `await` held in a delegate, so branching meant replaying the game from the start | `GameTask`, `GameEngine.Ask` |
| Strings at runtime: effect verbs and keywords were strings, `CardFilter.Parse` ran when an effect resolved | Engine, CardLibrary |
| State was a tree of reference objects in `Dictionary` and `List` | `GameState.cs` |

What it did well, and this engine keeps: full determinism (a seeded RNG in the state, shuffles and rolls recorded),
and self-play on every core in one process.

## Architecture

### Crates

| Crate | Holds |
| --- | --- |
| `cantrip-state` | the game state: the arena, its journalled write API, IDs, zones, the decision record, the generated subtypes. Plain data, no behavior. |
| `cantrip-rules` | the bricks: turn structure, priority, stack, targeting, layers, replacement ordering, triggers, state-based actions, combat, mana, costs, the game-log tree. |
| `cantrip-api` | the public surface card code is written against: `Game` and `Query`, card definitions, the event history, the request kinds. The only engine crate card code may depend on. |
| `cantrip-mechanics` | shared mechanics: parameterised recipes printed cards share, and the shared history questions. Depends on `cantrip-api` only. |
| `cantrip-cards` | the cards, one file each in `src/cards/`; its build script registers every file. Depends on `cantrip-api` and `cantrip-mechanics` only. |
| `cantrip-oracle` | characteristics, generated from `content/*/cards/*.json` by its build script (below) |
| `cantrip-engine` | the card table and the engine's entry points, tying the rules to the cards |
| `cantrip-host` | the `cantrip-native-host` sidecar behind `IRulesHost`: JSON lines over stdio ([host-protocol.md](host-protocol.md)) |
| `cantrip-script` | the `.cantrip` scenario runner, and `corpus`, which runs the corpus and says how each went |
| `cantrip-bench` | the benchmark |

The `cards` profile (release code, incremental) is the card loop's: an edit to one card rebuilds in about a second
([adding-cards.md](adding-cards.md)). Python bindings (`cantrip-py`, PyO3) are step 6.

What a player does with priority, and paying for it, is cut by subsystem in `cantrip-rules/src` (payments are parts,
"Payments as parts" below):

| Module | Holds |
| --- | --- |
| `actions.rs` | the options at priority (`priority_options`), and taking one (`act`) |
| `lands.rs`, `activate.rs`, `special.rs` | playing a land, activating an ability, special actions |
| `permissions.rs`, `targets.rs` | what lets a card be played and what forbids it; the candidates for targets, and choosing them |
| `advice.rs` | what a prompt says of an action before it is taken: its cost, its words, the most its X could be |
| `cast/` | casting: `mod.rs` (the procedure), `as_cast.rs` (a card read as the spell it would be), `ways.rs`, `announce.rs`, `cost.rs`, `payable.rs` (whether some announcement could be paid for) |
| `pay/` | paying: `offer.rs` (whether a cost could be), `bans.rs` (what the rules forbid a part to take, and what life may be paid), `executor.rs` (the parts in the payer's order), `window.rs` (mana abilities), `mana.rs`, `resolution.rs` ("may pay", "unless pays") |
| `mana/` | the mana there could be: `yields.rs` (what an ability makes), `available.rs`, `search.rs` (whether it pays a cost), `unsure.rs` (whether the mana abilities activated while paying could change what a cost hangs on) |

### Layers: core, shared mechanics, cards

1. **Core (`cantrip-rules`): rules authority.** The Comprehensive Rules' procedures and the state they act on:
   turn structure and priority; the stack and the casting, activating and resolving procedures (601, 602, 608); the
   cost-payment framework, targeting and legality; zones, zone changes and new-object identity (400.7) with
   last-known information; the layer system with timestamps and dependencies (613); application of replacement and
   prevention effects (614-616); trigger collection and ordering (603); state-based actions (704); combat; mana;
   game end; hidden information; the game log.
2. **Shared mechanics (`cantrip-mechanics`): parameterised recipes.** Code that is the same across cards and differs
   only in their data: keyword actions (scry, surveil, mill, investigate, explore), keyword abilities that are
   ordinary abilities with parameters (cycling N, ward N), common effect shapes, and history questions more than one
   card asks. Admission: name a second printed card that would use it exactly as written, and the
   reason it must be decided in one place (a rules subtlety, how a fact is represented, real logic); a couple of lines
   combining pieces already shared stay in the cards.
3. **Cards (`cantrip-cards`): everything one card does alone.** Grist's repeating +1, Gollum's parity choice. Built
   from the public API and the shared mechanics, nothing else.

**The test for the core is "does it need rules authority", not "is it in the Comprehensive Rules".** Keyword
actions (701) and most keyword abilities (702) are in the rules, but most need nothing beyond the public API, so they
are shared mechanics. A keyword is core only when it changes a core procedure: trample changes damage assignment,
first strike adds a combat damage step, split second changes when players may act. Shared use is not a reason for
core ownership; needing rules authority is.

**The boundary is enforced by the compiler.** `cantrip-mechanics` and `cantrip-cards` depend on `cantrip-api` alone,
and Rust cannot reach another crate's private items, so card code cannot name the rules crate's internals.

### State: one arena, every write journalled

Search needs two things from the state: reaching another position must be cheap, and a change must be small enough to
store as a delta. The layout is chosen for those two and nothing else. It is not an entity-component system: a game
has a few hundred objects at most, and rules code touches a handful of them at a time in specific ways, so ECS's
strength, sweeping many similar entities every frame, buys nothing here.

- The state lives in a few contiguous buffers of plain data: object rows, zone lists, continuous effects, triggers,
  the agenda, the RNG. Everything refers to everything else by ID or offset.
- **Objects are IDs.** An ID indexes a row holding the object's card (an index into the immutable card table),
  counters, damage, status, controller, owner, zone, attachments and timestamps. An object that changes zones becomes
  a new object (CR 400.7) with a new ID; its last-known information is a frozen row.
  That row also keeps both directions of its combat relationships, in two spans of the journalled `members` arena
  (CR 608.2b,h, 113.7a). Each simultaneous departure is captured against the whole pre-removal graph. The public
  `Query::creatures_blocked_by` and `creatures_blocking` ask the current graph for a live source, and its frozen graph
  once it has left or phased out: Tinder Wall's sacrifice cost, Abu Ja'far's death ability and Ydwen Efreet's pending
  trigger need the same authority. IDs remain the exact old incarnations; a target's current legality is still the
  targeting procedure's. Earlier combat removal, phase-in and a new incarnation do not revive old current pairings.
  Reading this historical graph notifies the history watch; its arena offsets are excluded from loop identity just
  as event-history offsets are. Search-world rebinding preserves these public relationships while changing hidden
  characteristics. No new event category or per-card remembered state is involved.
- **Zones are ordered lists of IDs.** Continuous effects, pending and delayed triggers and replacement effects are
  compact records that name objects by ID and card behavior by function index.
- **Derived data is not state.** A cache of something computed from the state (the list of static-ability sources)
  is keyed on `GameState::epoch`, which moves on every write and every undo and never goes back. It needs no
  journalling and is ignored by equality and hashing.

The card table is shared and immutable, so it is never copied. A whole position copies in about 1 us
(`clone_with_journal` is the deep copy, the journal included).

**Every write goes through one journalled API.** Nothing mutates the state directly. Each write (move this object,
add this counter, tap this, push this frame) records an undo entry. An entry is 32 bytes (`Undo`): what it must keep
that is bigger than a list (an object's row, a frame, a player, the turn) is boxed, since a search's tree holds
millions of entries and most are a length or a place. The journal serves three purposes at once:

- **Moving through the game tree.** The journal's entries are what the game log's nodes hold (next section), so
  any position is reached from any other by undoing and redoing them.
- **Checkpoint and rollback** for anything that tries a move and takes it back.
- **Rollback for card code** (below): undoing an effect's mutations before it re-runs uses the same journal.

The RNG lives in the state. Every random event goes through it, so a game replays exactly.

### The game log is the search tree

The game is a tree of nodes, one per answer (`cantrip-rules/src/tree.rs`). The real game is one path from the root;
a search branch is a sibling path that shares everything above it.

- **A node holds the state writes its answer made** (the journal above). For the nodes on the working state's path
  they are the journal's own undo entries; a node off the path keeps only the entries that redo them, and its events.
  `Game::goto` moves the working state from one node to another as a checkout does: undo up to the common ancestor,
  each entry undone leaving the one that redoes it; redo down to the target, each entry redone journalling the one
  that undoes it again (its inverse where it is applied: `GameState::step_back`, `step_forward`). Nothing is kept
  twice, and nothing is copied on the way: applying an entry and making its inverse is one step that trades the
  value set for the one in the entry (`GameState::turn_back`). `Game::verify` holds the journal made again to the
  one written, entry by entry. An answer already given
  at a node is reused rather than played again. A move costs 4-9 us. **Search moves through the tree, never by
  copying the game.**
- **A search lets go of the lines it will not go back to.** Nodes are only ever added, but `Game::prune` frees what
  the nodes off the way to a given set of nodes hold, and takes them from their parents: a kept search tree re-rooted
  after an answer keeps only the lines under it (`cantrip_ai::search`). An answer that led to a node let go is played
  out again if it is given again, to the same position.
- **A working state is the quick reference.** The live game, and each search thread, holds one fully built state and
  moves it through the tree. A value lookup is a read of the working state, never a rebuild.
- **A search thread starts from `Game::fork_for_search`**: the working state, the journal back to the lowest mark
  a waiting frame needs (so a question asked mid-resolution or mid-payment can still be answered and taken back), and
  a tree of its own rooted at the current position, whose ids follow the real tree's. Going above its root panics.
  `Game::reseed` gives it its own generator.
- **A search's world is dealt on a fork's root** (`cantrip_ai::determinize`). The operations it uses are not
  journalled, since a re-run reverting to its frame's mark would undo them. They rewrite the journal tail's stored
  copies instead, as `reseed` does:
  - `GameState::rebind_hidden` and `Game::rebind_hidden` give a hidden object, and the hidden rows it became from,
    another card, and patch the `AbilityRef`s naming it in the stack, triggers and log;
  - `GameState::reorder_library` reorders a library, renaming the objects the tail's removals put back and keeping in
    place what the tail made (`zone_order_fixed`);
  - `GameState::restamp_hidden` resets a timestamp no event recorded;
  - `Game::ask_again` asks the waiting question again of the new cards.
- **An answer without stages redoes its run from the run's start**, so its node begins before the events the run
  recorded until it asked; the node keeps those events (`displaced`, a range of one arena the tree holds, so an answer
  allocates nothing for them) and gives them back when the game goes up to its parent.
- `CANTRIP_VERIFY=1` turns on the engine's own checks while it plays: every answer is round-tripped through the tree
  and the position it lands on is compared.

**The event history is the record the rules ask about the past** (`cantrip_api::history`, read with `q.history()`).

An entry replacement that sacrifices permanents uses `Game::sacrifice_as_enters`: it delegates the simultaneous action to the
ordinary sacrifice procedure and records only actual departing permanents with the entry's original identity and linked text
(CR 614.1c, 607.2). `History::sacrificed_as_entered` reads their last-known battlefield rows for the entry or its one resulting
battlefield incarnation (CR 400.7), without attaching a remembered count to the permanent. A stopped entry attempt closes its
records so a later attempt of the same object cannot inherit them. Wood Elemental re-evaluates the
land type named by its current text; Dracoplasm can read the sacrificed creatures' last-known power and toughness. The
history-only record creates no trigger and follows the existing game-tree undo/redo and search history.

Battlefield arrivals retain the player who put the object there in
`Event::ZoneChange::put_by` (CR 110.2a, 608.2c), independently of its entering
controller. Thelon's Chant and Tourach's Chant use this player. Existing zone-change
dispatch, batching and `Event::player()` meanings are unchanged; the separately
recorded `Entered` event still describes the entering controller and characteristics.
Default entry verbs use the actual acting/resolving player, including scoped
replacement and mana effects. Explicit named-player actions use
`put_onto_battlefield_by` or simultaneous `put_all_onto_battlefield_by`: each row
separately states its controller and actor. An instruction that puts some cards onto the battlefield and the rest into
their owners' hands ("put one onto the battlefield tapped and the other into your hand", Back for Seconds' "onto the
battlefield instead of putting it into your hand") is `put_onto_battlefield_and_into_hand`: one move
(`ops::put_onto_battlefield_into` with the hand moves alongside, as Goblin Welder's sacrifice is), so a "one or more cards
leave" ability sees it once (CR 101.4, 608.2c, 603.2c). Shared search/put recipes and existing
"each player puts/returns" callers name those players explicitly. A control-only
entry replacement preserves the actor; a replacement redirecting a move onto the
battlefield supplies its own instructed player. Tokens are put by their creator,
before any entry replacement changes control. A CR 610.3 one-shot return retains
the original effect's actor on its `ExileLink`, rather than inheriting a later spell
that makes the exiler leave. Non-entry moves and genuinely actorless rules/setup
events retain `None`; neither the active player nor entering controller substitutes
for an unknown actor. No new trigger point or observation tensor layout is added.
Every rules event since the game began is a `Record` (serial, turn, step, the active player, its cause, and the
`Event`), recorded after its triggers are collected and its replacements applied. Records name objects and copy
nothing out of them: what an object was is read from its row, frozen as it left, or its last-known snapshot. It is
also the last-known-information record for one-off mechanics. A question about the past ("life gained this turn",
"the first card drawn in its controller's draw step") is a query over it: written in the card's file when one card
asks it, moved to `cantrip_mechanics::history` when a second printed card asks it in the same words. The core only
records events; no per-turn counter answers a history question, the layers' included: a static ability's condition reads
the history through `LayerQuery::history` (below). A state that changes in place is recorded as it changes, so the
history can answer for it afterwards: a permanent entering face down is `EnteredFaceDown` (with its controller then) and
turning one face up is `TurnedFaceUp` (with the player who did it, CR 708.8), as the face-down status itself is gone
once it is turned up; a `Damage` record carries its source's controller and colors as it dealt the damage, which
neither a later change of control or color nor the source leaving can alter.

- **Causes are recorded.** Each event names what produced it, which serves explanations, debugging and the AI's
  features. It is also what "with this [object]" asks: a resolving ability's records name its source
  (`Cause::Ability`), gone or not, so Cyclopean Tomb's "a land that a mire counter was put onto with this artifact but
  that a mire counter has not been removed from with this artifact" reads the `CountersPut` and `CountersRemoved`
  records whose cause is an ability of that Tomb - its activated one, and its delayed one after it has died. Every
  counter that comes off an object is a `CountersRemoved` event, filed with those put on (`EventMask::COUNTERS`), with
  how many of the kind are left (`total`). Triggers are looked for as it is emitted (`counters::remove`), which is how
  the rules' "when the last [kind] counter is removed" abilities trigger however the counter came off: suspend's cast
  (CR 702.62a) and a Siege's defeat (CR 310.12b), real triggered abilities the layers give (`Keyword::Suspend` once
  layer 6 is done, a Siege as layer 6 begins), found as any ability of the object is - so one that has lost its
  abilities has none to trigger.
- **Visibility is derived, not stored.** Who knows what follows from the state and the log, provided every action
  that gives a player knowledge is an event: a reveal, a look at cards (`seen_by` on a face-down card), a search.
- **Narration, replay and training data are views of it.** "State before a decision, the options, the choice, the
  outcome" comes out of the tree with no extra instrumentation.

**Hidden information is the bot's problem, not the engine's.** The real game's path holds the true hidden state,
and a search must not read what its seat cannot know. Search expansion ignores what is hidden from the AI and
branches on categories with probabilities, carrying each probability into the node's cost; what that needs
(visibility, and the events that give a player knowledge) comes out of the log. See
[ai-player-design.md](ai-player-design.md).

### Decisions are data

The engine's interface is a step function, not a coroutine:

```text
start(setup)               -> Step
step(state, seat, answer)  -> Step
Step = Pending { requests } | Over { outcome }
```

Everything the engine is in the middle of lives in the state, as data: the agenda is a stack of frames (resolving
this stack entry, applying this zone-change batch, putting these triggers on the stack), and a pending prompt is a
frame waiting for an answer. There is no suspended Rust future, so a game waiting on a prompt is an ordinary value.

#### Card code that asks questions

Card code is ordinary straight-line code calling `g.ask(...)`. When it reaches a question with no answer yet, it
stops and the frame records the question. When the answer arrives, the effect runs again from its start, with the
answers so far replayed, and continues past the question. The mutations it made before the question are journalled
and rolled back before the re-run, and card code is deterministic, so this is exact. It costs about 0.2 us per
question over writing each card as explicit stages, which the spike measured, and keeps every card readable.

Every answer is checked against its question before the card sees it (`cantrip-rules/src/validate.rs`): a card that was
not offered, the wrong number, an over-budget total is refused and asked again, so a card's file reads the choice and
nothing else.

#### Selection rules

A pile separation (CR 700.3a, 700.3c-d; Fact or Fiction, Liliana of the Veil) uses `choose::select` with `ANY_NUMBER`: the chosen
objects form the first pile and the complement the second, either possibly empty. The later pile choice carries each
pile's members in `Label::Pile`, so `RequestKind::objects` shows the chooser those objects and the host names the contents
in the options. Separating a pile neither targets (CR 115.10a) nor moves its members (CR 700.3c).

A face-down pile and a face-up pile (Riddles in the Dark; `choose::separate_face_down_and_face_up`, `choose::face_down_or_face_up_pile`)
are separated with `Purpose::SeparateFaceDown`: the chosen objects are the face-down pile and the rest the face-up one. The later
choice between the piles carries the face-up pile's members in `Label::FaceUpPile`, which `RequestKind::objects` shows its chooser, and
only the number of cards the face-down pile holds in `Label::FaceDownPile`: the chooser may not look at them, so nothing of what they
are reaches its view.

A question that picks a set of cards - a choice of cards (`RequestKind::ChooseCards`) or a library search
(`RequestKind::SearchLibrary`) - carries its **selection rule** (`Selection`, `cantrip-state/src/decision.rs`): which sets
of its cards are an answer, as data. A rule is a `Count` (`Exactly(n)`, `UpTo(n)`, `AnyNumber`, `AsManyAsCan(n)` - fewer only
when nothing more may be added, a search with no quality to fail at, CR 701.23b), the noun its caption uses (`kind`), any
number of **parts** (`Parts`: borrowed for the whole program for a rule built in a constant, `Selection::of`, shared when put
together as the question is asked, `.with`), and, for a question asked by a list (the older `choose` functions, `search_library`, the core's
costs), the list of cards it may take at all (`among`). A part is a validator over the cards chosen so far - a plain
function, `cantrip_api::select::SelectFn`, `fn(&dyn Query, &Choice, u32) -> Verdict`, with the one number it takes as data
beside it - never a closure, so the rule moves through the game-log tree (`Game::goto`) and replays like the rest of the
pending question. It reads the game through the `Query` and nothing else: "a card with the same name as a card in your
graveyard" reads the graveyard. (The state holds the function as `&'static dyn Any`, since `cantrip-state` cannot name the
`Query` it takes; `cantrip_api::select::part` / `tallied` make one - the validator is private to `Part`, so a part holds a
`SelectFn` or does not exist - and `judge` runs it. Parts compare by the function and their number;
they hash by their number and words.)

`cantrip_api::select::judge(q, &rule, &Choice { chooser, source, candidates, selected })` says what the rule says of the cards
`selected` so far: a `Verdict { complete, addable }` - whether they are an answer, and which of the candidates not yet chosen
may be added (a bit set over the candidates, in their order). Every part must allow a card for it to be addable and call the
cards complete for them to be an answer; then the count: a card is addable only while the count has room, and
`AsManyAsCan` is complete short of its number only when nothing more is addable. Removing a card is always allowed. A selection holding a card that is not a listed candidate is refused before
any part is run (`complete: false`, nothing addable), since parts read the characteristics of the cards they are given. The
cards a question may take at all are the addable set of none chosen.

**"Addable" means that adding the card does not break the rule - not that a complete answer is still reachable.** A client
that picks only addable cards reaches a complete answer one card at a time only if the rule is *downward-closed*: every
subset of a valid selection is itself addable-from (it breaks nothing), so the cards of any valid answer can be added one
at a time in any order. Every shipped part is: a quality of each card, `DIFFERENT_NAMES` (a pair is allowed only if each card
is allowed beside the others), and `total_mana_value_at_most` (a sum only grows as cards are added). A new part that
combined `exactly(n)` with a set rule that is not downward-closed ("exactly two, total mana value exactly 5", an
all-or-nothing group) could leave the player with cards that are all addable and no way to a complete answer: the client
would dead-end, so such a part must keep the property or answer the dead end itself. `GameClient`'s settling of a bot's answer
mends by backing out of a dead end, but a player picking by hand cannot. The core checks every answer with the same `judge`
(`validate.rs`: the cards are distinct candidates the list allows, and complete by the rule), the scenario harness answers
`Choose(..)` and `Search(..)` through it (each name the first card of that name the rule lets be added, `run.rs`), and a client
asks it as its player picks: the prompt carries the verdict for none chosen, and the host's `Check` request
(docs/host-protocol.md, "Checking a selection") answers any other selection. `cantrip_rules::selection_verdict` gives the same
`Verdict` for a cost's tapping for power, collecting evidence and crafting, so a client checks every card choice one way.

The ready-made rules are `cantrip_mechanics::select`, where a new card looks first: whole rules for the common wordings
(`select::CARD`, `BASIC_LAND_CARD`, `basic_land_cards(up_to(2))`, ...), the counts, qualities of each card (`BASIC_LAND`,
`CREATURE`, `mana_value_at_most(n)`, `named(card)`, ...), rules of the cards together (`DIFFERENT_NAMES`, CR 201.2b;
`total_mana_value_at_most(n)`, CR 202.3) and how to combine them (`Selection::new(count).with(part).called("noun")`). They
are asked with `choose::select` and `library::search` (or the `library::find_to_*` wrappers). The older card-facing
functions - `choose::{card, cards, card_from, cards_from, cards_from_kind, any_number_of, cards_within_total}`,
`search_library`, `library::Find` and the `search_to_*` wrappers - keep their signatures, re-implemented on the rules, and
are kept for existing cards; new cards use the rules.

"Up to two creature cards with total mana value 6 or less" (CR 202.3) is a rule with `select::total_mana_value_at_most(6)`,
each card's mana value read where it is (an {X} in a library or graveyard is 0, CR 202.3e); the part's `Tally` has the client
keep the running total for the player, which is display alone. Michelangelo's Technique asks it,
through `library::look_at_top_onto_battlefield` (which Aang, at the Crossroads and United Battlefront use without a total),
and Lively Dirge asks it from the graveyard; Ao, the Dawn Sky prints it too. "With different names" (CR 201.2b: each has a
name and no two share one, a split card sharing each half's name, CR 201.2a) is `select::DIFFERENT_NAMES`.

A target slot's targets together are judged by a set rule (CR 601.2c, 603.3d, 115.1): `TargetSpec::together` is one part
made with `select::set_part`, which besides its validator has a `LargestFn` finding one of the largest sets it allows, exactly
and in polynomial time (the first card of each mana value; the smallest values while they fit a total; for names, a search
within each group of cards whose names are one printed card's). `TargetSpec::together` refuses at compile time a part that
is not a set rule. A quality of each target alone ("with mana value X or less") is never the set rule's but the slot's
`filter`'s, which reads the X announced (`Query::announced_x`), so that on resolution a target that lost it is illegal alone
(CR 608.2b). A set rule whose number is `TargetSpec::COUNTED` reads the slot's count - the X announced, or the count a
reflexive ability was given (`Game::reflexive_trigger_counted`), kept on the item as `StackItem::counted`. "Any number of
target creature cards with total mana value X or less" (Fire Lord Sozin) is
`.together(select::total_mana_value_at_most(TargetSpec::COUNTED))`; "any number of target creature cards that each have a
different mana value X or less" (Agadeem's Awakening) is a filter of "creature card in your graveyard with mana value
`announced_x` or less" and `.together(select::DIFFERENT_MANA_VALUES)`; "X target cards with different mana values" (Long
Rest) is `.counted().together(select::DIFFERENT_MANA_VALUES)`; "up to six target creature cards with different names"
(Behold the Sinister Six!) is `.together(select::DIFFERENT_NAMES)`. `cantrip_api::select::judge_targets` runs the rule over
the objects among the targets (a player is no card to it, always addable and judged by nothing). Wherever targets are
chosen - a cast or activation (`targets::choose_slots`), a triggered ability going on the stack
(`settle::choose_trigger_targets`), the announcement search that offers a spell (`AnnouncementSearch`), new targets for a
copy (CR 115.7d) and a changed target (CR 115.7a, `ops::fits_together`) - `targets::within_together` takes out every
candidate the rule refuses by itself, `targets::enough_together` asks whether the slot's fewest targets can be chosen
together at all (`select::first_targets`, by the rule's `LargestFn`: a count no set reaches is no legal announcement, CR
601.2c), and the question carries the rule (`ChooseTarget::together`), by which the validator checks the answer and the
host's `Check` judges each pick, as for a card choice. The targets are judged together again as the spell or ability
resolves (CR 608.2b, `resolve::target_legal`): a set the rule no longer allows - a target gone read as it last was - makes
every target of the slot illegal (Nethroi, Apex of Death's and Run Away Together's rulings). Every part is downward-closed
(any of the cards of a set it allows are allowed too: `Part`, `SelectFn`), so the candidates offered are exactly those that
keep the choice legal. The client keeps a total's running total in the caption (`Tally`), shows the rule's words, and offers
only the candidates the host's verdict on those picked says may be added.

"Target [thing] of an opponent's choice" (CR 601.7, 602.3) is `TargetSpec::of_an_opponents_choice`: the slot is never
announced with the action (`targets_with_action`), and as `targets::choose_slots` reaches it the controller's opponent is
asked it - the one the controller picks where there are several (CR 601.7a, 602.3a, `opponent_choosing`), who cannot take
the announcement back. The candidates are the controller's still: the targets are the spell's or ability's (Nova Pentacle).
The opponent is decided before the candidates, among those the slot has a legal choice for, and kept with the item
(`StackItem::opponent_choosing`): the slot's filter asks about them as `Query::slot_opponent`, as they choose and as the
targets are judged again (Preacher's "target creature of an opponent's choice they control"). Before the announcement,
whether the slot has a legal choice asks every opponent in turn. A spell's or an activated ability's slot; no triggered
ability implemented prints it.

A spell's text that bounds or defines the X of its mana cost is `CardDef::x_rule` (`XRule`, CR 107.3, 601.2b), read by
the cast's announcement and by what judges whether it may be cast, never by a test in its effect. `XRule::AtMost`
bounds the X announced ("X can't be greater than the number of snow lands you control": Winter's Chill). `XRule::OfPlayer`
defines it as a value of a player the caster chooses among those it allows, asked as a player choice and never a target
("X is the number of artifact and/or creature cards in an opponent's graveyard": Spoils of War); whether it may be cast
searches only the values those players have. An activated ability's defined X is `ActivatedDef::x_defined`.

### Characteristics

- **Computed on query** (`chars()`), through the layers (613), from the object's card, its counters and the
  continuous effects that apply.
- **Base power (613.4a, 613.4b)** is `Chars::base_power`: the layers note the power as layer 7c begins, in the one place every
  route through 7c passes (`layers::starting`), so reading it does no layer work and the order of each layer stays the pass's
  (613.8). It is in the last-known row with the rest (`LastKnown::base_power`), so `chars` gives a creature's as it last was once
  it has left (608.2h, 400.7) and `history::DamageDealt::chars` as it dealt damage. A combat-damage trigger is checked immediately
  after the damage (603.10), on the source itself: `q.chars(source).power_above_base()`, which is Kutzil's, Ms. Marvel's and Baird's
  question ("power greater than its base power").
- **Control-changing effects (613.1b, layer 2)** set the permanent's stored controller (`Obj::controller`, with
  `marks.control_base` the one it had before any applied). They are resolved `EffectKind::Control(player)` effects
  (`Game::gain_control`, `exchange_control`, and `gain_control_of_all` for one action on several permanents, which change
  hands at once: settling is held over it as over an exchange, `ops::as_one_instruction`, so one batch of `ControlChanged`
  events is looked at once, CR 603.2c, 603.10d) and static abilities of `Layer::Control` made with `control_changing(affects,
  text)` ("You control enchanted creature": Mind Control, Treachery), whose source's controller gains what they affect,
  judged on what layer 1 made it, at the source's timestamp (an Aura's is when it became attached, 613.7e). Layer 2 is
  ordered as every layer is (`layers::control_order`): one control-changing effect depends on another if applying the other
  changes what it applies to (a reach that reads control through `LayerQuery::controller`, which in layer 2 is the
  controller the effects applied so far leave) or whom it gives control to (its source's controller), a dependency loop is
  broken by timestamp order (RX-3), and each permanent starts from whoever controlled it before any effect did. Its result
  is written to the stored controller (`ops::write_controller`); new control is new for summoning sickness and takes the
  permanent out of combat. `ops::settle_control` writes it for every permanent at every event and added effect and at the
  end of each instruction, at cleanup, in the untap step and as permanents phase in, and as the state-based actions are
  checked - with the "for as long as" effects ended in turn until neither changes anything
  (`ops::settle_lasting_and_control`: a change of control can end "for as long as you control [it]"); free while nothing
  has ever changed control. A phased-out permanent is reached by no control-changing static ability (702.26b). With
  `CANTRIP_VERIFY`, every trigger collection checks that each stored controller is what layer 2 says, and the contract
  check asks each control-changing reach with the stored controllers moved and the view's held. Every reader of a controller reads the stored one, which layer 2 settled, so layers 3 to 7 see it. A layer-2 ability applies though its source
  loses its abilities in layer 6 (CR 613.1). Durations end it as they end any effect: end of turn (`turn.rs`), a source
  leaving, a permanent untapping (`ops::end_lapsed_durations`), or a card's own "for as long as" condition
  (`Duration::AsLongAs(card, index)` naming one of `CardDef::lasting`, asked by `ops::end_lapsed_conditions` at each check
  of the state-based actions, and before the effect begins: one false then does nothing, CR 611.2b - Old Man of the Sea's
  "for as long as this creature remains tapped and that creature's power remains less than or equal to this creature's
  power"). "You may choose not to untap this ... during your untap step" is `CardDef::may_not_untap`: the untap step asks
  the active player of each such tapped permanent before anything untaps (CR 502.3). "Doesn't untap during its controller's
  untap step" is the permanent's own `Keyword::DoesNotUntap` (Mana Vault, Bombur), or another permanent's
  `CardDef::untap_bans` (Intruder Alarm, Infinite Coursework): a rule of that source, no ability of the permanent (CR 113.1a),
  so losing its abilities leaves it and no keyword of the permanent says it ("creatures with no abilities", CR 613.1f).
  "Can't become untapped" is `CardDef::cant_become_untapped` (Frozen in Ice): the same kind of rule, but it holds in every untap, an
  effect's and a stun counter's too (`ops::untap`, CR 101.2, 122.1d).
  Untapping is one planned simultaneous instruction (`Game::untap_together`, CR 502.3, 701.26b, 603.2c): every
  prohibition and replacement is decided before anything changes; all status/counter changes happen before
  durations and control settle. Each permanent's untap is a `Proposal::Untap` (`ReplacementKind::Untap`), naming the
  untap step it is part of (`untap_step`, CR 502.3) and, once an effect has replaced it, the counters taken off instead:
  a stun counter's replacement (CR 122.1d) is the core's own there (`Origin::Stun`), ordered by the permanent's controller
  with a card's (CR 616.1; Freyalise's Winds' "remove all wind counters from it instead"), the players choosing in APNAP
  order (`ops::untap_together_in`). The untap step and multi-object card instructions use the same operation. Actual
  untaps emit `Event::Untapped` in one trigger batch (Wake Thrasher, Mesmeric Orb); its distinct bit 64 widens
  `EventMask` to u128 so exact tapped-history counts remain unchanged. The native observation maps that bit to
  its own appended event category (66); the existing unknown category stays 65. Model loading checks the
  schema and hash, including explicit adapters for supported older layouts. Removing stun or a prohibited untap emits none. `Query::can_untap` asks whether the untap is payable before replacements: stun still permits a
  cost (CR 118.11), while "can't become untapped" does not. Untap-step-only restrictions do not bar an untap cost.
  `Duration::WhileSourceTapped` (Ashnod's Battle Gear, Seasinger, Lwaxana Troi) and
  `WhileSourceTappedAndControlled` (Rubinia Soulsinger), and `WhileSourceControlled` (Aladdin, Merieke Ri Berit,
  Orcish Squatters) ask the history about an uninterrupted source interval
  before first applying (CR 611.2b). `StackItem::tapped_since` starts at the source's final {T} cost; source control
  still counts from the ability's creation on the stack. A copy starts a fresh interval when created (CR 707.10).
  An interval broken and restored before resolution cannot revive that ability; the complete condition restarting
  during that resolution can. The resolving frame's existing history mark supplies that boundary, including replay
  after questions. Immediate mana abilities use their own declaration, final tap cost and resolution anchors beside
  `mana_activation_x`; both context values restore after nested activations, suspension or failed payment. A
  condition broken during an immediate mana ability's costs still cannot revive before its own resolution. Custom `AsLongAs` predicates, `WhileCounter`, play `Expiry`, and `WhileSourceOnBattlefield` keep their
  existing current-state beginning checks; their arbitrary pre-resolution condition histories are not reconstructed
  by these source-dependent duration types.
- **Text-changing effects (612, layer 3)** are `EffectKind::ChangeText { from, to }`, a `Word` (a color word or a
  subtype) replaced by another. The changes on one object apply to its whole text - type line and rules text - in one
  order (613.7, 613.8): `cantrip_api::text_changes` orders them on the words that text has (`CardTable::text_words`: the
  type line its copiable values give it, `copiable_subtypes`, and the color words, land types and creature types of the
  rules text of each text it has rules from, `rules_text::rules_words`, read once per card from its Oracle text by the
  reading the client's changed text is written with, `rules_text::scan`), by `Words::ordered`: "A -> B" depends on "C -> D"
  while the text has a C and A is C (it would take every A away) or D (it would make more As); a loop applies in
  timestamp order, the rest after what they depend on, judged again after each (613.8b-c, RX-3). So "Elf -> Warrior" then
  "Warrior -> Elf" on Lys Alana Huntmaster, whose text says both, makes every word Elf, and on a text with only "Warrior"
  leaves it Warrior. `Words` is the changes in that order, and a word reads as the changes take it one after another
  (`Words::word`), so a word's reading is decided by the whole text, never by the word alone. The layers apply that same
  order to the type line and the printed keywords' words at the start of layer 3, and card code reads every word of its
  rules text through `Query::words`, so the two can never read the object two ways, and the card does what its changed
  text says. The copiable values' words of a token made by changed text (`Copiable::words`) are its printed text (612.4,
  707.2): its text changes are ordered on the text they make and apply after them. Only an object with changes whose
  words could depend on one another reads its text; a game with no text change does no work. A token's
  colors and creature types are those of the text that made it (`Copiable::words`, 612.4), a permanent spell's effects
  go on to the permanent (400.7a), and an object that has left keeps the words it last had (`LastKnown::words`). An
  activated or triggered ability's text is fixed as it is put on the stack (602.2, 603.3, 113.7a): the stack item keeps its
  source's words then (`StackItem::words`), and while its own condition, targets and instructions are read
  (`Cx::own_text`, `resolve::Given::text`) `Query::words` of its source answers those - the engine turns that off while it
  asks other abilities in the middle of them (triggers, replacement effects, state triggers). A question it asks keeps the
  words it was asked in (`Request::words`, printed where none were captured), and a choice of cards, a search or a target
  slot's rule is judged in them wherever it is judged - the cards offered, the answer, a client's or a script's pick
  (`validate::as_asked`) - never in its source's text now (#3912). A spell reads its own words
  (a text change on the stack changes it); static abilities read their source's words now. A resolved replacement or
  prevention also retains its creating text in `ContinuousEffect::words` (611.2c, 612.1), for matching, applying and its
  follow-up instructions. The objects it examines keep their current qualities; other abilities asked during its
  instructions read their own text. An ability a resolved effect
  grants, and a delayed triggered ability, is the creating text's (611.2c, 603.7): the effect keeps that text's words
  (`ContinuousEffect::words`, for `EffectKind::AddAbility`; `Delayed::words`), and the ability is asked whether it triggers,
  and goes on the stack, with them (`PendingTrigger::words`, `layers::granted_words`, by the effect the layers say put each
  instance there, `Giver::by`). One another object's static ability grants is that static ability's text, its source's
  words now (612.3), and one a donor lends (Koh, the Face Stealer; Marvin, Murderous Mimic) is in the words the donor has it
  in as the layers lend it (`Giver::words`, 613.1c before 613.1f). A look back reads the words each slot had just before
  the event (`layers::acquisitions`, `settle::Then`, 603.10a). Which text an ability is of is decided once, where it is taken
  up, and every question asked of it from there reads that text through the plain `Query::words` of its source, so no card
  and no call site names it: an activated ability, a mana ability too, is taken up by `activate::ability_text` as the menu, a
  forecast or a row's advice judges it (its condition, costs, targets, what its mana may be spent on), and by
  `Cx::as_ability` as it is announced, paid for and, for a mana ability, resolved; a triggered one by `resolve::Given` as it
  is asked and `Cx::as_ability` as it is put on the stack, a mana one as it resolves; a static one by the layers' view
  (`layers::View::as_given`, the words its entry carries; an ability that static ability gives on is of the same text,
  `Giver::words`). The converse is `Query::others_text`: whatever asks a static ability, a replacement or a cost change in
  the middle of one ability holds its guard, so each reads its own text. A static ability's rule gets it from who asks it:
  `static_rules::StaticAsker`, the one way a rule of `static_rules.rs` is given its `Asker` (a test of the file refuses a bare
  one), reads its source's own text until it is dropped. `Game::run` checks, in a debug build, that whoever read one ability's
  text gave it back as each frame ends, so a copy or a search between frames carries none. An effect that gives an object
  another object's abilities as it resolves (Quicksilver Elemental, Havengul Lich; no card built does) has no verb yet:
  `Game::add_effect` keeps the words of the effect's source, so theirs has to take the lender's (`ContinuousEffect::words`).
  A copy of the game made in the middle of it, to
  judge its cost on another board, is asked in the middle of it too (`Game::hypothetical`). `Query::words` has no default,
  so a view over another `Query` can't lose the scope. Nothing of this is worked out until a text has been changed
  (`GameState::text_changed`). Layer 3
  also changes the words of printed keyword abilities that name a color or a land type: "hexproof from [color]",
  "protection from [color]" (`CardDef::protection`, White Knight) and a basic landwalk (`Keyword::Islandwalk` ...,
  702.14: Bog Wraith's swampwalk to Magical Hack's plainswalk); an ability another permanent grants reads the word through
  its source's text instead (Lord of Atlantis's islandwalk). Protection (702.16) is a set of qualities on `Chars`: colors,
  colorless, card types, creature types (`protection_subtypes`: Baneslayer Angel's Demons and Dragons), a least mana value
  (`protection_mana_value`: Mistmeadow Skulk), players, colored spells and everything; `Chars::protected_from_by` judges a
  source against them for targeting, damage, blocking and attaching, reading the source's mana value (a closure, worked out only
  when the protection reads it) at each of those sites. Protection whose effect "doesn't remove this Aura" or "doesn't
  remove Auras" (702.16n: Black Ward, Cho-Manno's Blessing, Tattoo Ward, Spectra Ward) is `Chars::protection_spared`
  (`Chars::protect_sparing`, `Spares`), from colors and card types, kept apart from `protection`: it is protection everywhere
  (`protection_colors`, `protection_card_types`), and only the Aura state-based action (704.5m, `attach::host_allows` not
  attaching) asks `protection_removes_aura`, which leaves out the instances that spare that Aura. Another instance from the
  same quality still removes it, two Auras each sparing only itself remove each other, and attaching an Aura (701.3b, 303.4i)
  or casting one at the creature is judged against every instance, as Spectra Ward's ruling has it. A text change is no copiable value (707.2), so a copy of a
  changed permanent has the printed text, and a permanent that leaves and returns is a new object with it too. An
  effect that sets a name (612.8, "named Everflame, Heroes' Legacy") is `EffectKind::SetName`, in layer 3: the object
  has that name alone (`Chars::name_set`), for the legend rule and every "same name" or chosen-name question
  (`library::object_names`).
- **Choice captions in changed text (612).** Labels that quote the source's text capture its words as
  `Label::WordedCard` or `WordedOption`; their printed card and option index stay fixed. `choose::one_of` captures the
  source text read by the resolving instruction. An entry choice instead reads `Query::words_as_enters`: prospective
  `Entering::copy.words`, followed only by applicable permanent-spell text changes (400.7a, 614.12, 707.5), independently
  of the resolving effect's words. The native prospective-entry projection shares the same carry rule. Host rows,
  choice headings and scenario mode matching all use engine `label_text_in` and its shared rules-text renderer,
  preserving card names and reminder text. Static captions borrow their strings; changed captions are owned, never
  interned or leaked. `ChosenOption` keeps its printed identity; ordinary labels, names and modal choices retain their
  existing indices and representation.
- **Dependency (613.8): the layer pass.** Each layer's application order is fixed once per position over the whole game
  (`layers.rs`, "The layer pass" below for the design): every entry of the layer - each static ability of each source, each
  ability an object was given, each resolved effect and keyword counter - in timestamp order (613.7), then ordered by the
  dependency system, judged on the game as the entries applied so far leave it (613.8c). An entry depends on another if
  applying the other would change whether it exists (its source losing it: `Chars::lost_all`, `Chars::text_lost`), what it
  applies to, or what it does to an object it applies to - judged on what it does to the object as it stands, so that two
  effects that set the same thing do not depend on each other through it (613.9: "has flying" and "loses flying") - over
  the objects the other applies to and any object the question read (`Judge`). A dependency loop is broken by timestamp
  order among its members, every other dependency kept (`docs/rules-exceptions.md`, RX-3). An object's characteristics are
  then its entries applied in that order (`at`, `through`), each read by the static abilities applied at the same step:
  a static ability applied at step `k` reads every other object at step `k` (`View::stage`). What is worked out is kept for
  the position (`GameState::layer_pass`, keyed on `GameState::chars_epoch`, which only writes that could change a
  characteristic move, and on the history's length once a static ability asked about the past); a layer with nothing that
  could depend on anything is in timestamp order and judges nothing. Characteristic-defining abilities apply first and apart
  (613.3, 613.8a(c)). An object's text changes are no entries of layer 3: they depend on one another alone, so they are
  ordered once for its whole text (`cantrip_api::text_changes`, `Words::ordered`) and applied together as layer 3 begins
  (`starting`, `change_text`), the one order its rules text's words are read in too. With `CANTRIP_VERIFY` one answer in
  sixteen is worked out again in a pass of its own and must agree.
- **Type-changing effects (613.1d, layer 4)**: `AddTypes`, `SetTypes`, `AddSubtype`,
  `SetCreatureType`, `AddAllCreatureTypes` ("with all creature types", only to a creature or Kindred, 205.3d) and
  `LoseAllCreatureTypes`. Changeling's every creature type is a characteristic-defining ability applied first (613.3).
  An object's subtypes follow its card types in one place, `subtypes_follow_types`, asked after each layer-4 entry, each
  layer-4 characteristic-defining ability and a copy effect's exceptions: a subtype the change gave that corresponds to
  none of the object's card types is not gained (205.3d), and a card type the change took takes the subtypes correlated
  with it that no remaining card type shares (205.1a) - removed, not hidden: a later effect that gives the card type back
  gives none of them back (Captain Rex Nebula's ruling). An effect that adds a subtype depends on one that gives the
  object the card type it needs, or takes it (613.8a: `part_applies`, `Judge::depends` - the subtype it could not gain
  is what it does). An effect that takes a card type depends on no effect for the subtypes it takes with it: it takes the
  type whatever came before it, and a later effect that gives the type and a subtype back stands, in timestamp order
  (613.7: Kitesail Larcenist's Treasure, then Donatello's Robot creature, is a Robot Treasure artifact creature). Effects
  leave the subtypes to that rule and filter none by hand.
- **Static abilities given to objects (613.1f, 613.7a)** are `granted_static` entries (`AbilityDef::Static`) of a card's
  `delayed` list, given with `EffectKind::AddAbility` or by a static ability that gives abilities (Rune of Flight's shape).
  One of layer 6 comes into being in layer 6 itself, once the entry that gives it has applied, and joins the entries still
  to apply; from 7a on the ones an object still has once layer 6 is done apply (so "loses all abilities" later in timestamp
  order takes them) - to it alone, with it as their source, or to what they affect (`granted_static_ability`, The Irencrag's
  "Equipped creature gets +3/+3") - each at the later of its object's timestamp and its giver's. One of an earlier layer is
  refused at table construction: it would come into being after its layer was done.
- **New timestamps (613.7d-g).** An object's timestamp (`Obj::timestamp`) is given as it enters a zone, and given anew,
  on the battlefield, by `GameState::give_new_timestamp` alone, from each event the rules name: an Aura, Equipment or
  Fortification becoming attached (`ops::attach`, 613.7e), a permanent turned face up (`ops::turn_face_up_as`, 613.7f)
  and a double-faced permanent transformed or converted (`ops::turn_over`, 613.7g; not a merged permanent, 731.2i, nor
  one phasing in, which the rules give none). Every effect of its static abilities reads it (613.7a, the later of it and
  a giver's), so they all move with it; keyword counters it entered with, which read it, keep the old one as their own
  (613.7c).
  It names no ability: what the permanent's static abilities give others is what they gave before ("Exiled with [this]",
  below).
  No permanent is turned face down on the battlefield yet; the instruction that does it will give one too (613.7f).
- **Timestamps received at once (613.7m)** go through `timestamp_order::chosen`, whatever order the objects are listed in: the
  active player's first, then each other player's in turn order, and each player's in the order they choose. What enters a
  zone together asks as the last question of its event, before anything of it happens (`move_together_entering_moves`,
  `create_tokens_entering`), and then takes its timestamps as one block, before any effect made as it arrives has one
  (613.7n); what is attached or turned over together asks before the first is (`Game::timestamp_order`, which a card that
  attaches or turns several in one instruction calls; day and night, `day_night`). The question is `ChooseCards`, one object at
  a time, the earliest first, and the order listed is its default.
  It is asked only of objects whose order could ever be told: no effect can come between two timestamps of one block, so two
  objects differ only by what their own effects do to each other. Each card's static abilities are read once, from their layer
  and text, into a `Footprint` (`cantrip_api::footprint`): the layers they write in, on others, on their host or on
  themselves, and whether they add or take. It is asked where two meet that don't commute (two in layer 2, 3, 5, 7b or 7d, or
  in 4; an ability given and one taken; two maximum hand sizes; two Roles on one permanent), where two additions do but an
  effect in force reads what they add and so may come to depend on them (613.8a), and where a permanent could become a copy
  of, or merge with, something for which either holds, since it keeps its timestamp (707.4, 702.140e) - an Equipment attached
  already among them, as it stays attached. What reads them may be phased out (702.26), or an effect that outlasted its source
  (611.3a). It is not asked of two that are the same but for which object they are. Each narrower answer is for wordings the
  footprint knows (`adds_abilities`, `reads_no_ability`, `adds_power_and_toughness`, `scope`); any other text counts as the
  widest, and is asked about. The
  argument is the text of `timestamp_order`; `CANTRIP_VERIFY` holds each effect to its footprint as it applies and as it is
  found to depend on another (`layers::verify_reach`, `verify_reads`).
- **Play rules given to objects (613.1f)** are `granted_play_rule` entries (`AbilityDef::PlayRule`) of a card's `delayed`
  list: one rule of the kind a card prints in `play_rules` ("You may play lands from your graveyard"), given with
  `EffectKind::AddAbility` (Nog, Ambitious Cadet) or by a static ability that gives abilities (Glowcap Lantern's "Equipped
  creature has 'You may look at the top card of your library any time'", Nerd Rage's "You have no maximum hand size"). It is
  one of the object's abilities from layer 6 on, so a later "loses all abilities" takes it and one given after that stays
  (613.7), and it ends with its effect. `permissions::each_play_rule` reads it off the abilities of each permanent the player
  controls, after the printed ones, only while one might have been given (`layers::play_rules_given_possible`: an effect
  gave one, or a source whose card lists one to give functions), and names it by its `AbilityRef::delayed` (`Grant`,
  `play_rule_at`); a maximum hand size it sets has the later of its permanent's timestamp and its giver's (613.7a).
- **"Loses all abilities" (613.1f)** comes from a resolved effect (`EffectKind::LoseAllAbilities`: Oko's Elk, The Wondrous
  Wasp) or a static ability (`loses_all_abilities(affects, text)`, a `StaticDef` with `loses_all`: Eaten by Piranhas; Darksteel
  Mutation, Kenrith's Transformation, Frogify and Humility print the same; `loses_all_abilities_except_mana_abilities` keeps
  the mana abilities the object has at its timestamp, 605.1: Blood Sun). Either is a layer-6 effect at its timestamp, so an
  ability gained after it stays (613.7). A permanent about to enter that such a static ability would strip is judged as it
  would be on the battlefield (614.12, below): its own `enters` replacements do not apply. Every rule read off a card - its static abilities from layer 6 on, cost changes,
  replacement effects, play rules, trigger, block and activation rules, granted ways, miracles - asks the one answer,
  `Query::lost_all_abilities` (`layers::lost_all_abilities`): the effects, then what the layer pass left the object
  (`Chars::lost_all`, set where the "loses all abilities" applied in layer 6's order), free while no such ability is on the
  battlefield. A source's static abilities of layers 1 to 5 have applied by the time
  layer 6 takes them (613.6: Painter's Servant enchanted by Eaten by Piranhas, or turned into an Elk, still paints everything),
  so the static-source list keeps such a source and leaves it out from layer 6 on - all but the effects that had begun by
  then. **An effect in parts (613.6)** is one `StaticDef` per layer, each later part marked `.continues()` (Opalescence:
  layers 4 and 7b; Puppet Crafting, Eaten by Piranhas, Ygra, Kaito, Wurmwall Sweeper). As an object's characteristics are
  worked out, the layers note the static abilities that applied to it (`Begun`, only while a source has an effect in parts); a
  later part applies to it exactly when its first part did - "the same set of objects", whatever its words say by then - and
  goes on applying though its source loses its abilities in a layer between, if the first part was of layers 1 to 5 or is the
  "loses all abilities" ability that took its own source's (Humility made a creature). A layer-6 part of a source that
  loses its abilities in layer 6 never begins (613.8a: its existence depends on the effect that removes it). One "loses all
  abilities" ability that would take another's source's applies first (613.8a dependency), each taking the other's in
  timestamp order (613.8b). The host lists every
  rules line of an object that lost all abilities as lost, not only its keywords and activated and triggered abilities.
- **Setting a land's subtype (305.7, layer 4)** is a static ability made with `sets_land_subtypes(affects, apply, text)`
  (`StaticDef::sets_land_subtypes`: Magus of the Moon, Multiversal Passage; Blood Moon, Spreading Seas and Evil Presence print
  the same), whose `apply` calls `Chars::set_land_subtypes`: the land's land types are replaced (its other subtypes, an animated
  land's creature types, stay) and every ability it has in layer 4 - its rules text's and its copy effects' - is taken; the
  basic land type's mana ability follows in layer 6 (305.6), and what other effects grant it after. Where in layer 4's order
  it applies, the land is marked (`Chars::text_lost`): its static abilities that have not begun to apply exist no more, and
  each depends on the setting effect (613.8a: existence), which applies first unless they are in a loop with it (Urborg
  under Magus makes nothing a Swamp, either order; a land whose own ability makes lands what another setting ability sets
  applies in timestamp order with it, 613.8b) - and `Query::lost_all_abilities` answers for it, so every rule its card
  prints is gone. The
  setting ability itself applies whatever its source loses in layer 6 (613.6: Magus under Eaten by Piranhas), and a land's own
  ability that sets its own subtype (Multiversal Passage) goes on applying and does not count it as having lost its text. A land
  about to enter is judged as it would be on the battlefield (614.12, below): under such an effect its own `enters`
  replacements - "enters tapped", "as this enters" - do not apply. A resolved spell or ability's effect sets a land's subtype
  the same way (`EffectKind::SetLandType`, applied in layer 4 at its timestamp): Cyclopean Tomb's "that land is a Swamp for
  as long as it has a mire counter on it" (`Duration::WhileCounter`), Shimmering Mirage's and Elsewhere Flask's "until end
  of turn", Tide Shaper's. A land's static ability it takes depends on it whatever the timestamps (613.8a), and
  `lost_all_abilities` answers for the land while such an effect names it.
- **What a permanent is as it enters is said once** (`ops::arrive`): it makes the permanent an `Entering` describes, for a card
  (`Arrival::Moved`), a token and the token a copy of a spell becomes (`Arrival::Made`), and one only judged
  (`Arrival::Judged`, below), and takes the `Entering` apart naming every field, so that a fact added to it does not compile
  until it is given to all of them. An `Entering` is written as `Entering { .., ..Entering::new(object, controller) }`. What a
  permanent spell hands on to the permanent it becomes (400.7d, 709.5d: kicked, what was paid, the gift, the mana spent, how it
  was cast, X, a Room's door, that it is bestowed) is `ops::HandedOn`, read off the spell and given in one place each, and taken apart by a merge,
  which takes none of it (731.2c); only a spell that resolves hands it on (`enters_as_spell`), not one an effect puts onto the
  battlefield. `one_arrival_tests` has every permanent card enter each way, judges it just before, and compares the whole rows.
- **A permanent about to enter is judged as it would exist on the battlefield (614.12)**: `ops::as_it_would_exist` puts it
  there for the moment of the question - under the player it enters under, tapped or not, with the face, copy effect,
  choices, counters, cast door, protector, meld counterpart and prepared designation the replacements applied so far gave it, at a new (the latest) timestamp, and
  with the permanents leaving the battlefield in the same move gone (`GameState::moving_together`, Goblin Welder), and named
  on `GameState::judged_entering` for the length of the question - it is there only for the question, so devotion leaves its
  own mana cost out (700.5; the Theros Gods' ruling: "replacement effects are considered before the God is on the
  battlefield"), and the layers keep the passes made for it apart (`PassKey`) - reads
  its characteristics and
  `lost_all_abilities` through every layer, other objects' static abilities and its own alike, and reverts. One answer serves
  every entering check: `prepare_entry` leaves its own `enters` replacements to apply, and daybound's "enters transformed", only if it
  would keep its abilities (asked only while a "loses all abilities" or land-subtype-setting static ability is on the
  battlefield or its own, `layers::abilities_may_be_lost`), and asks again as the copy once a copy replacement chose one; and
  `ops::judged_entering` sets the answer on `Cx::entering` while the replacement effects of its zone change and the counters
  it enters with are judged - again after each replacement that changes whom it enters under or whether tapped, and not at
  all once one sends it elsewhere (`ops::rejudge_entering`), its own replacements read off what it enters as - so `Query::chars` and `Query::lost_all_abilities` of the entering object answer as it would be
  there ("creatures your opponents control enter tapped" taps a Forest Life and Limb would make a creature; Containment
  Priest exiles a card entering transformed into a creature) - asked only where a replacement effect could apply
  (`replace::possible`) or a counter ban could limit its counters. A copy effect's additional counters (`CopyAlso::counters`,
  CR 707.9e-f: Spark Double's "an additional +1/+1 counter on it if it's a creature", a copy of Sol Ring under March of the
  Machines getting it) are judged by it too, on the copy it enters as. The copiable values a copy
  effect gave a land whose subtype is set, other than abilities, stay: CR 305.7 lists copiable effects among the sources of
  the abilities it loses, against the abilities other effects granted, which it keeps.
- **Ordered subtype choices (CR 614.12a, 607.2d)**: an entering permanent can choose a typed pair of subtypes.
  `Entering::chosen_subtype_pair` is kept in the existing linked `Choices` record and read through
  `GameState::chosen_subtype_pair`; the pair is not a copiable value, and each new object chooses for itself. The host
  presents both values in order and labels their subtype families. A single chosen subtype uses its existing record. A
  chosen card type has no record of its own: it is the chosen option of a card whose `labels` are card types
  (`CardType::WORDS`, all fifteen of CR 205.2a), read as a `CardType` by `cantrip_mechanics::choose::chosen_card_type` and
  shown by the host as the "card type" chosen.
- **A player's protection (CR 702.16)**: `PlayerProtectionRule::apply` writes the protection fields of a `Chars` that has
  nothing else (`Chars::PLAYER`), as a static ability writes a permanent's, so one question, `Chars::protected_from_by`,
  decides what either covers. A source's characteristics are read only where a protection reads them
  (`Chars::protection_reads_source`), and such a player is one of `layers::targeting_readers`, so a spell not yet cast is
  judged as the spell it would be on the stack. Boards with no such permanent pay a table lookup a permanent.
- **The order of a permanent's entering replacements (CR 616.1c-e)**: a replacement that has it enter as a copy applies
  first, then one that has it enter back face up (daybound at night, judged on the copy, `ops::enters_by_daybound`), then
  the rest. A card's own copy replacement is its typed `CardDef::enters_as_copy` (built with
  `cantrip_mechanics::copy::enter_as_copy*`), which `ops::prepare_entry` runs first; a plain `CardDef::enters` that makes it a
  copy stops a verifying run (`ops::enters_tier_fault`), so the engine, not a card, decides what is a copy
  replacement. What it becomes a copy of may have one too (a Clone that copied nothing, CR 707.9a): that is applied next, a new
  effect each time, until one makes no copy (CR 616.1f). What a copy effect does besides giving copiable values is data given with
  the copy (`CopyAlso`, by `Entering::enter_as_copy_of`): an exception that is an additional effect ("except it enters with an
  additional +1/+1 counter on it if it's a creature") and a linked "When you do". `Entering::copied` holds the last copy effect's
  alone, so an earlier one's never happens (CR 707.9e, 707.9g): `ops::prepare_entry` gives the counters once no copy replacement
  is left to apply, and the trigger is made as the permanent arrives, so an entry sent elsewhere makes none. Dominion Saboteur's
  "If you do, it enters with ..." and Vesuva's "enter tapped" are neither: the card does them as its effect applies, on
  what `copy::enter_as_copy_and` answers, and they stay. Primal Clay's "it becomes your choice of ..." is applied in the same
  place but copies nothing (CR 707.2), so it is no other copy effect. Copy replacements from other sources - Essence of the Wild's "creatures you control enter as a copy",
  Mystic Reflection's - are not built yet; when one is, it must take the same place, before the back-face-up one.
  Daybound only ever turns an entry over: a face an instruction or CR 707.8a gave it stays. The rest (CR 616.1e) - its own
  `CardDef::enters` and those of what it enters as a copy of (CR 707.9a), which `prepare_entry` only notes as still to apply
  (`Entering::own`), and every other replacement of its zone change - are applied by `ops::entry_replacements` in the order
  its controller chooses (`replace::entry`, `Origin::Enters`, offered in the card's own words), each judged again as it would
  exist once the ones before it applied (CR 616.1f): a land's own "enters tapped" and Spelunking's "lands you control enter
  untapped" in either order, so it enters tapped or untapped (Spelunking's ruling). Where no other replacement could apply
  (`replace::zone_change_possible`) its own simply apply, and nothing is judged or asked.
  A planeswalker's loyalty, a battle's defense and a Saga's lore counters (CR 306.5b, 310.4b, 715.3a, `Origin::Intrinsic`) are one
  of them, offered while the permanent as it would exist with the ones applied so far has that ability, its counters among what it
  is judged with: on his controller's turn Kaito, Bane of Nightmares is a creature from then on, so Deanna Troi's "other creatures
  you control enter with an additional +1/+1 counter" applies after it, and one loyalty counter from another effect first leaves
  him no planeswalker and without his own. Their place is asked only where it can make a difference
  (`replace::intrinsic_order_matters`, which works out both orders with nothing done): never for a planeswalker beside "enters
  tapped" or an additional loyalty counter. Counters the copy effect it enters by gives it (`Entering::copy_counters`) are
  no effect ordered with them, and don't take them (`ops::apply_intrinsic_past_copy`: Spark Double's ruling). Those the
  instruction putting it there gives it are on the permanent as it would exist (614.12), as "tapped" is: Tawnos's Coffin returning
  Kaito on his controller's turn with the noted loyalty counters returns a creature that is no planeswalker, with those alone.
  An effect that sends it elsewhere instead replaces the entry, which never happens (CR 614.6), with all the effects before it made
  of it: its `Entering` is dropped (`ops::move_together`), and of `ZoneChange::counters`, which are those it arrives with at `to`,
  only the ones that effect itself gives stay (`replace::drop_replaced_arrival`) - Dauthi Voidwalker's void counter, not the
  +1/+1 counter Deanna Troi's gave the entry.

- **An Aura or Equipment put onto the battlefield attached to a named object (303.4f, 303.4i, 301.5e)**:
  `Game::put_onto_battlefield_attached(card, controller, host)` ("return this card from your graveyard to the battlefield attached
  to target creature", Eagle's Rescue). The effect names the host, so `attach::choose_aura_hosts` is not used: the card is judged as
  it would exist on the battlefield (`ops::attached_entry`, `attach::enters_attachable`, the per-object test `aura_hosts` offers by)
  - an Aura stays where it is if the host is not a legal object for it, an Equipment enters attached to a creature it could equip
  and unattached to anything else (an Equipment that would be a creature there among them, CR 301.5c). Only the card's own entry is
  made. `Game::could_enter_attached(card, controller, host)` asks the same judgement before the move, for an effect whose player
  chooses the Auras and their hosts (Storm Herald): only its own entering replacements (`prepare_entry`) are left out, as their
  choices are made as it moves. `can_attach` is the question for an attachment already on the battlefield. An Aura spell resolving
  is judged the same way (`ops::attached_entry`, for an object or a player it targeted): its target is still legal (608.3b, the
  enchant ability and protection), but if as it would exist it can't legally enchant it ("can't be enchanted by other Auras", an
  Aura that would be a creature) it is put into its owner's graveyard instead of entering (303.4i, 608.3c), and a copy of one makes
  no token.

- **An effect that says what a card is as it enters is that from the start (614.12)**: `Game::put_onto_battlefield_as`
  takes an `EntersAs` ("It's an enchantment", the Enduring cycle; "It's an Aura enchantment with enchant Forest you control
  and '...'", Old-Growth Troll), carried on `Entering::becomes`. `as_it_would_exist` judges it with those effects, and
  `move_together` gives them to the new object as it arrives, before its arrival is announced, so nothing that watches
  creatures enter sees a creature: ordinary continuous effects of `Duration::Indefinite` (types in layer 4, then abilities
  lost and gained in layer 6, at timestamps in that order). As an Aura it goes through `attach::choose_aura_hosts` as a
  printed one does (303.4f-g); its enchant ability is `EffectKind::Enchant(card)`, the card's `becomes_aura_enchant` (Necromancy's too).
- **Enchant abilities are abilities (702.5a)**: a printed one and a given one are each an `AbilityRef::enchant(card)` among
  the object's abilities (layer 6), so "loses all abilities" takes them (613.1f). `attach::host_allows`, `player_allows` and
  `choose_aura_hosts` read them off the characteristics: each must allow the host (702.5c), one that has none is restricted
  by none, and an Aura that is a creature enchants nothing (303.4d). "It loses '[enchant ...]'" is
  `EffectKind::LoseEnchant(card)` (113.10b, 613.1f), every instance of that card's printed one: Animate Dead loses it and
  gains its `becomes_aura_enchant` as its enters ability resolves, so a card that then can't return leaves it attached to
  what it can no longer enchant (704.5m).
- **A face-down permanent is what the rule that put it there lists (708.2)**: `Game::put_onto_battlefield_face_down` takes
  `FaceDown::Manifested` (701.40a, a 2/2) or `FaceDown::Cloaked` (701.58a, a 2/2 with ward {2}), and gives the card those
  copiable values (`intrinsic::FACE_DOWN`, `intrinsic::CLOAKED`) before it enters (708.3). On the battlefield they are its
  face-down status, layer 1b over its copy effects (613.2b): `Marks::face_down_as` names them and `Obj::copiable` lays them
  over `Obj::copy`, which holds only the copy effects, so a face-down permanent that becomes a copy is still a nameless
  2/2 and the copy once turned face up (708.10); every reader of what an object is goes through `Obj::copiable` or
  `CardTable::current`. The core recognises them as data,
  `CardDef::face_down`, never by comparing card ids, and the special action that turns either face up is each one's ability
  `intrinsic::TURN_FACE_UP` (`CardTable::turns_face_up`, `CardTable::turn_up`), paid with its card's mana cost (701.40b, 701.58b). Ward {N}
  (`intrinsic::ward`) is defined with them, since a cloaked permanent has it by the rules; cards reach it as
  `cantrip_mechanics::triggers::ward`, and cloak itself as `cantrip_mechanics::cloak`.
- **Morph, megamorph and disguise cast a card face down (702.37c, 702.168b, 708.4)**: a card's way of `WayKind::Morph`,
  `Megamorph` or `Disguise` (`cantrip_api::face_down_way`, made by the keyword modules `cantrip_mechanics::morph`,
  `megamorph`, `disguise`) costs {3} and casts the face `intrinsic::MORPHED` or `intrinsic::DISGUISED` (`cast::as_cast::cast_face`),
  so everything that judges a spell before it is cast - permissions (601.3e), its speed, bans, cost changes, its additional
  costs (none) - judges that 2/2 with no text. So a land card with such a way may be cast, though a land never is
  (`CardDef::can_be_cast`, the one test of whether anything of a card can be), and as an effect has a card cast for its own
  costs the face-down cast is a `CastWay` of its own beside the card's (`face_down_ways_during_resolution`). `cast` gives the card those values as its copy before the move, and the move to
  the stack makes the spell face down with them as `Marks::face_down_as`, as one onto the battlefield does (708.3); resolving,
  it enters face down the same way (`resolve`), and a copy of a card cast that way (707.12: Kaervek, the Punisher) becomes a token
  that does (`ops::token_entries`, from the spell's `face_down_values`) - where a copy of a face-down spell (707.10) is
  face up, those values its own (`ops::copy_spell_as`). Its controller alone may look at it (708.5: `hidden_from`,
  `visibility::knows_face`); a face-down spell or permanent that goes to any other zone arrives face up and is `Revealed`
  (708.9). Turning a face-down permanent up by its morph or disguise cost is a special action every set of face-down values
  carries (`intrinsic::TURN_UP_MORPH_TEXT`, `TURN_UP_DISGUISE_TEXT`; `MORPHED` and `DISGUISED` have no mana-cost one), offered
  where the permanent would have that keyword face up (`Query::turn_up_way`) - cast face down, manifested or cloaked
  (701.40c-d, 701.58c-d). Morph and disguise are keywords a card has by its way (`CardDef::printed_keywords`,
  `Keyword::Morph`, `Keyword::Disguise`), so they go through layer 6 as any ability does; "would have it face up" is the
  layers' answer for the permanent judged with its normal copiable values (its card's, or its copy effects', 708.10) under
  every effect that applies to it now (708.8): `Query::chars_if_face_up` names it on `GameState::judged_face_up`, which keeps
  that pass apart. "Loses all abilities" (Humility, Turn to Frog) thus leaves no morph action, while a manifested or cloaked
  creature card is still turned up for its mana cost - a rules action, no ability of its card (Whisperwood Elemental's
  ruling). Its cost is the way's `turn_up`, a whole `Cost` paid as an
  activation's is (`special_action_whole_cost`: "Morph—Pay 5 life", a discard, a return), X announced and kept on the
  permanent (702.37f); megamorph's +1/+1 counter is put by `ops::turn_face_up_as` before `TurnedFaceUp` is recorded
  (702.37b, 708.11), only for that action. "Can't be turned face up" (101.2) is another permanent's static ability
  (`CardDef::face_up_bans`: Unable to Scream, Karlov Watchdog), read by `static_rules::cant_be_turned_face_up` where the
  special actions are offered (`activated_options`, so the ones `layers::turn_face_up_actions` gives back are vetoed too)
  and in `ops::turn_face_up_as`, which every turning up - special action or instruction - goes through: a banned permanent
  stays face down, unrevealed. "Can't become suspected" (CR 701.60, 101.2) is the same kind of rule
  (`CardDef::suspect_bans`: Airtight Alibi), read by `static_rules::cant_become_suspected` in `ops::suspect`.
- **A prototype card cast prototyped (702.160a, 719)** is cast as its prototyped face (`WAY_PROTOTYPE`): the card with only
  the inset frame's mana cost, power and toughness, and the color that mana cost gives (719.3b). The values are the card's
  content (`"prototype": {"manaCost", "power", "toughness"}`, `CardDef::prototype`); the face is made from the card by
  `cantrip_api::prototyped_face` (one leaked definition per card for the process, `CardDef::prototyped` set), never written
  beside it, so it has every rule the card prints (719.5), and every card table registers it after its card. It is one of
  `faces_to_cast`, so it is offered wherever the card could be cast and judged as that face (719.3a), for its own mana cost or
  any alternative cost (the ruling: casting it prototyped is no alternative cost). The spell keeps the face as its copiable
  values (`Obj::copy`) and so does the permanent it becomes (`resolve`), so a copy of either is
  prototyped (719.2a, 719.3c-d); anywhere else, and once it leaves the stack or the battlefield, it is a new object with its
  normal characteristics (719.4, 400.7). `cantrip_mechanics::prototype::prototyped` asks whether an object is.
- **A damage event names its source as it dealt the damage**: `Event::Damage::known`, a last-known row pushed as it is
  dealt (`ops::dealer_known`, from the characteristics the damage was judged by), read through `History::damage_dealt` and
  `DamageDealt::chars`, so "a creature that, at the time it dealt that damage, was an Assassin creature ... under your
  control" (freerunning, 702.173a) asks what it was then. It made `Event` 28 bytes rather than 24.
- **A card exiled face down has no characteristics (406.3a)**: `layers::chars` gives a face-down card outside the
  battlefield and the stack (`Obj::face_down_card`) those of `intrinsic::NO_CHARACTERISTICS` - no name, no mana value, no
  types, no abilities - for every reader, so nothing that counts or matches cards in exile sees what it is, and its abilities
  function nowhere. Who may look at it (`seen_by`, 406.3) is knowledge, not characteristics: the host view shows them the
  card, and a script names it by its card (`Game::known_name`). Playing it is asked of the resulting spell or land (406.3a-b,
  601.3): while the offers, the costs a menu row shows and a cast during resolution are worked out, `layers::judged_face_up`
  names that one card on `GameState::judged_face_up` and the layers give it the card's characteristics; as it is played,
  `ops::turn_up_to_play` turns it face up just before the announcement (601.2) or the land play.
- **A spell not yet cast is judged as the spell it would be (601.2a-c)**: a spell is on the stack, as the face it is cast as
  (709.3, 716.3, 712.6, 721.3), under its caster, before its modes and targets are announced. `layers::can_target` judges a
  spell whose card is elsewhere on everything that does not read it; where something on the board reads the spell that would
  target (`layers::targeting_readers`: a hexproof from a quality, a permanent's or a player's, a protection, a
  `TargetingRuleKind::Forbid`),
  `actions::priority_options` and the casts an effect makes (`cast_ways_during_resolution`,
  `could_cast_transformed_during_resolution`) judge each cast with modes or targets again with the card put on the stack for
  the moment as that spell (`ops::as_cast`, taken back after, with what the layers had worked out for the position set
  aside and put back: `GameState::set_derived_aside`), so every effect that applies to it there applies. A permission to
  cast as though it had flash (601.3b, 601.3e) is judged the same way (`cast::as_cast::SpellsAsCast`, open while
  `priority_options` answers): where one exists (an effect's `CastAsThoughFlash`, a permanent's `flash_rules`) and the spell
  could differ from the card where it is - a static ability that functions outside the battlefield exists
  (`layers::statics_everywhere`), or the card has a characteristic-defining ability - the offer takes a cast it has not
  judged as having no permission, asks for it where a cast at instant speed could be paid, and is made again once a
  judgment grants one (Rattlechains flashes an opponent's creature card that their own Arcane Adaptation makes a Spirit as
  their spell); suspend's timing (702.62a) reads the same. With neither, the card where it is has what its spell would have,
  and is read there. An alternative cost another permanent gives (118.9: Dracogenesis's "Dragon spells") reads the spell's
  characteristics so judged (`cast::as_cast::spell_chars`, through the view `AsSpell`), and the card where it is for anything
  else (Omniscience's "from your hand"); a cast an effect makes judges them at once (`chars_as_cast_now`). A ban
  on spells with some qualities (`spell_rules`) is judged on the spell there too, for each cast offered and each suspend
  (`casts_forbidden_on_the_stack`) and each cast an effect makes. The cost changes read a face through
  `layers::chars_as_face`: the card where it is, with the face's values (`GameState::judged_as`), through the layers - and,
  in the offer, the spell's characteristics judged on the stack where they differ (`spell_chars` in `deltas_watched`: Herald's
  Horn with Arcane Adaptation makes an opponent's creature card the caster casts cheaper).
- **A card's printed characteristics are made once** (`CardTable::printed`), as a pure function of the card, both
  before and after the ability layer, so an object nothing acts on costs a lookup.
- **The static-ability sources are found once per position** (the epoch cache above), not on every query.
- **A static ability whose condition is about the past** ("as long as you've lost life this turn", "as long as this Aura
  entered this turn") asks the event history (`LayerQuery::history`, the same records `q.history()` reads). The effect of
  a static ability is not locked in (CR 611.3a): the layers apply it whenever its condition holds as characteristics are
  computed. The history is a pure function of the position - kept beside the state, restored with it as the game tree
  moves, never cached - so every layers entry point (`layers::chars`, `can_target`, `targeting_rule`, `summoning_sick`,
  `describe`) is handed the log with the state. No cache holds characteristics: only the static-ability source list is
  cached on the epoch, and which permanents have static abilities does not depend on the history, so recording an event
  (which does not move the epoch) needs no invalidation; the condition's answer changes the moment an event is recorded
  and the moment a new turn begins. Essence Channeler and Shardmage's Rescue read it; the "this turn" conditions printed on
  Tenured Concocter, Thornfist Striker, Brightspear Zealot, Eyekite and the celebration cards are the same shape.
- **A noncreature permanent has no power or toughness (CR 208.3):** every read of an object's characteristics once layer 4
  has settled its types (`layers::chars_before`, and the layers' own reads of other objects) gives a noncreature permanent
  none, a Vehicle's printed box included, so no reader checks "is it a creature" to get 0 (`.power.unwrap_or(0)`, CR 208.5).
  The layer pass itself keeps what it worked out, so an effect or a counter that modifies a noncreature permanent's power
  applies the moment it is a creature again (CR 208.3a). A noncreature object off the battlefield keeps what it prints.
  A creature no value is given for (a land made one with no size named) is 0/0 as layer 7c begins (CR 208.5), so its
  counters count.
  The host sends the printed box apart (`ObjectView::printed_power`), for the face to draw.
- **No strings at runtime:** keywords, types, subtypes and colors are enums or bitsets, card behavior is reached by
  function index, and nothing about a card is read from JSON while a game runs.

### The layer pass (built; the design as reviewed)

**Why.** CR 613.8 orders *effects*, not objects. An effect depends on another if applying the other "would change the text
or the existence of the first effect, what it applies to, or what it does to any of the things it applies to"
(613.8a(b)). Today `layers::chars_before` works out each object alone, and orders a layer's effects by what that one
object shows (`in_order`, `by_dependency`, `ready`). A dependency visible only through another object is missed (KI-41).
The pass fixes one application order per layer per position, over every object the layer's effects could reach. That
order is the same whichever object is asked about.

**Entries and what each declares.** An *entry* is one part of one effect, in one layer or sublayer:
- a static ability's part (its own, or one granted to an object; 613.7a);
- a resolved effect's part - all its parts in the layer on one object where it has several ("becomes a green Elk creature"
  sets the card type and the creature type). The changes of layers one instruction makes from one source are one effect
  (`Game::effect_scope`: the outermost `Cx::instruction` open, until an `end_sentence`), made at one timestamp (613.7b).
  Its parts are simultaneous, so they apply by what each does and not in the order the code made them
  (`layers::part_rank`: card types set, then what takes away, then card types added, then a family of subtypes set -
  judged on the types the effect made - then what adds); a part that does something only to some objects (a creature
  type set, only to a creature) is judged where it comes, and the dependency system asks of each part
  (`parts_apply_differently`). An effect that depends on it waits for all of it (613.8b) and never applies between two
  of its parts;
- the continued part of an effect begun in an earlier layer (613.6);
- a keyword counter (613.7c).

Each entry declares, at table construction (for statics and granted statics) or when the effect is made (for resolved
effects):
- its *write set*: which characteristics its `apply` changes. Types, subtypes, colour, abilities, P/T, control, text and
  name are separate bits.
- its *read set*: which characteristics its reach (`affects`), its condition and its `eval` read; whether it reads the
  history; and which zones it reaches (battlefield; stack; hand, graveyard, library and exile for `everywhere` statics and
  `affects` over those zones).
- an `eval` beside `apply`, described next.

**`eval` and `apply`.** `eval(view, object)` works out the effect's instruction for one object it applies to:
- the N of "+N/+N" with N counted;
- the colour set;
- the ability list granted or removed;
- the P/T set;
- the types set or added;
- the controller.

`apply(instruction, chars)` carries the instruction out. The "what it does" criterion compares instructions, never
resulting characteristics. Take "has flying" and "loses flying" on a creature with printed flying (613.9). Applying
either one changes neither the other's reach nor its instruction ("add flying" and "remove flying" stay what they are),
so they are independent and go in timestamp order. Comparing results would make each "depend" on the other, through
whether flying is already there. Akroma's Memorial and Turn to Frog behave the same way: the Frog's "loses all abilities"
in layer 6 does not change what the Memorial's grant does.

**When a layer builds a pass.** A layer builds a pass only when some entry B in it could change another entry A of the
same layer. That means B's write set meets A's read set, or B strips A's source (existence; see below). Otherwise the
layer applies in timestamp order per object, as today, and nothing is built.

So an anthem plus Giant Growth never builds a pass: both write P/T in 7c and neither reads P/T, colour or anything the
other writes. A plain board builds none. The gate is on the entries present in the position, never on the card table.

**The set of objects.**
- Every permanent except phased-out ones (702.26b: a phased-out permanent is treated as though it doesn't exist, so it is
  outside every set, and its own static abilities do nothing).
- Every object on the stack.
- Every object a resolved effect names.
- Every object in a zone that an entry's declared zones reach.

Cards outside the game (sideboards) take characteristic-defining abilities only (604.3). Effects don't reach them, so
they are worked out alone. Abilities on the stack are outside the set, as now: their text is their source's.

**Existence.** An entry exists while:
- its source has the ability that generates it;
- its condition holds (an "as long as" that turns false makes the entry not exist);
- its source is where the ability functions (the battlefield, or any zone for `everywhere`).

Applying B changes A's existence when B removes A's ability from A's source, makes A's condition false or true, or (in
layers 1-4) changes whether A's source is a permanent whose ability functions. Examples of B: "loses all abilities"
(613.1f), a land-subtype setter under 305.7, a type change that turns a condition.

For 305.7, the abilities lost are those from the land's text, including text a copy effect gave it (KI-51: a land whose
subtype is set loses the abilities a copy effect gave it and keeps the other copiable values).

Entries also appear part-way through a layer. A static ability granted in layer 6 whose own part is in layer 6 (Rune of
Flight grants Colossus Hammer "Equipped creature has flying"; the Hammer's own "loses flying") enters the layer-6 order
as soon as its grant has applied. Its timestamp is the later of its object's and the granting effect's (613.7a). It is
re-stamped with the object, keeping the relative order (613.7e). Here the Rune's grant stamps it after the Hammer's
"loses flying", so the creature has flying.

An entry is dropped when its source loses the ability part-way through the layer, unless the entry began in an earlier
layer (613.6: it goes on). A granted static with parts in layers 4-6 joins those layers once it is granted. A layer-6
grant of a static that has a layer-4 or layer-5 part cannot apply that part, because those layers are done. Its parts in
layer 6 and later apply. Today's code ignores granted statics whose parts are earlier than 7a, and refuses them at table
construction. The pass keeps that refusal for parts in layers already done, and applies a granted static's parts in
every layer from the grant's own onward.

**613.6: the set is fixed when an effect first applies.** The first time an effect applies, in any layer, the set of
objects it applies to is recorded. Every later part of that effect applies to the same set, even if the ability is gone.
A begun effect therefore cannot depend on anything through "applies to" or through "existence"; it can still depend
through "what it does" (its later parts' `eval`).

This settles Humility and Opalescence in both orders:
- Opalescence's type change begins in layer 4, so its layer-7b part keeps its set (Humility among them, as a creature).
- Humility's 6 and 7b parts begin in layer 6, on the creatures of then.
- Their order in 7b is then by timestamp, as the rulings give.

**Building one layer (613.7-613.8).** The working copy holds each object of the set with what the earlier layers left it.
While a layer is being built, every characteristic a reach, condition or `eval` reads, of any object, is read from the
working copy as it stands at that point in the layer.

Dependencies are judged on this working copy at every step - the whole board with the effects applied so far - and judged
again after each application (613.8c); never on a pair of effects against all the rest. A depends on B when all of these
hold (613.8a):
- both are in the same layer and sublayer;
- both or neither are characteristic-defining abilities (CDAs go first, among themselves; 613.3);
- applying B to the working copy would change A's text (B is a text change to A's source), A's existence, A's reach, or
  A's instruction (`eval`) on an object in both reaches.

These are judged only over reach(B), restricted to where A's declared zones meet B's. An object B doesn't reach is
unchanged by B, so A's reach and instruction there are unchanged.

Of the ready entries (below), the earliest-timestamped applies, and then dependencies are judged again (613.8c). The judging is
incremental. After B applies, only the pairs whose read set meets B's write set are judged again, over the objects B
changed. Trial applications go into a copy-on-write overlay of the working copy (only the objects touched are copied),
which is then dropped.

**"Ready" (613.8b), decided: reading (C), `docs/rules-exceptions.md` RX-3.** 613.8b says a dependent effect waits for
all of the effects it depends on, and that "if several dependent effects form a dependency loop, then this rule is
ignored and the effects in the dependency loop are applied in timestamp order". Where a member of a loop also depends on an
effect outside it, only the dependencies inside the loop are ignored: the loop is broken by timestamp order among its
members, and every other dependency is kept, so the graph is a DAG. An entry is ready when every unapplied entry it depends
on is in a loop with it. Of the ready entries the earliest-timestamped applies. The two readings not chosen were:
- (A) the loop waits as a unit for every outside dependency of its members;
- (B) the rule is ignored for the loop's members entirely.

Every dependency is judged on the working copy as it stands at that step: the whole board with the effects applied so
far, re-judged after each application (613.8c). It is never judged on one pair of effects against all the rest; the
held KI-41 branch did that, and it contradicts 613.8c.

The Arcane Adaptation board (`blood-moon-life-and-limb-and-arcane-adaptation-making-a-saproling-depend-through-the-layer`,
held with KI-41) has Life and Limb (turn 1), Arcane Adaptation naming Saproling (turn 3) and Blood Moon (turn 5), all in
layer 4. Its starting graph, judged on the working copy:
- Arcane Adaptation and Life and Limb depend on each other, so they are a loop.
- Life and Limb also depends on Blood Moon.
- Blood Moon depends on nothing.

Results under each reading (C, decided, is the engine's):
- **(A):** Blood Moon, then Arcane Adaptation, then Life and Limb.
  - Taiga is a plain Mountain, tapping for {R}.
  - Llanowar Elves are a Creature Land, Elf Druid Saproling Forest, keeping {G}.
- **(B):** Life and Limb, then Arcane Adaptation, then Blood Moon.
  - Taiga is a Land Creature, Mountain Saproling, 1/1.
  - The Elves are a Creature, Elf Druid Saproling, keeping {G}, and not a land.
- **(C):** Arcane Adaptation, then Life and Limb, then Blood Moon.
  - Taiga is a Land Creature, Mountain Saproling, 1/1.
  - The Elves are a Creature Land, Elf Druid Saproling Mountain, tapping for {R} (305.7).

The held scenario expects (C). Tests pin the other two timestamp orderings of the same board, among them Blood Moon on turn 3
and Arcane Adaptation on turn 5.

**Layers 1 and 2.**
- **Layer 1:** copy effects and face-down values stay the copiable values the per-object pipeline starts from. A copy
  effect's values are fixed when it begins (707.2b, 707.2c), so layer 1 has no cross-object dependency left to judge.
  `Copiable` keeps CR 707.9d CDA exclusions per text acquisition: three packed bytes for the primary text, the existing
  merged components and each exception-text slot. Its characteristic-replacing builders exclude only texts already
  present; later `with_text` acquisitions are not excluded by an inherited stated characteristic (604.3a, 707.9a).
  `CardTable::texts` / `texts_linked` walk component exception texts too, using their component's link; the layers read
  the same walk with its exclusions, using their effective values for a face-up query (708.8) rather than the actual
  face-down text. Component-link lookups and replacement/prevention walks use the same origin metadata, including for
  a single object copying a merge. Rebuilding a merge distributes its prior group exclusions into the existing
  components before adding new ones. Losing a CDA leaves the primary card's box, not an exception or lower component's.
  Exception ability and text instance counts are `u32`, with plain arithmetic: Thespian's Stage copying itself as Lotus
  Field, untapped by Kiora's Follower with Illusionist's Bracers, can pass 255 repetitions. Instances share their existing
  distinct-ability slot; the six-slot capacity and its full-list behavior are unchanged.
  305.7's removal of what a copy effect gave a land is recorded by the layer-4 pass: per land, the point in the order at
  which its text abilities, including copied ones, went. Layer 6 reads that record.
- **Layer 2 (control):** ordered by the same rules (`layers::control_order`): its effects - control-changing static
  abilities and resolved control effects - in timestamp order unless one depends on another, a reach judged on what layer 1
  made each object and the controllers the effects applied so far leave (`LayerQuery::controller`), a loop broken by
  timestamp order (RX-3). Its result is written to the stored controller where control is settled (at every event, added
  effect and instruction's end), and every reader keeps reading the stored controller.

**Fixed eagerly, applied lazily.** Building a layer fixes its order and each entry's recorded set, nothing more.
- An object's characteristics through a layer are applied on demand: the entries of the order that reach it, in order,
  with their instructions.
- They are memoised per (object, layer, point in the order).
- An object asked about outside every set is worked out alone, and nothing it computes mid-layer is ever cached.

**Re-entrancy.**
- A pass is built into a local value and installed only when it is complete.
- While layer L is being built, a read of a later layer's characteristics answers from the working copy as it stands in
  L, plus the earlier layers' passes. Layers after L are not yet applied to anyone, which is what the rules see at that
  point.
- A request to build or read a pass while one is being built for the same position is a bug. Under CANTRIP_VERIFY it
  panics; otherwise it is answered from the working copy.
- The pass is never built or read while any of these is set:
  - `judged_face_up`;
  - `judged_as`;
  - the `GIVERS`, `WATCHED` or `WATCHING` ability-giver tracking;
  - the 305.7 and "loses all" `finding` flags.

  Those paths work their object out alone, uncached. The same holds for `as_it_would_exist` (a permanent about to enter,
  614.12), and for last-known information and look-back snapshots: each builds its own pass on its own state, in a local
  value, and never writes the live cache.

**The cache and its key.**
- A `RefCell<Option<Rc<LayerPass>>>` on `GameState`, no part of the position or the journal. A clone of the state shares
  the `Rc` or drops it; it never copies a large pass.
- The key is a *characteristics epoch*. It moves only on writes to layer inputs: objects' zones, timestamps, status,
  counters, attachments and face, effects, permissions that grant abilities, and control.
- `log.len()` is in the key only for a layer with an entry that reads the history.
- Re-stamps (613.7e-g: attaching, turning face up or down, transforming) move the epoch through the timestamp write.

**CANTRIP_VERIFY cross-check.** For each object asked about, the characteristics from the pass are compared with the
object worked out alone wherever the two must agree: a layer with no pass, or an object no entry with a dependency
reaches. A mismatch panics.

**What goes.** `in_order`'s snapshots and its waiting, `by_dependency`, `ready`, and `lost_to_statics` and
`land_text_lost` as separate fixpoints (their answers become the pass's records). KI-41's held per-pair judgement
(`through_others`, `layer_dependencies`) is not landed.

**Performance acceptance.**
- The normal bench must be within noise of main.
- The layers deck (Life and Limb, Blood Moon, Arcane Adaptation x4) must be at or below main's ~395 us per decision.
- Measured against main and against 8b841db84 (the per-pair judgement, ~5,100 us on that deck).

**Tests.** Kept: the existing layer-dependency scenarios and Rust tests, and KI-41's held tests (the Arcane Adaptation
scenario, `layer_dependency.rs`, the reviewer's order and off-field probes). New:
- the 613.9 pair: "has flying" and "loses flying" on a creature with printed flying, in both timestamp orders;
- Akroma's Memorial with Turn to Frog;
- Rune of Flight on Colossus Hammer, the creature equipped;
- Humility and Opalescence, in both orders;
- Blood Moon and Urborg, Tomb of Yawgmoth, in both orders;
- the 613.6 examples (Act of Treason; the "become 2/2 artifact creatures" set kept into 7b; Svogthos);
- Conspiracy with Arcane Adaptation, reaching cards in hand and library;
- a phased-out Changeling;
- a face-down card judged face up under Painter's Servant;
- Vesuva copying Urborg under Blood Moon;
- KI-61's loop (a land's own layer-4 ability beside Blood Moon);
- the same characteristics for two objects asked in either order.

### Card data: three sources

1. **Characteristics, generated.** Name, mana cost, types, colors, power and toughness, loyalty, core keywords and
   rules text are `content/<dataset>/cards/<card>.json`, which the client also draws from, so the engine and the
   client cannot disagree. `crates/cantrip-oracle/build.rs` turns them into Rust constants at build time (into `OUT_DIR`; nothing
   generated is checked in, so adding a card adds files and edits none). The subtype enum in `cantrip-state` is
   rules data, every subtype of CR 205.3, edited only when the rules add one; the build fails naming the card
   and the subtype if a card prints one that is not there. A card with nothing but characteristics (a vanilla creature, a basic
   land) needs no file. An MTGJSON import may replace the hand-kept JSON later.
2. **Behavior, in Rust.** Every ability: a card's file adds behavior with struct update syntax over its generated
   constant (`CardDef { spell: ..., ..oracle::LIGHTNING_BOLT }`). The compiler checks all of it, so there is no
   load-time validator, nothing is parsed at runtime, and a typo is a build error rather than a surprise in a game.
3. **Presentation, in JSON, editable without a rebuild.** Art and frames, never read by the rules. Planned: a
   variant list per card (`content/<dataset>/presentation/<card>.json`, keyed by the card's name) with an art asset,
   artist, frame template and a default; decklists may name a variant; `Cantrip.Art` serves art by card and variant.
   The tag rides outside the rules state and is shown under the same visibility as the card's identity.

### Events and triggers

Triggers are indexed by the kinds of event they listen for (`EventMask`), so an event checks only the triggers that
could match it. The mask uses 128 bits, with distinct bits for exerting, tapping, mutating and transforming
(CR 701.43a-b, 701.26, 702.140). Both the trigger index (`EventMask::of`) and the history's filing
(`EventMask::of_history`) therefore keep those different rules events separate; the recorded `Event` stays unchanged.
Two kinds few cards listen for are looked at for triggers only while something in the game could trigger on them
(`settle::listened`, over the card table's `Listeners` for the kind and the objects there are now, those an ability could be
lent from among them - Koh, the Face Stealer's card in exile - but none in a hidden zone): a triggered ability
being put on the stack (`Event::TriggerOnStack`, not recorded either while nothing listens) and a spell or ability
resolving (`Event::Resolved`, always recorded, as the history is asked of it). What a resolution triggers is looked for
once the spell or ability has left the stack (`resolve::resolution_triggers`; CR 608.2n, Tom Bombadil's ruling): a
permanent the resolution put onto the battlefield sees it, and the state-based actions are checked between it and the
trigger going on the stack. One that is countered or has no legal target does not resolve (CR 608.2b) and has no such
event, and neither has a mana ability, which is never on the stack (CR 605.3b, 605.4a).
Which of a Saga's chapter abilities is its final one (CR 715.2d-e) is judged of the Saga then, or as it last was, with the
`final_chapter` the state-based action reads too (`triggers::FINAL_CHAPTER_ABILITY_OF_YOUR_SAGA_RESOLVES`). What that makes
of a Saga that became a copy of another with the same final chapter number, and of one that has phased out, are readings the
owner is asked about, not settled rules.
Where a triggered ability functions (CR 113.6) is `TriggeredDef::functions`, and the engine asks it in
those zones only, so no matcher checks its own zone: the battlefield, unless its trigger condition can't trigger from
there (CR 113.6k) - "when you cast this spell" is made by `when_this_spell_is_cast` and functions from the stack, "when
this card is put into a graveyard from anywhere" is a shared trigger that functions from the graveyard, "when you discard
this card" functions wherever a discarded card can end up (`WHERE_A_DISCARD_ENDS`, a library included: CR 113.6k,
702.29c), a discard being the event rather than a move to a graveyard (Sand Golem's "return this card from your
graveyard" included). A card a discard put into a hand or a library unrevealed has undefined characteristics (CR
701.9c): `Event::Discarded::undefined` says so in the history, its own abilities trigger on nothing, and what asks what
was discarded reads it through `cantrip_mechanics::hand::discarded_card`, never `chars` (Aclazotz's land card, Seasoned
Pyromancer's nonland cards). A cycle (CR 702.29c) is the discard paying a cycling or typecycling ability's cost
(`ActivatedDef::cycling`, set only by the keyword's shared mechanics and held to the Oracle text by
`cantrip-cards/tests/cycling_matches_oracle.rs`), never another "Discard this card" cost (channel): `Event::Cycled`
follows that `Discarded` in the discard's batch, naming the same object, the card where it ended - or its own text
names the zone (CR 113.6b, 113.6m: "return this card from your graveyard"), which the card declares with `functions_in`.
The command zone is one such zone: an emblem's abilities all function there (CR 113.6p), but a card there - a commander,
a dungeon - has only those that say so (eminence, "if Edgar is in the command zone or on the battlefield", CR 113.6b), its ability
controlled by its owner (CR 109.4, 113.8); its battlefield abilities - triggered, state-triggered, static (`StaticDef::from`
is `Command` for one of the command zone) and play rules - do nothing there (`CardTable::is_emblem` tells the two apart).
Its cost changes function there when `CardDef::cost_changes_function_in` names the command zone (The Ur-Dragon's "as long
as [this] is in the command zone or on the battlefield, other Dragon spells you cast cost {1} less"), found beside the
battlefield's by `cost_change_sources`; never for its own cast, by which time it is on the stack (CR 601.2a, 601.2f).
Its activated abilities function there when their text names the command zone (commander ninjutsu, CR 702.49d: "from
your hand or the command zone"): an activated ability names one zone in `ActivatedDef::from` and a second in `also_from`
(`ActivatedDef::functions_from` asks both), and the offer walks the cards a player owns in the command zone after their
hand, graveyard and exile, its owner activating (CR 602.2) - an activation, never a cast, so no commander tax (CR 903.8).
`CardTable::functions_elsewhere` says per card which other zones to look in - and the rules' own abilities the layers give
for a keyword are looked for where that keyword's object can trigger: suspend's two (CR 702.62a), which function in exile,
on a card in exile that has a time counter or that the event took its last from, whether it prints suspend or gained it
(Delay, Epochrasite; a keyword an effect gives a card in exile applies there, as an ability does) - and
`cantrip-cards/tests/functioning_zones_match_text.rs` holds every ability's zones, declared or derived, to its words and
its card's Oracle text. "Leaves the battlefield" look-back (CR 603.10) reads the frozen last-known rows. Whether a triggering
looks back is the rules' to say from the event it matched (`CardTable::looks_back`), never a card's: a zone change
from the battlefield (a sacrifice's included) or from a graveyard, an object all players can see put into a hand or a
library, a permanent phasing out, an unattachment, a countered spell, a player losing the game. The two things a
zone-change event can't show are read from the ability's own trigger-condition words as the table is made
(`read_zone_words`): "from anywhere" (CR 603.6c: never a leaves-the-battlefield ability) and a card leaving a graveyard
(which looks back on a card put onto the battlefield from a graveyard, an enters-the-battlefield event for every other
ability, CR 603.6a). Whether all players could see the object is decided by the move as it is made
(`ops::seen_by_all`): a card in a hand or a library is public only while a reveal of it is in effect (CR 701.20a) - its
instruction moving it is the one that reveals it ("reveal it and put it into your hand": the reveal-and-move verbs,
`Game::return_to_hand_revealed` and its kin, mark the move; an effect's reveal lasts only through that instruction, so a
later draw in the same effect moves a hidden card), a replacement reveals it as it moves, a cost or announcement of a
spell or ability still on the stack revealed it (`StackItem::members`: behold, splice),
or its reveal triggered an ability not yet off the stack (miracle). Continuous library-top reveal is
`PlayRule::RevealLibraryTop` (Benjamin Sisko, Besieged; Garruk's Horde) for its controller's library, and
`PlayRule::PlayersRevealLibraryTop` (Field of Dreams, Lantern of Insight, Wizened Snitches) for every player's still in
the game, whoever controls it; any number of either reveal a top once. `library_visibility` owns the CR 401.5
announcement barrier and CR 401.6 identity renewal. A mana activation releases only its own barrier before
its immediate resolution (605.3b); a surrounding spell or ability announcement retains its barrier. Insertion and
final library ordering are one instruction;
shuffling interrupts the reveal even if the same card finishes on top. Static reveals carry a rules cause.
`Game::revealed_in_hidden_zones`, `visible_library_top` and `ops::seen_by_all` share that derived rule for host/AI
visibility and rules look-back. Play permissions remain independent. Frame snapshots and the currently revealed top
are journaled state, so `goto` undoes/redoes them with the rest of the game.
An effect that keeps a revealed card visible across its own choices uses `begin_effect_reveal` and `end_effect_reveal`
(Zur's Weirding, CR 701.20a). Replayed history holds balanced scope markers; moving the old object or shuffling its library
ends its visibility. A journaled optional frame offset guards the ordinary path: without an active frame carrying a reveal start no history is
scanned; otherwise the scan starts at the earliest such offset and ends at the current history. The offset survives staged
continuations and stays until its frame ends, even if its scopes have closed; rollback and replay restore it with the frame.
The library-top snapshot is a boxed slice, which pays for that offset without growing Frame. The history's `Event::Revealed` is what was shown,
never whether a card is revealed now. The card an ability is activated from in a hand or a library is revealed by the activation itself, one
`Event::Revealed` by the activator as it is announced and before any cost (CR 602.2a; a mana ability's too, CR 605.3; a
special action none, CR 116.2), and is not kept revealed while the ability is on the stack (RX-7 in
`docs/rules-exceptions.md`). No card declares anything. An ability that matches events of both kinds ("enters or dies") is
judged on each as that event says. An unattachment and a countered spell are announced just before they happen, so the
board they are judged on is the one before them. Phasing out and losing the game are recorded in the history but are no
trigger events yet (`EventMask::of` gives them no mask), so nothing triggers on them; the rule already says they look
back. No event records a change of control (CR 603.10d).

A static ability that stops abilities from triggering (CR 603.2: Torpor Orb's "Creatures entering don't cause abilities
to trigger", Doorkeeper Thrull, Hushbringer's "entering or dying") is a `CardDef::trigger_rules` entry, asked by
`collect_batch` of each event and each triggered ability the event matched (`Triggering`: its source, controller and
definition); true drops that triggering before it is put on the stack or counted against "triggers only N times each turn". Which permanents' rules
are asked follows CR 603.10: those on the battlefield after the event for an ability that triggers then (so a rule
entering with the permanent applies), those before it for a look-back ability (so one dying with the creature applies).
The rule judges the event through `Query` - an entering permanent as it is on the battlefield, copy and other effects
applied; a dead one by its last-known characteristics. Replacement effects and "as [this] enters" are not triggers and
are never asked about, and neither is the end of an "until" exile (CR 610.3, a one-shot effect). Whether a trigger's event is a sacrifice rather than the zone change it makes
(Hushbringer's ruling: "whenever you sacrifice a creature" still triggers) is derived, never stated by a card:
`Triggering::on_sacrifice` asks the trigger condition again of the same move made for no reason (`ZoneReason::Other`),
with the query and asker it matched with (`Triggering::condition`), and a condition that no longer matches named the
sacrifice. It is asked only when a rule needs it. The sources are found from the board, once per batch and only once
something has matched.

"Whenever [a creature or player] is dealt damage" is one constructor, `when_dealt_damage(filter)`: the card's filter says
which recipient its text names and what else it says of the damage (`DealtDamageFilter`, over `history::DamageDealt`), and
the engine asks it of each damage of more than 0, makes the recipient the trigger's subject, and adds up the damage dealt
to one recipient at once into one trigger (CR 603.2c; the enrage ruling of Ripjaw Raptor), where "whenever a source deals
damage to ..." is one for each source and is written with `when` (`TriggeredDef::sums`). The same `Event::Damage` matches
both, so the words decide, and the constructor is the only way to write them: `.sums_per_subject()` beside one does not
build, and `card-lint.py` flags a damage condition written by hand whose text says "is", "are" or "you're dealt".
`Trigger::or_when` adds other events to one ("becomes tapped or is dealt damage"), each its own trigger event.

"Whenever [something happens] for the first time each turn" is two questions, and `Trigger::for_the_first_time` is the half a
matcher can't ask. The matcher asks the event history whether it happened before this turn, and the history it sees ends just
before the events of the time being judged (`Game::history_end`), so two gains of life at once (two creatures with lifelink)
each find none before them; `for_the_first_time` makes them the one first time they are, one trigger for each instance of the
ability (CR 603.2c, 113.2c; `TriggeredDef::once_per_batch`). `cantrip-cards/tests/first_time_matches_text.rs` holds every ability with the
words to it.

Objects that move together (`ops::move_together`, and the tokens of one `create_tokens_worded`) are planned before any of
them moves (CR 614.12, 101.4): each one's copy and face (`prepare_entry`, done by the callers first), its own "as enters" choices and its zone-change
and entering-counter replacements and the last-known information of a permanent leaving are all worked out against the
game as it was before the event, then every object moves. So permanents entering together never see one another (a
creature returned with Gev or Containment Priest is untouched by them; Giada counts only the Angels already there), and
permanents leaving together all still see one another (Dauthi Voidwalker dying with an opponent's creature exiles it).
A permanent's own "enters with" and "as this enters" abilities (`CardDef::enters`, its own and those of what it enters
as a copy of) apply only if, as it would exist on the battlefield, it would still have its abilities (CR 614.12, Yixlid
Jailer's example): under Humility or Dress Down a creature enters with none of them (a Walking Ballista with no counters,
a Clone copying nothing). `prepare_entry` asks it by putting the object on the battlefield for the moment of the question,
under the player it enters under and as the copy it enters as, and reverting that; only while a "loses all abilities"
static ability is on the battlefield (`layers::loses_all_static_applies`).

A static ability that makes triggered abilities trigger an additional time (CR 603.2d: Elesh Norn, Mother of Machines,
Panharmonicon, Teysa Karlov, Harmonic Prodigy) is a `CardDef::additional_triggers` entry, the same shape asked of the same
permanents (CR 603.10) after the suppressing rules: a triggering they stop is never doubled. Each entry that says yes adds
one triggering (two Elesh Norns make three), so a "one or more" ability triggered once for a batch triggers once more for
each such ability that applies to any of the batch's events. The triggerings are separate (`collect_batch` pushes the
pending trigger that many times): each is ordered, gets its modes and targets as it goes on the stack, checks its
intervening "if" again as it resolves (CR 603.4), and counts against "triggers only N times each turn" (no numbered rule covers that wording), so a
once-each-turn ability under a doubler still triggers once. `Triggering::permanent` says the ability is a permanent's: a
delayed triggered ability is no ability of the object (CR 603.2d, 603.7) and is never asked about, and an ability of a
card in another zone or of an emblem (CR 114.4) is not "of a permanent". Triggered mana abilities (CR 605.1b) are asked too, each
triggering resolving at once, its intervening "if" asked as it triggers and again as it resolves (CR 603.4). One that an event of a mana ability under way triggers resolves as that mana ability ends
(CR 605.4a, `pay::window::activation_triggers`): where it may look back on the event (CR 603.10a), `collect_batch` finds it
among the permanents as they were just before the event, as it finds any look-back ability, and keeps it for that end
(`ManaInterval::found`) instead of the stack - Crime Novelist, an artifact under Mycosynth Lattice, sees its own
sacrifice to Ashnod's Altar; the others are asked of the board as the mana ability ends.

A resolved effect that makes a chosen permanent's abilities trigger again (Lwaxana Troi, Charming Guest) is read from
the active continuous effects, independently of its source's abilities (CR 611.2a). Each effect adds one triggering;
the existing `Then` snapshot preserves these effects for look-back events (CR 603.10a). Its "for as long as" duration
ends permanently when its condition fails (CR 611.2b).

Beam me up uses a part of its own (`cantrip_mechanics::beam_me_up::BEAM_UP`), returning its creature through the ordinary
return-to-hand procedure. Its `PayRule::banned_as`, `CostPayment::BeamUp`, lets an active static restriction forbid that payment (Marooned,
CR 101.2, 118.3), while other effects and costs can still return the same permanent to hand.

A trigger event is asked of the ability's source and controller (`TriggeredDef::fires`, an `Asker`): a matcher that says
"you" is written `when_asked` and reads the controller it is given. For an ability of a permanent that is the permanent's
controller; for a delayed triggered ability it is the delayed ability's own controller, the player who controlled the spell
or ability that created it (CR 603.7d-e), whoever controls its source afterwards and wherever the source has gone. Its
intervening "if" is asked with the same controller as it triggers. The asker also names the ability asked
(`Asker::instance`): the reference and the instance its stack item will carry (`StackItem::asked`), so "do this only once each
turn" (CR 603.2h) asks the history for what that ability did (`cantrip_mechanics::history::done_this_turn`) - never for
an ability named from the object's card, which a merged permanent's ability under its top card is not printed on (CR
702.140e).

A state trigger (CR 603.8: Mazemind Tome's "when there are four or more page counters on this artifact", Dandân's "when
you control no Islands") listens for no event: `state_triggered` gives it a `TriggeredDef::state` condition, asked of each
permanent and emblem after every event (in `collect_batch`'s `consider`, on the characteristics already found there) and
again each time a player would receive priority (`settle::state_triggers`, for a state that changed with no event), before
each check of the state-based actions, so a state a resolution left and a state-based action ends has still triggered (CR
704.3: Thespian's Stage that became a Dark Depths with no ice counters and lost the legend rule). A change with no event in
the middle of a resolution - an effect beginning (`Game::add_effect`) or ending, an object becoming a copy - asks them too
(`Cx::state_changed`, `settle::state_triggers_now`), so a state true only between two instructions of one resolution
triggers. A resolving spell or ability is a run of instructions (CR 608.2c), each judged once it is done and none half-done (`StateCheck` in `cantrip-rules/src/lib.rs`): an "each" or "all", an animation or "gets +2/+2 and gains trample" is one (CR 611.2c). Where the rules make the step themselves the engine judges between: each draw of several (CR 121.2), each mode of a modal spell (CR 700.2d), each half of a fused split spell; an event judges the board as it happens. Elsewhere only the card's text knows, so a card that changes the game with no event more than once in a resolution says, between each two such changes, either that they are one instruction (`cantrip_api::instruction`, `Game::one_instruction`; engine calls such as `add_effect` are each one already) or that one ends (`Game::end_sentence`). Under `CANTRIP_VERIFY` a resolution that says neither is refused, naming the card (`Cx::unsaid`), so the corpus - which runs every line of every card - finds a card that has not said it; `cantrip-cards/tests/one_instruction_loops.rs` finds a loop of such changes over a set of objects, which a scenario with one object in the set would not. Unsaid, a resolution is judged as one instruction. A staged run (`Game::ask_then`) that stops at a question keeps an unjudged change in its frame (`Frame::unjudged`) and goes on with it when answered; a run redone from its start is judged when it is redone. Only the objects that could have one are asked: a card as it is now
(face or copy) that prints or gives one (`CardTable::state_triggers`, its `delayed` list included), a copy's exception
abilities, an effect's granted ability, and every permanent while a static ability that gives others abilities is on the
board (`CardTable::ability_grants`). It
triggers while the condition holds unless it has already triggered and not left the stack - found this batch, pending, or
on the stack (`state_trigger_waiting`) - so it triggers again once it has resolved or been countered, if the state still
holds; an object that changed zones is a new one with a new ability (CR 400.7). It is told by its instance
(`PendingTrigger::asked`): the same ability twice on one object triggers twice (CR 113.2c).

Where the affected player chooses which of several applicable effects applies first (CR 616.1, `replace::choose`), a set of
identical effects is one choice (RX-12, the owner's ruling): printed effects that only reshape the event, besides their own
`draws` and `wins` (no "you may", `then`, mana choice, added damage or tokens), the same ability with the same "you" and link, of sources alike
in everything but identity (`replace::same_effect`), that make the same of the event as it now is (`stackable_probe`). A
set is shown once with how many it holds; where every effect is in one set nothing is asked. Each still applies one at a
time through the same path. Lasting effects of spells and abilities and prevention effects are always asked.

Replacement and prevention bookkeeping belongs to the core action it modifies (CR 614.6, 615.7, 616.1): exhausting a
shield, consuming a one-use replacement and doing its `then` must not count as independent instructions of the spell
that caused the event. A simultaneous zone change, damage event or counter placement keeps one core instruction over
all its parts. A replacement or prevention callback still checks its own card's instructions at a separate resolution
depth; two changes in that callback still need `instruction` or `end_sentence`. The pending state check is carried into
the callback, so an event or explicit sentence boundary judges all pending changes, then the enclosing instruction's
source and depth are restored. One transient judgment bit propagates a boundary even when the callback subsequently
changes the game again; it is verifier call bookkeeping, not persisted rules state or a card history counter. The
caller's own pending instruction is never forgiven by entering a callback. Neither state-based actions nor additional
priority are introduced.

Damage replacements can expand the event before any damage is processed into its results (CR 120.4b-d, 614.6).
A printed or granted replacement's query-only `with_damage` callback declares `DamageComponent`s alongside its
reshape: `Additional` is damage introduced by a new source (Eye for an Eye), while `Redirected` retains the original
source, combat status and amount attribution (Harm's Way, Captain's Maneuver). Partial redirection uses the same
recipient validation as whole redirection (CR 614.9); an impossible destination leaves the original damage and a
once-only effect intact. A once-only replacement applies to every currently eligible component of this event before it is consumed,
including original damage brought to the same recipient by a partial redirection. Every branch inherits the effects
already applied to its parent (CR 614.5), and a newly
introduced source can be chosen for a remaining limited prevention shield (CR 615.7). Original sibling components
and additions finish replacement/prevention before any have results; source/controller characteristics and
life-dependent infect are read before those simultaneous results. `damage` and `damage_together` total the original
fragments, excluding additions; the existing singular `damage_result` returns the first actual original component.
Eye's added damage is noncombat: CR120.2a defines the creature's assigned combat damage, while Eye is the
spell source specified by its effect (CR120.2b; its2009-02-01 source ruling). Sharing the modified event does not
change that source or classification. All components are recorded and announced together. Prevention's additional effects (`PreventionThen`) still happen
immediately after that event (CR 615.5), so Divine Deflection remains a separate damage event. An ordinary replacement's
`then` is done then too (`replace::event`); such callbacks keep their instruction verification, and damage they return
(`Together::Damage`) is a separate event from the one they replaced part of.

A token creation grows the same way (CR 614.1a). Its tokens are one event per player, a group per definition and copy
(`replace::token_batch`), and an effect that applies reshapes every group it applies to (`apply`: Doubling Season's count,
Draconic Visitor's definition) and may add tokens to the event beside them: a static ability's query-only `plus` callback
(`ReplacementDef::plus`, `plus_tokens`), asked of each group as the effect left it, returns `Plus` groups. One for the
event (`PlusCount::OneForTheEvent`: "those tokens plus a Clue token", Quina, Case of the Pilfered Proof, Worldwalker Helm)
is added once however many groups asked for it; one for the group (`PlusCount::ForTheGroup(n)`: "that many" Squirrels,
the Food and Treasure of Academy Manufactor's "instead create one of each", whose `apply` has made the group the Clues) is
added per group with its count. Every added group is a group of the event from then
on (`replace::apply_to_each_part`): the effects not yet applied meet it (CR 616.1f) - Doubling Season after Manufactor
doubles the Food and Treasure Manufactor added - and the effects already applied, the one that added it among them, do
not (CR 614.5), so two Manufactors make three of each and stop. The tokens all enter together, one creation. A group added
for a group stands for the tokens asked for that its group stands for (the host an instruction attaches a token to, the
defender it enters attacking), dealt out in turn as Doubling Season's extra tokens are; one added for the event stands
for none.

A creation makes a player tokens only while they control fewer than `ops::MOST_TOKENS_A_PLAYER_CONTROLS` (512) tokens,
phased-out ones among them: a deviation the owner allowed (`docs/rules-exceptions.md`, RX-11; KI-180), since doublers of
token doublers - Extravagant Replication copying Doubling Season each upkeep - ask for 2^2059 tokens within four upkeeps,
and the engine's cost of each entry and what the client draws grow with the permanents there. `create_tokens_entering`,
which every creation goes through, judges it token by token, by the player each is created for (`token_room`, that
player's own tokens; nontoken permanents are not counted): a token is skipped before anything is asked about it once its
player has no room, and only a token that enters uses room up, so one that is not created (a copy of an instant, an Aura
with nothing to enchant, an entry sent elsewhere) leaves its place to the next. Each player gets the first of their tokens
that enter, in the order asked for and then added, and none at the limit; one player at it never stops another's. The
limit is on creating: a token that comes under a player's control by a control-changing effect is never refused or
removed. So that nothing on the way allocates past it or overflows, a token count is held at the limit as each
replacement effect applies (`replace::normalize`, beside damage's floor at zero; and a `PlusCount::ForTheGroup`), and a
count asked for is made a list no longer than it (`tokens_asked`): "twice that many" and "three times that many" stay plain
arithmetic under any number of doublers. Below the limit every count is exact. The token a copy of a permanent spell
becomes is not created (CR 111.13) and is not held to it.

A delayed triggered ability waits as a `Delayed` record in the state, on no object (CR 603.7): once at the next such step
(`DelayedWhen::Step`), at each such step for the rest of the game (`EachStep`: paradigm, CR 702.192a, which goes on whatever
happens to the card it came from; Cyclopean Tomb's "at the beginning of each of your upkeeps for the rest of the game",
made as it dies, its source the Tomb as it last existed; epic's upkeep copies, CR 702.50a), or on events: each one this turn (`ThisTurn`), until an event (`UntilEvent`), until a
player's next turn (`UntilNextTurnOf`), or the next one this turn (`NextThisTurn`: "when you next cast ... this turn", CR
603.7b, used up by the event it triggers on and ended with the turn if none comes; two made in one turn both trigger on
that event, Doublecast's ruling), or the next one of an object it watches, whenever that comes (`WhenEvent`: "when that
land dies or is put into exile, return it", earthbend, CR 701.66a; its `matches` is asked of its `subject`,
`Delayed::watched`, it is stopped as any triggered ability is, and nothing the object loses or gains changes it, CR
603.7c; dropped as a turn begins once that object has changed zones). Only the end of an "until" wait (`UntilEvent`) is
no triggered ability (CR 610.3), so nothing stops it. One watching an object on every event for as long as it lasts
(`DelayedWhen::watching`) is asked its `matches` of that object and its conditions of its source, this turn
(`WatchingThisTurn`: The Inner Light) or until a player's next turn begins (`WatchingUntilNextTurnOf`, made by
`cantrip_mechanics::delayed::until_your_next_turn_watching`: Tamiyo, Field Researcher's "until your next turn, whenever
either of those creatures deals combat damage", one for each creature). Each delayed ability is an ability of its own: a
"one or more" or summed one is batched per delayed ability, never merged with another that shares its source and card
ability (two watched creatures dealing combat damage at once are two triggers, Tamiyo's ruling).

A repeating event ability limited to the combat uses `DelayedWhen::ThisCombat`
(Goblin Flotilla and Melee). It remains active through priority in the
end-of-combat step, then expires as that combat phase ends, before an extra
combat begins. Ending the phase or turn early also expires it; one created
outside combat ends at cleanup at the latest. Continuous effects ending at
the same boundary settle before the watcher is removed, so their resulting
control-change events can still trigger it. An already pending trigger is not
cancelled by the watcher's expiry. Source departure and ability loss do not
remove a created watcher. Expiry uses the existing journalled delayed list;
no per-object fields or quantity types change.

`Game::delayed_trigger_with` exposes both existing typed roles for step-delayed abilities: an independent singular
`subject` and one real-object list (`Delayed::members`, read through `event_objects` on its stack item). Infinite
Authority carries the original enchanted creature separately from the opposing creature, including across its nested
end-combat/end-step callbacks; Gift of Immortality and Next of Kin carry the returned/new host separately from the Aura
card in its first graveyard incarnation. Source, controller, acquired text, words and creation moment remain those
of the creating ability (CR 603.7c-e). No object IDs delimit groups, and no extra persistent state is required. This
constructor accepts step variants only; event-delayed subject/list retention remains a separate procedure. The
existing subject-only and list-only constructors keep their previous behavior.

`Game::delayed_trigger_carrying` gives a delayed ability a value the resolution that created it chose for it to refer to
(`Delayed::chosen`, a `ChosenValue`: a card name, a color or a number; CR 607.2d, 603.7): The Clone Saga's "Choose a card
name. Whenever a creature with the chosen name deals combat damage to a player this turn". The value is the delayed
ability's, not its source's: the ability exists apart from the source (CR 113.7a), so a source that has left or chosen
again changes nothing, and a copy of the creating ability makes its own choice and its own delayed ability (CR 707.10).
Its trigger event and condition read it as `Query::delayed_chosen`; it rides its pending trigger to its stack item
(`StackItem::chosen`), which its effect and target filters read, and a copy of that item keeps it. A choice a permanent
keeps for its own linked abilities (`Game::remember_chosen`, Medomai's Prophecy's chapter II read by chapter III) stays on
the permanent.

An explicit step of the next turn (`DelayedWhen::StepOfNextTurn { step, of }`, Mishra's Bauble and Urza's Bauble)
waits for the first actual `TurnBegan` after the ability was created, optionally for a named player. It reads those
events after `Delayed::since`; extra phases and steps in the creation turn cannot satisfy it, and an extra turn
can. If the selected turn ends without the step, the wait expires instead of drifting to a later turn (CR 614.10a).
A later occurrence of the step within that selected turn still counts. This differs from `Step`, which waits for
the next actual occurrence even if it is in the current turn. The host includes both waits in the controller's
visible pending effects until they trigger or expire, using their source and ability text.

An instruction to transform (CR 701.27) is `ops::transform`, which turns a double-faced permanent over and records
`Event::Transformed`. An activated or triggered ability of a permanent that tries to transform that permanent does so only
if it hasn't transformed since the ability was put onto the stack, and a delayed triggered ability of it only if it
hasn't since that delayed ability was created (CR 701.27g); otherwise the instruction is ignored. The verb asks the
history: each `StackItem` keeps `since`, the history's head when it was put on the stack (as it is cast, as an ability
is activated, before its costs, CR 602.2a, as a triggered ability or a copy goes on the stack), and a `Delayed` keeps its
own, which its pending trigger and stack item carry; the resolving item's source transforming at or after that serial
stops it. An ability of another object and a spell are not stopped, and a permanent that left and came back is a new
object the instruction never finds (CR 400.7). Aang, at the Crossroads's delayed ability (its 2025-10-02 ruling), the
activated transforms of the Incubator token, Ulvenwald Oddity, Aang, Swift Savior, Norman Osborn and Temple of the
Dead, and Dowsing Device's and Cecil, Dark Knight's triggered ones are what it governs. Nothing in content converts (CR 701.28), so no convert event is recorded.

"As this [permanent] transforms (into [this face]), ..." is `CardDef::as_transforms` (`AsTransforms`, CR 701.27i: an ability
the permanent would have after it transforms "is applied while that permanent is transforming ..., not afterward"). It is
a static ability of the face turned over to, so `ops::turn_over` - where every transformation happens, an effect's
(`Game::transform`), the permanent's own ability's (`transform_by`) and day and night's - turns the permanent over, then
applies the ability of the face now up unless the permanent has lost all its abilities there (CR 613.1f), with its
controller as "you", and only then records `Event::Transformed`. The ability may ask a question, so the transform verbs,
`Game::become_day`/`become_night` and the day/night procedures return the suspension and the run replays as every
question does. A permanent put onto the battlefield transformed did not transform (CR 712.11a) and never reaches it.
Sephiroth, One-Winged Angel ("you get an emblem"), Shinryu, Transcendent Rival ("choose an opponent"), Curse of Leeches
("attach it to a player") and Olag, Ludevic's Hubris print it; `cantrip-rules/src/as_transforms_tests.rs` proves it over
test cards. The benchmark measured 11.57 and 11.55 us per decision before and 11.15 and 11.26 us after (with two noisy
runs of 11.93 and 13.57 between, on a shared machine, 2026-10-18): the check is one field read per transformation.

"As this [permanent] is turned face up, ..." is `CardDef::as_turned_face_up` (`AsTurnedFaceUp`, CR 708.11: an ability the
permanent would have face up "is applied while that permanent is being turned face up"), the same shape for `ops::turn_face_up_as`,
where every turning up happens (a special action's, an effect's). Once the permanent is face up it reads the ability from the
permanent as it now is (the card, or what a copy effect makes it, CR 708.8) unless it has lost all its abilities (CR 613.1f),
runs it with the permanent's controller as "you" and as the one doing it (CR 122.6a), and only then puts megamorph's counter
(CR 702.37b) and records `Event::TurnedFaceUp`, so what triggers on its being turned up sees what it did. It cannot ask, as
turning up cannot suspend. Bubble Smuggler ("four +1/+1 counters") prints it; `cantrip-rules/src/morph_tests.rs` proves it.
`cantrip-bench --games 128` measured 15.83 and 19.96 us per decision before and 16.27 and 16.70 after (a loaded shared machine,
2026-11-17): a field read per turning up.

Becoming a target is `Event::BecameTarget { target, by, controller }`, emitted by `ops::became_targets` as a spell is cast,
an ability activated or put on the stack, a copy put on the stack (CR 707.10) and targets changed or chosen anew (CR 115.7):
once per distinct object or player, since one chosen for several instances of "target" (CR 115.3) becomes the target of that
spell or ability once (CR 601.2c) - ward, Bonecrusher Giant and Pawpatch Recruit trigger once for it. The event also carries
`serial`, the stack serial of that spell or ability: "that spell or ability" is the very stack item, so ward
(`intrinsic::ward_matches`, CR 702.21a) names an ability as `Target::Ability(serial)` and a spell by its object, never an
ability by its source - a source can have several abilities on the stack, and one whose target was changed (CR 115.7) need
not be the top one. `intrinsic::ward_counter` counters that item wherever it is, and nothing once it has left the stack.

A card put onto the battlefield transformed (CR 712.11a) enters with its back face up as one entry, `ops::put_onto_battlefield_as`: the counters the instruction gives it ("with a finality counter on it", CR 122.6, 614.1c) are on its `Entering` record with those the face it enters with gives it (a Saga back face's lore counter, CR 715.3a; a planeswalker's loyalty), so the replacements of counters put on a permanent apply to all of them at once and they are announced as it enters - chapter I triggers, and two lore counters from Innkeeper's Talent trigger I and II. `Game::put_onto_battlefield_transformed_with_counters` is Esper Origins's (and would be Ojer Pakpatiq, Deepest Epoch's, tapped with three time counters). A finality counter is the rules' replacement (CR 122.1h) in `ops::move_together`. The benchmark measured 6.75 and 6.88 us per decision before and 6.91 and 7.64 us after on a busy machine (2026-10-16): the path is only reached by the cards that put a card onto the battlefield transformed.

A crime (CR 700.13) is `Event::CrimeCommitted { player, by }`, emitted by `ops::commit_crime` from the three procedures that
choose targets for a new object - casting a spell (CR 601.2i), activating an ability (CR 602.2) and putting a triggered
ability on the stack (CR 603.3d), the trigger's controller the criminal - after their `BecameTarget` events, once for the
object however many of its targets are an opponent, a permanent, spell or ability an opponent controls, or a card in an
opponent's graveyard. A copy (CR 707.10) and a changed target (CR 115.7) choose no targets that way and commit none. It costs
nothing where nothing targets an opponent's things. The scenario dump lists a player's crimes as `BotN.Crimes`.

### Life: gaining it, and damage that can't be prevented

Damage originally proposed to a player who has left the game does not happen (CR 102.1, 120.1, 800.4a).
`ops::deal_damage_with` rejects that recipient before replacement/prevention; shield ordering leaves them out.
An invalid redirection is different: the redirection effect does nothing, leaving the immediately prior proposal
for other effects (CR 614.9). `replace::valid_redirection` checks changed recipients before offering/applying an effect;
absent/non-damageable permanents or departed players cannot be its origin/destination. No side effect or once-only
resource is consumed by an invalid redirection. Earlier replacement effects retain their one opportunity (CR 614.5).
A lasting redirection effect names the recipient it was made with in `EffectKind::Replacement`'s `into` (Nova Pentacle's
target creature), which its card's functions read as `Query::redirected_to` (`cast::as_cast::WithWords::effect`).
A live player at zero life still receives simultaneous damage before state-based actions. Life changes,
including lifelink from a departed source-controller's independent ability, likewise affect only players still in the
game. The original simultaneous batch and each source's live damage totals are preserved.

Every gain and loss of life uses the `ops::prepare_life_change` pipeline (CR 119.3): an effect's, a cost's (CR 119.4), damage (CR
120.3a), lifelink (CR 702.15b), and a life total set to a number (`Game::set_life_total`, CR 119.5: the player gains or loses
the difference). A gain does not happen while the player can't gain life (CR 119.7, `static_rules::cant_gain_life`): a
resolved effect about the player says so (`EffectKind::CantGainLife`, Screaming Nemesis's "for the rest of the game"), or a
static ability of a permanent on the battlefield does (`CardDef::cant_gain_life`, a `LifeGainRule` asked of the player:
`cantrip_mechanics::statics::players_cant_gain_life` for Sunspine Lynx, Giant Cindermaw, Rampaging Ferocidon and Leyline of
Punishment, `opponents_cant_gain_life` for Knight of Dusk's Shadow). The battlefield is searched only when a player would gain
life, and a permanent that has lost all its abilities has none of these. No life gain event is recorded for a gain that did
not happen, so "whenever you gain life" does not trigger (CR 119.9); paying life is a loss and is still allowed. The host shows
"You can't gain life." / "They can't gain life." beside a player's total while it applies (`Game::cant_gain_life`).

A loss does not happen while the player can't lose life (CR 119.8, `static_rules::cant_lose_life`: a static ability's
`CardDef::cant_lose_life`, a `LifeLossRule`; Platinum Emperion's "your life total can't change" is both rules). Damage is still
dealt - lifelink still gains, "whenever damage is dealt to you" still triggers - and only the life it would take is not lost (the
Emperion rulings). `change_life` asks both rules before the replacement effects and again of what they leave, so an effect that
would turn the event into a gain or a loss the player can't have leaves nothing. Such a player can't pay life (CR 119.8, 119.4b:
`pay::bans::payable_life` is 0 for them): a cost with life in it looks unpayable (and is tried and taken back), Phyrexian
symbols are paid with mana, and X paid in life is announced at 0. The host shows "You can't lose life." or, with both, "Your life total can't change." beside the total.

Losses one instruction causes for several players use `Game::lose_life_together` (Gul Dukat, Colonial Prefect;
Archfiend of Despair): the caller determines each amount once before the instruction applies (CR 608.2h), and the core
coalesces positive amounts per player. The shared `ops::prepare_life_change` runs each player's prohibitions and existing
life replacements in `GameState::apnap()` order (CR 101.4, 616.1), before any of the instruction's life updates. Then the
journal applies the changes and `Cx::emit_batch` records and collects their triggers together (CR 603.2c): "one or more
opponents" sees one occurrence, individual observers see each loss. The return value counts only final negative deltas,
not blocked losses, replaced gains or a replacement continuation's other actions. `each_opponent_loses_life` uses the same
operation for equal amounts; single-player changes still apply and emit immediately.

An instruction whose parts are different actions done at once, or whose player suffers several losses that are each their
own occurrence, uses `Game::together` (`cantrip_api::Together`): Rottenmouth Viper's sacrifices, discards and 4-life losses
"the appropriate number of times" (its rulings), and an exchange of life totals (CR 701.12c, `exchange::life_totals`). Each
signed change of life is its own occurrence, never coalesced: replaced on its own through `prepare_life_changes` and
announced as its own `LifeChange`, so "whenever an opponent loses life" (Bloodthirsty Conqueror) triggers for each and "one
or more" once. The sacrifices and discards are one `move_together` (each move with its own reason), which carries the life
changes: they are prepared and judged against the game before any move is made, applied with the moves and announced in
their batch; the discards' own `Discarded` events follow, as every discard's do.

For staged life costs paid as an instruction resolves, `Game::pay_life_with_permanents` commits the chosen payments, each
for a permanent, with the destruction of every permanent no payment is made for (Cleansing's lands). A payment whose payer
has left the game, or which its payer can no longer afford with their other payments, is not made, and its permanent is
destroyed (CR 118.3, 800.4a). Each payment made has its own resolution-payment receipt (CR 118.11–12). Mixed life and
zone replacements keep one pending proposal and applied lineage per occurrence; each replacement step is followed by an
APNAP recheck (CR 101.4c–d, 616.1). When a player has choices on multiple occurrences, the full-width occurrence-order
question names the relevant life amount or object without revealing a hidden card. A merged token's physical card component
is considered after the parent move survives replacement (CR 731.3e). If a replacement continuation changes the game,
the original action's look-back battlefield is captured after those continuations and before any original move. Ordinary
moves without life keep their direct path.

Damage uses that same life preparation and application within the existing `ops::DamageBatch`, with the four phases
of CR 120.4 kept distinct. Once every damage replacement and prevention has applied, the batch finalizes actual damage
and each recipient's total excess, records all of that dealt damage in the existing history through `Cx::record_batch`,
then calls `settle::collect_batch` for **damage triggers before any result replacement choice** (CR 120.4b).
History-dependent continuous effects already see that simultaneous damage (CR 603.10, 611.3a): Whiplash Wordsmith gains
haste from an opponent's damage in time for Sonic the Hedgehog to see it being dealt damage. No result event is recorded
yet. These are the ordinary journalled pending triggers, with their controller fixed now (CR 603.3a),
not a separate damage-trigger store. A concession during the following choices replays this collection before the
concession at its recorded cursor: an owner's departure removes their borrowed Darien, not the trigger controlled by a
player still in the game (CR 800.4a, 800.4d).

Noninfect player damage is a combined loss per player; lifelink is a separate gain per source, summed across that
source's recipients, never across different sources (CR 119.9-10, 702.15e). A prevention effect that gains "life equal to
the damage prevented this way" (`GrantedPreventionDef::gain_prevented`: Reverse Damage, Awe Strike) adds one more gain to
the event, by its controller, even where it prevented all the damage: CR 615.5 has the rest of a prevention effect follow the
prevention, but CR 120.4's Worship and Awe Strike example makes this gain part of the damage event ([5 damage is dealt to the
defending player, the defending player gains 5 life]), so it is replaced and announced with the other results; a `then`
(Deflecting Palm's damage) still runs after the event. Losses and gains are not netted as events, even if they leave a life
total unchanged: each is announced on its own. But a player's life results are **replaced as one event's**
(`replace::damage_life_results`, the mixed scheduler with `OrderReplacementOccurrences`): the player orders every effect on
any of them (CR 616.1, even one mandatory effect on each of two results), each is judged again after each applies (CR
616.1f), and each `Proposal::LifeChange` shows whether it is the loss damage dealt to that player causes (`damage`, CR
120.3a: not an effect's or a cost's loss, nor lifelink turned into a loss) and the net of the player's other results
(`alongside`). "Damage that would reduce your life total to less than 1 reduces it to 1 instead"
(`cantrip_mechanics::replacements::damage_would_reduce_your_life_below`) judges the event's net: [lose 5, gain 5] at 2
life does not apply, and at 2 life losing 5 and gaining 3 with Boon Reflection ends at 4 or 3 by the player's order.
**One APNAP preparation pass covers all result kinds**, not a pass per kind: each affected
player's life and poison, and the permanent counters whose recipients they control (CR 120.4c, 616.1). The next affected
player is read again after each prepared occurrence: if a concession returns a still-unprepared counter
recipient to an earlier player, outstanding choices restart APNAP (CR 101.4d). Permanent and
player counters use the existing `counters` put path's split preparation/application, preserving a placement per source
and its putter. No original life total, player counter, permanent counter, damage mark, loyalty or defense changes until
all applicable result replacements are prepared. Recipients and prohibitions are rechecked together, a player having perhaps
conceded at a question, before any original result is applied.

`DamageBatch::finish` then applies the results and records **only those result events** through `Cx::record_batch`
(CR 120.4c-d). The earlier damage records are not duplicated. Only the **result** events go through trigger collection
then, against the completed state; damage triggers are not collected again. Both collections use the history boundary
saved before recording any of this damage, so a result matcher does not mistake earlier damage, a limited triggering
or a continuation within this instruction for its prior history. Layer queries see every event that has actually
occurred by the phase being judged, never a private history overlay. A marks/removal-only result still
checks state triggers after completion. "One or more" damage and life triggers keep their whole batches: Ob Nixilis,
Captive Kingpin sees one event when several opponents each lose exactly 1, while Ajani's Pridemate still sees each
source's lifelink gain. Spell damage, single damage and combat all finish this same batch; prevention continuations still
run once afterward. An explicit `lose_life` or `gain_life` call remains its own event, not part of another instruction's
damage batch.

Draws (CR 121) are judged one card at a time (`ops::draw`): first whether the player can't draw it (`cantrip_api::cant_draw`,
a permanent's `CardDef::cant_draw` rule: "can't draw more than one card each turn", CR 121.2b) - then nothing happens and no
replacement effect replaces it (CR 614.17c) - then the `Proposal::Draw` replacements (CR 121.6), ordered by the drawing player
(`ChooseReplacement`'s `draw`, worded "You would draw a card"). A replaced draw is gone and nothing else replaces it (CR 614.6).
What an effect does instead is its `then`, done as it applies to a draw (CR 121.6b, 614.11a); the draws and the rest it makes are the modified
event, and meet only the effects that have not yet had their one opportunity at the event (CR 614.5): `Cx::lineage` carries the
effects applied so far into them, so two "draw two cards instead" make four, and a Notion Thief on each side returns the card
to its drawer. "Draw two cards instead" says so in `ReplacementDef::draws` (built with `.draws(2)`), not in a `then`: the
engine makes those draws itself, and so knows all the effect does. That is what lets K of them (Thought Reflection's copies,
2^K draws of one) end: every draw that takes a card is made, each its own (CR 121.2), but once the library has no cards in it
and the player has attempted to draw from it (CR 121.4, 704.5b), a draw left of an instruction that only such effects would
replace - effects that make nothing of a draw but more draws of the same player, or none (Living Conundrum's skip, which leaves
no attempt at all) - is more of the same attempt: it draws nothing, triggers nothing, is in no count of cards drawn, and is
not made (`replace::draws_only_repeat_an_attempt_from_an_empty_library`, judged between the draws of each instruction,
nested ones included, against the effects not yet applied, `Cx::lineage`) - where those effects are one, or one set of
identical effects (`replace::identical_sets`, the same judgment that offers them as one option, RX-12), whose order the
owner's ruling (2026-11-29) lets go unasked. Different effects (Thought Reflection's and Alhammarret's Archive's, a doubler
and the skip) are the player's to order at each draw (CR 616.1), so those draws are made and asked. An effect that does anything else with a draw
(Hullbreacher's Treasure, Laboratory Maniac's win while it can happen, a "you may") keeps every draw made, as do a `then` and
a lasting effect (dredge, which needs cards in the library to mill, CR 702.52b, never applies to a draw from an empty one).
"You win the game instead" says so in `ReplacementDef::wins` (`.wins()`), so a win that can't happen (`ops::can_win`: Platinum
Angel's "your opponents can't win the game") is known to do nothing but replace the draw, as a skip does: Mathemagics's 2^X
draws from an empty library under it end after the first (#3452). Once the game has ended (CR 104.1) no draw is made at all,
an instruction's own included (`ops::draw_cards`): Laboratory Maniac's win instead of the first of 2^X ends them; the rest of
the run under way goes on as before, making nothing more of a game that is over. A "you may ... instead" (`ReplacementDef::optional`, dredge, Abundance) asks its question as it would apply, and
declined leaves the event to the others. Dredge functions in its owner's graveyard (`ReplacementDef::in_graveyard`), the one
kind of replacement a card there has. A resolved "the next time you would draw a card" is a granted replacement that is used
up as it applies (`GrantedReplacementDef::once`). A question a `then` asks (which card to discard) suspends a run that cannot
stop there; the run is wound back to where the question was asked (`Cx::asked_at`), so the question names objects that exist.
What such a run does after its question, with a default answer no one gave, is thrown away however it ends, so it makes no
more draws (`Cx::past_its_question`, checked before each draw of an instruction): K "draw two cards instead" and an effect
that does more than draw (an opponent's Notion Thief) would otherwise walk all 2^K draws before the first question is shown
(#3451). It stops only where that work is certain to be thrown away: not in a frame written in stages (`Game::ask_then`, whose
stopped run keeps what it did), not in an announcement, not while an action begun before the question is under way that a
take-back could wind back to its start (`takeback::action_begins`: a cast or payment an effect makes, a mana ability activated
for one, a declaration with costs), and not in a hypothetical game that enumerates chance.

A permanent conniving (CR 701.50) is an event of its own, `Proposal::Connive` (`cantrip_mechanics::connive_n` asks `Game::would_connive`
before it draws; connive 0 is no event, CR 701.50e): "instead you draw a card, then that creature connives" (Leader, Super-Genius)
leaves the event as it was and draws in its `then`, the card meeting the draw replacements, so the connive that follows draws and
discards after it. The creature is read as it was if it has left the battlefield (CR 701.50b).

A permanent exploring (CR 701.44) is the same: `Proposal::Explore` (`cantrip_mechanics::explore` asks `Game::would_explore` before it
reveals), "if a creature you control would explore, instead you scry 1, then that creature explores" (Twists and Turns) leaves the
event as it was and scries in its `then`; two of them scry twice and the creature explores once (CR 614.5). When it is carried out
the explore is `Event::Explored` (CR 701.44b), which the explore triggers listen to; the creature is read as it was if it has left
the battlefield (CR 701.44c).

A player proliferating (CR 701.34a) is an event too, `Proposal::Proliferate { player, source, replaced }` (`ReplacementKind::Proliferate`),
met at the top of `ops::proliferate` before anything is chosen (`replace::would_proliferate`, nothing looked at in a game where no
replacement effect could apply). "If you would proliferate, proliferate twice instead" (Tekuthal, Inquiry Dominus) replaces it
(`replaced`, CR 614.6) and says what it does instead as data, `ReplacementDef::proliferates` (`.proliferates(2)`), as "draw two cards
instead" does: the engine makes those proliferates as the effect applies, one after another, each the whole procedure with its own
choice about the replaced one's source, and each a proliferate that meets the effects that have not yet had their opportunity at
the one it replaced (`Cx::lineage`, CR 614.5) - so two Tekuthals make four, and copies of one are ordered unasked (RX-12). Each
proliferate carried out is recorded, `Event::Proliferated { player }` - one in which nothing was chosen, or nothing had a counter to
choose, included ("whenever you proliferate" triggers then too); a replaced one is not.

What an effect does besides reshaping the event is its `then`, and **when that is run is decided in one place, from the kind of
event alone** (`ReplacementKind::more_done`); no card says it, and there is one way for a card to say what it does. A draw is one at
a time, what replaced one completed before the next (CR 121.2, 614.11a), and a connive, an explore and a proliferate are each one
action replaced whole: their `then` is run as the effect applies, before what the effect leaves of the action. Life gained or
lost, damage dealt and objects changing zones can be one event with several parts, so the whole event happens first, as the
effects have left every part of it, and is announced; then each `then` is run, before state-based actions are checked, before
anything triggered goes on the stack and before the instruction or action that made the event goes on.

A `then` is the card's own code, run on the game, **once for the event, told every part of it the effect applied to** (`Replaced`,
`Prevented`). What it does that no other effect's has to be merged with, it just does: Lich draws (one card at a time, CR 121.2,
after the parts that haven't been replaced, CR 121.7), Head of the Hunt's reflexive ability triggers, Firestorm Phoenix's rule
begins, Pyramids heals, Land Equilibrium's "then sacrifices a land" is chosen and made. So a card whose effect does something
new needs nothing of the core. What has to happen at one time with what the other effects on the event do - its tokens, counters,
life, damage, exiled and milled cards - it **returns**, as parts of one event (`Together`), since effects' code run one after
another could only make several. `replace::carry_out` runs the code of each effect, the active player's effects first, and then has
everything returned happen at once:

- what the replacement effects do instead is part of the modified event (CR 614.6), all of it one event: Kalitas's two Zombies for
  two creatures dying at once ("you'll get that many Zombies", his ruling), and those of two Kalitases, one creation for each
  player who creates some; the 2 life for each creature under The Darkness Crystal, one gain (its ruling);
- what the prevention effects do "takes place immediately afterward" (CR 615.5), one event after that one. A prevention effect is
  applied once to the damage several sources deal at the same time (CR 615.13; Phantom Nomad's ruling), so Anti-Venom gets that
  many counters once, and The Mindskinner's opponents mill once.

**`ops::together` is the one place that makes several things happen as one event**, whichever instruction or effects they are of:
`Game::together` gives it an instruction's parts (CR 101.4), `carry_out` the effects', each with the effect it is of
(`replace::Doing`: who does it, the words of its text, the effects that had their opportunity at the event, CR 614.5). The damage
is formed and its results prepared first, then the replacement effects on each player's tokens, counters, life and mill worked out in
APNAP order (CR 101.4, 616.1), then those on the moves - the changes of life ordered among them where objects were named to move
(`replace::mixed_life_and_zone`) - and only then does any of it happen, announced as one batch for "one or more" abilities (CR
603.2c). Each source's life gain stays a gain of its own, as the rules have it (CR 119.9); the tokens one player creates, the cards one
player mills and the counters one player puts on one object are one creation, one mill and one placement, however many sources
and effects they are of (Soul-Scar Mage's counters for two sources' damage to a creature: an effect that changes how many
"doesn't apply separately for each creature dealing damage", Vizier of Remedies' ruling). `Together` holds only what has to be merged or seen together; running a card's ordinary verbs in a scope
that collects them was the other way, and can't be had: a verb returns what it did (the tokens, what left, the life lost), and what
the card reads after it would be the game before it.

`replace::event` is the scope an event is carried out in: the outermost verb of the event opens one (`ops::change_life_as`,
`lose_life_together`, `pay_life_with_permanents`, `together`, `move_together`, `create_tokens_onto`,
`damage_batch`), what its effects have left to do is kept there (`replace::Afterward` on `Game::afterward`), and it is done as the
scope closes. So the parts of one instruction wait for one another whatever they are (`together`'s damage, discards and changes of
life), and an event made in the middle of another - a life payment as a permanent enters (CR 614.12a) - is its own, done whole. The
counters the core's own prevention effects remove wait there too (`Afterward::CountersRemoved`: a shield counter, CR 122.1c, and
`PreventionAmount::CounterForEach`, whose counters several sources' damage share, `replace::counters_left`): they are on the
permanent as the damage is dealt, and come off with the rest of the prevention effects. What a regeneration shield or a shield counter does instead of a
destruction (CR 701.19a, 122.1c) is done with the moves, so nothing that left in them sees it, and what was exiled until something
left comes back last (CR 610.3). What a `then` does meets only the effects that had not yet applied to any part of the
event it applied to (`Cx::lineage`, `replace::Doing`, CR 614.5), and what several do as one only those that had applied to none of
theirs. No other kind of event has an effect with more to do, and the builders refuse one at compile time until its verb waits for
it. An effect that changes what the event happens to says so itself, not in a `then`: Illusionary Mask's "instead it's turned face
up and deals damage" is `GrantedReplacementDef::turns_face_up`, done before the event goes on.

Replacement effects of a gain or loss of life (CR 614.1a: "you gain that much life plus 1 instead", "they lose twice that much
life instead", "that player loses that much life instead") are `ReplacementKind::LifeChange` effects over a
`Proposal::LifeChange { player, amount }`, `amount` signed (a gain above zero, a loss below), applied by `change_life` through
`replace::life_change` after the can't-gain check (a replacement of a gain of a player who can't gain life does nothing, CR
119.7) and ordered by the player whose life it is (CR 616.1, `RequestKind::ChooseReplacement`'s `life`, which the host words as
"You would gain 3 life"). Each is judged again on the event as the one before left it (CR 616.1f), so a gain turned into a loss
meets the effects on losing life; an amount left at zero is no event (CR 119.10). The `LifeChange` event records the life that
actually changed, so the history's `life_gained`/`life_lost` count it. Damage is replaced as damage before its life
results are prepared; the life lost to it is a distinct result of the same simultaneous event (Bloodletter of Aclazotz
doubles the loss, not the damage nor its lifelink). Lifelink is one gain
per source of a simultaneous damage event, however many recipients (`ops::DamageBatch`, CR 120.3f and Angel of Vitality's
ruling). The shared effects are in `cantrip_mechanics::replacements`. A cost's payability (CR 119.4) is judged on the payment,
not on what a replacement makes of the loss. A cost paid as an effect resolves - "you may pay {W}{B} and 2 life. When you
do", "counter it unless its controller pays {3}", a shockland's "you may pay 2 life" (CR 118.12, 608.2d) - is one payment,
`Game::may_pay` (`pay::resolution::may_pay`, asked as `RequestKind::UnlessPays` with its `life` and the card's `Question`): the
payer is not asked without the life (`pay::bans::can_pay_life`), may activate mana abilities while there is mana to pay (CR
605.3a), and may pay once the pool covers the mana and the life total still covers the life, so a mana ability that costs
life (Mana Confluence) can leave only declining. The life a cost pays is a `u32` in `Cost` and in the request, so a
variable amount ("pay that much life", Niv-Mizzet, Ghost Counsel) is kept whole however large, and it is compared with the
life total at full width: more life than the payer has is never payable, and nothing narrows it on the way. A cost with other parts - "sacrifice a creature", "discard a card",
"return a tapped creature you control", energy, counters - is paid the same way: paying is offered only while every part
can be paid now (`resolution_rest_payable`, judged as an activated ability's is), the permanents and cards are chosen once
the payer chooses to pay, after the mana abilities (CR 601.2g-h), with the questions a spell's or an ability's cost asks,
and a choice given up is undone and the payer asked again. The parts only a spell or an activation has (loyalty, emerge,
craft's materials, a granted ability's "sacrifice the permanent that gives it") are never paid. The whole is paid together,
and "if they do" asks whether they paid (CR 118.12). "You may pay {X}" where the text leaves X to the payer (CR 107.3f) is `Game::may_pay_x`
(`pay::resolution::may_pay_x`): the same question with its `x`, raised and lowered (`IncreaseX`, `DecreaseX`) while mana is made, any
X from 0 up, and the X paid is what it returns, for "when you do" to carry (Fire Lord Sozin). Its `PayX` says what the text
says of X: `PayX::up_to(n)` stops the raise at the text's bound ("X can't be greater than ...", Well of Lost Dreams, Shanna,
Purifying Blade; `UnlessPays::x_most`). An X the text defines (CR 107.3c: Primordial Ooze's counters, Syncopate's X) is no
choice: its cost is `ManaCost::defined_x(n)`, paid with `Game::may_pay` - at it, or declined. Either way the cost keeps its
{X}, a cost that contains {X} (Rosheen Meanderer's ruling), never `generic(n)`.

**An {X} the text defines has one shape** (#3802): `ManaCost::defined_x(n)`, one {X} symbol with its X already `n` generic
mana and `x_defined` set - no one announces or chooses it, and it is still a cost that contains {X} at any X, 0 included. It
is paid as the generic mana it comes to (`ManaCost::comes_to`), the payment keeping whether it contained {X} in its `Paying`.
So are an "unless pays {X}, where X is ..." as something resolves (Power Sink, Esper Sentinel, `counter_unless_pays_x`), a
cost to attack or block (Sphere of Safety; `AttackCost` holds what it comes to and `contains_x`), and a cost paid rather
than the mana cost (Hama, the Bloodbender's "waterbending {X} ..., where X is its mana value": `PlayGrant::instead_for`,
read by the cast as it begins, by `terms_announce_x` and by the advice's `LooksCast::routed_x`). Written, it is what it comes
to (`Display`); its `Debug` and `Hash` name the bit only where it is set. An activated ability's X its text defines
(`ActivatedDef::x_defined`) is read as its targets are announced and folded in as an announced X is. A variable source-counter
removal uses the available-counter bound shared with storage-land activations (`source_counter_x_limit`), including
fixed removals and repeated components. Its count is not capped by the mana-X picker, and a counter-only payment
offers no mana abilities. Paying zero still returns `Some(0)`; declining returns `None`. "You may pay {G} up to three
times" and "any number of times" are `Game::may_pay_times` (`pay::resolution::may_pay_times`): the same question with its `times`, the
number raised and lowered from 1 to the most (`ANY_NUMBER_OF_TIMES`: what the mana cost's shape holds, `ManaCost::times`) and
the mana that many times over paid at once, its number returned. "When you pay this cost one or more times" triggers once
for any number above 0 (CR 603.12a), given that number (`reflexive_trigger_counted`), and a modal reflexive ability's "choose up
to that many" is `ModalDef::up_to_that_many` (`max` `ModalDef::COUNTED`), its most modes read from that count as it is put on
the stack (`settle::put_trigger`, CR 603.3c, 700.2b) - Tranquil Frillback, Hawkeye, Master Marksman. Not built, because no card in content has one: exchanges of life totals, costs
that gain life, and an effect a spell or ability makes that a player can't lose life (CR 119.8: "can't lose life this turn").

"Damage can't be prevented" (CR 615.12) is asked by `ops::damage_can_be_prevented` before any prevention: a turn an effect said
so (Bonecrusher Giant's Stomp) or a `CardDef::unpreventable_damage` static (Questing Beast's combat damage,
`statics::damage_cant_be_prevented` for Sunspine Lynx and Leyline of Punishment). Every prevention effect asks it. A rule is
told the damage's source and its recipient as the effects applied so far have left it, and functions on a permanent or on
an instant or sorcery spell on the stack (CR 113.6; Lava Burst's damage to a creature). "Can't be dealt instead to another
permanent or player" is a `CardDef::unredirectable_damage` static, read where those are: `replace::valid_redirection` and
`valid_damage_components` refuse a redirection of such damage, whole or in part (CR 614.9), as they refuse one from a
recipient that can no longer be dealt damage. A resolved effect that says either of the damage that would be dealt to a
permanent for a duration is a lasting rule (`LastingRuleKind::DamageCantBePrevented`, `DamageCantBeRedirected`, CR 611.2c),
read beside those statics by `static_rules::damage_cant_be_prevented` and `damage_cant_be_redirected` of the recipient as the
effects applied so far have left it, so it outlives its source and holds whatever abilities either loses (Whippoorwill's
"damage that would be dealt to that creature this turn can't be prevented or dealt instead to another permanent or player").

### Excess damage

`Game::damage_result` returns damage's actual recipient, amount and excess after replacement and prevention
(CR 120.10). `damage` retains its amount-only result. `ops::DamageBatch` keeps each recipient's pre-damage
creature toughness and marked damage, loyalty and defense alongside its existing marked-damage accounting.
Excess uses the greatest amount among its creature, planeswalker and battle types; damage beyond 1 dealt to a creature by a
source with deathtouch, combat or noncombat, is excess (CR 120.4a). The batch finishes this calculation over all its sources before damage triggers are collected,
including combat damage. All simultaneous recipients are read before any damage is dealt; when replacement
effects are active on the current battlefield, all battlefield objects are read to cover redirected recipients. Each `Event::Damage::recipient_excess` repeats the recipient's total for that simultaneous
event; it is never summed across source records or attributed to one source. Violent Echoes uses the direct result;
Toralf and Aegar can ask the event history without reconstructing pre-damage characteristics from later state.

### Preventing damage

Prevention effects (CR 615) are applied by `replace::damage` with the replacement effects of the same damage, and the affected
player orders them together (CR 616.1, `RequestKind::ChooseReplacement`), each judged again on the damage as the one before
left it (CR 616.1f). There are three kinds besides protection's (CR 702.16e, `replace::Origin::Protection`):

- a static ability's, `CardDef::preventions` (`PreventionDef`: a hint and an `applies` over the `DamageEvent`), functioning
  while its permanent is on the battlefield and gone with its abilities (CR 613.1f): Black Panther, Hope Enduring's "Prevent
  all damage that would be dealt to Black Panther". It prevents all of what it applies to, or as much as its `amount` says
  of the damage as it now is (Gisela, Blade of Goldnight's "prevent half that damage, rounded up"), which is then ordered with
  the others like a shield, or as much as its permanent has counters of a kind, each used up by 1 damage (Rock Hydra's
  "remove a +1/+1 counter from it and prevent that 1 damage", `PreventionAmount::CounterForEach`). What it does besides (CR
  615.5), its `then`, is done once the damage event has been dealt, once for all the parts it applied to (`replace::event`; The
  Mindskinner's mill); such an effect still applies to damage that can't be prevented, preventing none, for that (CR 615.12);
- one a resolving spell or ability made (CR 615.3, 611.2), `EffectKind::Prevention { card, index, to, shield }`: of damage to an
  object (which it ends with, CR 400.7), to a player, or to anyone (`Target::None`), and of the damage the making card's
  `granted_preventions[index]` describes (any damage, combat damage: `cantrip_mechanics::prevention::ANY_DAMAGE`,
  `COMBAT_DAMAGE`). `Shield::All` prevents all of it while it lasts (Fog's "all combat damage that would be dealt this
  turn"); `Shield::Next(n)` is a shield (CR 615.7), reduced by what it prevents (`GameState::effect_set`) and gone at 0
  (Healing Salve's "the next 3 damage that would be dealt to any target this turn"); `Shield::NextTime` is "the next time
  [a source] would deal damage ..., prevent that damage" (CR 615.8), which prevents every part of the one damage event it
  first prevents some of and is used up once that event has been dealt (`replace::Afterward::Prevented`), damage it prevents
  none of leaving it waiting (CR 609.7b). The definition's `applies` is handed the
  object the effect is about, so one about no recipient can name the damage by its object: Maze of Ith's "all combat damage
  that would be dealt to and dealt by that creature" (`to: Target::None`, the creature the affected object, `of_it` how the
  creature's face words it). "A source of your choice" (CR 609.7a) is chosen as the effect is made
  (`cantrip_mechanics::prevention::choose_source`, from `damage_sources`: permanents, spells, objects the stack, waiting
  replacement and prevention effects and delayed triggers refer to, face-up command-zone objects; a waiting effect or delayed
  trigger refers to its own source only where its words do - read once, as the card table is made, from a delayed ability's
  `text` and a granted effect's `text` (its Oracle words: `cantrip_api::names_its_source`, `CardTable::names_its_source`,
  `Query::names_its_source`): "this" and a word for the object, a face's name, and for a legendary card the short name
  Oracle gives it or a personal pronoun; never "it" alone, which is the object the text named before, the ability's subject;
  `crates/cantrip-cards/tests/waiting_texts_match_oracle.rs` holds those words to the Oracle text) and is the object the effect
  is about, a permanent spell chosen being the permanent it becomes too (`by_chosen_source`): Deflecting Palm's "the next time
  a source of your choice would deal damage to you this turn" is `prevention::next_time_chosen_source_would_damage_you`.
  The definition's `then` (`PreventionThen`) is the rest of the effect (CR 615.5: "If damage is prevented this way, Deflecting
  Palm deals that much damage to that source's controller"): the event (`replace::event`) keeps what each such effect
  prevented of each part, and once the event has been dealt and announced - before state-based actions, and before the spell
  or ability dealing it goes on - the effect's controller runs it once for the event, told every part (`Prevented`);
- where two or more sources would deal damage to a shielded permanent or player at the same time (combat damage,
  `damage_together`), its player or controller chooses whose damage the shield prevents first (CR 615.7,
  `ops::order_for_shields`, a `ChooseCards` of the sources with `Purpose::PreventDamageFrom(left)`), asked whenever the
  shield would not cover all of it as assigned or a damage replacement on the board might make it more (Valley Flamecaller);
  the assignments then meet the shield in that order.

None applies to damage that can't be prevented (CR 615.12): it would prevent nothing, and a shield is not reduced by it; nor
is the rest of an effect run (every printed one says "if damage is prevented this way" or counts the damage prevented). A
player is not asked to order prevention effects that each prevent all the damage, use nothing up and do nothing else, since the
order changes nothing (`replace::prevents_all`) - one with a `then`, a static ability's or a resolved effect's, does something only
if it is the one to prevent the damage, so it is ordered (Fog or The Mindskinner, protection or Anti-Venom's own). Each prevention that prevents something records `Event::DamagePrevented { source, target, amount, combat,
by }` (CR 615.6, 615.13), protection's too, before what is left is dealt: what "if damage is prevented this way" (CR 615.5) would ask,
and the scenario dump's `Prevented`. It is one record for each damage event an effect prevents some of, emitted as it is
applied rather than with the damage batch, so a "whenever damage is prevented" trigger (CR 615.13: once each time an effect
is applied to one or more simultaneous damage events) would need them batched first. Not built, because no card in content
has one: that trigger, and "prevent N of that damage" from a static ability (CR 615.10). The host shows a resolved
prevention effect on the object it shields ("Prevent the next 3 damage that would be dealt to it this turn (Healing Salve)."),
or beside the life total of the player it shields, or of its controller for damage to anyone.

### Shield counters

A permanent with a shield counter has one replacement of a destruction and one prevention of damage (CR 122.1c), both the
core's (`replace::Origin::ShieldCounter`, ordered with the other effects of the same event, CR 616.1). A destruction "as the
result of an effect" (`ZoneReason::Destroy` and `DestroyNoRegen`; not a sacrifice, and not lethal damage or deathtouch, which are
state-based actions, CR 704.5g-h) is replaced: `ZoneChange::shielded`, the permanent stays and `ops::move_together` removes a counter,
no regeneration (it is not tapped and its damage stays). Damage to it is prevented, all of it, unless it can't be prevented (CR
615.12), and a counter is removed either way. Damage dealt at once by several sources is one damage event (CR 120.4), so the counter
applies to it once: `ops::DamageBatch::shielded` carries `DamageEvent::shielded` from one assignment to the next, and a second
assignment to the same permanent is prevented without a second counter removed. A permanent that loses its abilities keeps it (the
rulings), because it is a counter's, not an ability's. A card that enters with one is `effects::enters_with_a_counter::<{ CounterKind::Shield as usize }>`.

### Damage redirected, and damage that stays

A replacement effect may change whom damage is dealt to as well as how much (CR 614.1a: "all damage that would be dealt to
you and other permanents you control is dealt to this creature instead"): `DamageEvent::target` is the recipient, and
`ops::deal_damage_with` deals what the effects leave to whomever they leave it with, by the same source and still combat
damage if it was (the rulings). Everything about the recipient is judged there: protection, infect's counters or poison, toxic's poison (combat damage to a player alone, CR 702.164c),
lifelink, deathtouch, a planeswalker's loyalty, a battle's defense, the monarch's combat-damage steal and the `Damage`
event "deals combat damage to a player" triggers read. Once one effect has applied, the others are judged again against the
changed event and its recipient's controller orders them (CR 614.6, 616.1f), each applying once (CR 614.5), so with two such
creatures the damage passes from the one whose effect applied first to the other: the player chooses which takes it, as the
rulings say. Protection's prevention is ordered with them (CR 616.1, `replace::Origin::Protection`): Pyroclasm's damage to a
protected creature is either prevented or redirected, as its controller chooses, and protection of the new recipient
prevents what reaches it. The question carries the damage as the effects have left it (`RequestKind::ChooseReplacement::
damage`), which the host words into the prompt's `Event` ("3 damage from Lightning Bolt to you"). Ancient Adamantoise has
the redirection (`cantrip_mechanics::replacements::DAMAGE_TO_YOU_AND_YOUR_OTHER_PERMANENTS_IS_DEALT_TO_THIS`, which Palisade
Giant prints too).

A permission to play a card may say what becomes of a land played by it (CR 305.1, 614.1c: Lightstall Inquisitor's "each land
played this way enters tapped", `PlayGrant::enters_tapped`). That is a replacement effect of the permission, the core's own
(`replace::Origin::PlayedTapped`), ordered with the others that would change the same entry by the land's controller (CR
616.1): Archon of Emeria's "nonbasic lands your opponents control enter tapped" is a second, and once either has applied the
other has nothing left to change (CR 616.1f). Which permission a land play is made by is the one its action names
(`ActionOption::granted_by`, "Actions" below): the play keeps that permission alone as the land moves, so the replacement
finds it, and none for a play from the hand or by a rule for a graveyard or a library's top.
A permission may stand under a condition (`PlayCondition`, CR 611.2): "during any turn you attacked with a Rogue" (Robber of the
Rich), "if you control a Wizard" (`ControlsSubtype`, Flameshape), asked whenever the card would be played - a land play by the
permission as much as a cast - and so are its other terms (`permissions::permission_stands`: a warp card's later turn).
A permission may also be for the card's Adventure alone (`PlayGrant::adventure_only`, CR 716.3: Mosswood Dreadknight's "cast it
from your graveyard as an Adventure"): neither the card itself nor another face of it is cast by it.
A spell cast by a permission may be paid for with life equal to its mana value rather than its mana cost
(`PlayGrant::life_for_mana_value`, CR 118.9, 119.4: Inside Information), as Bolas's Citadel's rule pays for the top of a library
(`cast::cost::life_for_mana_value`, the face cast, X as 0); no other alternative cost goes with it (CR 118.9a). The {X} of
the cost a permission names instead may be defined the same way (`PlayGrant::x_is_mana_value`, `PlayGrant::instead_for`: Hama,
the Bloodbender's "waterbending {X} rather than paying its mana cost, where X is its mana value"): read of the face cast as its
total cost is determined (CR 601.2f, 709.3a, 716.3a), never of the card where it is, so a split card's half costs its own.
A permission may give harmonize (`PlayGrant::harmonize`, CR 702.180a: Songcrafter Mage): the card's mana cost, or the one `instead` names, with
the creature to tap for its power chosen as the cost is chosen (`pay::chosen::HARMONIZE`, as a printed harmonize way's is), and the spell
exiled as it leaves the stack, as flashback is; it is an alternative cost, so no other goes with it.

The cleanup step removes all marked damage (CR 514.2) except from a permanent a static ability keeps it on:
`CardDef::damage_stays` (`DamageStaysRule`, asked of each damaged permanent by the permanents on the battlefield with their
abilities, only in a cleanup step with damage marked). Ancient Adamantoise's "damage isn't removed from this creature during
cleanup steps"; Patient Zero's "from creatures your opponents control" and Case of the Market Melee's "from creatures" are the
same rule. Effects that remove all damage still do (regeneration, CR 701.19a), and a permanent that leaves and comes back is a
new object with none (CR 400.7). Having been dealt deathtouch damage is cleared either way: it matters only to the next check
of state-based actions (CR 704.5h).

### Miracle, printed and given

Miracle (CR 702.94a) is the core's: as a card is drawn, if it is its player's first draw of the turn, `ops::draw` asks
`static_rules::miracles` what miracle abilities it has - its own `CardDef::miracle`, then each one a permanent on the
battlefield gives it (`CardDef::granted_miracles` of each rules text the permanent has, a merged permanent's components'
too, asked of the permanent with its controller as "you", and not while the permanent has lost its abilities). With one, the player is asked whether to reveal it; with several, whether and then which
(`Label::Miracle`), since each miracle ability is linked only to its own triggered ability (CR 607.5). The linked ability
(`MIRACLE_ABILITY`) carries which one it was in its data, so the cost it offers is that one's even once the permanent that gave
it has left (CR 113.7a), and a granted cost is read for the face being cast (a Room's door, CR 709.3a). A grant's
`less` ("its mana cost reduced by {4}") is part of what the cost is (`reduced_by`): it takes the cost's generic mana, never
colored, before anything increases it (CR 601.2f), and what is left of it comes off what an {X} adds once X is announced
(`CastTerms::less`, CR 118.7a); the spell's mana value is unchanged. The battlefield is
searched on every draw a player makes after the first turn begins, before the history is asked whether it is the first.
The question is the drawing player's alone (`Session::held` and `poses_as_stop` in the host): the other seats are shown them
as if stopped in their draw step, or still answering the question before (docs/host-protocol.md, "A question nobody else may
know of").

### Ending the turn and the cleanup step

"End the turn" (CR 725.1) is `Game::end_the_turn`, called by a resolving spell or ability (`turn::end_the_turn`): the
waiting triggered abilities cease to exist (725.1a), every object on the stack is exiled at once, the resolving one
included, whose later instructions still run (725.1b), and state-based actions are checked alone (725.1c,
`settle::state_based_actions_alone`). It records `Event::TurnEnded` and sets `Turn::ending`; the priority round below the
resolution then ends without asking anyone, and `next_step` removes every creature from combat if the turn was in
combat and goes straight to a cleanup step of the same turn - a new one if it was already in one (725.1d). The end step
is never begun, so nothing "at the beginning of the end step" triggers (725.1e). Abilities that trigger during the
process wait for that cleanup step (725.1f).

The cleanup step (CR 514) gives priority only when state-based actions were performed or a triggered ability is waiting
once its turn-based actions are done (514.3a), and then marks `Turn::cleanup_again`, so another cleanup step follows when
everyone has passed. Ultima, Time Stop, Sundial of the Infinite, Glorious End, Day's Undoing, Hurkyl's Final
Meditation, Discontinuity and Obeka, Brute Chronologist end the turn.

"At the beginning of the next cleanup step" is a delayed triggered ability like any other (`DelayedWhen::Step` with
`Step::Cleanup`): it triggers as the step begins, waits through the discard and the damage wearing off (514.1-514.2), and
is one of the triggered abilities 514.3a puts on the stack. Necromancy's cycle ("if you cast it any time a sorcery couldn't
have been cast, the controller of the permanent it becomes sacrifices it at the beginning of the next cleanup step") is
`CardDef::untimely_cleanup_rider`: a static ability that functions on the stack, so `resolve` creates the delayed ability
(the rules' own, `intrinsic::UNTIMELY_SACRIFICE`, so no card names it by an index of its own) as the spell becomes a
permanent (CR 608.3g), about that permanent, when the spell was cast at such a time by its own "you may cast this spell as
though it had flash" (`Marks::untimely_by_own_flash`; Necromancy's 2022-12-08 ruling). Where another permission would let
it be cast then too - an effect's or a permanent's (Valley Floodcaller), an alternative cost's (Primal Prayers) - its
caster chooses which one they cast it by (CR 601.3): `cast::cast` judges the other permissions on the spell as it is on
the stack under its caster (CR 601.2a, 601.3b: an opponent's Necromancy cast from exile under Encroaching Mycosynth is an
artifact spell there, so Raff Capashen's permission applies) and asks it then, a
`ChooseModes` of `Label::CastPermission`s, its own first, since the sacrifice may be what they want. A spell an effect casts
as it resolves is cast by that effect's permission and is never marked.

### Extra turns and "that turn"

An extra turn (CR 500.7) is a `cantrip_state::ExtraTurn` in `GameState::extra_turns`, the most recently created last and taken
first: whose it is and a number that names it (`Game::add_extra_turn`). The turn being taken carries that number in
`Turn::extra` (0 for a turn of the ordinary rotation), which is what "that turn" means to an ability that made it:
`DelayedWhen::ExtraTurnStep { step, turn }` triggers at that step of that turn alone, and is dropped as the next turn begins
once that turn has ended without the step (an effect ended it, CR 725.1e) or will never be taken (skipped, CR 500.11). Final
Fortune and Last Chance's "at the beginning of that turn's end step, you lose the game" is
`cantrip_mechanics::delayed::extra_turn_then_lose`.

A turn that would begin may be skipped instead (CR 614.10, 500.11), decided as its untap step would begin
(`turn::turn_skip`) by three kinds of replacement effect: a resolved "[that player] skips their next N turns", one
`EffectKind::SkipNextTurn` per turn, used up by the turn it skips; a permanent's "you may skip that turn instead" of its
controller's own turn (Time Vault, `CardDef::turn_begin` with a question); and a permanent's standing "if [a player / an
opponent] would begin an extra turn, that player skips that turn instead" (Trouble in Pairs, Stranglehold, Ugin's Nexus:
`turn_begin` with no question), which applies to whichever player's turn it says, is told whether the turn is an extra
turn (`TurnBeginning::extra`, from `Turn::extra` - the rotation's turn taken because an extra turn was skipped is not
one), and is never used up. The permanent's abilities are read as the turn would begin, so one that left after the extra
turn was created skips nothing. With two or more that apply, the player whose turn it is chooses which (CR 616.1), and
one not chosen skips nothing: a "skips their next turn" waits on (614.10a). A skipped turn never began: it is not counted,
nothing "at the beginning of" it triggers, nothing waiting for that player's "next turn" is used up, and the next turn
takes its place, under its number. What the skip does instead (Time Vault's "If you do, untap this artifact") happens in no
step of the skipped turn - it had no untap step, so the untap is none "during your untap step" (The Millennium Calendar) -
and is recorded under that number, before the next turn begins ("before anything else happens in the next turn", Time
Vault's ruling), with the skipping player as the active player. So neither a record's turn number nor its active player says
which turn a player took: "their last turn" is the last that began for them, from its `Event::TurnBegan` to its end
(`cantrip_mechanics::history::last_turn_of`: Giant Turtle, Goblin Rock Sled, Halls of Mist, Tangle Kelp, Arboria, Weathered
Sentinels).

"On your next turn" is named the same way, by the turn's number: `DelayedWhen::NextTurnStep { step, player, after }`
triggers at that step of the first turn of `player` numbered past `after`, the turn it was made in, and is dropped as that
turn ends, with or without the step, or as it would have begun for a player who has left (CR 800.4m). A turn the player
skips never began (their `turn_began` stays where it was) and is not "the next": the ability waits for the first turn that
isn't skipped (CR 614.10a). The table says it as things stand: "on your next turn" (to the other seat "their"), and "this
turn's end step" once that turn has begun. Kav Landseeker's "at
the beginning of the end step on your next turn, sacrifice that token" is `cantrip_mechanics::delayed::at_step_on_your_next_turn_about`.

### Controlling another player

"You control target player during that player's next turn" (CR 724.1: Mindslaver, Sorin Markov, Worst Fears) is
`Game::control_next`, a player effect `EffectKind::ControlNext { player, window }` that waits on the player for the next turn
they actually take (`ControlWindow::Turn`): a skipped turn leaves it waiting (724.1b). As that turn begins (`turn::take_controlled_turn`, after the
skip is judged) every such effect on the player is used up, each whose controller is still in the game becoming an
`EffectKind::ControlsPlayer` with the timestamp it was created with; `GameState::player_controller` takes the newest
whose controller is in the game (724.1a; one on a player themselves gives no one else control, 724.9), so when that
controller leaves during the turn (CR 800.4a ends only theirs) the one it overwrote works on. The control lasts through
the turn's cleanup and any turn skipped after it - a skip is decided as a turn would begin, which a skipped turn never
does (CR 614.10, 500.11), so the controller answers it - and ends as the next turn actually begins (724.1). Emrakul, the Promised End's "after that turn, that player takes an extra turn" is
`ControlWindow::Turn { then_extra_turn: true }`: each such effect gives its extra turn as the controlled turn begins, the newest
extra turn being taken first (CR 500.7), so it comes right after that turn however long the turn waited, and an
overwritten effect gives its turn too (its rulings).

The engine changes nothing else: every request is still asked of the controlled player, who stays the active player and
controls their objects (724.3), and pays with their own resources (724.5a). Who answers is
`GameState::player_controller(player)` (724.5, 724.8), which the host routes by (`visibility::answering`: the request goes
to that seat with `ForSeat`, in that seat's handles, docs/host-protocol.md) and the scenario harness drives by (a script's
lines still answer as the player asked). What a seat sees follows `GameState::sees_as` (724.4): the controller looks into
the controlled player's hand, knows the faces they know, sees the top of their library when they may, and is shown what
their questions name - never the cards they own outside the game, which they therefore can't be made to choose from while
controlled (`Query::outside_the_game` is empty then). Conceding stays the seat's own (724.6).

Word of Command (724.2) controls a player for the length of a resolution. "You control that player until Word of Command
finishes resolving" is `Game::control_until_resolved`: a `ControlsPlayer` with `Duration::UntilResolved(serial)`, the
resolving item's stack serial, ended by `resolve::resolve` once that item's resolution is over - after its last
instruction and its leaving the stack, whatever its instructions did with it on the way (CR 608.2m-n). "You control the
player while that spell is resolving" is `Game::control_while_spell_resolves`: a `ControlNext` with
`ControlWindow::Resolution` whose `affected` object is that spell, so it ends with the spell if it leaves the stack any
other way (CR 400.7; it is not among `EffectKind::outlives_affected`'s), and as the spell begins to resolve - not if it
fizzles (CR 608.2b) - becomes a `ControlsPlayer` until it finishes (`resolve::begin_resolution_control`), with the timestamp
it was made with. `Event::PlayerControlled` is recorded at each end. Opposition Agent's "while they're searching their
libraries" is not built.

What the controlled player is made to play: "the player plays that card if able" is a land played by another player as
the effect resolves (`Game::land_ways_during_resolution_by` and `play_land_during_resolution_by`: only in that player's
own turn, with a land play left, CR 305.2-3; the land back face of a modal double-faced card too, CR 712.9) or a cast
that is required, `CastTerms::if_able` (Omen Machine and Wild Evocation print "casts it ... if able" as well). The player
must cast it if some sequence of choices completes the cast, and casts nothing if none does. Whether some sequence does is
Word of Command's own question, asked in its card file alone and nowhere in the core's procedures (docs/rules-exceptions.md,
RX-13): a search, before the play is chosen, of every answer to every question the cast asks - its modes, X, targets, costs,
and each mana ability activated while it is paid for, in every order, so that Phyrexian Tower sacrificing Collector Ouphe frees
Seat of the Synod's {U} - each tried on a hidden copy of the game (`Game::cast_trial`, `speculate::Trial`: the copy is made once
and played back to its start for each try, a frame resolving the card's stack item making the cast with the answers given), until
one completes the cast. Within its fixed cap of work it is exact; past it the card is not able to be played. The ways it offers
are those it finds able (an alternative cost where only that one could be paid, as Word of Command's pitch-spell ruling has it),
and the cast it makes is required: its caster may not give it up (`takeback::require`, read by `may_take_back`) and may make
any choice that is legal. What makes that cast end is its search (`required`): each attempt is a path through the tree of its
answers, an attempt that can't be completed is reversed (CR 734.1) and marks its path dead, the remake (CR 734.2) is offered no
dead answer (`required::narrow`; `Game::answer` refuses one the question could not leave out), and a question with no answer
left that the game accepts and that is not dead is never asked: it is a dead end that marks the path to it (`required::alive`,
which tries the answers lazily, for every kind of question a cast asks, and stops at the first live one), so no seat is ever
left with only answers that will be refused. A land whose own restriction keeps its mana from paying for the card (Mishra's
Workshop for a spell that is no artifact) is not offered either. The tree is finite - an X has as many answers as the rules let
it be announced: paid in life up to the life there is, paid in mana up to all that could pay for it (`x_bound`, where the board
as it stands tells it: not where a mana ability does something besides adding mana, `unsure::mana_abilities_act`) - and a path
that completes the cast exists, so the search ends with the cast. `Game::cast_ways_during_resolution_as` gives the ways such a
cast may be made by, whatever their costs.

"While doing so, the player can activate mana abilities only if they're from lands that player controls and only if mana
they produce is spent to activate other mana abilities of lands the player controls and/or to play that card" (CR 724.7)
is `CastTerms::land_mana_only`, as the owner ruled it on 2026-11-27. While the cast is made the core holds an
`EffectKind::LandManaOnly { player, card }` (made and ended by `cast_during_resolution`): `static_rules::activation_barred`
refuses every mana ability of the player's that is not a land's they control, their own mana abilities (CR 605.1a) are not
offered, and so whether they are able is judged from their pool - mana floating before, which they may spend - and their
lands alone; a land's ability whose yield is not stated is run for its yield then (`effect_productions`, in `available_as`:
Tolarian Academy's {U} for each artifact). A land's mana ability may be activated only if some of what it makes is spent
on what is being paid for - the card, or another land's mana ability's own cost: `spent_on_what_is_owed` offers only those
one of whose yields covers some of what the pool does not, and of a choice of colors only the colors that do, and one whose
yield shows only once it is activated and covers nothing reverses the action (CR 734.1). Over-producing is legal, and what
is left over is ordinary mana (keeping only its land's own restriction, Mishra's Workshop's).

"...during their next combat phase" (Secret of Bloodbending) is the same effect with `ControlWindow::CombatPhase`: it waits
on the player for the next combat phase they actually take, a skipped turn or combat phase leaving it waiting, and one
made during a combat phase of theirs waiting for a later one (`Turn::combat_began`, set as that phase's first step begins
and cleared as it ends). As the first
step of that phase that is not skipped begins (`turn::take_controlled_combat`, before its beginning triggers) it becomes a
`ControlsPlayer` with `Duration::EndOfCombat` and the timestamp it was created with, so it ends where every "this combat"
effect does, as the combat phase does in `next_step` (also when an effect ends the combat phase or the turn early), and the
control of the turn it overwrote works again. `Event::PlayerControlled` is recorded at both ends.

### Phasing

A permanent's phased-in or phased-out status (CR 110.5, 702.26) is `Marks::phased`, a `Phased` saying how it phased out: under
whose control, directly or indirectly with what it is attached to (702.26g), and "until [a permanent] leaves the
battlefield" (610.4), tapped as it returns or not. A phased-out permanent is treated as though it does not exist (702.26b), so
it is kept off the battlefield's list - which every rule that looks at the battlefield reads - in `Zone::PHASED_OUT`
(`ZoneKind::PhasedOut`, "not a zone", as `Gone` is), as the same object (702.26d): no zone change, no new object, no
"leaves" or "enters" trigger, counters, damage, status, attachments and the effects on it kept, a token still in existence
(704.5d leaves it alone), and its characteristics worked out as on the battlefield for what it shows. `phasing.rs` is the
whole of it: `phase_out` (attachments phase out indirectly, recursively, and everything is removed from combat, 506.4;
"until" a permanent that has already left phases nothing out, 610.4b), the untap step's first turn-based action (502.1, 702.26a:
what phased out directly under the active player phases in, with what phased out indirectly with it, and, simultaneously,
every phased-in permanent with phasing (`Keyword::Phasing`, read from its characteristics now) the active player controls
phases out, before anything untaps; one that phases in does not phase out again, and not one phased out "until", 610.4a), and `phase_in_returning`, the one-shot effect that phases a permanent in once
the permanent it waited for has left (610.4), carried out with the returns of exiled cards the moment it leaves (below). An
attachment that phased out directly phases in unattached if what it was attached to is gone (702.26i), for the state-based
actions. "Until [this] leaves the battlefield" goes on while its source is phased out (`phasing::still_on_battlefield`:
Banishing Light's ruling), "for as long as" durations end (702.26f: `WhileSourceOnBattlefield` asks the battlefield), and a
resolved effect never includes a phased-out permanent (702.26e, `add_effect`). Cleanup removes damage from phased-out
permanents too (514.2). Events: `PhasedOut`, `PhasedIn` (recorded; nothing triggers on them). The phasing keyword itself
(`Keyword::Phasing`, 702.26a) is the core's: Breezekeeper, Merfolk Raiders, Sandbar Crocodile, Teferi's Drake and Tolarian
Drake print it. Teferi's Protection (`Game::phase_out`) and Oubliette
(`Game::phase_out_until_leaves`) use it; the host shows a phased-out permanent with the battlefield, marked
`ObjectView::phased_out`, and the script dump lists them as `BotN.PhasedOut`.

Counters and phasing (CR 702.26b-d): `counters::put_together` excludes phased-out recipients before replacements and rechecks
presence after their continuations; removal rejects phased-out recipients too. Existing counters remain through phasing;
normal placements on cards in other zones still work. Identity liveness is unchanged, so phasing does not become a zone
change or erase a source's history. A failed counter placement never stops the rest of a card's effect.

"Your life total can't change" (CR 119.7, 119.8) is `EffectKind::LifeTotalCantChange`, a player effect `ops::change_life`
asks before any replacement (nothing replaces what can't happen) and `pay::bans::can_pay_life` asks of a cost of more than 0
life. Damage is still dealt; only its loss of life doesn't happen.

### Exiled or phased out until a permanent leaves

"Exile [it] until [this] leaves the battlefield" (CR 610.3) and "phases out until [this] leaves the battlefield" (CR 610.4)
are one-shot effects that each create a second one: it "is created immediately after the specified event" and gives the
card back - to the zone it came from, a permanent under its owner's control (610.3c) - or phases the permanent in. It is
neither a triggered ability nor a state-based action, so it waits for no player to receive priority and for no check: it
happens in the middle of whatever made the permanent leave - a cost being paid (Yasharn back on the battlefield as the White
Auracite holding it is sacrificed to Krark-Clan Ironworks, so a sacrifice later in the same payment can't be made, 601.2h),
a resolution (the card back before the spell's next instruction), the state-based actions (back before the next check,
704.3: a check is one event, so its returns wait until all of it - the losers' leaving the game included - is done, and
are then made together, 610.3d). The link is the exiled card's `ExileLink` (`until_leaves`) or the phased-out permanent's `Phased::until_leaves`;
`phasing::still_on_battlefield` says the permanent has not left (phasing out is no leaving, 702.26d).

"Exiled with [this]" is per ability, not per object (CR 607.1, 607.2a, 607.5): an `ExileLink` names the object and the card
whose text the exiling ability is printed in (`Linked`: `Query::linked` for a resolving ability, `Query::linked_to` for one of
the text the object has now; either face of a transforming card and either door of a Room are one text, 607.1b,
`CardTable::linked_card`), and how the object acquired the ability (`Acquired`: by its own text, by a copy effect applied
to it later - the timestamp of its `EffectKind::RestoreCopy`, `GameState::copy_acquired` - or by the effect that granted it,
which `layers::ability_givers` names), and `Query::exiled_with` answers only an ability of that same text acquired the same
way. A static ability's grant is named by which static ability of which source it is and by what gave the source that
ability: the copy effect the source has its text by, or the effect that gave the static ability itself (`GEntry::giver`). A
resolved effect's is named by the effect's timestamp. An ability lent from another object (`Chars::grant_ability_from`:
Agatha's Soul Cauldron's and Territory Forge's exiled cards, Koh, the Face Stealer's last chosen card) is named by that donor
too (`Acquired::donor`; the layers note the donor per slot as they work out the givers, `cantrip_api::noting_lent`), so two
cards of one name lent by one effect are separate linked groups. None of it is the source's timestamp, which orders the effect
and names nothing: a granter that transforms, or an attachment that moves, has a new one (613.7e-g) and gives what it gave.

**An ability lost and had again is another** (607.5; Thranduil, the Elvenking's ruling: "If it loses the abilities and then
regains them, the link is lost"): its links are its own, its "only once each turn" counts anew (113.2c), and a state trigger
of the old one holds back none of it (603.8). That is kept in `GameState::given` (`GivenAbility`): for each ability an effect
gives an object that something of the game remembers, whether the object has it, and the timestamp at which the one before
ended, which names the one had since (`GameState::named`). It is present rules state, as a World's interval is
(`Obj::world_since`), because nothing else says it: the layers work out what is had now, no event says an ability was lost, and
the effect that gives it is the same before and after. An ability is listed from its first use (`given::used`: it is activated
or triggers, exiles or chooses something, or gives a permission that is used), with the others the same effect gives out of
that text, and one entry for those of the text the object did not have then; so a game in which no given ability has been used
keeps nothing, and a plain mana ability (Chromatic Lantern's) is never listed. `given::sync` compares the list with the layers
after each instruction and after each event outside one: what one instruction takes and gives back was never lost (608.2c),
what two do was. An entry goes with its object or with the effect that gives it. While its object is phased out, what another
object's ability gave it is lost (702.26b), and what its own ability or a resolved effect gave it is as it was (702.26d,
702.26f). The text a copy effect gives a permanent is listed as one: it is linked as long as the permanent copies that object
(Nascent Metamorph's ruling), so another copy effect that covers it ends it and losing all abilities does not. So is the text a
card entered with as a copy (Clone's), from the first copy effect that covers it on (`given::covered`): what it has once that has
ended is had by a copy effect anew. The object's own printed abilities are never listed, its other face's and a prototyped card's
among them, nor are those a token was made with as a copy, which are that token's original characteristics (Mirrorweave's ruling):
they are linked by being printed on it (607.1), however they are lost for a while.

A resolving ability's `Cause::Ability` also retains that captured `Acquired`, so a history lookup for tokens it
created can distinguish a later copy effect's linked abilities (Dance of Many). A stack item, a pending trigger and a delayed trigger carry how their ability was acquired (worked out as it is
activated or triggers, `layers::acquired`, with nothing to work out unless an effect could have given it; a look-back
trigger as it was then, `Then`). So a creature that copies another (Mirrorweave) does not see, through the copied text's
linked ability, the cards its own text exiled, nor a creature the cards an ability lent to it exiled (Agatha's Soul
Cauldron). A replacement
effect that exiles links what it exiles the same way when its card has an ability that refers to them (607.2b:
`ZoneChange::exiled_with`, set by `replacements::exile_instead_linked_apply`); only its direct result is linked, so an effect
that applies afterwards and sends the card elsewhere leaves it unlinked (`replace::drop_replaced_arrival`).

`ops::return_until_left` carries both out (`ops::returns_due`: `return_exiled`, `phasing::phase_in_returning`), and is
called by whatever can make a permanent leave: `move_together`, after the move's events and their triggers (so "leaves"
abilities and the return's "enters" ones are collected in that order, and the history has the return after the leaving),
`leave_game`, whose leaving player's permanents cease to exist (800.4a), and `settle::state_based_actions` once its check
is done, which holds the others' calls for the length of the check (`GameState::returning`). The returns of one event are
one move (610.3d, 610.4d), and it goes round until nothing is due, since a return can make another such permanent leave;
the moves it makes don't call it again. A return can ask a question - what a returning Aura enchants (303.4f), an "as enters" choice - and
the move it follows returns no suspension. The question waits on the frame and the run goes on, as for a replacement
effect's question asked mid-move (`Cx::ask_core`); the run is then wound back to the position the question was asked in
(`Cx::asked_at`) whether it ends or stops at a later question, so the question is judged and answered there, and redone
from the frame's start with the answer. Outside a run (a rules test's bare `Cx`, a concession between runs - a player
conceding while their own announcement waits) nothing could be asked, so it does nothing; settling (`settle::settle`,
`state_based_actions_alone`) carries out any return still due first, before the state triggers and the state-based actions
look at the board, and finds nothing due when the moves have done it. Nothing runs between: a change sets
`GameState::unsettled`, and priority settles before it is given.

### Winning, losing and drawing

A player loses to the state-based actions of CR 704.5a-c through `ops::loses_to_state_based_actions`, which leaves out each
way a static ability says the player doesn't lose (`CardDef::loss_rules`: Platinum Angel's "you can't lose the game",
Phyrexian Unlife's "you don't lose the game for having 0 or less life"); a draw from an empty library is forgotten with the
check that saw it (704.5b: "since the last time state-based actions were checked"). An effect that says a player loses
(`lose_game`, 104.3e) is stopped the same way, and one that says a player wins (`win_game`, 104.2b) does nothing for a player
who can't win (`CardDef::win_rules`) or who has an opponent who can't lose. A concession is the host's and is never stopped
(104.3a). Every loss records `Event::GameLost` with its `LossReason`, and a draw `Event::GameDrawn` with its `DrawReason`,
which the host tells each seat (`PlayerLostEvent`, `GameEndedEvent.DrawReason`).

Concession, an effect's loss and a state-based loss share `settle::lost_the_game`: the loss is recorded before its
continuous consequences, control is settled before collecting triggers, and `leave_game` removes the losers' objects,
all of a check's losers together, and their pending abilities (800.4a, 800.4d). Loss triggers ask the captured pre-loss
battlefield and controllers (603.10f), even though the current board has already given back a creature controlled through
the loser's Aura. Each phased-in permanent leaving the game with its owner leaves the battlefield (603.6c): the history
records it as `Event::ZoneChange` from the battlefield to `Zone::GONE`, its `new` a fresh object in no zone as the
permanent last was (`ops::nowhere`) - never an object an arrival made, so a reader that finds "the move that made X" by
`new == X` (convoke's creatures, a prepared spell) never takes the departure for it - in one batch with the changes of
control the leave makes (an Aura of theirs that gave another player a creature leaving, 603.10d: Zidane, Tantalus Thief
leaving with it still sees the creature taken from its controller) and with the attachments it ends, looked back on with that same pre-loss board - so every
leaves-the-battlefield matcher sees it, and nothing that asks for a destination (dies, exiled, put into a hand) does. A state-based check captures
that board only when it has a loser, and marks all its losers after judging and performing its other actions (704.3);
neither its legend-rule choices nor its commander-return choices are asked of a player leaving in that check. All
simultaneous losers are marked before the monarch or initiative is passed, so neither passes to another loser.

**What is known of a player who has left (800.4i).** An effect that asks about a player who has left reads what was last known of
them before they did. Their life, counters and the like stay in `Player`; what they had is in the record of their loss
(`Event::GameLost`'s `had`, a run of `GameState::members`): the permanents they controlled, their hand and their graveyard, as
they were just before the loss, which for a state-based one is before the check, whose actions all happen at once (704.3).
`Query::permanents_of`, `hand_of` and `graveyard_of` read it once the player is out of the game, and the zones until then, so a
card asks the same question either way and a game nobody has left pays one look at `Player::lost`. The objects that left with their
owner are listed themselves, with last-known rows taken from that same board (`ops::cease_together_as`); a permanent of a player who
stays goes on being theirs, so an object in no zone stands for it as it was (`ops::as_it_was`). Nothing can be done to any of them:
verbs find them in no zone, and a question that lists them is asked without them (`Cx::as_allowed`, `without_departed`). The record
can't change, so reading it is no look at the history (`note_read`). A static ability or a characteristic-defining one reads the
game as it is now through `LayerQuery`, with nothing left to find: the rulings on Sewer Nemesis and Entropic Specter.

What players *did* is asked of the history, which has it whoever has left since (800.4i's second sentence): "if an opponent lost
life this turn" goes over `GameState::opponents_ever`, "if a player ..." over `seats`. `opponents` and `apnap` are the players an
effect does something to or with now.

A player can leave in the middle of a resolution, which goes on (608.2m), and its "you" is then a player who has left. No card
asks about that; each verb does, once, of the player it is given (800.4b, 800.4d):

- an entry under their control is one that can't be made (`ops::entry_forbidden`, where "can't enter the battlefield" is
  asked), so the card stays where it is and nothing is chosen for it; tokens are left out of `ops::create_tokens_entering`
  before anything replaces their creation. Both ask again once every question of the batch is answered, as a player can
  concede at any of them;
- an emblem (`emblem_with_words`), a copy of a card (`copy_card_into`) and a copy of a spell or ability (`copy_spell_as`,
  `copy_ability`, asked again after its new targets are chosen) is not made: the verb returns None;
- no effect gives them control (`Cx::begin_effect`), no spell is cast (`castable_from_where_it_is`), no turn is added
  (`add_extra_turn`) and no triggered ability of theirs is put on the stack.

When the last effect that gives someone control of a permanent ends and the player who would control it without one has left,
it is exiled as control is settled (800.4c, `ops::left_without_a_player`, which also finds what is exiled as a player
leaves, 800.4a); it never changes to that player's control.

A spell on the stack is exiled as its controller leaves (800.4a), one they were still casting too, which has no stack item yet.
A triggered ability of theirs that is resolving goes on (608.2m), and is kept among what has left the stack
(`GameState::left_stack`) for what asks whose it was.

Someone who concedes while they announce or pay for a cast a resolution has them make ends that cast there
(`Cx::still_casting`): the spell left with them or was exiled, the resolution goes on, and what the cast did stands, as it
does when they concede in an action of their own (`Game::concede`). Where it is the card's owner who leaves while another player
casts it (Robber of the Rich), there is nothing left to cast: the cast can't be completed and is taken back (601.2, 734.1). A
concession is never undone with the action it came in the middle of: `takeback::take_back` winds the position back and then has
the conceded leave again - or, where a mana ability that stays was activated after they left, keeps their leaving as it keeps
that ability, in its place before it.

What a payment's question offers is worked out again where another player leaves the game as it is asked (`Cx::ask_paying`):
their leaving may give the payer more to pay with, as where a permanent of theirs had exiled a creature until it left, and not
only take options away.

A choice a player who has left was to make is made by whom the rules say (`cantrip_state::stand_in`, `another_chooser`,
800.4f-h). A cost is not paid. A choice a rule asks is the next player's in turn order. A choice an object asks is made by
another player, an opponent where it was an opponent's, whom the object's controller picks - the controller of the spell or
ability resolving, where one is (113.8) - or, that controller gone too, the next player in turn order after them: 800.4g asks the
pick of the controller, so it is itself a choice a rule asks of a player who has left. With one player to pick nobody is asked,
nor where nothing is left to choose.

**A player may leave at any question**, and takes with them what it was worked out from. A concession is kept with the place in the
run it came at (`Frame::conceded`) and the run is replayed, so on the replay the player leaves before that question is put, and the
question is put again, to whoever makes it now, over what is left (`without_departed`). That is enough for a list of which each
entry stands alone. A minimum comes down to what there is. A choice of exactly so many, with fewer left, is of nothing, as what it
pays for can't be paid (118.3), and is not asked - unless it says `or_fewer`: an instruction does as much as it can (609.3), which
is what `choose::cards` and its like ask for. Where the question follows from more than its list, the code that asks works it
out again once someone has left as it would be asked (`Cx::concessions_here`, or `Cx::ask_anew`, which says so of the question
who makes the choice too):

- a spell or ability given new targets (115.7) is found again by what it is and not by its place, and what it may be given is read
  anew; nothing is done where it has left;
- the slots, modes and divided targets of a spell or ability being announced (601.2b-d, 603.3c-d): a required target nothing is
  left for ends the announcement;
- the declarations of attackers and blockers, with their requirements, costs and limits (508.1, 509.1); what was declared before
  stands, less what left;
- how combat damage is divided (510.1c-d): what nobody has assigned yet is assigned without what left. What has been assigned is
  dealt (510.2), by a creature that then left too, as it last existed (608.2h, 120.7), to what is still there to be dealt it;
- which turn or step is skipped, what unspent mana becomes (106.4), the cards over the maximum hand size.

**What happens at one time is worked out on one game** (`Cx::one_event`): a batch of moves, sacrifices, damage, life or tapping, a
check of state-based actions (704.3), the untap step's untapping (502.3), the creation of tokens, and a permanent's entry from
the first thing chosen for it (what a Clone copies, the player who protects a battle, what an Aura enchants), each with what its questions settle - which replacement
effect applies first (616.1), what is paid as a permanent enters (614.12). Who sacrifices what, the controllers who choose, the
last-known information and what looks back on it (603.10a) are all facts of the game before the event, none of which has happened
while it asks. So a player who concedes at one of those questions leaves before the event, and not before that question: the answers
given for the event are dropped with the run's end (`Frame::leave_at`), the replay has the player leave as the event begins, and all
of it is worked out again and asked again. Nothing has to be filtered afterwards, and nothing of it has been published
(`Cx::log_kept`). An event inside the working out of another is a part of that one. `Game::one_event` is the same for a card or a
shared mechanic that judges whether a cost can be paid whole and pays it (118.3): Scavenger's Talent's three permanents, the
cumulative upkeep of several age counters.

Nothing of this is worked out in a game nobody leaves: each is behind a look at the frame's concessions as a question is asked. A
player's leaving is a change of its own, no part of the instruction it came in the middle of: the state triggers judge the game
without them at once (603.8). `crates/cantrip-script/tests/concede_at_every_question.rs` plays some scenarios of three players and
has each player concede, in a copy of the game, at each question but priority with an empty stack, and the game go on from there.

Loops are `loops.rs`'s (CR 104.4b, 733; `docs/rules-exceptions.md`, RX-4), watched in `GameState::loop_watch` and
`GameState::loop_keys`, journalled like any other write. The engine finds one kind of loop only: a run of passes that
comes back to the same exact position. Any choice ends a run - an action at priority, or an answer to any other question
with more than one legal answer (a "may" declined is one, RX-2, and so is every question a player who left was asked and
the choice of who makes it, CR 800.4g); a question with one legal answer is none. Every priority given with something on
the stack in a run but its first two is fingerprinted up to the identity of objects (objects numbered by where they are,
references to objects that left followed one move to what they became - no rule follows `became` further - and named
past that by what they still say, timestamps by their order), with every amount in it (life, poison, counters, damage,
mana, libraries). A fingerprint seen again is the loop come round once more, but no round rests on a hash: the first
time a position comes round, it is written out in full (`loops::words`, every word the fingerprint is made of) and kept;
each time after, a round is counted only if its words are the same. When one has come round `LOOP_ROUNDS` (three) times
so confirmed, the game is a draw (`DrawReason::MandatoryLoop`). The rounds are let go by because a player holding an
answer outside the loop (a Disenchant in hand) may still choose to end it, and no player can be made to (CR 733.5). The
event history is not in the fingerprint; every read of it is counted instead (`cantrip_api::history::note_read`, made by
`History::new`), and a read clears the positions seen, so a loop that "the third time this turn" or "only once each
turn" could end is never found by its positions (`loops::settled_read` asks a question whose answer the rest of the turn
can't change without counting it; what working out a priority's options reads is not counted, as it changes nothing
while every player passes; a layer pass kept on the state that was worked out asking the past notes a read each time it
is used again, as its characteristics depend on the history). Every other loop - a fragmented one (CR 733.3 is not
applied), one player's, one whose players decline what its objects offer - is played by hand and never cut off, capped
or made to change: the engine supports no loop shortcuts (CR 733.2), players perform every loop action by hand, and a
combination may go round as many times as it needs; a person is held to the match clock (RX-4's draw offers come with
the server's support for them), and a seat nobody drives stops itself (`LoopGuard`, C#: past 4096 questions in one step
it passes, declines and picks each answer in turn). A game whose history reaches `MAX_GAME_EVENTS` (2,097,152 events) is
a draw, checked between two frames (`Game::run`; RX-1): a run of play that never repeats exactly is neither a loop the
rules can find nor ever ended by them, a loop of mandatory actions that never gives anyone priority is drawn there, and
an automated seat whose passive answers cannot end a run reaches that draw rather than conceding. The cap bounds every
count of things that happen - objects, effects, grants, rounds, questions, the history, arena entries - at 2^21 between
frames, where it is checked (within one frame, only memory bounds them), so such a count is a `u32` (a length made one
by `count_u32`, which saturates rather than wrap, and sent as the host's `int` by `wire`), and one kept narrower is a
bug; a game deals at most `MAX_SEATS` (eight) seats, which a set of seats holds a bit each. It bounds no amount:
counters, damage, mana, life, power and toughness can double in one event. The watch keeps each position of a run once
(found through an index keyed by the fingerprint itself, journalled an entry at a time), and the words of those that
have come round, so a run of any length costs a fingerprint and a lookup per priority, and a position seen again its
words besides; nothing bounds what it keeps but `MAX_GAME_EVENTS`. The fingerprint is a folded-multiply hash, and an
object's row hash is kept from one priority to the next while the row is the same (`loops::row`). A normal game pays a
fingerprint per priority with something on the stack but the first two of each run, and a count per read of the history.

### Payments as parts

**The owner's decisions.** These stand over everything below.

- The goal (2026-12-14): "make the payments and validations thereof match the targeting and search validation code shape.
  it should allow for fully custom payments backed by one-off code whenever it makes sense, and for shared, narrow,
  siloed code when it's a common payment mechanism", and complicated payments properly encapsulated, however many cards
  that touches.
- The offer (2026-12-14): whether a cost can be paid is not the engine's to decide before the player tries. Every spell
  or ability a player may begin (its timing, its permission, the zone it is in) is offered whatever its cost; the player
  tries, and if it can't be paid they cancel and the game is taken back, as Arena does. If the engine would have guessed
  wrong and it can be paid, it is paid. The engine does no search of the orders mana abilities could be activated in to
  decide an offer. A cheap guess may be kept for the client to light up what looks castable, and for the bots to prune
  with, and it gates nothing; what a guess is worth to the AI's search is the AI's matter, never the engine's load.
- Offers carry no judgment of whether they can be paid: the engine computes none on the offer path (2026-12-15). Of the
  client's guess (2026-12-15): "the auto-pay options can come from the engine, but we don't need to account for cases
  that require multiple steps to achieve".
- Of the mana abilities (2026-12-14): "the game state changes and we enumerate what abilities are available for
  presentation already, why not just use that list?"
- Speed (2026-12-14): slightly slower execution is accepted if the new shape really makes payments easier to implement.
  That was read as about 5% more "engine answering" time for the whole redesign, against main just before it began; a
  cost that is cheap to avoid is still avoided.

**What it comes to.** A cost is its mana and a short list of parts (`Cost { mana, parts }`). A part is a rule - a static
struct of plain functions - and its number. The core runs the parts and knows none by name. What a part may take is one
function, asked by the offer's guess, the question, the check of the answer (engine, client, harness) and the payment. A
part several cards print is in `cantrip_api::pay` (`source`, `given`, `chosen`, `drawn`, `for_mana`) or a file of
`cantrip-mechanics`; a card with a payment of its own writes the rule in its file (Baron Helmut Zemo's `BLACK_SYMBOLS`).
Adding a payment touches that one file. Constructors keep their names (`cost("{1}{G}")`, `TAP`, `sacrifice(1, f)`,
`.and(..)`), so a card writes a cost as it always did.

```rust
pub struct PayPart { pub rule: &'static PayRule, pub n: u32, pub x: bool, pub kind, pub filter, pub together, pub except, pub called, .. }
pub struct PayRule {
    pub does: Does,                                     // the act, the zones, last, what it takes, loyalty, counts, adds, draws
    pub takes: fn(&dyn Query, &Payment) -> Take,        // what may be taken now, and the rule a choice of it must meet
    pub able: fn(&dyn Query, &Payment) -> bool,         // what else must be so
    pub pay: fn(&mut dyn Game, &Payment, &[ObjectId]) -> Result<Option<Vec<ObjectId>>, Suspend>,
    pub reports: fn(&Payment, &[ObjectId]) -> Vec<Event>,
    pub words: fn(&dyn Query, &Payment) -> String,
    // and, each with the first part that needed it: banned_as, told, announces, governs, most, least, less, for_mana, reveals
}
pub struct Take { pub from: Vec<ObjectId>, pub rule: Selection, pub slots: Vec<Slot> }
pub struct Payment<'a> { pub asker: Asker, pub n: u32, linked, taken: &'a [ObjectId], giver }
```

- `PayRule::NOTHING` is the base, so a rule states only what it has.
- `Take::rule` is the `Selection` searches and targets use, with `goal: Option<Goal>` for "with total power N or more" and
  each candidate's worth (a total of at least N is not downward-closed, so it can't be a `select::Part`).
- What the other parts took (CR 118.3) is in the payment, and `takes` leaves it out. A card of a library is taken by its
  place, so `takes` lists none and `pay` finds it; `does.from` says so, and the part waits for the commit.
- `takes` and `words` read the game through `Query`: the words of a text may be changed (CR 612), and what a part says may
  name what it finds. A part whose question is not "which objects" asks it in `pay` (counters from among permanents).
- No state type holds a `Cost`. The journal, `goto`, hashing and saved positions hold the answer, the receipt (which of
  the costs paid together it paid, `CostOrigin`, and the part's place in that cost, `CostPart`) and the events; a replay reads the part again from the card. Two
  parts are the same when they name the same static (`ptr::eq`).
- A part can't judge whether what it takes is allowed (`takes` gets a `&dyn Query`): the core judges it from what the part
  `does`, in one place, `pay/bans.rs`, which knows what the cost is paid for (`PaymentScope::paid_for`). Every reader of a
  part asks `bans::takes` and `bans::payable`, never `PayRule::takes` alone (Village Rites under Yasharn, CR 101.2).

**Claims.** `Does::act` says what a part does to what it takes. Two parts can't both tap an object, nor both remove it;
tapping it for one and then sacrificing it for another is legal. `Payment::taken` carries that while paying. Life and
energy wanted by several parts are added up by `Does::draws` (CR 119.4).

**Who asks and who pays.** One executor, `pay/executor.rs`, for a spell, an ability, a mana ability, a special action, a
cost paid as something resolves and a cost to attack or block. What is paid for is a `PaymentScope`; what is owed, a
`Bill`: the costs, the mana with what else may pay it, what was announced already, and the additional costs other
permanents impose, each with the static ability imposing it (`Bill::extra`). `pay_scheduled_costs` pays a bill's parts;
`pay_bill` is the whole of a payment that isn't a spell's or an activation's. For each part, in the order the payer
chooses: whether it can be paid (`able`, and `Take::rule` reachable from `Take::from`; if not, the action is taken back);
the question, `ChooseCards { cards: take.from, rule: take.rule }`, its answer judged by `select::answers`, which the
client's check and the harness call too; then `pay` (None takes the action back), `reports` and the receipt. A part that
would show a hidden card, as `does.from` and the cards chosen say, waits for the commit with the others of its kind
(`Later::Part`, RX-9).

The core keeps, by rules authority: locking the total (CR 601.2f); the mana-ability window (601.2g); the order, with random
parts last (601.2h); the take-back (734.1, `takeback.rs`); simultaneous moves, replacement effects and last-known
information, which are in the `Game` verbs `pay` calls; summoning sickness for {T} of the source (302.6) and loyalty's
timing (606.3), read from `does`; and assist (702.132a), which is another player's window and no part. Derived from `does`
and `takes`, with no flag on a card: whether the order can matter, what is put off to the commit, how often a mana ability
can be paid for, what a sacrifice for mana could free. Convoke, improvise, delve and a waterbend cost's taps are parts
with `for_mana`, paid in the mana's window beside the mana abilities (they are not mana abilities, CR 605.1a); emerge's
family is `less`, chosen before the total is locked and judged again by `takes` as it is paid.

**Mana.** One relation says which unit pays which symbol (`mana/spending.rs`, "Which mana pays which symbol"); an {X}
the text defines is `ManaCost::defined_x(n)`, paid as what it comes to and never announced; and what can be paid is judged
from the one list of the mana abilities a player could activate now (`pay::window::mana_ability_options`), which priority
and the payment window present already.

**Who is asking.** Every `Asker` says what is asking, `asks: Asking`, with no default: an asker that doesn't say does not
compile.

```rust
pub enum Asking { Spell, Ability(AbilityInstance) }     // activated, triggered or static; a static one by its place in the text
```

A spell is `Asker::spell`; an ability `Asker::ability`, with which instance of it (CR 113.2c). A resolving spell or
ability asks as `Query::item_asker`, and a payment it asks ("you may pay", "unless pays", `Game::may_pay` and its kin)
names that asker, its controller the payer. A static ability is named by its place in its card's text: the abilities
printed in its list where they are, and each rule beside the list - each kind `RuleList` names, its lists counted in
order - in a band of `AbilityRef` of its own (`AbilityRef::RULE`, `CardTable::rule`, `Asker::rule`), its instance as the
object has the text (`CardTable::instance_of`). So, for the hooks that had no place in an ability list:

- A rule beside the ability list (`CardDef::cause_rules`, `attack_rules`, `replacements`, `cost_additions`,
  `cost_changes` and the rest) is the `k`th of its kind (`Query::rule_asker`, `static_rules::RuleText::asker`). A
  replacement that changes how its own card enters (`CardDef::enters`) is the `Enters` rule of the text applying it
  (`Entering::own`, `Query::enters_asker`), so a payment it asks (a shockland's life, Mox Diamond's discard) is that
  static ability's.
- A cost a static ability imposes on another's spell or ability (`CostOrigin::Imposed`, "spells cost {2} more unless",
  Drought's sacrifice) is asked by the imposing ability, carried with the bill beside the receipt's origin
  (`Bill::extra`, `SourceText::Imposed`); its payer is the asker's controller.
- A cost to attack or block (Propaganda, Ghostly Prison, Sphere of Safety) is asked by the static ability imposing it,
  by its place among its card's rules; a total of several is paid as the first's. Enlist and exert are their attacker's
  own triggered abilities (`Cx::triggered_instance`).
- The companion's {3} (CR 702.139a: "Once per game, any time you could cast a sorcery during your main phase, you may pay
  {3} and put that card into your hand. This is a special action") is asked by the companion ability of the card in the
  command zone (`RuleList::Companion`): the special action is that keyword ability's, and the {3} has no ability of its
  own.
- A rule a resolved spell or ability made for a duration (`CardDef::lasting_rules` and their kin) is asked by its place
  in the making card's list (`static_rules::lasting_asker`), its source and controller the effect's.
- An enchant ability is asked per enchant ability (`AbilityRef::enchant`, `enchant_given`), a play rule by the rule that
  permits the play (`Grant::ability`).

**Turned down.** Exploring the boards after each mana ability exactly (each new card adds a case, and it refuses what it
misreads); a view of the state on which a read nobody placed doesn't compile (440 files, for what a wrapper gives with
none); a trait with an object per part (a `const` cost can't hold it); new parts beside the old fields for good (two
systems for one job); and, by the owner's decision above, any judgment of payability on the offer path.

### Offers: what may be begun, and a guess of what can be paid

Whether a cost can be paid is tried by the player, never decided by the engine before (the owner's decision of 2026-12-14,
"Payments as parts" above). A cast, an activation, a special action or taking a companion is offered whenever the rules let it
be begun - its timing, its zone, the permission that lets it be played, the bans on it, its targets (CR 601.2c) and its own
conditions - whatever its mana, life, sacrifices, discards, taps, counters or X. One that can't be paid is tried and given
up, and the game is taken back (CR 734.1, below). A mana ability's own cost is still judged (CR 605.3a: a tapped land's
is not offered), as is a cast that must be made if able (CR 608.2g: Word of Command's own search, RX-13) and a cost a
resolving effect lets a player pay (CR 118.3): there a rule asks whether it can be paid.

An option carries no guess of whether it can be paid: the offer computes none. The engine's guess is a function of its own,
off the offer path, for whoever runs the engine in-process (`advice::looks_payable`: the AI's seat, the bench seat, the
scenario harness): naive, each part of the cost judged once against the board as it stands - mana from the pool and what the
mana abilities state they make (`mana/available.rs`), in no order and with no board after one is activated; a sacrifice,
discard, tap or life whether there is something to pay it with now. A client works out its own (the owner's ruling of
2026-12-15): each option of a priority carries what it costs as data (`OptionCostView`), and `Cantrip.Client.LooksPayable`
judges it one step a part against the pool, the prompt's mana abilities and the seat's view. Neither gates anything: the
bots leave out what looks unpayable, and the web client outlines what looks payable.

### Casting: when a cost's choices are made

What a cost takes is chosen as it is paid (CR 601.2h), after the mana abilities (CR 601.2g), unless a rule says it is chosen
earlier. With the announcement (CR 601.2b) come only the decisions: which costs are paid (CR 118.8a, 118.9a) and the value of
every X and every other number a cost has. So:

- **Chosen with the announcement:** how many permanents "sacrifice X", "any number" or "one or more" is, but not which; the
  permanent emerge sacrifices (CR 702.119c; the rulings have it still there while the total is determined and mana abilities are
  activated) and offering's (CR 702.48b, no card of which the engine has), and the creature harmonize taps (CR 702.180b): each
  determines the total (CR 601.2f), and each is only sacrificed or tapped as the total is paid; and the cards exiled from a hand
  to cost less (March of Otherworldly Light's), whose number does. Each is a part that takes something off the total
  (`PayRule::less`), chosen as its cost is announced (`cast::announce::announce_less`, before X and the targets) and paid with the
  rest (the step's `objects`); one whose number alone was announced (`Less::fixed` false) is chosen again as it is paid where
  what may pay it changed meanwhile.
- **Chosen as the cost is paid, after the mana abilities:** every other permanent, card or counter - an additional cost's
  sacrifice (Natural Order), bargain's and casualty's (CR 702.166a, 702.153a: the rules for additional costs, 601.2b and
  601.2f-h), what teamwork, crew and conspire tap, the creature web-slinging and sneak return ("must be tapped at the time you
  pay costs, but doesn't necessarily need to be tapped before you start casting", Scarlet Spider, Ben Reilly's ruling),
  blight's creature, what a cost exiles or discards, craft's materials, and all that an activated ability's cost names (CR
  602.2b).

The parts of the total are paid in the order the player chooses (CR 601.2h, `pay_scheduled_costs`), each asked for as its turn
comes: a spell's, an ability's, a mana ability's, a special action's, a cost's paid as something resolves and a cost's to attack
or block (`PaymentScope`), all by that one executor. Each part is a rule of its own (`PayRule`, "Payments as parts" above) that says
what it may take, how it is paid and what it does; a `Cost` is its mana and its parts. A Lotus Petal sacrificed for an escape cost's mana is a card it may exile, a Rebel Springleaf Drum tapped for the mana is
not offered as the Rebel Otharri's return taps, nor a Lotus Petal sacrificed for the {1} as Hungering Puppetbeast's
artifact (CR 118.3). A permanent chosen before the mana (emerge's or harmonize's, `PayRule::less`, or a mana ability's, which comes with its activation) is
judged again once it is paid (the step's `objects`, each still one its part may take): one a mana ability sacrificed or tapped meanwhile can't pay the cost,
and the cast or activation is taken back (CR 734.1), never paid with less.

What is chosen later is paid with what there is by then. Every cast or activation is offered whatever it costs; one whose cost
can't be paid with what is there, where the mana abilities of its payment could change what the cost hangs on
(`payable_by_then`, `unsure::may_change_by_then`), is not guessed unpayable but unsure, and the payment, which chooses what the
cost takes after them (CR 601.2g-h), decides: Natural Order with no creature on the battlefield where a green one is in exile
under a Pinnacle Starcage that Krark-Clan Ironworks could sacrifice for mana (CR 610.3), or where Foraging Wickermaw could become
green. No board after them is made. The most a number announced may be is bounded the same way (`most_by_then`: no lower than
the bound a count leaves untold where they could change it), but for one its text bounds by what is there as it is announced
(Soul Immolation's X). Emerge's permanent has
to be there already. What the mana abilities put into a hand or a graveyard is counted instead (`pay::offer::ManaFeed`: the
cards their costs could sacrifice, discard
or return, and anything at all where an ability's own effect does more than its listing says); delve counts those cards too, and a
pay rule that takes cards from a graveyard (collect evidence, whose choice is refused where it can't be paid, CR 701.59a) is judged
on one copy of the position with those cards in the graveyard besides (`parts_payable`), whatever order the abilities are
activated in. Each
is refused by the payment, with the cast taken back (CR 734.1), where the player did not do what would have paid it: auto-mana
pays the mana as it always does and the sacrifice is asked after it. A cost with no mana in it gives the mana
abilities no chance (CR 601.2g, 605.3a), and a resolution's payment (`pay_during_resolution`) offers them on what they could
feed it but judges paying exactly, on what is there when the payer asks to pay; a payment the engine refuses there without a
question is not offered again until a mana ability or X changes the position. One card pays one cost (CR 118.3): what one
part of a payment discards or exiles from a hand or a graveyard (escape's cards, delve's, the cards exiled from a hand for
less) is not offered to the next (collect evidence, a count of mana symbols, a variable exile). A cost of tapped permanents (`pay::chosen::RETURN_TAPPED`, `Does::tapped`, web-slinging's "return a tapped creature you control", CR
702.188a) is chosen once the mana is paid, since mana abilities come first (CR 601.2g) and one of them may have tapped
the creature (Spider-Sense's ruling): it is offered while a creature is tapped or a mana ability its controller could
activate would tap one, its own {T} or Springleaf Drum's, and a payment that leaves none tapped can't be completed, so
the cast is taken back (CR 601.2h). An activated ability's is the same (CR 602.2b: Urban Retreat's "{2}, Return a
tapped creature you control to its owner's hand", activated from the hand), offered by the same test and chosen once
`activate` has paid the mana; only a mana ability, whose permanents come with its activation, can't have one (none
printed does), refused by a card-table test (`every_activated_ability_has_a_cost_activation_can_pay`). The host marks
such a cast or activation `TappedAfterMana`, and the web client's payment caption for it says to tap a creature for
mana while none is tapped; one that leaves none is still taken back after it is paid.
A permanent cost may also name one object that can't pay it whatever its filter says (`PayPart::except`, CR 118.3,
601.2h), which the offer and the payment's choice both refuse: Scotty, Miracle Worker's granted beam me up excludes
Scotty, the granting permanent, which a filter asked about the spell cannot name. Only that object: a copy of Scotty, or
Scotty as a new object, still pays (CR 201.5, 400.7).

The chance to activate mana abilities before a cost is paid (CR 601.2g, `pay::window::mana_activation_window`) is one place for
every payment that has one - a cast, an activation (a mana ability's own mana cost included), a cost to attack or block, a
special action's. The window is the player's until they close it (`ConfirmCasting`), whether or not the pool already
covers what is owed: a mana ability activated there may still change what the pool's mana pays for, or how - a source
sacrificed or changed in place (Krark-Clan Ironworks sacrificing March of the Machines, so the source of an ability whose
payment spends Castle Garenbrig's restricted mana is no longer a creature, CR 602.2a, 113.7a), a static ability that let
mana be spent as another type gone (CR 609.4b, 611.3a), life gained for the life the cost asks besides (CR 119.4, 601.2h).
Auto-mana is the seat's (owner rulings 2026-12-06, #3838): a seat with it has a covered cost paid at once, the window not
asked and the option list not even worked out, so the bots, the search and the bench pay as before - whatever its life
total, so that it plays the same at any life: life the cost asks besides that can't then be paid has the action taken
back (CR 119.4, 734.1), and a player who means to gain it first with a mana ability plays without auto-mana. It is `Player::manual_mana`, false for every seat that never says: set by the deal (`Setup::manual_mana`, a
scenario's `[Auto Mana]`) and by an action the seat takes with priority that says so (`Action::manual_mana`, the web
client's setting with each action), written in that action's run, so that the game-log tree, every replay of the run and a
take-back carry it as they carry the action; it then holds for every payment of the seat's until another action says
otherwise, a cost to attack or block and a cast an effect makes included. A window is asked only where a mana ability can
be activated in it, one that works from the hand included (Simian Spirit Guide's), and closes by itself where none can;
the owner ruled on 2026-12-06 that asking only when a mana ability is available, hand included, is not treated as a leak
of the hand. An "unless pays" payment (`RequestKind::UnlessPays`) offers its mana abilities beside `PayCost`, the
payer paying when they are done.

### Taking back an illegal action

A cast or an activation given up part way, or one whose payment cannot be completed, is an illegal action: "the entire
action is reversed and any payments already made are canceled" (CR 734.1), and so are the mana abilities its player
activated while making it - "unless mana from those abilities or from any triggered mana abilities they caused to trigger
was spent on another mana ability that wasn't reversed. Players may not reverse actions that moved cards to a library,
moved cards from a library to any zone other than the stack, caused a library to be shuffled, or caused cards from a library
to be revealed." Beside it is the owner's ruling: **an undo never reveals information**. A mana ability whose activation
made hidden information known - a card drawn (Chromatic Sphere), a card leaving a hand, a library, the outside of the game
or face-down exile (Elvish Spirit Guide's exile, a discarded hand), a card moved into a library, a reveal, a look, a search,
a card a question showed, a shuffle, a scry - is not reversed; one that only moved a card into a hidden zone (returned to a
hand) is. Nor is one whose result was random - a die rolled (Vexing Puzzlebox's d20), a coin flipped, a choice at random:
reversing a mana ability is the player's option, the same game as activating it again only where it would do the same
again, and a random one would not, so it is always kept (RX-9, the owner's ruling of 2026-12-05), and the
generator as it left it. Every place that takes an action back goes through `takeback::take_back`: the Act frame's cancel in `Game::run`,
a cast during a resolution, a mana ability given up while an "unless pays" cost is paid, and a declaration of attackers
whose cost is not paid.

The journal undoes in order only, so the action cannot be taken out from under a mana ability that stays; and the ability
cannot be activated again on the game as it was before the action, for that is not the game it was activated in. What it did
depends on the board as it then stood - who controlled what, what was attacking, which replacement effects applied, what it
triggered - and of that board anything may have been the doing of a part that is reversed. So the action is reverted whole, as
any run is, and what each ability that stays did is done to the game again, in order (`takeback::again`). One line divides it:

- **What was done once stands**, whatever the board is now: what the ability moved, the mana it added, the damage it dealt, the
  effects it made, the shield it used, its events, what those triggered, what it rolled, what its player answered. It is carried
  over and never judged again. The journal gives the game as it stood before and after, and `GameState::carry` does the
  difference between the two to the game: a thing changed has its new value; an amount - life, damage, counters, mana, what a
  prevention shield has left - changes by as much as it did; what was put in or taken out of a zone, the stack or the effects is
  put in or taken out.
- **What the rules say of the board is said of the board as it now is**: who controls a permanent, what is attacking and paired,
  what still lasts, whose hand is public, which library's top is revealed, who has the city's blessing or bears the Ring, which
  state triggers trigger. Two things may have made it so together, one reversed and one kept, so nothing is carried of what the
  rules said then: with two March of the Machines, one sacrificed (reversed) and the other gone with the player who conceded, Sol
  Ring is a creature still and never left combat. The rules are asked again where they were asked then, with the events and
  triggers of what does change here and none of what doesn't.

The line is drawn where the rules are asked. Every function that settles the game runs through `takeback::settled` with the `Rule`
it says, which notes when it did while a mana ability is under way; the ability's own doing is the stretches between those steps.
A new function that settles something goes through it too. `carry` names every field of the state, of an object, a player, the
turn, a stack item, a waiting trigger and a delayed one with no rest pattern, so one added doesn't compile until it says which of
the two it is (`object::carry`: `set`, `mark`, `bits`, `count` and `signed`, or `board`); a field of the board that a part changed
outside a step is an assertion. A bare number can't be `set`: it says whether it is an amount. What is carried names its
places in the history by where they now are (`takeback::Redo::place`), and the objects and the rows of the append-only arenas keep their
ids, room for them made first (`GameState::make_room`). Every write is journalled as any run's are, so the game-log tree moves
through it as through anything else, a search included.

In the checked build every part is first done again to the very game it was done in (`takeback::does_it_again`), which must give
the state and the events it gave: a change left out, or a rule settled that nothing noted, fails the first scenario that takes a
cast back over it. `takeback_differential_tests` holds the whole to the rule: orders of a set of mana abilities and a
concession, taken back, are the game in which only those that stay were activated, on a board where most things are kept so by
two others.

A player who conceded before a mana ability that stays was activated had left the game it was activated in. Their leaving is a step
like any other (`Rule::Left`), in its place before the ability: they leave the game as it is without what is reversed, so what
they had as they left (CR 800.4i) is the same whether or not anything was kept after it. What their leaving brought back from exile
(CR 610.3) was done once, with the answers given as it entered, and is carried over. The rules are settled once more as the
take-back ends (`Rule::All`).

Which stay is read from what happened, never from a card: each frame's run keeps a trail of the mana abilities activated
in it (`takeback::Trail`: its span of the journal and of the history, the mana it was paid with and the mana it added),
cleared as each run begins. One stays when its own events reveal; one whose mana paid for one that
stays (a Mountain's {R} for the Sphere's {1}; as many activations as it took of that very mana, by all a pool keeps mana apart
by), or that made an object one that stays went on to change (moved it, tapped it for its cost), stays with it; a
mana ability still under way when the action was given up is part of the action, and goes. CR 734.1's "may" reverse is the
engine's to take for the player: what stays is what may not be reversed, and the player may activate again any of the rest.
The table's courtesy undo of a mana ability (`cantrip_engine::undo`) was already offered only for one that showed nothing.

The action's own payment never shows anything hidden before the action is committed. The owner's ruling of 2026-11-21,
binding and over CR 734.1 where they differ: no cost action that reveals hidden information is carried out until the
cost is fully paid and the action can no longer be cancelled - the engine follows Magic Online, which reveals nothing
until the cancel window has closed and the spell or ability is on the stack. A part of a cast's, an activation's, a
resolution's or a declaration's payment that would make hidden information known as it is carried out (the events
`takeback::reveals` names) is chosen as the payer pays it, with its choice fixed then, and carried out at the commit
(`pay::executor::Later`, kept in a `Deferred` that `pay_scheduled_costs` is handed): a card discarded (`Discard`, a variable
discard, cycling's and channel's discard of the source), a card exiled from a hand (Force of Will), a card beheld from a
hand (revealed, or revealed and exiled), a card put into a library, a card leaving a hand, a library or face down
(a face-down permanent sacrificed, CR 708.9), life paid that a replacement effect would make another event (Ashiok, Wicked
Manipulator's exile of the top of the library, CR 119.4, 614.1a: `replace::paying_life_replaced`), and the card an
ability is activated from in a hand or a library, revealed as CR 602.2a has it (`Later::Reveal`, first of them), and a
creature type chosen in secret, revealed as a cost (`Later::RevealSecret`, A Killer Among Us: read as it is paid, before
the sacrifice paid after it, and told with the ability at the commit). A card an ability's cost exiles from a hand at the
commit is exiled with the ability's object, as one exiled at once is (CR 607.2a, `ops::exile_with`). The
commit is where nothing more may give the action up: once `pay_scheduled_costs` returns
(`pay::executor::commit`). There every part is carried out, in the order the payer paid them, once each object it acts on is
found where it was when it was chosen (otherwise nothing is carried out and the action is taken back); no question asked
while they are offers a cancel (`takeback::committing`). Until then the player may cancel, and the take-back has nothing
hidden to keep: the card chosen is still in the hand, nobody has seen it, the history holds no event of it. A mana
ability's own payment is not deferred: it is no part of the action committed, and one that reveals stays through a
take-back as above (Lion's Eye Diamond's discarded hand). A special action's cost (`special::special_action`) is paid the
same way, `pay::executor::pay_bill`: the window, the parts in the order the payer chooses, each asked for as its turn comes,
and the commit, where the action is done at once.

Deferring is CR 601.2h's own freedom - the costs are paid in any order - only where no step paid after the part could tell
that it was carried out later (`pay::executor::blocks`): a step that chooses from, or reads, a zone the part changes where what it
puts there could be chosen (a card discarded is a new object in the graveyard, CR 400.7, which a cost that exiles from the
graveyard may take - but not a hand: the cards a part takes from it are left out of every later choice from a hand,
`taken` and `Deferred::moving`); a step that changes a zone the part reads (the library Ashiok's exile takes from); a part
that changes a zone while a later step may choose among objects whose characteristics the board decides (a
characteristic-defining ability, which `layers::statics_reach_itself` counts, or another permanent's static ability:
Cosmogoyf's power counts the cards its owner has in exile, and Fling deals it); the mana, where delve reads the graveyard or
convoke, improvise and waterbend tap the battlefield; and, where the payer was asked the order (`order_matters`) and put the
part first, a later step that puts cards into the graveyard or the library it puts cards into, since the order they arrive
in is theirs (CR 404.2, 401.1). Where the engine chose the order because it cannot matter, a part that waits is paid last,
after steps the payer was not asked to put it before (Masked Meower's sacrifice is in the graveyard under the card
discarded with it). A part that can't wait is carried out at once, after the parts waiting before it (`pay_or_defer`), and
the action is past giving up from then on (`takeback::paid`: `may_take_back` is false, `ask_core` asks without a cancel and
the payment offers no `CancelCasting`); the player completes it. The marks are scoped to the action: a take-back truncates
them with the rest of the trail, and an action made during a resolution clears its own once it is made
(`takeback::finished`). A payment left with no way on but giving it up (no mana, nothing else to pay with) still offers
it, since no answer could complete it, and an action the engine must take back because a later step can't be paid - the
payer's own choice, made after such a part, left it unpayable - is taken back whole (CR 734.1), that part with it.
Where paying a cost's life would be replaced, what the payment does is the replacement's, which `order_matters`' copy of
the moment cannot show: the order of the steps is asked where another step could read it (`blocks`).

### Costs that depend on the targets

The total cost of a spell or ability is determined once its modes, X and targets are announced (CR 601.2b-c, 601.2f,
602.2b), so every cost change (`CostChange`) is handed the targets announced, in slot order, and the total is locked in
there: what happens to a target later changes nothing paid. Casting and activating apply the changes after the targets
are chosen (`cast::cast`, `activate`), and the payment asks for that total, which is what the client's payment shows.
Whether an action is worth offering is judged before anything is announced: where its one target is announced with the
action (equip, most single-target spells) and something could change the cost - a cost changer on the battlefield, or
the spell's or ability's own - it is judged for each candidate, and only the candidates it could be paid for are
offered, with what is announced after it that a change may read or that brings targets of its own (a kicker, an optional
cost, cards spliced onto it). Any other - several slots or a slot of several targets, a modal spell, targets after X or a
kicker, a gift, a division, a splice - is offered if some legal announcement could be paid for (`cast::payable::some_cast`,
`some_activation` for abilities): what comes before the targets is walked (each choice of modes, as many as the board allows (`ModalDef::up_to_if`), X up to what changes the
targets or what an additional cost that pays X life or sacrifices X permanents allows, kicked or not, the optional cost
paid or not, the gift promised to each opponent or not, each order of the
cards with targets that could be spliced on), the card judged as it would then be (`Announcing`: a filter or a change
that reads its X or kicker sees them), then the targets each brings, as `choose_slots` would take them
(`some_announcement`), each slot's targets different; the payment is judged once for each different thing the cost
changes make of them (`deltas`), at the total that announcement comes to (`Earlier`: the modes' costs, X, the kicker,
the optional cost, the splices). An optional cost flagged `OptionalCost::flash` ("You may cast this spell as though it had flash if you pay {2} more to cast it", CR 601.2b, 601.2f, 118.8) is that
same question: `Speed::of_judged` lists the card with the instants, since the permission can be used at any time, and where the
spell could not otherwise be cast now (no sorcery timing, no flash of its own - `flash`, `flash_if`, a static or resolved
permission - and none granted by another source) the cost is owed, so `Offer::offer` judges it paid (`some_cast`'s `paid` is only `true`)
and `cast` pays it without asking; at sorcery timing it is asked like any optional cost. A way another permanent gives the card
(`Offer::granted_ways`: Underworld Breach's escape) lists and owes it the same, as escape lets it be cast from the graveyard and
not at instant speed; a given way for any time an instant could be cast (Ninja Teen's sneak, `GrantedWay::instant_speed`) is a
permission of its own, so nothing is owed, nor where an effect casts it as it resolves (cascade, CR 608.2g), which only asks. It is an additional cost, so it adds to the total
with cost changes, other additional costs and alternative costs, and changes no mana value (CR 202.3). The cost need not be mana: a behold (Molten Exhale, "if you behold a Dragon as an additional cost", `OptionalCost { flash: true, ..behold::optional(..) }`) is owed the same way, and the cast is offered at instant speed only where it could be paid (`offer_costed` judges its parts that are not mana with `can_pay_other`). A kicker's cost may be more than mana (`Kicker::extra`, `multikicker_cost`: Squad--Exile four
cards from your graveyard, CR 702.157a): the times it is paid are announced no higher than that whole cost can be paid (each
count of it is 32-bit, `Cost::times`). The count is searched by halving - being payable is monotone in it - up to what the game
holds for its parts (`multikick_most`: the cards the caster owns for exiles and discards; the permanents, counters, life and
energy there are where no mana ability with an effect of its own could make more; else the kicks' mana, as `most_x`), so a
mana ability whose effect makes every count look payable (Ancient Tomb's) never walks it to 2^32. The cost beside mana, times
the kicks, joins the spell's
additional costs, chosen and paid with them. So This Town Ain't Big Enough ("{3} less if it targets a permanent you control", up to
two targets) is offered for {1}{U} with a permanent of its caster's to aim at. The last slot's candidates that no change
is given (its source, what is costed) are taken as alike, and judged by how many of them are chosen, for as long as the
changes judged read nothing that could tell them apart (`Watch`: a candidate's characteristics, an object's record, the
state, the history); once one does, the slot is walked whole. So Fireball ("{1} more for each target beyond the first")
on a board of twenty creatures is judged at twenty-one announcements, not a million. Past `ANNOUNCEMENT_BUDGET` steps (a
change that tells apart the candidates of a slot of many targets among more than a dozen) it is offered, and choices that
then leave the cost unpayable take it back at the payment (CR 601.2h, 734.1; KI-108). Where nothing could change the cost it is judged once, before any target
is looked for. An activated ability's menu row says what it costs with each candidate where that is not the printed cost
(`activation_costs`, the host's `option_message`: "Equip {4}. ... (costs {1} targeting Dwarven Mauler)"). Ajani's Response
("{3} less if it targets a tapped creature") is a spell that reads its target this way. Dwarven Mauler,
Helitrooper and Fervent Champion ("equip abilities you activate that target this creature cost {N} less"), Dragonfire
Blade ("{1} less for each color of the creature it targets") and Ghostfire Blade ("{2} less if it targets a colorless
creature") read them.

A cost change may add life as well as mana (`CostDelta::life`, CR 118.8: Terror of the Peaks' "spells your opponents cast
that target this creature cost an additional 3 life to cast"). It is part of the total cost locked in once the targets are
announced (`apply_cost_changes_total`), paid with the rest of it (CR 601.2h), and a player can pay it only with at least the
whole of the life the total cost asks - an additional "pay X life", Phyrexian symbols and X paid in life counted with it
(CR 119.4, 118.3): a cast or activation that cannot is taken back (CR 734). The advice counts it too: a single-target cast
announced with its action looks unpayable where its caster could pay the tax of no target (`added_life_payable`).

A static ability may apply an additional cost of permanents (CR 118.8, `CardDef::cost_additions`, a `CostAddition`):
Drought's "spells cost an additional 'Sacrifice a Swamp' to cast for each black mana symbol in their mana costs", Brutal
Suppression's "activated abilities of nontoken Rebels cost an additional 'Sacrifice a land'". It is asked of every spell
cast and every activated ability, mana abilities included, with the rest of the total cost once the targets are announced
(`cost_additions`, CR 601.2f), and becomes a part of the total of its own (`CostOrigin::Imposed(source)`), paid apart from
every other part by its own filter (CR 601.2h). Its filter is asked as the permanent that applies it (`SpellPayment::asker`),
so it reads the words of that permanent's text (CR 612.2: a Magical Hack on Drought makes it "Sacrifice an Island"). The
advice offers no cast or activation whose payer controls too few permanents that could pay it (`imposed_payable`): nothing
before payment (CR 601.2a-g) can give them more, so it refuses only what could never be paid. The mana and life a static
ability adds stay `CostDelta`'s.

A cost change may be made by a resolving spell or ability for a duration rather than be a static ability (CR 611.2a/c:
Armor Wars's "artifact spells you cast this turn cost {1} less to cast", Urza, Planeswalker's +2, Academy Loremaster's
"spells they cast this turn cost {2} more"): an `EffectKind::SpellCostChange { card, index, player }` about the player,
naming the `index`th of `card`'s `lasting_cost_changes` (`Game::spells_cost_this_turn`). `change_parts` applies it to the
spells `player` casts with the static changes (increases first, then reductions), whatever has become of its source, and
it ends with the turn (CR 514.2). The guards that skip cost-change work when no changer is on the battlefield also look
for one (`lasting_changes`, `spell_cost_changers`). "The next spell you cast this turn costs {1} less" (Hardened Berserker,
Kaza, Invasion of the Giants), which is used up by the spell it applies to, is not built.

What besides mana may pay a spell's total cost (CR 601.2f-h: convoke 702.51, delve 702.66, improvise 702.126) is the card's
own `pay_with` together with what the permanents on the battlefield give it (`CardDef.grants_pay_with`: Ironheart, Clever
Champion's "noncreature spells you cast have improvise", Chief Engineer's convoke, Teval's delve): `cast::payable::pay_with`.
Each is a part whose objects pay for mana (`PayRule::for_mana`, `pay::for_mana::{CONVOKE, IMPROVISE, DELVE, WATERBEND}`), and
so is a waterbend cost's taps (CR 701.67b, `WATERBEND` with its own {N} as its number) and a card's own (Heirloom Epic's
creatures, `ActivatedDef::paid_for_mana_by`): `pay::for_mana::of` gives a cast its delve, convoke, improvise and waterbend in
that order, and the payment holds them apart from the cost's own parts (`Helpers::for_mana`) - they are paid with the mana,
not as steps of their own, and four of them always fit, where joined to a cost's parts they could pass the four a cost holds.
The mana step offers what each part may take that would pay something (`pay_candidates`: `takes`, less what the bans forbid),
an object once for each part that may take it, by the part's `PAY_*` index (`ForMana::offered`), but for a waterbend cost
where improvise pays the same {1} of any of the generic mana; it taps each as it is chosen, sets delve's cards apart to be
exiled together, and records each object's receipt as its part's place among them (`CostOrigin::ManaTotal`,
`CostPart`). The advice reads the same parts (`covers_total`, with the grantors found once per decision in
`Available::grantors`). It judges an artifact or creature that could make mana as either tapped for the cost or
spent for its mana, never both (CR 601.2g-h): `TapFor` names what may be tapped (`TapFor::of` the parts: convoke's creatures,
improvise's artifacts, and both for a waterbend cost, CR 701.67a, capped at the waterbend cost's own generic mana; a spell with
improvise or convoke cast by waterbending, Hama's, has both, each permanent tapped for one of them, CR 601.2h: for improvise
or convoke where it may be, which pays at least what the waterbend would, and otherwise for the waterbend, `Tap`), and
`available_as` makes being tapped for it one more alternative of each such permanent's mana sources - its own abilities, an
altar that would sacrifice it, Urza that would tap it - so the existing search over alternatives decides, alike
permanents counted together; one nothing else would spend is sure to be tapped (`Available::tapped`, taken off the cost
by `less_taps`). Several instances are redundant (CR 702.51d, 702.66c, 702.126c). "The next spell you cast this turn
has convoke" (Wand of the Worldsoul, Archway of Innovation's improvise) is not built.

A cost change may set the least the total comes to (`CostDelta::at_least`: Trinisphere's "each spell that would cost less
than three mana to cast costs three mana to cast"). It is one of the "effects that directly affect the total cost" CR 601.2f
applies once the total is otherwise determined: after the mana cost or alternative cost, every increase and every reduction
(the cast's own too - harmonize's tapped power, a sacrifice for each, emerge's sacrificed mana value), generic mana making up
the difference, before the total is locked in and paid. A spell cast without paying its mana cost (Omniscience) or for an
alternative cost of no mana (Force of Will's) comes to three like any other. A cast takes it apart from the rest
(`apply_cost_changes_before_least`) and applies it last, after its own reductions; the advice does the same
(`least_cost_parts`, `finish_parts`): a permission's "costs {N} more" and additional mana are in the base the changes apply
to, and the least comes after a sacrifice for each and `way_covered`'s emerge and harmonize reductions. The host's row for a cast says what the total comes to whenever the changes in play make it other than the
cost it is cast for (`cast_total`: "(costs {3})"), as it does for a cost that depends on the target - from wherever the
card is cast: a hand, the command zone with the commander tax (CR 903.8), a graveyard, exile or the top of a library by the
rules or a permission, from the cost the cast itself starts from (`cast_parts`: what the option is made by and the cost of
its way, read by the same `cast_made_by` and `cast_way_costs` the cast pays by - what the permission names instead, its
"costs {N} more" and its additional costs). The rows of one prompt ask all of this of one copy of the game (`Advice`), made
only where some row needs a frame's view, and their costs come from one call each (`option_costs`): the totals the changes
make and the life the action pays (`LifeCost`, #3859).

A static ability that forbids casting spells with certain qualities ("noncreature spells with mana value 4 or greater can't
be cast", Gaddock Teeg) is `CardDef::spell_rules` (`SpellRule`, CR 101.2, 601.3). Each cast the rules would offer is judged on
the face it casts (CR 601.3e, 709.3a: one half of a split card, an Adventure, a back face), with X as 0, and left out if a
permanent with such a rule forbids it (`castable`, the casts an effect makes as it resolves too); and once a cast's proposal is
complete (CR 601.2a-d) the spell on the stack is judged again, its X announced, and a cast no longer allowed is taken back
(CR 601.6). The battlefield is searched for these only when something could be cast.

A static ability that forbids some land plays ("your opponents can't play land cards from graveyards", Tomik, Distinguished
Advokist; "you can't play lands", Aggressive Mining; "players can't play nonbasic lands with the same name as a nontoken
permanent", Cornered Market) is `CardDef::land_play_rules` (`LandPlayRule`, CR 101.2, 305.1): asked of the player, the card
where it is and the face it would be played as (the card, or a modal double-faced card's land back face, CR 712.9). It is
asked of every land play whatever allows it - the rules from a hand, a rule for the graveyard or the library's top, a way a
permanent gives, a permission an effect gave, an Adventure's exile - and of a land an effect plays as it resolves
(`could_play_land_during_resolution`, CR 608.2g), and it overrules each (CR 101.2). A land put onto the battlefield by an effect
is not played, so it is not asked (that is `enter_rules`). One look at the battlefield finds these and the enter rules together
(`static_rules::land_play_bans`), made only once the player has a land play left; a permanent that lost its abilities has none
(CR 613.1f). An effect that says a player can't play lands (Solfatara) is not built: no card in content has one.

A static ability that keeps some permanents from entering, named by what they would be on the battlefield ("lands can't enter
the battlefield", Worms of the Earth) is `CardDef::permanent_enter_rules` (`PermanentEnterRule`, CR 101.2, 614.17), apart from
`enter_rules`, which name cards where they are (Grafdigger's Cage's ruling). It is judged on the permanent as it would exist
there (`ops::entry_forbidden`, `as_it_would_exist`, CR 614.17d), in turn with the replacements that modify its entry: before
any, after its own copy and back-face replacements (`prepare_entry`, CR 616.1c-d), as the move is planned, and after each other
replacement applies (`replace::apply_each`). Once it forbids the entry, the event can't happen and no other replacement
modifies or replaces it (CR 614.17c): a card stays where it is, a permanent spell is put into its owner's graveyard (CR 608.3e:
a Clone copying Dryad Arbor), a token is not created. The battlefield is searched for these at each such point; with none
there nothing more is worked out.

A special action with a cost (CR 116.2: plotting, suspending, foretelling, turning a face-down permanent up, unlocking a
door) is costed as `Costed::SpecialAction`: it is no activated ability (CR 116.1), so what changes the cost of activating
abilities (Forensic Gadgeteer, Anointed Peacekeeper) leaves it alone, and only a change that names it applies - Doc Aurlock,
Grizzled Genius's "plotting cards from your hand costs {2} less" (CR 116.2k, 118.7), which knows plot's action by
`ActivatedDef::plot`. `special_action_cost` applies the changes to the printed cost, for the advice and the payment alike;
the host's menu row says what it costs when that differs ("(costs {B}{G})"). For the same reason nothing that forbids
activating abilities (CR 602.5) forbids a special action: `static_rules::activation_barred`, the one place an effect's
"can't be activated" and a static ability's `activation_rules` are asked, passes every special action before asking them,
so Clarion Conqueror leaves a face-down creature to be turned up and Sorcerous Spyglass leaves its named card to be
foretold or suspended. What would stop suspend's cast stops suspending, judged as a cast (`cast_barred`, CR 116.2f).

An action an effect lets a player take at a later time (CR 116.2c: Guardian Angel's "until end of turn, you may pay {1} any
time you could cast an instant. If you do, ...") belongs to the player, not to any object: the resolving spell makes an
`EffectKind::PlayerSpecialAction` naming a `special_action` ability of its card's `delayed` list and what it is about ("that
permanent or player"), and while the effect lasts the player is offered it any time they have priority, a spell with split
second on the stack included (CR 702.61b), as an `ActivateAbility` option numbered from `PLAYER_SPECIAL_ACTION` and offered
from the card, wherever it has gone. Taking it is the same `special_action` any other is, its effect handed the effect's
subject as its first target. The effect's `SpecialActionTiming` says when: `Priority` (CR 116.2c's default), or
`ManaAbility` where the effect specifies "any time you could activate a mana ability" (Channel; CR 117.1d): that one is
offered in every mana-ability window instead (`mana_ability_options_as`), a payment's included, never as an activation -
no stack, no `AbilityActivated`, so Yasharn's "can't pay life ... to activate abilities" does not reach it - and its mana's
source is the spell that made the effect (CR 106.3), a copy that has ceased to exist included
(`take_mana_special_action`). An action that stops a delayed
triggered ability from triggering (CR 116.2c: Nafs Asp's "that player loses 1 life at the beginning of their next draw step
unless they pay {1} before that draw step") is made with it by `Game::delayed_trigger_unless`: the `Delayed` names the
effect by its timestamp (`Delayed::unless`), and taking the action takes away that ability and ends the effect, which allowed
the action once.

"As an additional cost to cast this spell, you may sacrifice any number of nonland permanents. This spell costs {1} less
to cast for each permanent sacrificed this way" (Rottenmouth Viper) is `pay::chosen::SACRIFICE` measured, its number the
announcement, with `Cost::less_each`: how many is announced as the spell is cast (CR 601.2b), no X though it is announced as
one (its mana cost has no {X}), so the total cost is determined knowing it (CR 601.2f) - `less_each` generic mana off each,
after any increase (CR 118.7a) - and which ones are chosen once the mana is paid (CR 601.2g-h). The advice counts every permanent that could be sacrificed. The host's announcement says
what the number is (`PayCostsPromptMessage::SacrificeReduces`). A spell's mana value in its `Cast` record counts X once
for each {X} in its mana cost (CR 202.3e), and not at all for an X a cost defines without one.

"As an additional cost to cast this spell, you may exile any number of white cards from your hand. This spell costs {2} less
to cast for each card exiled this way" (the five Marches; March of Otherworldly Light's part, in its file) is a part that takes
something off the total by how many it takes (`PayRule::less`, `Less::fixed` false). The cards themselves are
chosen first, with the question of what a part takes (CR 601.2b: the intention to pay, which fixes how many), nothing
moved; X is then announced with the existing announcement, which starts at the X their reduction pays for; the targets
follow, judged by that X; the reduction comes off the total once it is determined, after any increase (CR 601.2f, 118.7a);
and the cards are exiled as the cost is paid (CR 601.2h). Which cards pay is the payer's choice as it is paid: if a mana
ability activated while paying (CR 601.2g) changed which cards could pay, as many as were chosen are asked for again, and
with too few the cast is taken back. The advice counts every card that could be exiled. X stays the spell's X, so its mana
value on the stack is X plus 1 whatever was paid (the ruling).

An additional cost the targets define ("collect evidence X, where X is the total mana value of the permanents this spell
targets", Urgent Necropsy) is `CardDef::cost_of_targets`, asked once the targets are chosen and added to the total then
(CR 601.2c, 601.2f); one its caster can't pay takes the cast back (CR 601.2h). A batch of zone changes moves an object once
however many times it is named (`move_together`), by the first of its moves (a later one to another zone is dropped): a
permanent a spell targets in two slots is destroyed once.

A cost that exiles graveyard cards by a total other than mana value is a part of the card's own (`PayRule`,
"Payments as parts" above): "exile any number of black cards from your graveyard with fifteen or more black mana symbols among
their mana costs" (Baron Helmut Zemo's boast) offers the graveyard's cards of the color with each one's symbols of it
(`Query::mana_symbols`, as devotion counts them, CR 700.5) as what each is worth towards the total (`Goal`). The cards it
exiled, as they are in exile, are the activated ability's `Query::cost_objects`. The color is a word of its source's text, used
twice (the cards it may exile, the symbols they count): the rule reads it through the source's words (`Query::words`), as a
cost's filter reads a color it names, so Sleight of Mind turning "black" to "green" on Zemo makes both green (CR 612.1, 612.2).

### Actions: the source's own option, and what made it possible

An action is what a player does with priority or while paying - cast a spell, activate an ability, take a special action,
play a land (CR 116.2a, 305.1) - and an offered action (`ActionOption`) names four things:

- **kind**: `ActionKind` (cast, activate, play a land, and the payment steps).
- **source**: the card cast or played, or the object whose ability is activated.
- **entry** (`index`): which of the source's *own* options it is. For a cast or a land play, the way number: 0 the card for
  its mana cost, n its nth printed alternative way (`CardDef::ways`: evoke, flashback, sneak), `WAY_ADVENTURE`, `WAY_OMEN`,
  `WAY_SPLIT_LEFT`/`RIGHT`, `WAY_FUSED` (a split card with fuse cast as both halves from its owner's hand, CR 702.102a:
  the core makes the fused split spell from the card's halves - the left half's targets then the right half's
  (`CardTable::spell_targets_of`), and as it resolves the left half's instructions then the right half's, each on a view of
  the item that is that half cast alone (`resolve::run_fused`, CR 702.102d), so a fuse card is `fuse: true` and its halves;
  with the card's combined cost and characteristics on the stack, CR 702.102b-c, drawn as both halves with each target
  naming its half; offered by the rules from a hand, for its mana cost or an alternative cost, and to a cast an effect makes
  from a hand (`Label::Fused`), never by a permission from elsewhere), `WAY_BACK_FACE` (a modal double-faced card's spell or land back face), `WAY_BESTOW`,
  `WAY_OVERLOAD`; for an activation, the ability's place in the computed ability list. It names the face the action casts or
  plays and the cost of the card's own it is made for, and never a position in a list another object makes.
- **granted_by** (`Option<Grant>`): what made the action possible where the rules every player has do not (CR 601.3,
  305.1) - the object and which of its abilities. `Grant { object, ability }` is an object, not a card: two Serra Paragons
  are two permissions, and a permanent that changes zones is a new object (CR 400.7). Its `AbilityRef` names an entry of the
  card's `abilities` as anywhere else, or one of the static abilities a card lists apart, by band: `AbilityRef::granted_way`,
  `exile_cast`, `spell_alternative`, `play_rule` (the kth play rule, those under a `While` counted), and `retrace` (the
  card's own keyword, printed or given). A play permission an effect gave keeps the spell or ability that gave it
  (`PlayPermission::by`, from the cause as `allow_play` runs); Yawgmoth's Will's is the spell whose effect it is. None for a
  card cast or played from its owner's hand, a card on an Adventure (CR 716.3d), a prepare spell's copy (CR 723.3) and a
  card's own "you may cast this card from your graveyard".
- **paid_by** (`Option<Grant>`): the alternative cost another object gives that a cast pays rather than its mana cost (CR
  118.9: Omniscience, Jodah, Primal Prayers' energy), or an activation rather than its ability's (CR 602.2b: Forge Anew's and
  Kili's {0} equip, `AbilityRef::ability_alternative`). A permission and a cost are two things (CR 601.2b, 601.3), so a cast
  by Lurrus's permission for Primal Prayers' {E} names both.
- An activation's **granted_by** is the other object whose effect gave the source that ability (CR 113.2c, 613.1f:
  Chromatic Lantern's mana ability on a land, an Equipment's on the creature), with the ability.

**Every open combination is its own option.** `castable_ways` (`Offer`) offers each card by each `Route` that lets it be
cast from where it is - the rules for the hand; each play permission; each permanent's permission to cast from exile; the
card's own say-so or Yawgmoth's Will for the graveyard, retrace beside them; each way a permanent gives that is a permission
(`GrantedWay::permission`: Lurrus, Serra Paragon); each rule for the top of the library (Bolas's Citadel's for life, Mystic
Forge's, Case of the Locked Hothouse's) - and by each route, each face it allows (judged as that face, CR 601.3e), for the
mana cost or what the route names instead, for each alternative cost another object gives where the route names none (CR
118.9a), and for the card's own ways that name no zone (CR 118.9: evoke from exile by a permission; not warp, CR 702.185a),
and bestowed (`Offer::bestow`, CR 702.103a) where the route names no cost of its own - judged as the Aura spell it would
be (CR 601.3e, 702.103b), so Lurrus casts Springheart Nantuko bestowed and Leonardo's creature permission does not, and
Bolas's Citadel's life never pays a bestow cost (CR 118.9a). So is overload (`Offer::overload`, CR 702.96a), judged as the
card it is (CR 118.9c) and whether or not it has a target (CR 702.96b): Robber of the Rich casts an exiled Vandalblast
overloaded, and Snapcaster Mage's flashback never does. A cast an effect makes as it resolves (CR 608.2g,
`payable_ways`) is open to the same costs where it pays the card's own (`pays_its_own_costs`): those that leave the spell what
the card is are a choice of cost (`cost_choices`: the mana cost, evoke, overload, another object's alternative), and those that
cast another spell - bestowed, or face down by morph or disguise - are each a `CastWay` with that spell's face, so a card's
"cast an artifact spell" judges them by what they would be. The effect is the one permission such a cast is made by, so a way
that is a permission of its own is no cost of it (`way_open_during_resolution`): flashback, escape, harmonize and mayhem, printed
or given (CR 702.34a, 702.138a); nor is sneak's, for a time its caster has priority (CR 702.190a, 304.5). A cost a permanent gives
the cards in a hand is (`given_ways_during_resolution`: Tannuk's warp, CR 702.185a).
A way a permanent gives that is its cost too (escape, mayhem, Iroh's flashback) is offered beside them. Nothing is
first-found: Citadel and Mystic Forge both out offer both casts of the top card, two Yawgmoth's Wills two casts of a card in
the graveyard, and the player chooses (CR 601.2b). Land plays are offered the same way (`land_plays`): by the rules from a
hand, and by each rule for the graveyard or the library's top (Crucible-like rules, Yawgmoth's Will, Bolas's Citadel, Case of
the Locked Hothouse), each way a permanent gives (Serra Paragon) and each permission, every one its own option. Additional
land plays (CR 305.2) are counted together, as no card cares which allowed a play: a permanent's static rule
(`PlayRule::ExtraLandPlays` for its controller, `PlayRule::PlayersExtraLandPlays` for every player: Rites of Flourishing,
Ghirapur Orrery, Storm Cauldron) and the "you may play an additional land this turn" effect a resolved spell or ability makes
for its controller (`Game::additional_land_plays`, `EffectKind::ExtraLandPlays`, until end of turn). The
common case pays as before: a card in hand has the one route, and the rest is looked for only where a card is in another
zone, each list built lazily once per pass, and a face other than the card itself judged through a view of it only where
there is a face to judge. The records keep a grant in eight bytes (`Grant::NONE` for none) rather than an `Option`'s twelve.
The benchmark measured 8.15 us per decision against 8.21 us on main, six runs each alternating the two builds (2026-10-20);
before the faces were judged lazily it was 9.2 us, nearly all of it `CardTable::id_of`'s search for each face's id.

The card's own graveyard permission is offered only while the card has that ability in its current characteristics
(`layers::chars`, CR 613.1f), not merely because its printed keyword remains in the card definition.

**The executor makes exactly the action offered.** The answer is checked against the options (`validate::fits`: the
grants are part of the option), and `act` reads back what the `Grant` names - the route's terms (`through`) - and hands them
to `cast` (`CastBy`: the grant, a way's cost and riders, what the permission adds, life for mana value, the alternative's
cost). Nothing is re-derived and no permission is searched for again, so what the menu said is what is paid.

**Playing a land is an event of its own** (CR 305.1, 116.2a), `Event::LandPlayed`, emitted just after the land's zone change by
the special action and by a land played as an effect resolves alike (CR 608.2g): "whenever you play a land" triggers on it
(`cantrip_mechanics::triggers::land_played_by` and the matchers on it), never on the zone change, which a replacement may have
sent elsewhere or under another player's control, and which is what Torpor Orb stops and Ancient Greenwarden doubles.

**The history records provenance.** `Cast::by` (read with `Cast::granted_by()`) and `Event::LandPlayed { land, player, way, granted_by }` keep what
each cast and land play was made by, so "once during each of your turns" is a history question
(`cantrip_mechanics::history::permission_used_this_turn`, which Lurrus and Serra Paragon share) and "if you cast it this
way" can be one. The question is asked of the ability, not of its object (CR 113.2c): the core asks a static ability that
lets cards be cast, or gives a cost for them, with an `Asker` whose `instance` names it, and a record of what an ability did
(`AbilityActivated`, `Resolved`, `ModesChosen`, `Done`, `Cast`, `LandPlayed`, `PaidAlternative`) is followed by an
`Event::ByInstance` where that was not the object's own text - an ability a copy effect or another object gave it - which
`History::instance_of` reads. So a permanent that used its "once each turn" and became a copy of another has a new one, and
when it stops being a copy has its own again, used; an activation's limit, a modal ability's "that hasn't been chosen", "do
this only once each turn" and "the second time this ability has resolved this turn" are counted the same way. The entries of
one printed sentence - ways of casting with the one text, play rules under the one `While` - are one ability
(`CardDef::one_ability`), so a card says nothing about which it is. A cast paid for by an alternative cost another object gives (`paid_by`, a `SpellAlternative`) has it
recorded too, as `Event::PaidAlternative { spell, by }` just before its `Cast` - an event of its own rather than a field of
`Cast`, so the history's records stay small, and filed under `EventMask::CAST` - so the same question answers "once during
each of your turns, you may cast ... from your hand without paying its mana cost" (Zaffai and the Tempests; Vision,
Spectral Synthezoid; One with the Multiverse, whose casts from a library's top are permitted by one of its abilities and
paid for by another, both recorded). So is how many Phyrexian mana symbols its caster chose to pay 2 life for (CR 107.4f,
601.2b), as `Event::PaidPhyrexianLife { spell, symbols }` where there were any: compleated reads it (CR 702.150a,
`cantrip_mechanics::compleated`), which no other record could answer: a life change can't tell those 2 life from life
paid for an additional cost or a mana ability, and the mana spent can't tell a symbol paid with life from one a cost
reduction took. Riders that outlive the cast are attached at cast from the action's grant (Serra Paragon's "it gains", a
way's flashback). An activation is the same: `AbilityActivated { by }` records the object that gave the source the ability,
where another did. The layers know the giving card of an ability (its `AbilityRef`), not the giving object, so
`layers::ability_givers` works the object's characteristics out again watching each entry of layer 6 that puts an ability on
it (not the dependency system's trial copies) - asked only for an ability whose card is not the object's own, so nothing is
paid for it the rest of the time; two Chromatic Lanterns give a land two abilities, each its own option made by its
Lantern. Each cost a static ability lets a player pay rather than an ability's activation cost - all of it, its parts other
than mana and any choice among ways of paying it included (CR 118.9, 602.2b; `CardDef::ability_alternatives`) - is an
activation of its own (`paid_by`), offered beside the ability for its own cost, whether or not that could be paid, described with
the cost and the permanent ("Equip {2} - paying {0} rather than its cost (Forge Anew)"), and paid as offered: nothing
is asked as it is announced.

**Cost changes are one list** matched against what is costed (`Costed`: a spell, an ability, a special action, CR 116.1),
asked once the targets and X are announced (CR 601.2f): "can't reduce the mana in that cost to less than one mana"
(`CostDelta::less_to_one`, Forensic Gadgeteer, Zirda) is a change like any other. A land play has no cost and no change
applies to it. A card's own changes ("this spell costs {1} less to cast ...", `CardDef::own_cost_changes`) are asked only
as it is cast (`Costed::Spell`, however it is cast), never for an ability of it or of its permanent (CR 602.2b) nor for a
special action; an ability's own ("this ability costs {1} less to activate ...": channel) is that ability's
(`ActivatedDef::cost_change`), asked only as it is activated.

**On the wire** the host numbers each option of a question (`ActionOptionMessage::OptionId`, from 1) and the client echoes
it (`TakeActionAnswer::OptionId`): the grants stay engine-side, so no hidden object leaks, and an answer naming an option by
kind, source and index alone is refused where two options share them. A cast another object makes possible says which on
its menu row where its cost does not (`describe`), and so does a land play: "Mystic Forge", "Retrace", "Yawgmoth's Will", "Pay {E} rather than its
mana cost (Lurrus of the Dream-Den)"; an ordinary cast reads as it always has. Where the permission is one of several ways one
card gives to cast from the same zone (Muldrotha, the Gravetide's kind), the row names that way's own words instead of the
permanent (`permission_label`), so the rows read apart.

### Ways a permanent gives: from a graveyard or from a hand

A `GrantedWay` names the zone of its controller's own it casts from (`GrantedWay::from`): a graveyard (Lurrus, Serra
Paragon, Underworld Breach's escape, mayhem) or the hand. Each is judged on the face being cast and offered as that face's
cast with the way's `Grant`, which the spell's `Cast` record keeps (`Cast::by`): what the spell was cast with is read from
it and the way it names (`GrantedWay::kind`, as `WayDef::kind` for the card's own ways), so a card escaped by Underworld
Breach's escape escaped as one cast by its own (`escape::escaped`, CR 702.138b), and one warped by Tannuk, Steadfast
Second's warp was warped (`history::way_kind_of`, `warp::was_cast_for_warp`). A way whose keyword leaves a delayed
ability behind, as a card's own way does through `CardDef::end_step_riders`, names it among the granting card's `delayed`
abilities (`GrantedWay::end_step_rider`: warp's "exile this permanent at the beginning of the next end step", CR
702.185a). The spell's static ability creates either as the permanent the spell becomes is put onto the battlefield (CR
608.3g, `resolve::end_step_riders`), controlled by the player who controlled the spell as it resolved (CR 603.7d) and about
that permanent, which the spell's `became` names - none for a spell countered or whose permanent never entered. A granted
way's is found through the cast's `Cast::by`, so it happens whether or not the granting permanent is still there; the token
a copy of the spell becomes gets the card's own (its `cast_way` is the original's, CR 707.10) and never a granted way's (a
copy has only copiable values, CR 707.2). One that is a permission (`GrantedWay::permission`: Lurrus, Serra Paragon, The Holodeck's from a
graveyard or from outside the game) is a route: the card
is cast by it for its mana cost or any alternative cost, as by any permission. Any other is an ability the permanent gives
the card (CR 113.6): its cost says which cards have it, and its `condition` when it may be used (mayhem's discard this
turn, sneak's declare blockers step), so a card has it whether or not it may be used now - what "a card with no abilities"
reads (`Query::has_granted_way`, Rise from the Wreck, Fang-Druid Summoner). It is the one alternative cost of that
cast (CR 118.9a); additional costs and cost increases still apply to it (CR 118.9d). Whether X is announced follows from the
cost the way names (CR 107.3a-b): a cost that is or includes the mana cost has its {X}; `Cost::NONE`, "without paying its
mana cost", leaves X 0. A card with no mana cost may be cast that way (CR 118.6a). The host marks a cast for nothing
`WithoutPayingManaCost`, with the cost it comes to as its `CostText`, and the tactical bot takes it over the card's ordinary
cast. An emblem gives ways and alternative costs as a permanent does (CR 114.4: its abilities function in the command
zone), so Tamiyo, Field Researcher's "You may cast spells from your hand without paying their mana costs" is a
`SpellAlternative` on its emblem; nothing else in the command zone gives any (CR 113.6).

What a spell gains as it is cast is an effect on the spell (`EffectKind::AddAbility`, `AddKeywords`), made as it is put
on the stack or as its mana is spent (CR 601.2a, 611.3d, 106.6), and nothing else: the spell has it on the stack, and
the permanent it becomes has it as it enters, by the same effect at the same timestamp (CR 400.7a-b,
`ops::carry_effects`) - so an enters trigger it gained triggers (CR 603.6a), a "loses all abilities" newer than the
effect takes it and an older one leaves it (CR 613.7), a copy has none of it (CR 707.2), and whether what gave it is
still there makes no difference. Three things make one: a way's "if you do, it gains ..." (`GrantedWay::gains`, Serra
Paragon), for a spell cast that way, a continuous effect from a static ability and so as old as the permanent that has
that ability, with a new timestamp when it gets one (CR 611.3d, 613.7a, `GameState::give_new_timestamp`); a static ability's "[such] spells you cast gain ... as you cast them"
(`CardDef::spell_gains`: Ashling, the Limitless's evoke, Zinnia, Valley's Voice's offspring), whatever the spell is cast
for, a one-shot effect and so as old as the cast (CR 610.5); and mana that gives the creature spell it is spent on haste
until end of turn (Arena of Glory, Carnelian Orb of Dragonkind), as old as the payment. An offer judges the spell with
the first two (`ops::as_cast`). Evoke given so is two things: the cost, a `GrantedWay` of the giver, and the triggered
ability, a `SpellGain` - a spell cast for its mana cost has evoke too, which "a creature with no abilities" can tell.

The way itself, where it is an ability the card was given - Underworld Breach's escape, Tannuk's warp, retrace, a miracle or a
suspend it was given, and no permission (`GrantedWay::permission`: Lurrus) - is the spell's too, cast that way (CR 400.7g): an
effect on it (`EffectKind::GivenWay`), which no layer applies, so the permanent does not keep it (CR 400.7b) and a copy does
not have it. `Query::has_granted_way` is the question (Jasmine Boreal of the Seven's "spells with no abilities",
`targets::has_no_abilities`). It is true only of a spell cast that way: a card Underworld Breach gives escape, cast by
Yawgmoth's Will, is a spell without it. So while a cast is judged before it is made (`judging_cast`, the offer's and a
resolving effect's), the question is answered for the spell that cast would make, not for the card where it is. Web-slinging a
permanent gives the spells its controller casts is an ability of each of them, whatever it is cast for (CR 113.6d,
`SpellAlternative::kind`), judged on the face it is cast as: a legendary card cast face down is no legendary spell.

A way a permanent is given rather than prints is a `GrantedWay` held as an ability: `AbilityDef::GrantedWay` in its card's
`delayed` list (`granted_way`), given by a static ability or an `EffectKind::AddAbility` as any ability is, as a given play
rule is (`AbilityDef::PlayRule`). `granted_ways_of` reads it from each permanent's abilities once layer 6 is done, so a
"loses all abilities" effect newer than the grant takes it and one older leaves it (CR 613.7) - where a printed way, like
every printed static ability, is gone to any such effect (CR 613.1f) - looked for only while one might have been given
(`layers::ways_given_possible`). Its `Grant` is its `AbilityRef::delayed`, read back by `CardDef::permanent_way` (and so
`CardTable::way_of`) as a printed one is by its band. Exploration Broodship's 8+ striation gives its graveyard permission
so (CR 722.2b): the striation's effect began in layer 4, so it still gives the way under an older Dress Down (CR 613.6).

"If you cast a spell this way, ..." (CR 614.1a, 614.1c) is the way's `spell_replacement`: the index of one of the granting
card's `granted_replacements`, which the core makes as the spell is put on the stack (`cast/mod.rs`, as the way's `gains`,
above) - an `EffectKind::Replacement` about the spell, from the granting permanent, controlled by its controller then,
lasting as long as the spell does (`Duration::Indefinite`). It is the lasting-effect machinery a resolving spell's "that
creature enters with an additional +1/+1 counter" uses (`next_creature_counter`), not an ability of the permanent, so it
applies whether or not the permanent is still there or still what it was (the rulings on Kess, Dissident Mage and Lier,
Disciple of the Drowned): Leonardo, Sewer Samurai's "that creature enters with a finality counter on it" (applies to the
spell entering from the stack), Kess's "if a spell cast this way would be put into your graveyard, exile it instead"
(applies to the spell leaving the stack for that graveyard, resolved or countered). A permission to cast from the top of
the library carries the same rider in the same way: `PlayRule::LibraryTopSpells(filter, Some(n))`, the rule's card's
`granted_replacements[n]` made about a spell cast by that rule (and by no other rule or way), controlled by its caster -
Mikey & Don, Party Planners' "if you cast a creature spell this way, that creature enters with an additional +1/+1 counter
on it", which still applies once Mikey & Don has left (`spell_replacement_by`). It is about the spell, the object
(CR 400.7): a copy of it was not cast (CR 707.10) and has none, and once the spell has left the stack, whatever it became
is a new object the effect knows nothing of, and the effect is dropped with the other effects about objects that are gone.
A lasting replacement effect names the card it is defined on (`EffectKind::Replacement { card, index, to }`, as `Prevention`
does), the card of the spell or ability that made it (`item.ability.card`) or of the way: never read from its source as
the source is later, which may have become a copy of something else, turned over or left (CR 707.2, 712.6). A damage
replacement whose words name the recipient besides the source - Jade Monolith's "the next time a source of your choice would
deal damage to target creature this turn, that source deals that damage to you instead" - names it as `to`, as `Prevention`'s
`to` names whom the damage it prevents is dealt to: the core asks the effect only about damage to it (`replace.rs`), and its
`affected` object is then the chosen source, which it outlives (CR 609.7a: a permanent spell chosen is followed to the
permanent it becomes, `prevention::by_chosen_source`), so it ends only with its duration.
`value` is a number the effect's words fix as it is made (CR 608.2h), kept by that one effect as Nova Pentacle's
recipient `into` is: Aladdin's Lamp's X. Its functions read it as `Query::replacement_value`, answered by
`WithWords::effect` for `applies`, `apply` and `damage` - hypothetical evaluation included - and by `Cx::effect_text`
for `then`; two effects of one card are two candidates, each with its own number (CR 616.1), and a definition marked
`show_captured_value` names it beside its hint when a player orders them. The number lives in the journaled
`GameState.effects`, so it survives the source leaving, the effect being used up, nested replacements and replay. 0 for
every other replacement effect.

### Alternative costs a permanent gives the spells a player casts

"You may cast Dragon spells without paying their mana costs" (Dracogenesis), "you may pay {W}{U}{B}{R}{G} rather than pay the
mana cost for spells that you cast" (Jodah, Archmage Eternal; Fist of Suns), "you may pay {0} rather than pay the mana cost for
Zombie creature spells you cast" (Rooftop Storm), "you may cast spells from your hand without paying their mana costs"
(Omniscience) and "you may cast creature spells with mana value 3 or less by paying {E} rather than paying their mana costs. If
you cast a spell this way, you may cast it as though it had flash" (Primal Prayers) are `CardDef::spell_alternatives`
(`SpellAlternative`: `applies(q, asker, spell, player)`, `cost`, an `InsteadOfManaCost` of nothing, mana or energy (CR
107.14), and `flash`, CR 118.9, 601.2b). Such an ability is a way of paying, not a permission (CR 601.3): it stands beside every
cast the player may already make of a face for that face's mana cost - from a hand, a graveyard (Yawgmoth's Will, the card's
own say-so, aftermath, retrace, Lurrus), exile (an Adventure, `ExileCast`, a `PlayPermission`), a library's top - as an
option of its own (`paid_by`), and the cast goes on as that face's own with that cost as `instead`. A `flash` one's casts are
offered whenever an instant could be cast, by a permission that does not say when (CR 601.3: not plot's), and what forbids
casting at such a time (Teferi, Time Raveler) still does (CR 101.2). Each face is judged alone (CR 709.3a, 716.3a, 712.6a), in
the zone it is cast from; one that two permanents of a player give is one choice. It is offered whether or not the mana cost
could be paid, and for a card with no mana cost (CR 118.6a). It is the one alternative cost of the cast (CR 118.9a), so it is
not offered with a route that names one: a permission's "without paying" or "rather than" (`PlayGrant::instead`), flashback or
harmonize a permission gives, life for its mana value (Inside Information, Bolas's Citadel), a card's own ways, or a way a permanent gives
that is its cost. Additional costs (kicker, a permission's `more`, an `ExileCast`'s, retrace's discard) are still paid (CR
118.9d), what changes the total applies to it (CR 601.2f: Thalia, Trinisphere, Terror of the Peaks), and X is 0 (CR 107.3b).
A cast an effect makes as it resolves paying its costs (`cast_during_resolution` with no `instead`, CR 608.2g: Chandra, Torch
of Defiance's "you may cast that card") announces the cost as it is cast (CR 601.2b): its caster chooses between
`Label::ManaCost`, each of the card's own ways open from where it is (`Label::Way`: evoke from exile; flashback from its
owner's graveyard only, CR 702.34a) and each `Label::AlternativeCost` that applies. The battlefield is searched for these once
per offer, and only once something could be cast.
One a resolved spell or ability gave the next spell ("the next red or green creature spell you cast this turn can be cast
without paying its mana cost", World War Hulk's chapter I) is a player effect, `EffectKind::SpellAlternative` naming one of
its card's `lasting_spell_alternatives` (`Game::next_spell_alternative_this_turn`, CR 611.2a/c): offered as a static one is,
whatever has become of its source, and used up by the first spell it applies to however that spell is paid for
(`apply_next_spell_effects`). It keeps the words of its source's text as it resolved (CR 612.1, 608.2h), which its `applies`
reads through in place of the source's own: a text-changing effect on the Saga afterwards changes the Saga, not the effect.
The caster is the resolving effect's controller unless the effect names another player (`CastTerms::caster`, CR 608.2g:
Spell Queller's "the exiled card's owner may cast that card", Knowledge Pool's "that player", Allure of the Unknown's "that
opponent"). Whether that player could cast it is asked for them (`could_cast_during_resolution_by`,
`cast_ways_during_resolution_by`: their targets, their "you", what keeps them from casting), the "may" is asked of them, and
they announce the spell, choose its face, modes, targets and costs, pay them and control it (CR 601.2, 405.4).
Every cast an effect offers or makes - the card as any of its faces, face down by its morph or disguise or by Illusionary Mask,
transformed as a defeated Siege is - first asks one question about the player and the card where it is,
`cast::ways::castable_from_where_it_is`: the player is still in the game (CR 800.4b, 800.4g: another makes the choice, but
the spell would be put onto the stack under the departed one's control), the card is there and is no token that left the battlefield (CR 111.8), nothing bars casting from
that zone or playing that card (CR 101.2), and no spell with split second waits under what resolves (CR 702.61a). What is asked
of the spell it would be - restrictions, bans, targets - follows, for each way apart.

### Hexproof from a quality

"Hexproof from [quality]" (CR 702.11d) is `Chars::hexproof_from`, a `HexproofFrom` bitset of qualities: the five colors,
monocolored, multicolored and card types. Printed, it is `CardDef::hexproof_from` (part of the copiable values; a color
word in it changes with the text, CR 612.2); a static ability gives it in layer 6 (`hexproof_from::gives`).
`layers::can_target` refuses a source with one of the qualities - a spell, or an
ability's source, as it is now - controlled by an opponent of the permanent's controller, unless a targeting rule lets
hexproof be ignored; losing hexproof (Shadowspear) or all abilities loses it (CR 702.11e). Knight of Grace, Knight of
Malice, Sphinx of the Guildpact, General Ferrous Rokiric and Dragonfire Blade have it. A resolved effect gives it to a
permanent in layer 6 (`EffectKind::HexproofFrom`: Mondo Gecko, Skrelv). A player's hexproof from a quality is a resolved
effect about the player (`EffectKind::PlayerHexproofFrom`, CR 702.11c-d: Veil of Summer's "you ... gain hexproof from blue
and from black until end of turn", its colors the words of its text, CR 612.2): `can_target` refuses an opponent's spell
or ability from a source with one of the qualities, as for a permanent, and `targeting_readers` names the player, so a spell
not yet cast is judged as it would be on the stack. Not built, as no card in content needs it: "hexproof from activated and
triggered abilities" (Volatile Stormdrake).

### "Can't be the target of" restrictions

A static ability that says what can't target an object - "Thrun can't be the target of nongreen spells your opponents
control or abilities from nongreen sources your opponents control", Fiendslayer Paladin's "black or red spells your
opponents control", Shanna's "abilities your opponents control", Spellbane Centaur's "Creatures you control can't be
the targets of blue spells or abilities from blue sources", Ground Seal's cards in graveyards - is a
`TargetingRuleKind::Forbid` in its card's `targeting_rules`: `applies` names the objects, and the `TargetingForbid`
function reads the spell or ability that would target (`Asker`: its controller, and `Asker::spell`, whether it is a spell
or an ability, CR 115.1a) and the characteristics of its source - the spell itself, or the ability's source as it is or
last was (CR 608.2b). `layers::can_target` asks it of every object target, in any zone, after shroud, hexproof, hexproof
from a quality and protection, so it holds as targets are chosen (CR 601.2c, 602.2b, 603.3d) and as the spell or ability
resolves (CR 608.2b). It is no hexproof ability: what ignores hexproof (CR 702.11e, Nowhere to Run) leaves it. The
permanents with targeting rules are found once per state (`StaticSources::targeting`), so a board without one pays
nothing; one that lost all its abilities applies none (CR 613.1f). The rule is read off the texts the permanent has - its
card's, a copy effect's (CR 707.2), a merged permanent's components' - while it is on the battlefield; a card's rule that
functions in another zone would add that zone to `StaticSources::targeting`.

The other rules a card lists beside its abilities and that are asked of the permanents and emblems where they function
(`cast_rules`, `loss_rules`, `granted_ways` and the rest of `static_rules`' and the casts' `given` lists, each a
`RuleList`) are found the same way: `CardTable::rule_lists` says which kinds each card lists, and the layers' sources for a
position list, in battlefield order and then the command zone's, the permanents and emblems whose texts
(`CardTable::texts_linked`) list each kind (`StaticSources::rules`, `emblem_rules`; `layers::rule_sources`). The list is made with the rest of
`StaticSources`, for one `epoch`, so it follows every write and undo; whether a source has lost its abilities, who controls
it and what its rules say are still asked as the question is.

The function is told which spell or ability is targeting, not only its source: `Asker::targeting` is the face of the card
the spell is on the stack as (`CardTable::current`: a half or an Adventure cast, the card a copy of a spell copies), or
the ability itself (`Asker::instance`), named by its card and its place in that card's list wherever it is - printed,
on a copy, given to another object (Koh, the Face Stealer; Necrotic Ooze), on the stack after its source left, or a copy
of it. Every asker the engine judges targets with names it: the priority menu's offer, the announcement (`choose_slots`,
`ask_divided`, `choose_modes`), a triggered ability put on the stack, new targets for a copy or a change of targets
(`resolve::item_targeting_asker`), and the check as it resolves (`resolve::target_legal`). A card names a particular spell
or ability of another card with `Targeter` (`Targeter::spell(&super::tunnel::CARD)`, `Targeter::ability(&super::ali_baba::CARD,
"{R}: Tap target Wall.")`): the ability is found by its text as the naming static is compiled, so a text that names no
ability, or two, stops the build. Wall of Shadows' "spells that can target only Walls or abilities that can target only
Walls" is its list of them (RX-10). Not built, as no card in content needs it: a resolved effect that says it (Vines of
Vastwood, Autumn's Veil, Veilstone Amulet).

"Enchanted land can't be enchanted by other Auras" (Consecrate Land, Anti-Magic Aura; CR 303.4: "Other effects can limit
what a permanent can be enchanted by") is kept with the targeting rules, `TargetingRuleKind::NoOtherAuras`
(`cantrip_mechanics::attach::ENCHANTED_NO_OTHER_AURAS`): a rule of the Aura's, no ability of the permanent, found from the
same `StaticSources::targeting`. It limits what may enchant, not what may be targeted: an Aura spell's legal targets are
its enchant ability's alone (CR 303.4a, 115.1b, 702.5a), so another Aura spell may target the permanent, and is put into
its owner's graveyard as it resolves (CR 303.4i). Attach legality - `attach::host_allows` (attaching, CR 303.4j; attached,
the state-based action of 303.4c and 704.5m) and `aura_object_allowed` (entering, CR 303.4f, 303.4i, `could_enter_attached`)
- asks `layers::enchanting_forbidden`.
Each such rule excepts its own source alone, so a second copy is another Aura: it is refused, and two attached to one
permanent at once remove each other.

### Craft

Craft with [materials] [cost] (CR 702.167a) is an activated ability whose cost exiles its source and its materials
(`craft::cost`: "exile this" and a part of `craft::EXACTLY`, `OR_MORE` or a card's own, `PayPart::crafts`): `count`
objects, or `count` or more, from among the permanents the activator controls and the cards in their graveyard, the
source apart, each passing the materials' filter, which reads where the object is (a type alone is a permanent or a card
of that type, CR 702.167b). They are chosen as the part is paid, a choice of cards (`ChooseCards`, `Purpose::Craft`),
and exiled together with the source in one move, the source first, so the history holds the source's exile and then the
materials' just before the activation; the cost's "exile this" is left to that part. The ability is
`cantrip_mechanics::craft`'s: it returns the card the cost exiled transformed under its owner's
control (CR 712.11a; a token, or a card that was only a copy of a craft card, stays where it is). Before it moves, the
materials, the part's receipts, are linked to the craft card in exile as exiled with it
(`Game::link_exiled`, CR 607.2a), so "the exiled cards used to craft it" (CR 702.167c, `craft::used_to_craft`) are the
exiled cards linked to the object that became the permanent: there from the moment it enters, readable by a
characteristic-defining ability through the state (Mastercraft Raptor), and none once it leaves or they do. Such an
ability reads the cards' power with their own defining abilities applied (`LayerQuery::chars_with_defined_pt`, CR 613.8a:
a Barrowgoyf used to craft Wretched Bonemass counts as it is in exile). Materials named one by one ("a Dinosaur, a Merfolk,
a Pirate, and a Vampire", `craft::each`, `Take::slots`) must be separate objects: payable only when each can be matched to
a distinct candidate, and asked for in turn. Only an activated ability pays materials
(`only_an_activated_ability_that_exiles_its_source_exiles_materials`). No card in content copies an activated ability, so
a copy of a craft ability (which would find the card already returned) has no scenario.

Craft cards not built, each for want of a rule elsewhere: Eye of Ojer Taq ("two that share a card type", and Apex
Observatory's "the next spell you cast this turn of the chosen type can be cast without paying its mana cost"),
Paleontologist's Pick-Axe (Dinosaur Headdress makes the equipped creature a copy of a chosen card, a static copy effect),
The Enigma Jewel (Locus of Enlightenment gains the exiled cards' activated abilities and copies activated abilities),
Unstable Glyphbridge (Sandswirl Wanderglyph's "they can't attack you or planeswalkers you control this turn"), Braided Net
("its activated abilities can't be activated for as long as it remains tapped", and net counters) and Master's
Guide-Mural (Master's Manufactory asks whether an artifact entered under your control this turn, whatever happened to it
since: the history does not keep the controller or the types an object entered with).

### Counters put by an effect, by a cost and by a turn-based action

`Game::add_counters_with_limit(object, kind, amount, maximum_total)` preserves an instruction's restriction on the
resulting total (Clockwork Beast and Clockwork Avian; CR 101.2, 608.2c, 609.3, 614.17). The requested amount goes through
the ordinary counter replacement chain first; only then does the common put path restrict that kind to the remaining
room, before storage, timestamps or `CountersPut` observations. The restriction belongs to that placement, so entry
doubling and other effects can exceed the printed number, and existing counters above it are never removed. Other
counter kinds remain unchanged. The actual acting player puts them, as with `add_counters`.

The quantity domains remain bounded (RX-5): stored counters and counter proposals use `i32`, and stack X uses `u32`.
Local arithmetic may use wider intermediates before a bounded result; hypothetical entering characteristics use the
same counter domain as the state.
`choose::number` uses a bounded `u32` range; the host presents at most 256 values as modes and larger ranges as scalar input.
The limit must not be implemented by reducing an up-to-X choice to remaining room (a halving replacement can make a
larger choice fit), or by clamping X to 255. Wider intermediates and scalar input do not widen the stored counter or X
domains or introduce arbitrary-precision game state.

`Game::pay_counter_cost(payer, placements)` pays a resolving counter cost on already selected objects (CR 118.3,
118.11, 118.12a). Thelon's Chant and Tourach's Chant put a -1/-1 counter on a chosen creature; Sheltering Ancient's
cumulative upkeep puts +1/+1 counters on opposing creatures. The card/shared selection keeps the ability's original
source and `Purpose::PutCounters`, while the core checks every positive recipient for live state, phasing and counter
bans before paying any component. Each row is a separate component, including repeated recipients, and goes through
the common counter-placement path with `How::Cost` and the actual payer, in the order supplied. Components retain
separate replacement/trigger observations, so later components see counters placed earlier. Replacements changing a placement to
zero still pay the cost. This neither changes the meaning of `may_pay.source` nor performs the blight keyword action.

Every counter comes to be on an object or a player through one path, `cantrip_rules::counters` (`put`, `put_all`,
`entering` and `place_arrived` for what a permanent enters or a card arrives with, `put_on_player`), and every counter is
put by a player, named there as a `PlayerId`, never left out: the controller of the spell or ability whose effect puts it
(CR 608.2; card code's `Game::add_counters` asks `Cx::doer`, which is also the controller of a replacement effect or mana
ability being carried out), or the player the effect has put them (CR 608.2c, 122.6: "target opponent blights 2",
CR 701.68a; "its controller amasses", CR 701.47a - card code's `Game::add_counters_by`, and `add_counters_together_by` with
a putter for each entry, "each player puts ..."; `amass` puts as the amassing player, Azog, Moria's Ruin's "its controller"),
which changes only who puts them - the rest of the effect, the continuous effects it begins among it (CR 611.2a), stays its
controller's, so it is a putter given to the verb and never `Cx::acting_as`; the player paying a cost (CR 118.3) or doing a turn-based action ("that player puts a lore
counter", CR 715.3c), the controller of a source whose damage puts -1/-1 or gives poison counters (CR 120.3b, 120.3d), or
for a permanent entering, its controller (CR 122.6a) - its intrinsic loyalty, defense and lore counters (CR 306.5b, 310.4b,
715.3a) included, a token copy's too. The storage is private to `cantrip-state` (`Obj::counters`, `Player::poison`,
`energy`, `experience`, `rad`); reading and removing are open (a player's through `counters::remove_from_player`, card code's
`Game::remove_player_counters`, as many as there are), and the one adder, `put_path_add`, is called from the put path
alone, which a test (`only_the_put_path_puts_counters`) holds to. No scenario writes counters either: they are played on.
The putter an effect names (`add_counters_by`, 2026-10-30) left the benchmark in the noise: 15.47 us per decision after
against 16.02 us before, on a shared machine.

Counters one instruction puts on several objects, or of several kinds on one, are one simultaneous event (CR 608.2, 101.4,
122.6): `counters::put_together` (card code's `Game::add_counters_together`) takes every placement - what one
instruction puts on an object is one (`add_counters_together` makes it so), and each source's damage dealt as counters is
its own (CR 120.3d) - applies the replacement effects of counters being put to each (CR 614.1a) before any counter goes on, then puts them all on and announces every `CountersPut` in one `emit_batch`, so "whenever one or more
counters are put on one or more ..." triggers once (CR 603.2c). `put` and `put_all` are one placement of it.
Proliferate's permanents, the turn's lore counters on each Saga (CR 715.3c) and the -1/-1 counters infect's damage is dealt
as (`DamageBatch::finish`, announced with the damage, CR 120.3d, 510.2) go through it; so do the shared effects that put
counters on each of several permanents (`effects::counters_on_creatures_you_control`,
`double::counters`, `counters_divided`). A card never loops
`add_counters` over objects or kinds its one instruction names together.
The preparation/application split is `counters::Batch`, used by ordinary placements, damage and proliferate.
`next_player` reads the current affected controllers in APNAP order; damage includes its outstanding life occurrences
in that selection and interleaves their preparation with `prepare_next`. `retain_allowed` checks every permanent and
player before `place` applies anything through the single journalled put path. Player poison is not given while damage
assignments are still being replaced. Proliferate uses `put_mixed_together`: one additional counter of **every** existing
kind per chosen recipient, one player placement for poison, energy, experience and rad together, and no type-by-type
application. Contagion Clasp, Contagion Engine and Tezzeret's Gambit therefore use the same ordering procedure as damage.
A later replacement continuation or concession cannot leave an already-prepared placement on a departed recipient or
one now prohibited from getting those counters.

A counter proposal already inside replacement processing is refreshed too (`replace::apply_each`, CR 616.1, 611.3a).
For a non-entering battlefield recipient, its current controller is reread before candidate matching, choices and
prohibitions on each rebuild, including a concession at its own outstanding choice; the final prohibition check uses
that refreshed controller. The putter remains the original effect's or damage source's. An entering proposal instead
keeps its prospective battlefield controller (CR 614.12), never overwritten by the old-zone object's controller/owner.

Counters that would be put on a permanent are one `Proposal::Counters` (CR 122.6, 614.1a), whose `CounterPlacement` says who puts
them (`putter`, CR 122.6a: "if you would put", Innkeeper's Talent) and whether an effect does (`effect`: "if an effect would put",
Doubling Season); counters on a player are one `Proposal::PlayerCounters`, poison, energy and experience, with its `putter`. An effect is a resolving spell's or ability's, or the replacement effect a permanent enters with counters by
(CR 614.1c: a planeswalker's loyalty, CR 306.5b; a battle's defense, CR 310.4b; a Saga's first lore counter, CR 715.3a -
abilities of what the permanent would be on the battlefield, CR 614.12, not of its card: `counters::intrinsic` gives none to one
that enters as no planeswalker, battle or Saga, or having lost its abilities, Urza's Saga under Blood Moon among them). A cost's
counters are none (CR 118.3): a loyalty ability's (CR 606.4), "put a page counter on this artifact" (Mazemind Tome) and blight's
(CR 701.68a) go through the replacements with `effect` false (`counters::How::Cost`), as does the lore counter a player puts on each
Saga as their precombat main phase begins (CR 715.3c, a turn-based action). So Doubling Season doubles a planeswalker's entering
loyalty and not its +1, and Innkeeper's Talent doubles both. A cost that would put counters a static ability forbids (CR 101.2,
`CardDef::counter_bans`: Solemnity, Melira) can't be paid (CR 118.3, Solemnity's ruling): such a loyalty ability, counter cost or
blight is not offered. Whether damage's -1/-1 counters (infect, CR 120.3d) are an effect's has no ruling; they are put as one.

Read ahead (CR 702.155, `Keyword::ReadAhead`) is a core keyword, since it changes how a Saga enters and when its chapters
trigger. As a Saga that would have it on the battlefield enters (CR 614.12: its own, a copy's, or a static ability's like
Barbara Wright's), `ops::prepare_entry` asks its controller a number from one to its final chapter number (`ChooseNumber`,
CR 702.155b, 715.2d), kept on the entry (`Entering::read_ahead`); `counters::intrinsic` gives it that many lore counters in
place of 715.3a's one, put like any it enters with. A chapter of a Saga with read ahead triggers the turn it entered only on
exactly its number of lore counters (CR 702.155a, `settle::chapter_reached`, the history asked whether it entered this turn),
so the skipped chapters and those later counters pass over that turn don't trigger. A card prints it as `"ReadAhead"` in its
content file's `keywords` and needs no code for it.

Riot (CR 702.136) is a core keyword too, since its choice is made as the permanent enters (CR 614.12a) and one instance may be
another permanent's grant (Spider-Punk's "Other Spiders you control have riot"). Its instances are a count, `Chars::riot`
(`CardDef::riot` for the printed one, `cantrip_mechanics::riot::have_riot` for a grant), since each is chosen separately
(CR 702.136b). Each instance the permanent would have on the battlefield is one of the replacements that modify how it enters
(`replace::Origin::Riot`), ordered with its own "as this enters" and the others in the order its controller chooses (CR 616.1,
`ops::entry_replacements`) and offered while it would have more instances than have applied, judged again after each one
(CR 616.1f): a Roaming Throne naming Spider under Spider-Punk gets riot once its choice has applied, and riot may apply before
an own replacement that would take it away (Rhythm of the Wild's ruling on Rescuer Sphinx). Each asks a `ChooseModes` as it
applies (`ops::apply_riot`), labelled by the intrinsic card's options: a +1/+1 counter goes on the entry, unless a static
ability forbids it, which is haste (the ruling); haste is an indefinite effect from its arrival (`Entering::riot_haste`), kept after the grant is gone. A card prints
it as `"Riot"` in its content file's `keywords`.

A static ability may say an activated or triggered ability can't be countered (CR 101.2, 701.6a,
`CardDef::uncounterable_abilities`): `resolve::counter_at` leaves such an ability on the stack
(`static_rules::ability_cant_be_countered`), as it leaves a spell that can't be countered.

A resolved spell or ability that says spells can't be countered for a duration (Veil of Summer's "spells you control can't be
countered this turn", Determined's "other spells you control") is a lasting rule about spells (`LastingRuleKind::CantBeCountered`,
CR 611.2c, 101.2): `resolve::can_be_countered` asks its set of each spell as a counter would happen, so it takes in a spell on
the stack as the effect began and one cast later alike, judged on who controls the spell then; the counterspell still resolves
and does the rest. A rule about spells (`LastingRuleKind::about_spells`) takes in nothing off the stack, and the client shows
it on the spells it takes in. "The next spell you cast this turn can't be countered" (Mistrise Village) is different - one
spell, marked as it is cast and used up (`EffectKind::NextSpellCantBeCountered`).

A static ability may forbid some payments of the costs to cast spells and activate abilities (CR 101.2, 118.3, 601.2h, 602.2b:
`CardDef::cost_bans`, a `CostBan` asked of the payer, what the cost is for - `CostFor::Spell`, `Ability` or `ManaAbility` - and the
payment, `CostPayment::Life` or `Sacrifice(permanent)`, through `static_rules::cost_banned`). Yasharn, Implacable Earth forbids life
and nonland sacrifices, Angel of Jubilation life and creatures, Karn's Sylex life outside mana abilities. Every cost path of a cast or
an activation reads it: the life a cost may pay (`payable_life_for`, which also limits Phyrexian symbols and "pay X life"), the
permanents a sacrifice may take (`pays_permanents`, `variable_candidates`), "sacrifice this" and "sacrifice [the granter]". A cost that
can be paid only that way can't be paid, so the spell or ability isn't offered; one with another way (a land for "sacrifice a
permanent", a Phyrexian symbol's color) is paid that way. 0 life can always be paid (CR 119.4b). What a resolving spell or ability
has a player pay (CR 118.12: `may_pay`), and a special action's cost (CR 116.2), are paid for none of these, and pass `None`.

A static ability may let a player pay life rather than the mana of a colored symbol in any cost they pay (CR 601.2h:
`CardDef::life_for_symbols`, a `LifeForSymbol` of a color, the life per symbol and whom it serves; K'rrik, Son of Yawgmoth's "For
each {B} in a cost, you may pay 2 life rather than pay that mana", gathered by `static_rules::symbol_life`). It changes how a
symbol is paid, never the cost or its mana value: once a cast's, an activation's (a mana ability's too), a cost to attack's or a
special action's total is locked in - after every increase and reduction - and before its mana abilities' window, or as a
resolution's cost is paid (`pay_announced`), `announce_symbol_life` asks which of the symbols it reaches (each colored symbol of
that color, and each hybrid symbol with such a half, paid so as that half; never generic mana) are paid with life, a choice of
modes like the Phyrexian one (`Label::PayLifeFor`), takes them out of the mana owed and carries them in `Helpers::symbol_life`.
`pay_mana_used` pays their life with the mana, only while the abilities still let it (`SymbolLife::life_of`): a source
sacrificed for mana in the window, or by another part of the cost paid first (the mana step's footprint holds the sources, so
`order_matters` asks the order), leaves the payment refused and taken back. Before a window every symbol reached may be chosen,
whatever life may be paid then: the window may change that (a life gain, Phyrexian Altar sacrificing the player's Platinum
Emperion), and the payment judges it, so the choice is capped by the life that may be paid only where no window follows (a
resolution's cost). Several such abilities give a symbol one choice. The
advice counts it (`More::symbol_life`, kept off `Available`'s inline layout; `symbols_paid_with_life`; the resolution's offer to pay),
on the cost's own symbols before mana spent as though it were mana of any color turns them generic (`Available::covers_viewed`,
`can_afford_as`: every offer passes its view in, never a viewed cost), and not counting a ban on paying life where a mana ability
may take a permanent off the battlefield first (`SymbolBudget`'s `leaves`) or the cost itself takes one, paid before the life in
the order its payer chooses (`Available::covers_taking`; `life_footprint` makes the order theirs). What the cast or activation
takes is read wherever its cost comes from - the card's own additional, optional and kicker costs (`spell_takes_a_permanent`),
the way it is cast by and an alternative cost, way or permission another object gives (`taking`, passed by the offer that
knows it), an additional cost a static ability applies (`imposed_takes`), an ability's own and its ways of paying
(`activation_takes`) - and only where a symbol may be paid with life, so an ordinary offer asks none of it. It is not Phyrexian life:
compleated's `Event::PaidPhyrexianLife` never counts it (Vraska, Betrayal's Sting's ruling).

A permanent that "can't be sacrificed" (CR 101.2, 701.21a) can't be sacrificed by anything: it has the ability
(`Keyword::CantBeSacrificed`, printed or granted, so "loses all abilities" ends it), a resolved effect says so
(`EffectKind::CantBeSacrificed`, which outlasts its abilities), or another permanent's static ability does
(`CardDef::sacrifice_bans`, Assault Suit's equipped creature) - all read by `static_rules::cant_be_sacrificed`. It pays no
cost that sacrifices, whatever the cost is for (`may_sacrifice_for`); `ops::sacrifice`, `sacrifice_and_return` and a Saga's
state-based sacrifice (CR 715.4) leave it; and a choice of what to sacrifice asked by card code (`Purpose::Sacrifice`, through
`Cx::as_allowed`, for `ask` and `ask_then` alike) offers only what `ops::sacrificeable` allows - which also leaves out a
permanent whose controller the resolving spell or ability can't make sacrifice (Sigarda) - taking as many as it can when fewer
remain than it asks, and answered with nothing unasked when none does. Card code that takes what it sacrifices without asking,
or offers a sacrifice as one option among others, asks `Game::can_sacrifice`.
A sacrifice always names who sacrifices (CR 701.21a: a player can't sacrifice a permanent they don't control):
`Game::sacrifice(player, ..)` and `can_sacrifice(player, ..)`, `sacrifice_each` for several players at once ("each player
sacrifices"), and `ops::sacrificeable` checks the permanent is that player's, so a card can't forget it. Nor can it sacrifice by moving: `Game::move_together` takes a `MoveReason`, which has only the reasons no verb of its own carries out (no sacrifice, destruction, discard, draw or mill), so the type refuses it. The player is the one
the text names: "you" is the spell's or ability's controller, a delayed ability's included (CR 603.7d-e: Kiki-Jiki's token,
decayed, Underworld Breach), whoever controls the permanent by then; "its controller sacrifices it" (evoke, CR 702.74a; Animate
Dead) is the permanent's controller as it resolves; a cost's sacrifices are its payer's (`may_sacrifice_for`). "You may
sacrifice it" is not offered when `can_sacrifice` says no (CR 608.2d: Cacophony Scamp taken by Old Man of the Sea).
The permanent's controller orders the replacements (CR 616.1), told the counters as the effects so far have left them
(`RequestKind::ChooseReplacement::counters`, which the host words "1 +1/+1 counter would be put on Walking Ballista"); the
tactical bot has one that adds a counter apply before one that doubles them.

### Blight, counters from among permanents, and casting from exile by a permanent's leave

Blight N (CR 701.68a) is `Cost::blight`, paid by a spell's cost (Requiting Hex) and by an activated ability's (Dawnhand
Dissident; Gristle Glutton and Sting-Slinger print it too). An activation chooses the creature after its mana is paid, as a
spell's additional cost does (CR 601.2g-h by way of 602.2b): from what is there then, and with no creature left the activation is
taken back (CR 701.68b). The creature need not survive the counters (the rulings). 701.68d's "whenever a player blights" has no
event yet: no card in content triggers on it.

"Remove N counters from among [permanents you control]" (CR 118.3, 122.1) is `Cost::remove_counters_among`, a `CountersAmong`: a
count and a filter over the payer's permanents, and the kind of counter it names - none for "counters" of any kinds (Dawnhand
Dissident, Tayam), one for "remove two +1/+1 counters from among creatures you control" (`remove_kind_counters_among`: Hopeful
Initiate, Novijen Sages; The Filigree Sylex's oil counters), which no counter of another kind pays. It is payable while there
are that many such counters among them, and is asked as `RequestKind::RemoveCounters` - each kind on each permanent a
`CounterPool` with how many there are (only the cost's kind, when it names one), answered with
`Answer::Counters` (how many of which kind from which permanent, adding up to the total, which `validate` checks) - chosen
after the mana like blight and removed as the cost is paid (`counters::remove`, so a Siege's last defense counter still
triggers). The host sends it as `RemoveCountersPromptMessage`; the web client offers a button for each kind on each permanent
and takes one of a permanent's counters on a click on it, naming the kind in its subtitle when every pool is of one. Dawnhand Dissident's casts pay it; Tayam, Luminous Enigma's ability is
the same cost on an activated ability, which `activate` pays too, though no card in content has it there yet.

"Remove up to N counters from target creature" as an effect resolves (CR 608.2d, 122.1: Heartless Act, Hex Parasite, Price of
Betrayal's permanents) is `Game::remove_counters_up_to(player, source, object, n)` (`counters::remove_up_to`): the same
question with `up_to`, its pools every kind of counter on the one object, answered with none to N of them in all, no more of a
kind than there are (`validate`); they come off through `counters::remove`, and the verb says how many did ("for each counter
removed this way"). Nothing is asked of an object with no counters or one that has changed zones. The prompt carries `UpTo`, and
the web client captions it "remove up to 3 counters", its button removing whatever is chosen, none included. A player's counters
(Price of Betrayal's "or opponent") have no removal path yet.

A permanent's static ability that lets a player cast cards in exile (CR 601.3, 604.1) is `CardDef::exile_casts`, an `ExileCast`:
whether a card may be cast by it now (asked of the permanent, its controller "you", with the card as the face that would be
cast, so "creature spells" refuses a creature card's instant Adventure; a condition on the game state, Null Summoner's threshold,
is asked there too, since a static ability is never locked in, CR 611.3a), an additional cost owed on each cast by it (CR 118.8,
601.2f), and whether mana of any type can be spent on that spell (`any_type`, CR 609.4b, read with the permission as the cast
begins). It is a permission, not a way of paying: `castable` treats the card as permitted, so it is cast for its mana cost or any
alternative cost it has (Solitude's evoke), at the speed its type gives (a flash creature at instant speed, the rulings), and the
additional cost joins `extra` in `cast::cast`, read from the permission the action names as the cast begins (`CastBy`), so the
permanent need not stay while the spell is paid for (Dawnhand Dissident's ruling). A permanent that has lost its abilities gives
none, and "cards exiled with this" are those an ability of its own text linked (`Query::exiled_with`, CR 607.2a), so a
flickered one finds none (CR 400.7). A card that a play permission of its own lets be cast, or a card on an Adventure, is cast by that instead; two
such permissions on one card are not offered as a choice, since no card in content can have both. The host shows the
permission's text on the card while it would allow the cast (`exile_cast_texts`). Rona, Disciple of Gix and Kheru Mind-Eater
print the same kind of ability with no additional cost.

### What a cost chose, for the effect to read

An activated ability's cost may choose permanents - tap, sacrifice or return them (CR 601.2h by way of 602.2b), crew's and
saddle's creatures too - and its effect may name what it chose: "Put a number of charge counters on this permanent equal to
the tapped creature's power" (station, CR 702.184a), "deals damage equal to the tapped creature's power" (Unerring Sling),
"where X is the power of the creature tapped this way" (Keldon Battlewagon, Impelled Giant). `activate::activate` keeps them
on the stack item, in `GameState::members` through `StackItem::members` (the span a "one or more" trigger keeps its batch in,
which an activated ability had no use for), as they are chosen, so a copy of the ability has them too (CR 707.10); the effect
reads them with `Query::cost_objects(item)`, an object id each, whose characteristics `chars` gives as they are now or, once
the object has left, as it last existed (CR 608.2h). Nothing is pushed for an ability whose cost chose nothing, so the
benchmark is unchanged. A spell's additional cost is still read from the history (Kazuul's Fury, Broadside Bombardiers'
boast ability): the cast path does not keep its chosen permanents yet.

### Crewing and saddling as though power were greater

Crew and saddle (CR 702.122a, 702.171a) are parts of a cost (`PayRule`) in `mechanics::tap_for_power`, with teamwork, each with
its total power as the number and the keyword with which a creature tapped for it counts as though its power were 2 greater:
`Keyword::CrewsAsThoughPowerTwoGreater` for crew (`mechanics::crew`), `SaddlesAsThoughPowerTwoGreater` for saddle
(`mechanics::saddle`), none for teamwork. "This creature saddles Mounts and crews Vehicles as though its power were 2
greater" is both keywords (`tokens::PILOT_SADDLES_AND_CREWS`); a printed one is a JSON `keywords` entry, a granted one a
layer-6 grant. Every printed amount is 2. The power counted is the creature's plus 2, a negative power too, and the
prompt's powers are signed: a creature whose power is still negative takes from the total (CR 107.1b: "If a calculation
or comparison needs to use a negative value, it does so"), so the validation sums them as they are and the cost is
payable while the creatures with positive power are enough.

A creature tapped to pay a spell's teamwork cost (CR 702.194a) becomes tapped to pay it: the part reports
`Event::TappedForTeamwork { creature, spell }` for each, right after its `Tapped`, so "whenever [this] becomes tapped to pay a
teamwork cost" (Agent Maria Hill) triggers once the cast is complete. A creature tapped for mana or convoke is none, and a crew or
saddle cost is no teamwork cost.

### What the board was as a spell was cast

"If you controlled a Faerie as you cast this spell" (Faerie Fencing) asks the board as the spell became cast (CR 601.2i), once
its costs are paid: a Faerie sacrificed to a mana ability while paying does not count, and one lost or gained afterwards
changes nothing (the rulings). A card says what it asks with `CardDef::cast_fact` (`CastFact`, a function of the game asked
of the spell and its caster), which `cast::cast` asks just before it records the spell's `Event::Cast`, and the answer is
kept in that record, `history::Cast::fact`: the past is asked of the history, so nothing is added to the stack item. The
effect reads it with `History::fact_as_cast(spell)`. A copy of the spell was not cast (CR 707.10), so it has no `Cast` and
its fact is 0, which is the rulings' "the copy wasn't cast, so whether you controlled a Dragon won't matter". Nor has it
what its object carries of a cast: `ops::copy_spell` gives it no `cast_from` (Sevinne's Reclamation's copy was not cast from a
graveyard and does not copy itself; `statics::spell_you_cast` is `cast_from` alone, so a cast copy of a card, a prepare
spell's, is a spell you cast), no `untimely_by_own_flash` and no granted way's `gains`. What was chosen and paid as the original
was cast it does copy: X, kicks, other additional costs, gift and the alternative cost (`cast_way`, the item's `way`: a copy
of a sneak-cast spell had its sneak cost paid). The `Cast`
record grew from 12 to 16 bytes and the `Event` stayed 20; a card with no fact costs one `Option` test per cast. Steer
Clear ("if you controlled a Mount"), Flame Discharge ("a modified creature"), Lethal Exploit ("for each modified creature you
controlled") and Lifestream's Blessing ("the greatest power among creatures you controlled") print the same thing; a
number goes in the fact as it is. The modes a modal spell or ability may choose by the board as it is cast or put on the stack (Flame of Anor,
Captain James T. Kirk) are `ModalDef::up_to_if`, asked as the modes are announced (CR 601.2b, 700.2a-b), which is earlier. Not built: the Dragon cycle's
"if you revealed a Dragon card or controlled a Dragon", whose reveal is an optional additional cost a copy does copy
(Draconic Roar, Silumgar's Scorn; none in content). The benchmark measured 6.55, 7.01, 6.75 us against 6.60, 6.68, 7.00 us
before, alternating the two builds (2026-10-16).

### Copies of abilities

`Game::copy_ability(Target::Ability(serial), copier, new_targets)` (`ops::copy_ability`) puts another instance of an activated
or triggered ability onto the stack (CR 707.10): the original's item with the copier as its controller and a new serial, so
the same source (the Lithoform Engine ruling), targets, modes, X, subject and the objects its costs were paid with, and new
targets chosen as for a spell (`retarget`, CR 707.10c). It was not activated: no `AbilityActivated`, so a Locus of
Enlightenment does not copy its own copy. "Whenever you activate an ability ... copy it" names the ability by
`triggers::activated_ability_on_stack`, the topmost activated item of that source and ability as the activation is
emitted (triggers are collected then, CR 603.2), carried as the trigger's subject. An activated ability's item joins
`left_stack` as it leaves the stack (`GameState::left_ability`), so one countered before the trigger resolves is still
copied as it last was (the Rings of Brighthearth ruling); a triggered ability is copied only by what targets it. Rings of
Brighthearth, Kurkesh, Illusionist's and Battlemage's Bracers and Locus copy activations; Lithoform Engine, Strionic
Resonator and Return the Favor target. An item that finishes resolving now leaves the stack by its serial (CR 608.2n),
not its old position, since its effect may have taken an item under it (Ertai Resurrected countering an ability).

"You may activate each of those abilities only once each turn" (Locus, Mairsil, the Pretender) is
`CardDef::granted_once_each_turn`: the card says how many of its permanent's instances of an ability its static gave with
the limit, and `activate::granted_limit_reached` counts the selected instance's activations by the object this turn in
the history (CR 602.5b-c). An unlimited instance of the same ability keeps its independent budget.

A static ability that lets a class of abilities be activated more times than its keyword's limit is an
`ActivationAllowance` (`CardDef::activation_allowances`): the class (`LimitedAbilities`: power-up's "only once", boast's
"only once each turn", told by `ActivatedDef::power_up` and `ActivatedDef::boast`), how many times
(`ActivationTimes::Additional`, summed: Wonder Man; `RatherThanOnce`, the most any says: Birgi) and the card's own
`applies` for the object whose ability it is ("permanents you control", "creatures you control ... during each of your
turns"). `limit_reached` asks `static_rules::activations_allowed` only of an ability of such a class that its object has
already activated in the limit's span, and holds it to the same count of that object's activations of that instance
(CR 602.5b-c), whoever controlled it.

Activation identity is separate from the grouping of linked abilities. `AbilityAcquisition` records the actual grant
entry, physical donor and equal occurrence within that grant; it is captured before costs on `StackItem::instance`
and `Event::AbilityActivated::instance`. The acquisition also names the `granter`, the object whose text gave the ability
(`ObjectId::NONE` for the object's own text), so an ability that refers to its source as "the Equipment that gave it"
reads `StackItem::instance.granter`, which is the object's id as it was when the ability went on the stack: a granter
that has since left the zone it was in is a new object (CR 400.7) and the instruction does nothing to it
(Trusty Boomerang). Availability conditions and mana callbacks receive the same exact definition
and acquisition through `Asker::instance`. Removing another donor may pack the displayed slots, but does not transfer
its activation count. A fresh grant or copy has a fresh acquisition; changing control does not. A self-granted ability
printed in the object's own text still shares its existing CR607 linked group while retaining its own activation
identity. `statics::grant_activated_abilities_from` retains donor incarnations, and the shared history question
`this_ability_activations_this_turn` supplies Vampire Bats and Farrelite Priest's independent counts. Native `.once()`
and `.once_each_turn()` restrictions use the same event identity; the existing activation-turn marker is a cheap guard.
A copied static ability's grant is named by its copy effect (`GEntry::giver`), for links and limits alike; a
separately granted layer6 static that survives the copy retains its existing acquisition. Neither changes the order in
which continuous effects apply (`Giver::timestamp`).

These are internal authority fields, not new player choices or wire/model observations. Characteristics retain a
parallel physical-donor array while layers run. The composed engine's layout guards, rather than an isolated-feature
measurement, define the memory constraint. Captured metadata follows ordinary journalled stack/history writes,
fork/undo/redo, and stack copies; it adds no mutable activation-count cache. Loop positions canonicalize donor IDs and
acquisition timestamps rather than treating ever-increasing IDs as new positions.

An object holds up to `MAX_ABILITIES` (32) abilities, printed and granted (`Chars::abilities`, `LastKnown::abilities`), and
`Obj::activated_mask` is as wide: Locus has every activated ability of the cards used to craft it (CR 702.167c), nine or
more from five ordinary artifacts, which the old eight dropped without a word. The ability copying, the activation limit
and the wider list measured, base (`cf999fa8`) then this branch, three back-to-back pairs on a loaded machine (other agents
building): 25.38 / 16.20, 9.83 / 10.98, 12.79 / 12.22 us per decision - no difference past the noise (2026-10-17).

### Station

Station (CR 702.184a) is `cantrip_mechanics::station::ability(text)`: "tap another untapped creature you control" as a cost
(`Cost::tap_untapped`, not the {T} symbol, so a summoning-sick creature pays it and the station permanent needs no untapping),
sorcery speed, and an effect putting charge counters equal to the tapped creature's power (`cost_objects`), none for a power
of 0 or less. A static ability may make it use the creature's toughness instead (CR 702.184c): `CardDef::stations_by_toughness`,
asked through `Game::stations_using_toughness` (`static_rules::stations_by_toughness`) as the ability resolves, of the
tapped creature as it last existed if it has left (Tapestry Warden). A station symbol (CR 722.2) is the card's own static ability gated on its charge counters,
`station::charged::<N>` as the static's `affects`: "{N+}[abilities]" grants the abilities, which the card lists in its
`delayed` list (`station::has::<INDEX>`, layer 6), and a "[P/T]" box also makes it a creature in layer 4
(`station::is_a_creature`) with that base power and toughness in layer 7b (`station::base_pt::<P, T>`). A station card prints
no power or toughness in its content file (CR 722.2c). Counters from anywhere count and counters removed take the abilities
away (Vampire Hexmage), and a copy has the striations with its own counters (Phyrexian Metamorph). Adagia, Windswept Bastion;
Uthros, Titanic Godcore; Evendo, Waking Haven; Wurmwall Sweeper. The web client greys a striation whose number the
permanent's charge counters have not reached (`CardReading.StationUnreached`); the ability it gives is listed with its
abilities once it has it. "Except it's legendary" (CR 707.9b) is `Copiable::legendary`. An exception that names a card type
with no "in addition to its other types" ("a legendary Human Mercenary Villain creature", CR 707.9b, 205.1a) is
`Copiable::typed(types, subtypes)`: those are its card types and subtypes instead of the copied card's (supertypes kept, an
instant or sorcery keeping that type; Taskmaster, Mercenary Mimic). One that names a creature type alone ("a 4/4 black
Zombie") is `Copiable::creature_typed(subtypes)`: those replace its creature types, and its card types and other subtypes stay
(The Scarab God, through `copy::copy_except_its_a`). Either way a Changeling it copies is left behind (CR 707.9d), and an
exception added after it adds to it. Ardyn, the Usurper ("a 5/5 black Demon") uses `typed` for its own ruling's sake.
A subtype an exception names that corresponds to no card type the copy has is not gained and no part of its copiable values
(CR 205.3d, 707.9b): `copiable_subtypes` leaves it out, and `Query::copiable_values` drops it as the values are taken for a
next copy (`settled_subtypes`), so no card type a later exception adds brings it back (Applied Geometry on a Glasspool Mimic that
copied a Vehicle). It is done there and not in the builders, as only there is one exception known to be whole: `with_subtype`
before `with_type` is one exception's wording. Each face of a double-faced object is judged by itself (CR 707.8a); a subtype one
face alone gained is kept for that face (`Copiable::one_face_subtypes`, an interned set).

Which face of a double-faced object is up is no copiable value: it is `Obj::transformed`, on the stack as on the battlefield
(CR 712.6b-e), so a spell cast as its back face has it set (`ops::put_as_face`) and enters as it is (CR 712.10). `Obj::copy` on a
double-faced object is then always a copy effect over it, but for a double-faced token's or copy's own exceptions, which are
marked (`Obj::own_faces`); any other set of characteristics a card is cast as (an Adventure, a half, a prototype) is in `Obj::copy`
still, but for what bestow makes of it (below). A copy effect is over both faces (CR 707.8a), and the values taken of such an object say so
(`Copiable::over_both_faces`, set by `Query::copiable_values` alone): the card they name can't, as a Delver of Secrets that
Mirrorweave made a copy of another is a copy of its own front face. `ops::token_faces` makes the token from them, and the copy of
a double-faced spell too (CR 707.10g), whose token is double-faced with the face up that the spell had.

What bestow makes of an object is no copiable value either: effects on it make it an Aura enchantment with "enchant creature"
until it ceases to be bestowed (CR 702.103b). It is `Obj::bestowed`, set as the spell is cast (`ops::put_as_face`), handed on to
the permanent, the copy of the spell (CR 702.103c) and that copy's token, and cleared when its target is illegal (CR 702.103e),
as it becomes unattached (`ops::unattach`, the state-based action; CR 702.103f) and as it phases in unattached (CR 702.103g).
The effects are the layers' (`GKind::Bestow`): in layer 4 they set its card types and subtypes (CR 613.1d, 205.1a), in layer 6 they
add its enchant ability (CR 613.1f), at the object's timestamp, as bestow is a static ability of it (CR 702.103a, 613.7a): what it
gets as the permanent enters and each time the Aura becomes attached (CR 613.7d-e). So a Mycosynth Lattice that enters later makes it
an artifact and an earlier one doesn't, "each other non-Aura enchantment" (Opalescence) depends on them and waits (CR 613.8a), and a
later "loses all abilities" takes "enchant creature". The definition such an object has (`CardTable::current`) is its card's, or the
one it copied; the Aura face (`CardDef::bestow`) is what the spell is cast as, with its costs and its target (`CardTable::cast_as`),
and where the effects read what they give. A bestowed permanent that becomes a copy of something is that, still an Aura enchantment
with "enchant creature", and all of it once unattached; a copy of a bestowed permanent or of its spell onto a permanent is the creature.

Three kinds of values in `Obj::copy` are still no copy effect's, and no reader can take them for one's:
- A double-faced token's or copy's own exceptions (CR 707.8a, 707.10g) are marked as such, and every reader that has to tell asks
  `Obj::own_faces`.
- Face-down values are there only from the moment a card is turned face down (CR 708.3, 708.4) until it arrives, where
  `ops::turned_face_down` reads them; on the battlefield and the stack they are `Marks::face_down_as`. Nothing asks for the
  copiable values of a card in between.
- The face a spell was cast as is there only while it is a spell, and no effect makes a spell a copy of something. Its values are the
  spell's copiable values too (a prototyped spell's by CR 719.2a, whose permanent keeps them), but for a Room's door: a Room spell's
  are both halves' (CR 709.5b), which `Query::copiable_values` gives (The Myriad Pools makes a permanent a copy of the whole Room).

### Effects that end when a card is cast from exile

"Until this card is cast from exile" (CR 611.2a, 400.7) is `Duration::UntilCastFromExile(card)`, the object in exile.
`cast::cast` drops those effects as that object becomes cast (CR 601.2i), after its costs are paid, so a mana ability
the effect grants may pay for the cast (Emrakul, the Exigent Doom's ruling). The card leaving exile any other way is a
new object that is never cast as this one, and the effect lasts as long as its affected object.

### Effects that last while a counter is on the object

"For as long as it has a [kind] counter on it" (CR 611.2b) is `Duration::WhileHasCounter(kind)`. `add_effect` refuses to
start one on an object with no counter of that kind (a replacement kept it off), and the effect ends the moment the last
one comes off - `ops::end_counter_durations`, called wherever counters are removed (`counters::remove`,
a cost that removes counters, a stun counter replacing an untap, damage to a planeswalker), with the state-based check as
the backstop - and is deleted, so a counter put on again later does not bring it back. Its source leaving changes nothing.
A control effect that ends this way gives the permanent back (CR 613.1b). Eluge, the Shoreless Sea; Aquitect's Will,
Xolatoyac, the Smiling Flood and Quicksilver Fountain print the same words. The paths no printed card can show (a counter
put back without a new effect; an effect begun without a counter) are `crates/cantrip-script/tests/counter_duration.rs`.

### Permissions to play under a condition

A standing permission to play a card (`PlayPermission`, CR 601.3, 305.1) may hold only while a condition does
(`PlayGrant::when`, CR 611.2), worked out each time the permission is asked (`permissions::permissions_for`), so it is
offered, or not, as the game is then: `PlayCondition::AttackedWithThisTurn(subtype)` ("during any turn you attacked with
a Rogue", Robber of the Rich) asks this turn's history; `PlayCondition::ControlsSubtype(subtype)` ("you may play them if
you control a Wizard", Gandalf, Goblins' Bane's Flameshape; Possibility Technician's Kavu) asks whether the holder controls
a permanent with that subtype now, its characteristics through the layers (a changeling counts). Losing the last one stops
the permission until another arrives; a spell already cast stays cast. The card in exile keeps the permission all along -
only a zone change ends it (CR 400.7). The host says the condition beside the permission ("Playable while it stays here,
if you control a Wizard").

### Permissions to play the cards exiled with an object

"Until end of turn, you may play [a card | cards] exiled with [this]" (Raphael, Most Attitude; Lobelia, Defender of Bag
End; Kayla's Music Box; Urianger Augurelt) is a `PlayPermission` whose subject is a set, not a card:
`Playable::ExiledWith { by: Linked, one }`, given by `Game::allow_play_exiled_with`. A single-card permission
(`Playable::Card`, `allow_play`) is for the object the card is when it is given; this one names the ability it is linked
to (CR 607.2a) and covers whatever card in exile is linked to it when asked (`GameState::permission_covers`): it changes no
object, so it is a rule of the game that reaches the cards the linked ability exiles after it began (CR 611.2c), and it
is a resolved effect, so it lasts its `Expiry` whatever becomes of the object (CR 611.2a) - a permanent that leaves and
returns is a new object whose cards it never covers (CR 400.7). `one` is "a card": the first card played or cast by it
uses it up (`permissions::use_up_permission`, before the card moves); two triggers' permissions are two cards. It is offered
as any permission is (`permissions_for`, `land_plays`), with every timing rule and land play the card's type needs.

An emblem whose text names the object that made it ("you may play cards exiled with Tibalt, Cosmic Impostor") keeps that
ability on the emblem (`Kept::Maker`, in the emblem's `Choices`, so it is journaled, hashed and canonicalized for the loop
watch as a chosen object is): the object as it was then, its text and how it acquired it, a whole `Linked`, read by any
ability of the emblem with `Query::made_by` and handed to `exiled_with`. An exile link stays on the card when the
exiling object leaves (only `return_exiled`'s "until" path acts on that, CR 610.3), so the emblem reads the cards after the
maker has gone, and a maker that comes back is a new object (CR 400.7) with its own emblem and its own cards. A resolving
ability passes its own link (`Game::create_emblem_made_by`). "As this enters, you get an emblem" (CR 614.12) can't: the
permanent is not yet the object it will be, so its `CardDef::enters` only says which emblem (`Entering::emblem`), and the
engine makes it as the permanent arrives (`ops::emblem_as_it_arrives`, in `move_together` and for a token), naming the
new object, under the player it entered under, with the text it entered with acquired as its own. An entry that a
replacement sends elsewhere arrives nowhere and makes none, and one judged again before it arrives (`as_it_would_exist`)
makes none either.

### Restricted mana

An ability's explicit "Activate only as an instant" is `ActivatedDef::priority_only`, written with
`.only_as_an_instant()` (CR 304.5, 602.5e). It does not change mana-ability classification (CR 605.1a): the ability
still resolves immediately at priority. `pay::window::ManaWindow` separates priority inventory from every payment
inventory, including nested mana-ability costs, casting during resolution, attack taxes, special actions and unless/ward
payments. Cost estimates count only sources available during payment, so a priority-only source must be activated
before announcing the cost; mana already in the pool still pays normally. Restrictions are read from actual current abilities, so copied and granted abilities
keep their restriction, while an ordinary ability of the same permanent is unaffected. Lion's Eye Diamond prints this
restriction on a mana ability. The 128-game benchmark measured 13.80 us per decision before and 13.74 after in
back-to-back runs of the two builds (2026-10-24; shared-machine load, no speed claim).

Mana a restriction limits (CR 106.6) is kept in the pool apart from ordinary mana, one `ManaPool` per restriction present
(`GameState::restricted_mana`, a list of player, restriction and pool beside the players, so that a player stays plain
`Copy` data; written through its own undo entry, only when it changes, and empty in nearly every position). A
restriction is a limit on what may be cast or activated, and an effect the mana has on what it pays for
(`ManaRestriction::effects`: haste, can't be countered): `Spells(types)` pays only for casting a spell with one of the
card types (Mishra's Workshop, Great Hall of the Biblioplex, Gideon's Memorial), or with none named any spell
(`ManaRestriction::SPELLS`: Klauth, Unrivaled Ancient, Leyline Immersion and Piracy's "only to cast spells" - the total
cost of casting it, never an ability, a special action or a cost paid as something resolves), `Abilities(types)` only for activating
an ability whose source has one of them, or any source (Sunken Citadel, Steelswarm Operator, Omen Hawker),
`SpellsFrom(zone)` only for casting a spell cast from that kind of zone and `NotSpellsFrom(zone)` for anything but that
(CR 601.2a: `ManaPayment::Spell::from` is the zone the card was in, `Obj::cast_from` once on the stack; Interdimensional Web
Watch's "spells from exile", Heartwood Crafter's "can't be spent to cast spells from your hand"),
`Subtypes(SubtypeSpells)` only for casting a spell with one of up to two subtypes, a creature spell where it says so,
uncounterable where it says so, and where it says so also for activating an ability of a source with one of them
(`SubtypeSpells::abilities`: Flamebraider's Elementals, Eclipsed Realms' chosen type; `ManaPayment::Ability` carries the
source's subtypes), and where it says so only a colorless spell and an ability of a colorless source (`SubtypeSpells::colorless`,
CR 105.2c: Eldrazi Temple's "colorless Eldrazi"; `ManaPayment::Spell` and `ManaPayment::Ability` carry the layers' colors,
the spell's on the stack - a devoid card's none, an effect's color counted - and the source's as the ability is activated)
(Desolation of Smaug and Sarkhan, Fireblood's Dragon spells, Maelstrom of the Spirit
Dragon's Dragon or Omen spells, Unclaimed Territory, Pillar of Origins and Cavern of Souls' creature spell of the chosen
type), `NonSpells(types)` only for casting a spell with none of the card types (Chandra, Chill of Compliance and Narset
of the Ancient Way's "a noncreature spell": an artifact creature spell is a creature spell), `ColorlessSpells` only for
casting a spell colorless as it is on the stack (CR 105.2c: Shrine of the Forsaken Gods; the advice works the card's colors
out whenever such mana is at hand, `ManaRestriction::reads_subtypes_or_colors`), `ManaValue(ManaValueSpells)`
only for casting a spell whose mana value on the stack is N or greater, X counted as announced and a split card's cast
half alone, or, where it says so, whose mana cost has {X} (Ashling, Rimebound's 4; Troyan, Gutsy Explorer's 5 or {X}),
`LegendarySpells` only for casting a legendary spell (Plaza of Heroes), `CumulativeUpkeep` only for the keyword cost (Adarkar Unicorn and Snowfall; CR 702.24a), `XCosts` only on a cost that
contains {X} (Rosheen Meanderer; CR 107.3), and `NotNonartifactSpells`, `GainsHaste` and `LegendaryUncounterable` are the three single cards' own.
`SubtypeGainsHaste(subtypes)` limits nothing and gives haste only to a creature spell with one of the subtypes (Carnelian
Orb of Dragonkind's "a Dragon creature spell", CR 106.6): an effect of the mana, no trigger, so what it does is judged
per mana as it is spent (`ManaRestriction::effects_on`, the spell's subtypes worked out for it). A subtype
is any of hundreds, so the pool's list holds whatever restrictions the game made; those with no subtype or number are a named list
(`ManaRestriction::NAMED`, which the build checks a card's `.only_for` against). A mana ability's restriction is made
concrete as it is activated (`pay::mana::restriction_from`): its subtype words read through its source's words (CR 612),
"the chosen type" the source's `chosen_subtype` (CR 607.2a), or none - no spell - for a source that never entered. A spell
is judged by its characteristics on the stack (`cx.chars`: changeling, text and type changes count); the advice whether
a card in hand is castable (`spell_kind`) takes the face's subtypes, its changeling and the whole card's own as it is in
the hand. A spell's subtypes are only worked out where some mana at hand is restricted by subtype. `ManaPayment::Spell`
carries the spell's mana value (`Query::mana_value` on the stack; for the advice, the face's with X at 0, a nonmodal back
face's its front face's, CR 712.6b) and whether its mana cost has {X}: a card with {X} still to announce is offered when
some X would bring it to a mana value the restricted mana pays for (`Available::covers_for`). A copy of a spell had
no mana spent on it, so it gets nothing the mana did to the original (CR 707.10). What a payment is for
is `ManaPayment`, judged as the cost is paid (`pay::mana::payment_for`): casting a spell on the stack (CR 601.2g), activating
an ability of a source in any zone - a mana ability's own mana cost too (CR 605.3a) - the cumulative upkeep keyword cost, or anything else, which no
"abilities" mana pays: a special action (CR 116.2, turning a face-down permanent up, unlocking a door), "unless ... pays"
(CR 118.12). Each says too whether the cost it pays contains {X} (`ManaPayment::contains_x`, CR 107.3), which
`XCosts` (Rosheen Meanderer's "only on costs that contain {X}") reads: the payment that determines the cost says so in its
`Paying` - a cast for its total cost (CR 601.2f: the mana cost or the alternative cost it is cast for, and the additional
costs paid, a kicker {X} only kicked, an {X} a permission defines as the mana value of the face cast, `PlayGrant::x_is_mana_value`), an activation for its cost, a
special action for its cost or the mana cost it pays (X 0 there and still an {X}), a resolving payment for the cost it was
given (`PayX`, `ManaCost::defined_x`), a cost to attack or block for its total (`ManaCost::defined_x`) - at any X, 0 included, a reduction taking
no symbol off. `ManaRestriction::may_pay` is the one rule, read by the payment (`restricted_for`), by the advice whether a
cost can be paid (`Available::covers_for`), and by the options offered while paying: a mana ability whose mana could pay
nothing of this cost is still offered (CR 601.2g) and is marked `pays_nothing`, which the bots read. The restriction's
mana goes where the player sends it: two mana of one restriction may pay one ability or two. The pool empties at the end
of each step and phase as any mana does (CR 106.4).

A static ability may say a player doesn't lose some unspent mana as steps and phases end (CR 500.5). Examples are "red
mana" (Electro, Assaulting Battery), "green mana" (Omnath, Locus of Mana) and all of it (Upwelling). Such an ability is a
`CardDef::mana_kept` rule, a `ManaKeptRule` asked of a player and a type of mana. As each step or phase ends, `turn::next_step`
asks `static_rules::mana_kept` once over the battlefield, which leaves out permanents that have lost their abilities
(CR 613.1f). It passes each player's kept types to `GameState::empty_mana_keeping`. Mana of those types stays, restricted
mana with its rider too (Electro's rulings). Kept mana whose own duration has run out stays on as ordinary mana. Once the
ability is gone, the mana is lost at the next ending, as any mana is.

A static ability may instead say that unspent mana a player would lose becomes mana of one type (CR 614.1a: Ozai, the Phoenix
King's red, Horizon Stone's colorless). It is a `CardDef::mana_lost_becomes` rule; `static_rules::mana_lost_becomes` lists each
player's types, one entry for each type with its first source. It applies as steps and phases end, and to an effect that makes
a player lose their unspent mana (`Game::empty_mana_pool`). Kept mana is not lost, so it is never turned. With more than one
type for a player who would lose some mana (`GameState::would_lose_mana`), the player chooses which applies (CR 616.1) with a
`RequestKind::ChooseReplacement` whose `mana` is set. Once one applies the mana is no longer lost, so the others do nothing
(CR 616.1f). Between steps there is no frame to ask in, so `turn::next_step` pushes `FrameKind::EmptyMana` only when such a
choice exists. That frame asks each such player in APNAP order before any pool empties, empties the pools, and moves the game
on to the next step. Without a choice the pools empty with no frame, as before. An explicit loss asks from the frame resolving
it, and is replayed with the answer (`Cx::ask_core`).

A mana ability without {T} may be activated again for as long as its cost can be paid (CR 602.2, 605): where that cost is
one permanent sacrificed (`mana::available::Repeat`), the advice counts it once for each permanent it could sacrifice. One that
leaves its source and every other permanent as they are - it costs mana, life, counters from its source (Cryptic Trilobite)
or nothing - is a source of its own (`mana::available::Repeated`), counted as often as its own limit, the life there could be by
then and its counters allow (`activations_paid`), and without end where its cost, as changed, is nothing; two of one
permanent (Necrotic Ooze's) each count for themselves. An ability that taps an untapped permanent instead (Urza, Lord High Artificer's "Tap an untapped artifact you control: Add {U}") is
activated once for each permanent it could tap.

Each permanent is then one source for `Available` whose alternatives are its uses (`mana::available::source_units`), so it is
tapped once and sacrificed once. Its tap: its own {T} mana abilities, the abilities that could tap it (Urza's, a gang's
below), its tap for the cost judged (convoke, improvise, waterbend), one of them. Its sacrifice: its own ability that
sacrifices it (an Eldrazi Spawn's "Sacrifice this token: Add {C}") or one that could sacrifice it (Ashnod's Altar, Phyrexian
Altar, Krark-Clan Ironworks), one of them. A sacrifice may also follow any tap but convoke's: the uses chosen are a set,
payable if some order pays them - tapped first (for its own {T} mana, a Drum, Parents or Urza), then sacrificed, all in
CR 601.2g - while convoke's tap is paid with the cost, after the mana abilities (CR 601.2h), when a sacrificed permanent is
gone, and an ability that taps and sacrifices it together needs it untapped. So each such tap is an alternative alone and
with each sacrifice after it (`Alternative::then`), the two manas each as its own ability makes it - its restriction, snow
and triggered mana (Mana Flare's on a Swamp Rain of Filth lets be sacrificed) - every such pair one alternative. Its mana
abilities that neither tap nor sacrifice it (Foraging Wickermaw's "{1}: Add one mana of any color" beside Cryptolith Rite's
{T}) are a source apart: they may be activated whatever it was spent for. Only a permanent whose uses need it is built so:
another's ability could tap or sacrifice it, or one of its own only sacrifices it; an ordinary board's are counted as they were. What the pair dominates is left out: a tap alone where a
sacrifice that costs nothing may follow it, a sacrifice alone where a tap that costs nothing may come before it, and a
sacrifice another makes at least as much as, unrestricted and for nothing (Ashnod's {C}{C} over a Spawn's own {C}) - each
spends no more and makes no less, every other use of the permanent is an alternative of the same choice, and more mana never
makes a cost harder to pay. So a board of altars and Parents with a score of creatures is judged within the search's budget.
What only such boards have (`mana::available::More`: the gangs, the sacrifices after a tap, what a choice spent for each gang) sits
behind one pointer, and an alternative's gang and sacrifice are two-byte indices (`Joined`, `Then`), so the structures
every judgment copies are the size they were before (pinned by a test).

A permanent a mana ability takes off the battlefield can let more mana be made by leaving (CR 601.2g-h): a ban, a tax or a type
change it imposed ends (Collector Ouphe, Magus of the Moon, Damping Sphere), what it had exiled or phased out until it leaves is
back (Pinnacle Starcage, CR 610.3), an effect that lasts for it ends (CR 611.2b), or its card in the graveyard meets a condition
or lends an ability (Lys Alana Dignitary, Necrotic Ooze, Anger). No board after a mana ability is made to see what (the owner's
decision of 2026-12-14, "Payments as parts" above): `mana::unsure` asks only whether it may happen, of the board as it stands.
Where a mana ability that can be activated takes a permanent that may hold mana back - by what something lasts for
(`lasted_for`), by what kind of static ability it has (`CardTable::holds_mana_back`, `changes_moves`, or what it changes of the
mana abilities' costs), by its card where a graveyard is read (`may_lend`) - or does something besides adding mana that others
read (`Could`: a color, counters, life, cards moved; `CardTable::statics_read`, `mana_changes`), what is counted of the board is
not all there could be (`Available::unknown`), which the X a required cast is asked for reads (`x_bound`, CR 608.2g); the
payment shows what there is. A mana ability whose own effect takes its source (Gemstone Mine's "If there are no mining counters on this land,
sacrifice it") is one that takes, where it would now; and what the payment puts into a graveyard (`mana_feed`) is opaque where a
permanent's leaving may give more. What pays a cost besides the mana itself - spending mana as though it were other mana (Agatha's
Soul Cauldron, CR 609.4b), life for a symbol (K'rrik), convoke a permanent gives - is asked of the board as it stands, as is mana
limited to some spells (CR 106.6).

With assist (CR 702.132a) the chosen player activates mana abilities first and the caster after, so what the one takes may free
the other's mana: where the helper's could take a permanent, the caster's cost is not guessed unpayable. What another player could
pay is judged as the caster may be told it (CR 400.2): a face-down permanent of theirs that a mana ability could take leaves it
unknown, whatever its card is.

The mana abilities of the cards in a player's hand (Elvish Spirit Guide) are sources as permanents are (`hand_sources`), each
used once, and not for that card itself being cast, which has left the hand (CR 601.2a). Another player's are told to nobody
(CR 400.2): where one could pay with assist, each card of their hand counts as a mana, whatever it is (`assist_could_pay`).

A mana ability whose whole cost is one permanent taken (`Repeat::Take`: sacrificed to Ashnod's Altar, exiled for Food Chain) is
activated once for each there is. Each permanent is one source with its own uses and those of the abilities that could take it, each
with how (`unsure::Uses::takes`); what it makes is listed, or follows the permanent taken
(`ByTaken`: a type Squandered Resources' land could produce, Food Chain's 1 plus the mana value, `ManaCapability::TakenManaValue`).

A mana ability that takes one card and nothing else - Skirge Familiar's "Discard a card", Cadaverous Bloom's "Exile a card from your
hand", Titans' Nest's "Exile a card from your graveyard" - is activated once for each such card (`Repeat::Card`), as Ashnod's Altar is
for each creature: each card it could take is a source, whose one use is one of the abilities that could take it or its own. What an
ability discards, for that cost alone or with more (Bog Witch, Overeager Apprentice), is in the graveyard for the next one (CR 601.2g),
and where the graveyard is read (Molt Tender exiles the card, Necrotic Ooze has its abilities) a discard for mana leaves what is
counted unsure (`unsure::Taken::Discarded`). The hand is left without the card being cast (CR 601.2a, `apart_from`). Where
an ability takes cards and another mills or draws one, which card that will be nobody knows, and what can be paid is unknown
(`ManaChanges::unseen`).

A cost that taps more than one untapped permanent (Supportive Parents' "Tap two untapped creatures you control", Baylen's two
tokens), or one besides the source's own {T} (Springleaf Drum's "{T}, Tap an untapped creature you control"), is an
`mana::available::Gang`: no permanent's alternative alone pays for an activation, so each permanent it could tap has one alternative
more, being tapped for it (`Join::Tapped`), and a Drum's own {T} is its alternative for it (`Join::Source`). How many
activations there are is decided in the affordability search once those choices are made: each gang is a group after the
sources' (`Search::group`), of as many activations as the permanents chosen for it allow - every `taps` of them one, and
with {T} no more than the sources chosen. So a creature is tapped for Parents, for its own mana, to convoke or by Urza,
once. A gang whose permanents have no other use is counted outright, as any source is (`Gang::activations`).

The cost being judged may tap permanents itself: Sephara's alternative cost taps four fliers, Fear of Exposure's additional
cost two creatures or lands, an ability's "Tap another untapped creature you control". Those are tapped as the cost is paid,
after the mana abilities (CR 601.2g-h), so each is a `Claim`: a gang that makes nothing and needs that many of its permanents
(`Gang::need`), a choice of the search passing only where they are kept for it. A permanent it could tap has being tapped
for it as one more alternative, beside its own mana, the gangs', convoke's - one use - and never followed by a sacrifice for
mana, which comes first. Worked out only where one of those permanents could be spent otherwise (`Available::claiming`);
elsewhere the permanents are judged apart, as they were.

### Mana spent on X

"Spend only black mana on X" (Drain Life, Consume Spirit, Crypt Rats; red for Crimson Hellkite, white for Atalya, Samite
Master's modes, "black and/or red mana" for Soul Burn) restricts what pays the X of a cost, not what mana does
(CR 107.3, 601.2h): it is `CardDef::x_mana` for the X of a spell's mana cost or kicker and `ActivatedDef::x_mana`
(`.x_mana(..)`) for an activation cost's, an `XMana` - the types that may pay X, and whether one of each at most
(Emblazoned Golem's "Spend only colored mana on X. No more than one mana of each color may be spent this way",
`XMana::COLORED_ONE_EACH`). `cantrip-cards/tests/x_mana_matches_oracle.rs` holds both to the Oracle text. The
declaration is the printed text; its color words are words of the text (CR 612.1, `XMana::color_words`; "colored" and
"colorless" are not), so every place a cost is judged or paid reads it through the words of the spell or ability whose cost
it is (`cast::announce::x_mana`, `XMana::through`): the spell's own words (`spell_x_mana`: Swirl the Mists changes a spell's text
as it is cast), an activated ability's the words its stack item is put on the stack with (`ability_words`, the granting
text's for a granted one; Sleight of Mind on Crypt Rats makes it "Spend only red mana on X"). "Black and/or red" with both
words made red is red alone. It is read as X is announced (CR 601.2b), for the announcement and its advice; what is locked
in as the total cost is determined is the amount (CR 601.2f), not the restriction, which applies as the spell's text says
it when the mana is paid (CR 611.3a; the owner's ruling of 2026-12-05, #3450). So a spell's restriction is read again
through its words as each unit is spent (`Helpers::x_mana`, `x_mana_as_paid`: the mana abilities' window and the payment
alike), and the mana spent on X (`Event::SpentOnX`) is checked against the text once more as the cast is committed
(`x_spent_as_the_text_says`), since a part of the cost paid after the mana may change it - the permanent whose effect
changed "black" sacrificed. A payment the text no longer allows is refused and taken back to where the paying began,
what may not be undone kept (`takeback::take_back`, RX-9), and the player pays again or gives the cast up. Where the
order of the parts is the engine's to choose, the mana of such a spell is paid last (`canonical_step`), which is never
refused where mana paid first would be allowed. An ability keeps the words it was put on the stack with, so its
restriction as X was announced still holds. No implemented card changes a spell's text before its costs are paid, so the
cast under a changed text is shown only by Rust tests (`cantrip-rules/src/x_mana_tests.rs`, over a test creature whose
mana ability changes the text of the spell being paid for while it is on the battlefield): the card that first does
(Swirl the Mists) owes the scenarios of Drain Life and Soul Burn cast under it - one with Swirl the Mists sacrificed for
mana during the payment, and one with a step that can't be undone (a die roll) before it - and Crypt Rats or Crimson
Hellkite the one of its ability under Sleight of Mind.

The cost carries it once X is announced (`ManaCost::with_x_mana`, then `plus_x`): `generic` is still all the generic mana,
`not_x` how much of it is not X's, and `x_part` the rest. A cost increase is not X's (Atalya's ruling; `add_generic`, which
`add_cost`, `ManaCost::plus`, the cost changes and Trinisphere's least use), while a reduction of generic mana takes X's part
first (Drain Life's ruling: a reducer may reduce the X part), and so does what pays generic mana without spending mana -
convoke, delve, improvise, CR 702.51a, 702.66a, 702.126a: the restriction is on mana spent. Either could pay either part,
and X's is the part fewer kinds of mana may pay, so taking it first is never worse for the payer. A unit of mana spent on the
generic mana pays X's part where it may (`ManaCost::spend_generic`; one of each takes its type away), the rest otherwise, for
the same reason; so a pool or a payer paying unit by unit never strands mana X needed. Mana spent as though it were of any
color pays X's part (CR 609.4b; Celestial Dawn's ruling: white spent as though another color pays what only that color may),
so the payment's view of the cost (`paid_with_any_color`, `paid_with_any_type`) drops the restriction, unless one of each
asks more than there are types.

Every judgment of a cost with an X part splits the mana between X and the rest by trying the shapes X's part could be paid
in (`ManaCost::x_shapes`): that many symbols of its one type, each split of it among two types, or each set of as many
colors as it is for one of each (at most ten). The pool's way of paying (`ways`), the advice (`Available::covers_left`, and
`Search::staged`'s flow, after what is tapped for the cost has paid its share), and the AI's payment (`owed_shapes`) each
take a cost as paid if one shape is. Costs with no X part never make one, so nothing else pays for it. The most X an
announcement could be paid for (`most_affordable_x`, the host's `MostAffordable`) is found by doubling and halving X over
that advice, so it is the split's too. Each X is judged by the total the cast or activation would lock in: the announcement
carries what the total is made of (`RequestKind::PayCosts::x_cost`, an `XCost`: the cost before X, what each X adds, a
kicker's rest, a reduction announced before X, what is costed, the modes and targets announced), and `x_total` is the one
function the cast, the activation, the special action and the advice all take the total at an X from; the advice then
applies what the cast applies before locking it in (CR 601.2f) - the cost a spell's targets define, the cost changes
(`change_any`), the life they add, the reduction announced before X, and the least the total may come to - at some legal
announcement of the targets still to be chosen (`some_announcement`, as the menu's advice finds one), so a tax (Thalia, a
Sphere) lowers it, a reducer raises it, and a change its targets bring is counted. The mana it judges with is what the
payment has (`x_available`): never the creature harmonize taps, chosen before X (`XCost::tapped`, CR 702.180b), whose
power comes off the total instead (`XCost::off`); and with the taps of a waterbend cost paid instead of the mana cost (`XCost::bent`,
Hama's). A spell's is judged by the function its offer is judged by (`covers_spell`, under `covers_total`), so an X its
text defines (CR 107.3c) is never taken back as it is announced where the cast was rightly offered: its convoke, delve
(but not the cards another part of the cost exiles, `XCost::exiled`), improvise, assist and waterbend taps pay, mana is
spent as the permission it is cast by lets it be (`XCost::any`), and mana limited by the spell's mana value is judged at
the X announced (CR 202.3e), in the offer too (`Earlier::x`), as is a cost change that reads the spell's mana value
(`Announcing`: The Scarlet Witch's, It That Heralds the End's). An offer, made before X is chosen, is judged at the least
X, at the least X that brings the spell to each mana value the mana at hand asks for ("spells with mana value 4 or
greater"), and at each X where the cost changes come to something other than at the X before (`raised_x`, `deltas_by_x`:
no X in a game with no such mana, and where no change that applies read the spell's mana value or record at the least X),
each through the whole judgment, so a reduction and what pays
instead of mana take from that X (CR 601.2b, 601.2f); a way of the card's own and a granted harmonize are judged with
the targets and the X too (`way_covered`). The most X is searched for from the largest of those X that is payable. For
an activation, it is what the priority menu offers it by, through the same function (`activation_available`: not the
source of a {T} cost, CR 602.2b, 605.3b; what a waterbend cost may tap at that X). Only an X judged payable is answered,
and a search past its
budget answers no, so it never says more than can be paid. The benchmark (`cantrip-bench --games 128`, "engine answering", 2026-11-05, main
62a9b085 against the branch, alternating on a shared, loaded machine): 17.85/18.59, 17.82/18.63, 17.96/17.85, 18.12/17.63
us - within the noise.

### Mana spent as though it were of any color

"Spend mana as though it were mana of any color" (CR 609.4b) is a `CardDef::spend_any_mana` rule, which answers `AnyMana` - none, color or type (Vizier of the Menagerie's "mana of any type can be spent to cast creature spells"), the widest of the rules that apply winning - asked of a payment
(`SpendingAsked`: the player, what it is for, and whether it is casting that spell, activating an ability of it or another
payment, `SpendingFor`; an activation carries its source as the activation began, `ManaPayment::Ability`, as restricted
mana judges it, so a creature sacrificed while its ability is paid for is still the creature it was, CR 602.2a, 113.7a, and
which of its source's abilities it is, `AbilityInstance`, with how the source has it, as the stack item and the history keep
it - the same ability had twice is two, CR 113.2c - so "those abilities", the ones the rule's own permanent is lent, are
`acquisition.lent_by(asker.source)`, whatever has become of the lender since the activation began. The instance is worked
out only where a permanent has such a rule):
Agatha's Soul Cauldron's for its controller's creatures' abilities, Oath of Nissa's for its
controller's planeswalker spells, Mycosynth Lattice's for every player and payment. Where one says yes, the cost is paid
as `ManaCost::paid_with_any_color` (`AnyMana::view`) has it - each colored and hybrid symbol by any mana, colorless included, a {C} symbol by
colorless only - by the payment itself (`pay_mana_used`) and by the advice (`Available::covers_for`, which asks once per
player whether the rule holds for every payment; whether a card can be cast, which asks for that spell, read as the face
it would be cast as, CR 712.8c, 709.3a, 716.4 - `spell_covers`, `covers_total`; and the activation offers, which
ask for that ability, as the advice of each choice its activation announces does, `activation_any`; and the mana abilities
that could pay for any of these, each one's own mana cost kept as what may pay for that ability pays it, `Alternative::cost`,
CR 605.3a); the cost, its mana value and the mana spent are unchanged, and no restriction on the mana is lifted. A
permission to cast one spell may say the same of that spell (`PlayGrant::any_color`, Robber of the Rich). "Mana of
any type can be spent to cast that spell" (`PlayGrant::any_type`, `ExileCast::any_type`) is the same with {C} too (`ManaCost::paid_with_any_type`).
A cast carries which of them it was made by as `AnyMana`, into `Helpers::any` and each announcement whose choices depend on what can be paid, its X (`XCost::any`) and its symbols paid with life among them. The payment keeps the cost's symbols and asks for the mana by that view of what is left, so what
pays instead of mana still pays only its own share: delve and improvise the generic mana, convoke a symbol of its
creature's color.

One type of mana as though it were another ("You may spend white mana as though it were red mana": Sunglasses of Urza) is a
`CardDef::spend_as_though` rule (`SpendAsThoughRule`: whether a player may spend a unit of one type as though it were
another, for every payment), kept apart from `AnyMana` and the costs: a permanent with one is found with the other spenders
(`static_rules::any_mana_spenders`), and only then is it asked (`static_rules::spend_as_though`: for each type, the others it
may be spent as, chained by CR 609.4a), so a game without one runs as before. While one is in force for the payer, the
advice matches each unit of mana it judges to the symbols the types it may be spent as pay (`Available::as_though`, asked
through the relation below by each symbol of the flow of `covers_with` and of the activations of `Search::staged`; no
pruning in `Search::might`), and the payment pays its pool as a flow, as it does snow mana (`Spending::spends_as_though`):
each unit the payer may so spend is offered a second time, as though it were the other type,
wherever that pays what it would not as its own (`ActionOption::spend_as`, `Spend: W as R` in a scenario, captioned "Spend
{W} as though it were red mana"). Spent so, the unit pays as that type and stays its own - in the pool's history, on X
(`Event::SpentOnX`), for converge and "if {R} was spent"; whether a rule for one spell was needed counts it as able to pay
either (`credit_reading`). It is read as each unit is spent, as `AnyMana` is (`spend_any_now`).

Which mana pays which symbol is one relation, `mana::spending::pays(unit, symbol, how)` (#3334): a unit (`ManaGroup`: its
type, snow source, restriction) pays a `Symbol` (a type, a hybrid pair, X's part only some mana may pay, the rest of the
generic mana, {S}) where its restriction lets it pay for what is paid for (CR 106.6), it comes from a snow source if the
symbol is {S} (CR 107.4h), and its type, or one `how` lets it be spent as though it were (CR 609.4b), is one the symbol
asks for (CR 107.4). `how` is the payment's `Spending`, built once for it from what it pays for (judged only where the
player has restricted mana, `payment_now`), its `AnyMana` and the "as though" types (`spend_any_now`), and again as what
it reads may change between units. The search's flows (each `Demand` carries it), the pool's options
(`quality_assign_options`, `assign_options`), the check of an answer (`viable_pool_assignments`), what is left uncovered
(`uncovered_as`) and the payment ask it; a cost viewed for `AnyMana` (`Spending::view`) is matched with `Spending::viewed`,
every symbol any unit pays being generic there. Plain mana keeps the search's count by color (`Available::fixed`, `flex`),
built once a board; restricted mana joins it where `Spending::admits` lets it.

A rule may reach only a spell's mana cost, its additional costs and cost increases still paid normally (CR 601.2f keeps
them apart in the total): "for one spell this turn, you may spend mana as though it were mana of any type to pay that
spell's mana cost" (North Star). A resolved ability gives one, for one spell, as `EffectKind::ManaCostRuleForOneSpell`
(`Game::mana_cost_rule_for_one_spell_this_turn`), naming one of its card's `mana_cost_spend_rules` (`ManaCostSpendRule`: a
`SpendAnyManaRule` asked of the payment for the spell, and its text, which the page shows while it lasts). No printed card
gives the standing form, a rule on mana costs alone for every spell. Only while its caster has one
does a cast keep the mana cost's share of the total apart (`Helpers::mana_cost`): the face's mana cost where it is cast for
it - never for an alternative cost, a granted way, flashback or harmonize a permission gives, bestow or overload (CR
118.9) - following its symbols as they are announced (`on_announced`: a Phyrexian symbol paid with mana, a {2/W} paid with
its color, a hybrid one announced as a half). What reduces the total takes the other symbols first: a reduction may reduce
an additional cost (Morophon's and Edgewalker's rulings) and the player determines the total and applies its reductions in
any order (CR 601.2f), so the share is the mana cost's symbols the total still has (`ManaCost::paid_with_any_on`). The
payment's view pays them as the rule says (`as_paid_on`), and a unit of mana pays a symbol outside the share before one in
it (`spend_on`), never worse for the payer. Which symbol a unit paid is no part of the payment (CR 609.4b), so a rule for
one spell is used up only by a spell whose mana spent could not have paid without it (`use_up_mana_cost_spend_rule`:
`paid_with`, a flow from the mana, by type and snow, and the creatures that convoked it to the symbols). The advice judges
a cast for its mana cost with the share (`Share`, `mana_cost_share_judged`: `Offer::offer`, `covers_total`, `spell_covers`,
and an announced X's `XCost::mana_cost`); the other ways of casting with none.

### Monocolored hybrid

`ManaCost::twobrid` counts {2/W}-style symbols by color (mana value 2 each, CR 202.3f; the card is that color); {C/W} is
an ordinary `hybrid` pair with `Mana::C`. As a spell is cast or an ability activated, `announce_twobrids` asks which are
paid with {2} rather than their color (CR 601.2b, 118.13a; `Label::PayGeneric`, advised with the fewest {2} that leave a
cost the player could pay), before the total cost, so a generic reduction reduces what was announced as {2}; a cost paid
on resolution announces just before it is paid (CR 118.13b), and `pay_mana_used` announces whatever is left. The advice
(`Available::covers_for`) tries every announcement.

### Tapped for mana

`Event::TappedForMana { permanent, player, produced }` is recorded when a mana ability with {T} in its cost resolves
(CR 106.12): `produced` is the mana that ability itself added, every restriction counted, told from every player's
pools before and after it (its tapper's, and another's it adds to) - so a replacement of its mana counts, and the mana a triggered mana ability adds for the same tap
does not (`pay::window::tapped_for_mana`).

Replacement effects on that mana (CR 106.12b: Damping Sphere's "produces {C} instead of any other type and amount", Mana
Reflection's "twice as much of that mana", Contamination's {B}) are `ReplacementKind::ManaProduction` effects over a
`Proposal::ManaProduction { permanent, player, to, mana, restriction, lasting }` (`player` the tapper, `to` whose pool): while one could apply
(`replace::mana_may_be_replaced`, a permanent whose card has one - `CardTable::mana_replaces` - or a lasting granted one), the
mana the ability's effect adds is held (`Cx::producing`) rather than added, proposed whole once the effect is done
(`pay::window::produce`, `replace::mana_production`), ordered by the player who tapped it (CR 616.1), each effect once (CR 614.5),
and what is left added to the pool with the ability's rider (CR 106.6) - before the tap is recorded, so the triggered mana
abilities it triggers see the mana as replaced (CR 106.12a). Everything that predicts a tap's yield judges it through the
same effects (`replace::mana_outcomes`: every outcome, in every order the player could choose, each "you may" taken or not,
no `then` run): what the player has to pay with (`available_without`, one alternative per outcome, its triggers judged on
it), the types a permanent could produce (CR 106.7, `Query::producible_types`), a mana ability's row (`replaced_mana_yields`, the
host's `produces`) and the scenario harness's "for {B}". The triggered mana abilities it triggers (CR 605.1b) resolve at once, and only when
it produced some mana (CR 106.12a); one that asks (`cantrip_mechanics::mana::add_one_mana_of_any_type_that_land_produced`,
a type of `Label::ManaType`, "Choose which type of mana to add") suspends the activation, which runs again with the
answer. "One mana of any type that land produced" reads `produced`: Lavaleaper, Mana Flare, and Heartbeat of Spring,
Dictate of Karametra, Zendikar Resurgent, Mirari's Wake and Vorinclex, Voice of Hunger as written.

Cards read a permanent's mana capabilities with `Query::producible_types` (CR 106.7), which returns colors and whether
colorless is possible. It ignores activation costs and spending restrictions and reads conditional effects on an advice
copy, capturing their production without activating the real permanent. Recursive dependencies use a scoped path of
permanents being queried: a cycle without an independently defined output supplies no mana type (CR 106.5), while a
reachable independent output propagates through the dependency. This path is bookkeeping of the query, outside the
journal, and is inherited by advice copies; no persistent capability cache can become stale after undo or redo.
Exotic Orchard filters opponents' lands before asking; Squandered Resources asks the same core operation of the land
selected for its sacrifice cost. Controller identity and continuous effects remain the rules host's authority.

An activated stack ability that can add mana declares `.produces_mana()` (Deathrite Shaman's targeted land ability).
This metadata does not make it a mana ability (CR 605.1a). The capability query chooses legal targets and effect
answers, then runs the ordinary stack resolver on each advice copy; mana added there is recorded and remains in
that copy's pool for later instructions. Tap-for-mana replacements apply only to activated mana abilities with
the tap symbol in their cost (CR 106.12b). Unsupported hypothetical announcements or questions report the exact
gap. Hypothetical announcements use the normal target, modal, divided and late-target rules, including
target-bounded X without an affordability limit. Effect questions enumerate legal ordered targets, colors,
card selections, modes and chance outcomes; each advice copy preserves ordinary sequencing and history.
Where the run is advice to a player about what they can pay with (`advised_productions`), one that meets a card hidden from
them, or a chance, tells nothing, since what they are offered would tell them of it: the records it leaves
name every card it drew, revealed, milled, looked at or searched through (`hidden_met`), whatever the effect is.
Mana-producing triggered abilities can also declare `.produces_mana()` (Lotus Cobra's Landfall trigger). The
query resolves their effect hypothetically without making a trigger event happen. The annotation leaves their
ordinary stack/mana classification unchanged (CR 605.1b). Current intervening conditions are checked by the
resolver; trigger-only conditions do not constrain what an ability would do if resolving now (CR 603.4, 106.7).
Granted abilities keep their acquisition and text links for targeting, conditions and resolution (CR 607.5).
Every supported legal target and ordered answer path is explored, without a trial or target-count budget.
The actual Lotus Cobra made a Forest and actual Forest Deathrite with 43 legal land targets have regressions;
capability reads leave state, history and the game-log tree untouched through all Query adapters.

Actual pending/on-stack triggers supply their subject, data, members, acquisition and word context. No event
is invented for an ability with no current triggering: missing numerical values use zero (CR 107.2), and missing
objects/players remain absent. Subject-chosen targets without a current chooser report an explicit gap.

A mana ability that chooses between finite, complete bundles uses `add_one_bundle_of`: the static bundles and their card labels define both the choice made as the ability resolves and every mutually exclusive outcome considered by payment advice, replacement previews and producible-type queries. Restrictions and tap-for-mana replacements apply to the selected whole bundle. The host exposes the full alternatives and only their common mana separately, so a client does not treat alternatives as simultaneous production (Adarkar Unicorn, CR 605.3a, 106.12b).

Wizard's Rockets and Vivi Ornitier use shared executable color-combination recipes with capability contracts.
An announced-X recipe denotes the entire positive-total family, independently of what can pay its activation;
the current-power recipe reads layers and treats nonpositive/undetermined power as zero. Actual production asks
successive wire-sized color batches and preserves every mana unit, including amounts above 255. Changing an
`Adds` callback clears its recipe contract. Unbounded opaque callbacks require a new declared quantity rule.

`triggered_mana_combination` constructs an executable preparation followed by a terminal color-combination
instruction (CR 608.2c-d), rather than metadata about an opaque effect. Coalition Relic keeps counter removal
in its card file and returns the actual removed count; both actual resolution and capability analysis run
that preparation fully, with ordinary targets, conditions and advice-copy state. Actual play then uses the
same full-width combination procedure as Wizard's Rockets and Vivi. A capability query records the terminal
instruction's exact possible types for its resulting fixed total: zero gives none, any positive count gives
each listed color. These are type facts, not sampled pools, and apply only to the outer generated effect.
Nested or subsequent opaque callbacks retain normal execution and explicit unsupported-judgment gaps.
Pentad Prism and storage lands remove counters as costs, so they are not peers for Coalition's removal effect;
no shared counter-removal recipe or peer-card migration is inferred from similar Oracle words.

A single mana replacement may offer several output types (`ReplacementDef::mana_types`), as Naked Singularity and Reality Twist do for a land with multiple basic land types. The tapper chooses one type, the entire output retains its quantity, and the effect has one identity for CR 614.5 and 616.1. `mana_outcomes` branches over the same options while keeping that identity, so payment planning and producible-type advice agree. The callback sees the source and player, not the quantity; its nonempty result also defines applicability, so no independent amount predicate can introduce an undeclared threshold into capability analysis. Land-type words are read from the replacement source's current text; mana symbols are fixed.

Damping Sphere and the Contamination core fixture declare fixed-output/total-threshold replacements. Actual
guard/application and the capability's quantity partition execute the same declaration; no independent amount
callback can contradict it. The thresholds partition positive totals into equivalence classes, including the
final unbounded interval. Within each class, replacement paths depend only on total comparisons and source
qualification, and either preserve the original colors or yield a fixed pool. Each color's representative therefore
denotes a whole class, with no guessed X witness or cutoff. All legal replacement orders and optional declines
use the normal CR 614.5/616.1 procedure. A sacrificed source retains its land qualification through LKI.

The registered ordinary activated/triggered mana producers carry `.produces_mana()` independently of timing.
Capabilities still depend on each printed definition being exact: metadata cannot repair a faulty callback.
A mana replacement without that declaration (Ritual of Subdual, Deep Water) is tried at one mana and at two of each
color: each printed one reads no amount or only "two or more". Answers are tried as what they are - a slot's targets,
cards and modes as sets, "any combination" colors as multisets - for at most 4,096 runs of one ability. A gap
(an unsupported question kind or cost context, an X nothing bounds, more answers than that) never panics in a game:
what was found stands beside what the ability lists, and under verification it panics so the first card to reach one
fails its scenarios (KI-124).

A delayed triggered ability can be a mana ability too (CR 603.7, 605.1b): "until end of turn, whenever you tap a Mountain
for mana, add an additional {R}" (Molten Tide, High Tide, Bubbling Muck) is a `DelayedWhen::ThisTurn` ability whose def
is `.mana_ability(TriggeredMana::One(Mana::R))`. `tapped_for_mana` runs the waiting ones whose matcher accepts the tap right after the permanents'
(`delayed_mana_abilities`, looked for only while some delayed ability waits on an event), each at once with its own
controller as "you" (CR 603.7d-e), stopped as any delayed ability is but never made to trigger again, its mana produced by
its source, the spell that made it, wherever that has gone (CR 106.3); settle's delayed abilities skip a mana ability, so
it never goes on the stack (CR 605.4a). "Whenever [you tap / a player taps] a [land type] for mana, [that player] add[s]
an additional [mana]" is `mana::you_tap_a_land_type_for_mana` or `a_player_taps_a_land_type_for_mana` with
`mana::that_player_adds_an_additional`, the type read through the source's words (Nissa, Who Shakes the World too).

Mana can carry a delayed triggered ability: "Add [mana]. When that mana is spent to cast [a spell], [effect]" (CR 603.7a,
106.3; Path of Ancestry, Pyromancer's Goggles, Primal Wellspring, Second City). The mana ability's `Adds::when_spent(i)`
names the card's `delayed[i]`; as the activation produces its mana (`activate_mana_as`, `Game::mana_rider`) every unit of
it, through whatever replacement effects change it, is added with a fresh rider number (`ManaFrom::rider`), kept apart
from all other mana, the same source's included, and told apart for its payer from every other mana - its source's
other mana and every other rider, its source's too: two riders are two abilities, each with the words its source had and
created at its own moment (Pyromancer's Goggles' "red" rewritten between two activations), so which pays is the payer's
choice (CR 601.2h; `static_rules::mana_told_apart`'s `ManaPart` of source and rider, an `AssignMana` option's and an
answer's `rider`, the view's `RestrictedManaView::rider`, `Spend: W Riding from ...`). A rider that a mana ability a take-back keeps had
made has its number still (`GameState::carry`); then a
`DelayedWhen::ThatMana(rider)` ability is created, its source the mana ability's, its controller the activator (CR
603.7e). Each `Event::ManaSpent` names the rider of the mana it records. On a `SpellCast` the ability triggers once for
each mana of its rider spent to cast that spell, when its own matcher accepts the spell as cast - wherever the source has
gone; once none of its mana is left in a pool (spent, or lost as a step ends) it is dropped (`drop_spent_mana_riders`).

Every triggered mana ability states what it adds (`TriggeredDef::mana_yield`, a `TriggeredMana`: one mana of a type, one
of a type the permanent produced, one of its source's chosen color, one of any color), since its effect is code. The advice of what a
player can pay (`mana::available::available_without`) counts it: while some permanent's or delayed triggered mana ability waits
(`waiting_mana_triggers`, empty and unallocated otherwise), each mana source the player could tap is asked whether its
tap would trigger it (`tap_triggers`, the ability's own matcher on a `TappedForMana` of that source), and each permanent a
mana ability's cost could sacrifice whether that sacrifice would (`sacrifice_triggers`: Crime Novelist's, with a Treasure,
Ashnod's Altar or Phyrexian Tower), each its intervening "if" true, as many times as it would trigger - none where a static
ability stops it, again for each that makes it trigger an additional time (`triggered_mana`, CR 603.2d) - and what it states
it adds is counted with the source's mana - so with High Tide resolved a {2}{U}{U} spell is offered from two untapped
Islands before either is tapped (CR 601.2g-h). Every
object leaves last-known information as it ceases to be that object (CR 400.7, 608.2h, 113.7a) - a move out of any
zone (`move_together`) or ceasing to exist (`ops::cease_to_exist`: a token or a copy of a spell, CR 111.7, 707.10a, a
player's objects as the player leaves, CR 800.4a) - a row of `GameState::last_known` that the old object names
(`Obj::last_known`), so `last_known(id)` is one index and no reader needs to know which zone it left. So the delayed
ability of a High Tide whose "Island" Magical Hack made "Swamp" reads "Swamp" through High Tide's words once the effects
on the spell are gone (CR 603.7d, 611.2c, 612.1). A row keeps the name (a copy's, one an effect set) and supertypes as
well as the types, colors, power, toughness, keywords, abilities and words, and `Chars::as_known` lays it over the
object. A spell is also kept as it became cast (CR 601.2i): a row pushed then, named by its stack item
(`StackItem::cast_known`), which `Cast::chars` reads, so "the first non-Lemur creature spell with flying you cast" judges
an earlier cast as it was cast, not as Artificial Evolution made it on the stack. The rows are compared with the position but not hashed: the
objects naming them are.

"You may activate abilities of creatures you control as though those creatures had haste" (CR 302.6) is
`CardDef::activate_as_though_haste`, asked (`static_rules::activates_as_though_haste`) only where a summoning-sick
creature's {T} cost is paid: it gives no haste, so the creature still can't attack (Shang-Chi, Master of Kung Fu;
Thousand-Year Elixir).

The restrictions by zone, by creature source and by a subtype's spells or sources, `produced` and the haste permission were
benchmarked (`cantrip-bench --games 128`, "engine answering", 2026-10-16, with about twenty agents building on the machine):
main 24.45, 33.98, 35.55, 44.43 us against this work 29.22, 31.98, 26.85, 18.83 us alternately, and again once the
last of it was in, main (2bbe5edc) against the branch, three back-to-back pairs: 10.72/11.44, 10.35/10.30, 11.24/11.22
us. Within the noise.

### Where mana came from

Every unit of mana has a source (CR 106.3): the source of the ability that produced it - a mana ability's own source, a
triggered mana ability's source (Mana Flare's additional mana is Mana Flare's, not the land's), the spell or ability
resolving, the spell whose effect allowed a special action that adds mana (Channel's) - or none for a player's own mana
ability (CR 605.1a, `ObjectId::NONE`). The pools keep it beside the counts:
`GameState::mana_from` breaks each player's pool and restricted mana down by source (and by restriction, and how long it
lasts - `ManaLasts`: its step, until end of combat or until end of turn, restricted mana as well as ordinary, CR 106.4,
500.5: Klauth, Unrivaled Ancient's mana is spent only to cast spells and not lost as steps and phases end until end of
turn; what of each restriction outlasts an ending is `GameState::mana_lasting_past`), written only by the state's mana methods (`add_mana`, `spend_mana`, `empty_mana` and `empty_mana_keeping`),
which write the counts too, so the two cannot disagree; each entry is undone on its own (`Undo::ManaFromSet` and its
kin), not by copying the list. Card code still says `g.add_mana(player, mana, n)`: `Cx::mana_source` says whose it is.

What a payment spent is in the history, not on the spell: `pay::mana::pay_mana_used` records one `Event::ManaSpent { player,
source, on, cast, mana, kinds, rider }` for each source it took mana from, as the payment completes, so a spell's records come
before its `Cast`. "Whenever you cast a spell using mana produced by [this]" asks `History::cast_using_mana_from(spell, source)`
(`mana_spent_to_cast` gives each source with its mana); a copy was not cast and had none spent (CR 707.10). Mana that was
spent on anything else (an ability, "unless pays") is recorded with `cast: false`, for whatever asks next.

**What the source was is settled as it produces the mana.** "Mana from a Treasure" is mana whose source was a Treasure as it
made it: the source may be sacrificed, changed or changed back before the mana is spent (Blood Moon resolving with a Cave's
mana in the pool; Kitesail Larcenist making a tapped Sol Ring a Treasure), so nothing asks the source about it later. Each
entry of `mana_from`, and each `ManaSpent`, holds `kinds: SourceKinds`, a set with one place for every kind of source a
printed card asks about (`SourceKind`: snow, an artifact source, an artifact, a creature, a basic land, a Treasure, a Cave, a
Desert). `SourceKinds::of_source` alone decides what each means: a noun by itself ("creatures", "a Cave") is a permanent
(CR 109.2, Myr Superion's ruling: Elvish Spirit Guide's mana is not a creature's), "a snow source" or "an artifact source"
a source in any zone. `Cx::mana_source_kinds` reads the type line as the mana is added, last known for a source that has left
(CR 608.2h); a replacement's mana keeps the ability's source (CR 106.12b), a triggered mana ability's is its own. A card
reads it with `History::mana_from_spent_to_cast(spell, kind)`, the amount. Mana one source made as two kinds of thing is two
entries and two records. Drain Power's "you add the mana lost this way" is `Game::give_unspent_mana`: the same mana,
its sources, kinds, restrictions and riders unchanged (CR 106.13).

The player chooses which mana pays a cost (CR 601.2h, 118.3a), and mana that some ability could ask about by its source is a
kind of its own while it could: `CardDef::mana_told_apart` (`ManaAsked`: its own mana, or the mana of kinds of source) says
what a card's abilities ask, and `static_rules::mana_told_apart` gives the parts of a player's pool told apart by that, each a
`ManaPart`: what its source was, of the kinds asked about and no others, a rider, and the source itself only where a card asks
about its own mana or a rider rides it. So lots that differ only in what nobody asks about are one, whichever sources they
came from - the mana of three creatures is one option for "mana from creatures" - and ask the payer nothing; nor is anything asked while no two entries
differ, or while every unit that could be spent is. Lots under different restrictions are asked about for those already; where
what their sources were differs too, each says that (a Memnite's {G} for creature spells only beside a Mox's {G}).

**Who asks is every card in sight, not only an ability that functions now** (`static_rules::mana_asked`). The choice is made
as the mana is spent, and what asks may come after it: Clever Impersonator is cast, and only then enters as a copy of Bat
Colony; a permanent arrives while the mana that was kept is still there; Thespian's Stage makes {C} and then becomes a copy of
Barracks of the Thousand, whose "mana produced by Barracks of the Thousand" it made. So the objects of every public zone are
asked - by any face, by the card under a copy effect, whatever abilities they have lost - through one entry per card of the
table (`CardTable::mana_told_apart`), and only once the pool holds lots that differ and not all of them are spent. Where
a card asks about its own mana, each permanent's mana is told apart (`sources_apart`). A game with no such card in sight
asks nothing.

**What is hidden never decides whether a player is asked** (CR 400.2; owner ruling 2026-12-06, #3838): an ability that asks
could also come from a hand or a library, and a question asked for it would tell its existence. That choice belongs to a seat
without auto-mana (`Player::manual_mana`): it is asked wherever lots differ in any kind of source a printed card asks about,
whatever the game holds. With auto-mana, the player has the engine choose there.

Such mana is offered as an `AssignMana` option naming its part, after the ordinary mana of its kind, and a payment that would
spend only some of a kind split among such sources is the player's choice rather than paid at once, as restricted mana is.
The host shows it as a pool chip of its own (`RestrictedManaView::source`, captioned "from Barracks of the Thousand"), or
by what its source was where no more is asked (`source_was`: "Cave mana"); a scenario spends it with `Spend: W from
Barracks of the Thousand`, `Spend: R Cave`, and the dump lists the pool by source (`BotN.ManaFrom`).
Mana no rule tells apart is spent in the order it came, ordinary before lasting, as before. Barracks of the Thousand tells
apart its own, Smaug, Wicked Worm a Treasure's. Restricted
mana is told apart by its source among the mana of the same restriction too ("mana from creatures" that a land and a creature
each made for creature spells only), each lot still under its restriction; the payment pays such a pool as a flow (`ManaGroup`),
as it does snow mana. The benchmark
(`cantrip-bench --games 128`, "engine answering", 2026-10-17, main 13a3944f against the branch, three back-to-back pairs):
9.82/9.93, 9.53/9.92, 9.81/10.06 us, about 2.5% for keeping every unit's source and recording each payment.

### Creatures that convoked a spell

A creature tapped to pay for mana in a spell's total cost convoked it (CR 702.51a, 702.51c). `pay::mana::pay_mana_used` records
`Event::Convoked { creature, spell }` as it taps one for convoke (what `pay::for_mana::CONVOKE` reports of it), right after its
`Tapped`, so a spell's come before its
`Cast`; a creature tapped for mana or for improvise while paying convoked nothing. It is recorded only, and costs nothing
where nothing convokes. "Creatures that convoked it" asks `History::convoked(object)`: the creatures, in the order they were
tapped, of the spell `object` is, or of the spell a permanent was (its move from the stack, CR 608.3), counted whether or not
they are still on the battlefield (Knight-Errant of Eos's ruling) and read through `chars` as they are now or as they last
existed (CR 608.2h) - the record copies nothing out of them. A copy of a spell was not cast, but an effect of it that refers
to the objects used to pay its costs uses the original's (CR 707.10, as Fling's example has it): a copy, a copy of a copy and
the token a copy of a permanent spell becomes (CR 707.10f, whose move from the stack names the copy) read the original's
creatures. Venerated Loxodon, Zephyr Singer, Knight-Errant of Eos, Ancient Imperiosaur, Lethal Scheme and Everything Comes
to Dust print it; `cantrip-rules/src/convoked_tests.rs` proves it over test cards. The benchmark (`cantrip-bench --games 128`,
"engine answering", 2026-10-24) measured 14.70, 14.82, 14.86 us before and 15.29, 14.32, 14.29 us after: within the noise.

### Assist

A spell with assist (CR 702.132a, `PayWith::assist`, content `"assist": true`) whose total cost, once locked in (CR 601.2f),
has generic mana is paid in the rule's order (`cast::assist`): its caster may choose another player in the game
(`Purpose::Assist`, then `ChoosePlayer` with more than one); that player has a window to activate mana abilities, then the
caster has one (`PayCosts` with `AssistStep::HelperActivates` / `CasterActivates`, `ConfirmCasting` closing it, asked only
while the player has one to activate); then the chosen player announces how much of the generic mana they pay, no more than
it and than their pool could pay (`HelperAnnounces`), and pays it from their pool (`HelperPays`, no cancelling another's
spell); then the caster pays the rest (`CasterPays`) - with no mana ability offered to either once paying has begun
(`Helpers::abilities_closed`, CR 601.2g). The assisting player's mana is mana spent to cast it (`Obj::spent`, its
`ManaSpent` records, what its restrictions do to the spell). The offer counts on the most any other player could pay of
the generic mana (`assist_could_pay`), so a cast its caster could not pay alone is offered.

Prototype, surge, freerunning (with the damage event's source row) and assist together measured 7.40, 7.47, 7.49 us per
decision against 7.42, 7.52, 7.44 us before, three alternating rounds of 128 games (2026-10-27): no change the noise shows.

### Spells in an inset frame: Adventures and Omens

An adventurer card (CR 716) and an omen card (CR 721) print a second set of characteristics in an inset frame:
`CardDef::adventure` and `CardDef::omen`, from the content keys `adventure` and `omen`, and `CardDef::inset_faces` names
either with the way it is cast by (`WAY_ADVENTURE`, `WAY_OMEN`) and the face a granted way names it by. The card is cast as
that face wherever the card itself may be cast - from the hand, or from elsewhere by a permission, by its own say-so or by an
effect's (Yawgmoth's Will), for what the permission says to pay (CR 601.3, 716.3, 721.3) - but not as an Adventure by the
permission an Adventure gives the card it exiled (CR 716.3d). Only the face is judged to see whether it can be cast, at its own
speed (CR 716.3a, 721.3a) - which a permission to cast spells as though they had flash reads too, through a view of
the face (`permissions::Speed`, as for a split half, a Room's door, a back face and a bestowed Aura) - and on the stack it is that face alone (`Obj::copy`, CR 716.3b, 721.3b), which a copy of it and a
choice of new targets for it read too (CR 716.3c, 721.3c). As it resolves, an Adventure is exiled on its adventure (CR 716.3d)
- into its owner's exile, by and for its controller (`Obj::on_adventure`), who "may play it" though another player owns it
(an Adventure cast by Null Summoner's permission) - and an Omen is shuffled into its owner's library by its controller (CR 721.3d); a copy of an Omen still shuffles its owner's
library and ceases to exist. Countered, or with every target gone, either goes to the graveyard. The host sends the face as
`ObjectView::inset_spell`, printed beside the card. A land card with an Adventure (Lindblum, Industrial Regency) is cast
only as the Adventure, never as itself (CR 305.9), and exiled on its adventure it is played from exile as a land play (CR
716.3d). A static ability that gives a way to cast "each X card in your graveyard" (Lier, Iroh, Underworld Breach, Green
Goblin's mayhem) judges the card as the face it would be cast as: only that face's characteristics are evaluated to see
whether it may be cast, the continuous effects that would apply to them included (CR 601.3e, 716.3a, 709.3a, 712.8c;
Lier, Disciple of the Drowned's ruling of 2025-10-02: Stomp is flashed back, Bonecrusher Giant is not), so Lindblum's Mage
Siege escapes by Underworld Breach; the cost is the face's. What is not a cast - a target, a card put into a hand - still
sees the card as it is there, with only its normal characteristics (CR 716.4). From the top of a library a permission offers each face it allows as it offers the
card (`Offer::by_route`): Bolas's Citadel casts Stomp for Stomp's mana value in life, and a filter
(`PlayRule::LibraryTopSpells`) judges the face, not the card.

### Costs to attack

"Creatures can't attack you unless their controller pays {2} for each creature they control that's attacking you" is a
cost to attack (CR 508.1d, 508.1h), a `CardDef::attack_costs` entry (`AttackCostRule`) asked, while its permanent is on
the battlefield with its abilities, of each creature that may attack and each player, planeswalker or battle it may
attack: the cost of that one attack, or nothing. `cantrip_mechanics::statics` has "attacking you" (Ghostly Prison,
Propaganda, Windborn Muse; Dáin, Lord of the Iron Hills while its controller has an enduring story) and "attacking you or
planeswalkers you control" (Baird, Steward of Argive, Archon of Absolution). The same cost made by a resolving spell or
ability for a duration (CR 611.2c: Summon: Yojimbo's "until your next turn, creatures can't attack you unless their
controller pays {2} for each of those creatures") is a lasting rule, `LastingRuleKind::AttackingYouCosts(cost)`, about the
player its words named as it resolved: `static_rules::attack_costs` and `lock_attack_costs` read those effects beside the
permanents' static costs, each effect its own cost (two chapters, or one beside Ghostly Prison, add up), an attack on that
player alone (never their planeswalkers or battles), and it outlives its source. The declaration (`turn::declare_attackers`)
follows CR 508.1: the question carries each attack's cost (`RequestKind::DeclareAttackers::costs`, every ability's
added up, so two Ghostly Prisons ask {4} a creature, and `can_pay`, advice on the unrestricted mana the player could pay,
with `can_pay_total`, the most that could pay a total without {X} and with it, restricted mana that may be spent on it
counted, `Available::most_for` of `ManaPayment::Other`, as the total is paid); the chosen
creatures are tapped (508.1f); the total is locked in (508.1h) and paid with the mana abilities offered while it is owed
(508.1i-j, `PayCosts` with the `attackers` it pays for). A payment given up (or one that cannot be completed) makes the
declaration illegal: everything since it is reverted, mana abilities included but those that may not be (CR 734; "Taking
back an illegal action"), and attackers are declared again.
Requirements on a declaration of attackers are counted as CR 508.1d says, as blocks are (below): `turn::attack_rules` puts
one `RequiredAttack` per source in the question's `AttackRules` - each instance of "attacks each combat if able"
(`Chars::must_attack` counts them, printed or gained in layer 6), two for each player who goaded the creature (attack; attack
a player other than that one, CR 701.15b-d - goad is an effect, read from the effects, so losing abilities keeps it), and one
per "attacks [that player or permanent] if able" (`EffectKind::MustAttackAt`: Ursine Monstrosity's player this combat,
`Duration::EndOfCombat`; Gideon, Battle-Forged's planeswalker during the creature's controller's next turn,
`Duration::DuringControllersNextTurn`, in force only during the first turn its controller then begins after both the effect
and their gaining the creature (`controlled_since`) -
asked of the history's `TurnBegan` records, `turn::in_force` - spent with that turn once attackers are declared or its
cleanup comes, whoever controls the creature afterwards, `turn::spend_next_turn_effects`). An aim that is not among what may be attacked (the planeswalker gone) obeys nothing. The declaration must
obey as many as any declaration can attacking for free (a cost is never a requirement): a goaded creature told to attack its
goader may attack the goader or another player, each obeying two of three. `AttackRules::judge` (`cantrip_state::attacks`) is
the one validator - complete, issue, addable, cost - that the core, the scenario harness and the host (`CheckAttacks`) use,
and `GameClient.Answer` settles every declaration of attackers with the host. A restriction on one attacker at a time lets
`AttackRules::solve` add up each attacker's best free attack. A cap on how many creatures may attack one player,
planeswalker or battle (CR 508.1c, `CardDef::attack_limits`: Tomik, Orzhov Lawmage's and The Eternal Wanderer's "No more
than one creature can attack this planeswalker each combat", Judoon Enforcers', Mirri, Weatherlight Duelist's while
tapped) is room the attackers share, so the most is no longer each creature's best added up but a maximum-weight assignment
of creatures to targets with the caps as capacities (`attacks::Assignment`): each creature takes its best attack where
nothing caps it, and the room at the capped targets goes where it obeys the most beyond that, by successive augmenting
paths - exact, and polynomial in the creatures and targets, so sixty creatures that attack if able against seven capped
targets are settled at once - and a creature that must attack a capped target is not displaced by one that need not.
`AttackRules::limits` carries each target's cap (the smallest where two apply), `judge` refuses a declaration over one
(508.1c) and the most it is measured against counts them, and `addable` asks for each attack whether some declaration
extending the declaration with it still reaches that most. One best assignment of the creatures not yet attacking
answers that for every attack: a creature taken out frees its place, which goes where it adds the most (`fill`), and a
creature put at a full capped target makes room there the way that loses the least (`shed`) - each the best change of
an optimal flow for one unit of capacity more or less, so exact - in time quadratic in the creatures (400 creatures
against six capped planeswalkers: well under a millisecond). The requirements are read once per question into a table of
what each attack obeys. With no cap among the targets both are the sums they were. The
cap is on the declaration alone: a creature put onto the battlefield attacking, or stated to be attacking, is not under it
(CR 508.4c). The board is searched for these only as attackers are declared. The
benchmark measured 5.73 us per decision before and 5.76-5.85 us after (2026-10-16, the same noisy machine); the caps
(`attack_limits` and the assignment) 10.29 and 10.29 us against 10.25 and 10.41 us on main, alternating (2026-10-25); with `addable` from one best
assignment and the AI's attack masks, 10.60 and 10.79 us against 10.78 and 10.85 us on main (2026-10-25).

Which creatures could attack (Season of the Witch's "except for creatures that couldn't attack") is a fact of the moment
attackers are declared, which nothing at the end step can rebuild (a Moat gone since leaves no trace), so the declaration
records it: once the question is built and before it is asked, `turn::declare_attackers` records an `Event::CouldAttack`
(history-only, `EventMask::COULD_ATTACK`) for each creature `AttackRules::free_attackers` finds - those some legal
declaration that pays no cost to attack contains, per the owner's ruling of 2026-11-29: an attack that costs something
(Propaganda, Ghostly Prison, a sacrifice) counts for nothing whether or not it could be paid, so no payability is judged;
it is per defender (a creature free to attack one opponent could attack); every restriction, cap, group and the most
requirements a declaration must obey hold as they were then. It is `judge`'s own `addable` from the empty declaration
under the rules with every costed attack barred, which keeps `most` (already of free attacks) and makes a legal
declaration exactly a legal one that pays nothing. It is recorded whatever is then declared, before a declaration taken
back so it is not recorded twice; a combat with no creature able to attack records nothing, and so does a turn with no
declaration. A card asks `History::could_attack_this_turn(creature)`: any combat of the turn, the object as it was (CR
400.7). The benchmark: 29.28 us per decision before, 29.30 us after (2026-11-29).

Optional costs to attack (CR 508.1g) are a static ability of the attacker and the "when you do" ability linked to it (CR
607.2h), kept as one triggered ability (`paid_as_it_attacks`, `TriggeredDef::attack_option`: `AttackOption::Enlist`, CR
702.154; `AttackOption::Exert`, CR 701.43d), so each instance has its own cost and its own trigger (CR 702.154d). Once the
chosen creatures are tapped, `turn::choose_attack_options` asks about each instance each attacker has now (lost abilities
offer none), in declaration order: enlist as a choice of up to one creature (`Purpose::Enlist`: untapped, controlled by the
attacking player, not attacking, free of summoning sickness, and not chosen for another enlist), exert as a yes or no. The
choices are locked in with the mandatory costs (508.1h); after the mana is paid (508.1i) each creature to be enlisted must
still be untapped, or the declaration is illegal and taken back as an unpaid one is; then each is tapped and each exerted
attacker exerted (508.1j). `Event::PaidToAttack` (attacker, option, which instance of which ability, the creature tapped) is
emitted in the declaration's batch, so the linked ability - whose trigger the core owns (`settle::paid_to_attack`) - goes on
the stack with the attack triggers, about the creature enlisted; "whenever this creature enlists a creature"
(`cantrip_mechanics::enlist::THIS_ENLISTS`) reads the same event. Enlist's +X/+0 reads X as it resolves (CR 608.2h).

### Several defending players

Each attacker's `Attacker::defending` (CR 508.5) names the player who may block it: the player it attacks, the controller
of the planeswalker it attacks, or the protector of the battle it attacks. `turn::declare_blockers` has each such player
declare blockers in APNAP order, turn order from the active player (CR 802.4, 101.4), through `turn::declare_blocks_of`:
that player's untapped creatures, the attackers whose `defending` they are and no others (CR 802.4a), and the
restrictions, requirements, caps and costs among those alone (CR 802.4b) - menace counts only that player's blockers,
a "must be blocked if able" attacker is a requirement only on the player it attacks, and Caverns of Despair's "no more than
two creatures can block" ignores the blocking creatures of other players. Each declaration's blocks are made before the
next player is asked ("the first defending player declares all their blocks, then the second"), so a later defending
player sees them (CR 101.4b); a declaration whose cost to block isn't paid is taken back to the start of that player's
declaration only. The blocks' events of every declaration are announced together once the last is made, then the
unblocked attackers (CR 509.1g-i, 509.2a), so a "one or more creatures block" trigger triggers once for the step (Tide of
War's ruling: "triggers only once each combat"). A replacement of the declaration (Camouflage's "each defending player")
and another player choosing the blocks (Melee) apply to each defending player's declaration in turn. A two-player game has
one defending player and plays exactly as a lone declaration. The benchmark (128 games, three runs each, alternating
builds, median): 25.15 us per decision before, 25.32 us after (2026-12-07, a shared machine: the runs of each build spread
over 24.2-26.3 us), the same games to the decision and the same 22.01 KB allocated per decision.

### Blocked by at most one creature

"Can't be blocked by more than one creature" (CR 509.1b) is `Keyword::CantBeBlockedByMoreThanOne`, an evasion ability when
the creature prints it, so "loses all abilities" takes it (a content `keywords` entry: Stalking Tiger, Charging Rhino, Ironhoof
Ox, none in content yet; Sunder Shaman and Bristling Boar print the same). Another permanent's "enchanted creature ... can't be
blocked by more than one creature" (Meltstrider's Resolve; Familiar Ground, Challenger Troll and Vorrac Battlehorns say the
same) gives the creature no ability - there is no "has" or "gains" (CR 113.1a) - so it is never in the creature's keywords,
which are the abilities it has ("creatures with no abilities", Muraganda Petroglyphs, asks them): it is that permanent's
`CardDef::blocker_limits`, read with the block rules' sources (`turn::maximum_blockers`), so the creature's losing its
abilities (CR 613.1f) leaves it and the source's losing its own ends it. "Can't be blocked" follows the same split: printed or
gained, `Keyword::CantBeBlocked`; another permanent's (Cryptic Coat; Wrecking Ball Arm's "by creatures with power 2 or
less"), that permanent's `CardDef::block_rules`; a resolved "it can't be blocked this turn" (Escape Tunnel, Manifold Key,
Creeping Tar Pit), `EffectKind::CantBeBlocked`, an effect on the creature that `turn::can_block` reads (CR 611.2c), as
`EffectKind::CantBlock` is; and a resolved "can't be blocked this turn except by ..." (Gingerbrute's "except by creatures with
haste"), `EffectKind::BlockRestriction { card, index }`, which names the `index`th of the `CardDef::lasting_block_rules` of the
card that made it - a `BlockRule` asked of each possible block, with the effect's `affected` object as its source, while the
effect lasts, as `EffectKind::SpellCostChange` names a `lasting_cost_changes` entry. It is read beside the
static block rules in `turn::can_block`, but from the effects, not from a source permanent's abilities, so neither the
creature's nor the source's losing abilities ends it. The effect captures its creator's `Words` when it begins;
`WithWords` supplies those words under the callback's affected-object argument, which still identifies the attacker.
Tower of Coireall and Joven's Tools therefore use the text which created the restriction, not a later text change on
their source or an unrelated text change on the targeted creature (CR 611.2c, 612.1).
`Chars::maximum_blockers` is the counterpart of `minimum_blockers`: a declaration giving an
attacker more blockers is refused (`validate`, CR 509.1b), and an attacker whose minimum is above its maximum (menace as well:
the restrictions are cumulative) is offered no block at all (`turn::declare_blocks_of`). The question carries both per attacker
(`DeclareBlockersPrompt::maximum_blockers`, 0 for any number); the web client sends at most that many of the creatures picked up
at the attacker clicked and says why the rest are still held; the tactical, random, automatic and language-model seats never
declare more. A multi-pair refusal in a scenario is judged by the engine's check of that declaration.

### Blocking more than one creature

Every creature blocks one attacker (CR 509.1a) unless something says it can block more: "can block any number of
creatures" or "can block an additional creature" ("an additional N creatures"), each a `BlockCapacity` (`AnyNumber`,
`Additional(n)`), which add up (`BlockCapacity::total`; "any number" is any number). The split is the one above: a static
ability - the creature's own (Wall of Glare, `cantrip_mechanics::combat::can_block_any_number`; Two-Headed Giant of Foriys,
`can_block_an_additional_creature`) or another permanent's (Entangler, Echo Circlet, High Ground) - is that permanent's
`CardDef::block_capacities`, read with the block rules' sources (`turn::block_capacity`), so losing abilities takes the
creature's own and not another's; a resolved "can block any number of creatures this turn" (Valor Made Real, Blaze of Glory,
Act of Heroism's "an additional creature") is `EffectKind::BlockCapacity`, an effect on the creature that outlasts its losing
abilities (CR 611.2c). `BlockRequirements::capacities` carries each creature offered that can block more than one, and
everything that judges a declaration reads it (`capacity_of`): `judge`'s issue ("can block only two creatures", and "already
blocks" for an attacker named twice or a second member of a band it blocks, CR 702.22h), `addable`, and `solve`, which lets
each blocker choose any set of the attackers it may block up to its capacity. A declaration is still a list of
(blocker, attacker) pairs, one creature appearing in several, and the combat state keeps one `Block` for each pair, so
`blocks`, "blocked by" and removal from combat (CR 506.4: each pair goes with its creature) need nothing new.

"Blocks each attacking creature this turn if able" (Blaze of Glory) is `EffectKind::MustBlockEach`: a requirement for each
attacker the creature may block (`RequiredBlock { blocker, attacker }`, as Lure's are), so the maximum-requirements rule (CR
509.1c) counts each block that obeys one, and a creature that can block them all must. "Blocks this turn if able"
(`MustBlock`) on such a creature is one requirement, obeyed by its first block however many it makes (`solve` counts it once
per creature). A blocker blocking two or more divides its combat damage among them as its controller chooses (CR 510.1d,
`turn::blocker_division`, the same `DamageDivision` a band's blocker had). Its blocks are announced together (CR 509.1g) as
one `Event::Blocks` for each pair, `declared` on its first alone, so "whenever this creature blocks" triggers once (CR 509.3a)
and "whenever this creature blocks a creature" once for each attacker (CR 509.3b); "becomes blocked by a creature" (CR 509.3d)
reads each pair from the attacker's side.

A replacement of the declaration itself (CR 614.1a, 509.1: Camouflage's "this turn, instead of declaring blockers, each
defending player ... divides them into piles ... each creature in a pile that can block the creature that pile is assigned to
does so") is `EffectKind::BlockersInstead { card, index }`, made by `Game::blockers_instead_this_turn`, naming the `index`th
of the `CardDef::blockers_instead` of the card that made it: a `BlockersInstead { text, blocks }`, whose `blocks` carries out
the card's own procedure (its questions, its random choices) over a `DefendingCreatures` - the defending player, the
attackers they defend against, and each creature they control with its capacity (`turn::block_capacity`) - and names the
blocks it means to happen. `turn::declare_blocks_of` asks it instead of each defending player in turn, and keeps of what it names the
blocks the restrictions allow (the same `allowed` pairs a declaration is offered: CR 509.1b), then, with those blocks as the
requirements and nothing else (there is no declaration for Lure's to apply to), as many of them as the restrictions on the
whole allow (`solve`: menace, "can't be blocked by more than one creature"); only where no declaration has every one of them is
the defending player asked which, through the ordinary `DeclareBlockers` question narrowed to those blocks. The blocks are then
made and announced, and the unblocked attackers named (CR 509.1g-h), exactly as after a declaration.

Another player making the declaration (CR 509.1, 101.1: Melee's "you choose which creatures block this combat and how those
creatures block"; Master Warcraft, Berserker's Frenzy and Odric, Master Tactician print it) is `EffectKind::ChoosesBlocks`, a
player effect about no object: while it lasts, `turn::declare_blocks_of` asks the ordinary `DeclareBlockers` question - the
same eligible creatures, allowed blocks, restrictions and requirements - of the effect's controller instead of each defending
player (`turn::blocks_chosen_by`; of several, the one created last, as with control of a player, CR 724.1a). Nothing else
changes: the blocks are the defending player's creatures', made and announced as after any declaration. A block that costs
something (CR 509.1d-f) is paid for by the defending player, whose creature it is, and if they don't pay, the chooser
declares again (`turn::declare_paid_blocks` takes the declarer and the payer apart; Odric, Master Tactician's ruling).
Under `BlockersInstead` as well, the replacement wins: it replaces the declaration whoever would make it, and its own words
say the defending player makes its piles, so the chooser has nothing to choose.

A resolved rule about a set that can still gain members (CR 611.2c: an effect that changes no characteristics is a rule of
the game, and reaches objects that weren't there as it began) is `EffectKind::LastingRule { card, index, about }`, naming the
`index`th of the `CardDef::lasting_rules` of the card that made it, made by `Game::add_lasting_rule`: a `LastingRule { text,
rule, applies }`, whose `rule` (`LastingRuleKind`) is one of the per-object rules above - can't block, attacks if able,
attacks if able and attacks a player other than the rule's controller if able (goad's two requirements without the goaded
designation: Maximum Carnage, Kardur, Doomscourge), doesn't untap; another joins it with the first printed card that says it of a set - and whose `applies` (`OpenSet`) is asked
of a permanent each time that rule is read, so Falter's "creatures without flying can't block this turn" bars a creature that
enters later and frees one that gains flying. It is the one system for such rules: Aragorn, King of Gondor's "creatures can't
block this turn" and Headliner Scarlett's "creatures target player controls can't block this turn" are lasting rules too.
`about` is what the words named as it resolved ("target opponent", for Exhaustion's "creatures and lands target opponent
controls don't untap during their next untap step"; "target player", for Headliner Scarlett), handed to `applies`. It is read
beside each per-object effect (`static_rules::lasting_rules_on`: `turn::attack_rules`, `cant_block`, `untap_step`), from the effects and not from any object's abilities, so neither the source's nor the permanent's losing
abilities ends it, and it outlives its source. `LastingRule` also captures its creation-time `Words`, read through `WithWords` by both `lasting_rules_on` and
`lasting_rules_barring_attacks`. The objects' characteristics remain live; only the rule's words are fixed.
`AttackingYouCosts(cost)` (CR 508.1d, 508.1h) is a cost to attack, not a restriction: read with the static costs to attack
(`static_rules::attack_costs`, `lock_attack_costs`; "Costs to attack" above). A kind carries data only where it is printed
(`AdditionalBlocks(n)`, this cost); each effect made is its own, so two of one rule add up.
`AttackingDoesntCauseTap` (CR 508.1f) is read as a declaration taps its attackers, of each of them before any is tapped, beside
vigilance (CR 702.20b) but no ability: Johan's "attacking doesn't cause creatures you control to tap this combat if Johan is
untapped", whose set asks whether Johan is still the untapped permanent it was.
Two kinds are about cards rather than permanents. `CantBePlayed` (CR 101.2, 701.18b) forbids the player its words named (`about`;
every player for none) every cast and land play of a card its set takes in, with priority or as an effect resolves, whatever
permits it (`static_rules::play_forbidden`, asked by `permissions::cast_only_if_met` of every cast and by each land-play offer);
another player an effect lets play it still may. `RevealedInHand` (CR 701.20a) makes a card in a hand public while it lasts,
through the continuous hand visibility a static ability's `PlayRule::HandRevealed` uses, one card rather than a whole hand
(`hand_visibility::cards`, `Game::revealed_hand_cards`): every seat's projection holds it, `ops::seen_by_all` treats it as
public for the look-back of a move (CR 603.10a), `hand_visibility::sync` records it shown to each other seat (`Event::Shown`),
and a move out of the hand says it left a public hand (`from_revealed_hand`). Firestorm Phoenix
makes both from its replacement effect, about "that card": its open set asks the history for the one object the Phoenix became
in a hand (CR 400.7), so no flag or record follows the card.
Island Sanctuary's islandwalk exception thus survives a later Magical Hack of the enchantment. A set the words fix as
the effect resolves ("each attacking creature doesn't untap during its controller's next untap step", Tangle;
"those creatures", Frost Breath) is an effect on each object instead:
`EffectKind::DoesntUntap`, weaker than `CantBecomeUntapped` (another untap still untaps it, CR 502.3), with
`Duration::DuringItsControllersNextUntapStep` - whoever controls it at that untap step, per the Tamiyo, the Moon Sage ruling -
or `Duration::DuringNextUntapStepOf(player)`, which applies in that player's untap step alone; both end as that untap step
does (`turn::untap_step`).

### Blocks an effect requires

A requirement to block (CR 509.1c) is one `RequiredBlock` of the question's `BlockRequirements`, one for each effect or static
ability and each creature it is about (CR 509.1c counts requirements: two Lures on a creature are two of each able blocker,
two "blocks this turn if able" on a creature two): a blocker and an attacker it must block; a blocker with no attacker, which
must block whichever attacker it blocks; or an attacker with no blocker, which must be blocked by any creature ("must be
blocked if able", obeyed once however many block it). Lure's "all creatures able to block enchanted creature do so" is a
`CardDef::block_requirements` entry (`BlockRequirement`), asked of each block the restrictions allow with the permanent as its
source (`static_rules::block_requirements`, only while a permanent with one is on the battlefield with its abilities); "this creature
must be blocked if able" is a `CardDef::must_be_blocked` entry (`MustBeBlocked`), asked of each attacker some block is allowed for,
true making one requirement with no blocker (Raphael, Ninja Destroyer); "target
creature blocks this turn if able" is a resolved effect, `EffectKind::MustBlock` (an effect, not an ability: a creature that
loses its abilities still must), one requirement per effect of a creature that may block something; provoke's "blocks this creature
this combat if able" is `EffectKind::MustBlockAttacker(attacker)` with `Duration::EndOfCombat`, one requirement naming the blocker and
that attacker, made only while the restrictions allow that block. A creature that is
tapped, can't block or may block no attacker is required nothing. Costs to block (CR 509.1d) are data in the question
(`BlockRequirements::costs`, one `BlockCost` per block and ability that taxes it), from the static abilities that make blocking
cost something (`CardDef::block_costs`, a `BlockCostRule` asked of each allowed block: Hipparion's "can't block creatures with
power 3 or greater unless you pay {1}"; `static_rules::block_costs`), and the verdict carries a declaration's total, in which
each ability is paid once for each creature whose blocks it taxes (Hipparion blocking two such creatures asks {1}; Archangel
of Tithes' "for each of those creatures" counts blocking creatures, not blocks); `most`
counts free blocks only, since no requirement is obeyed by paying (CR 509.1c). A declaration that costs something is paid as
a cost to attack's mana is (`turn::declare_paid_blocks`, `pay::executor::pay_combat_costs`: the total locked in, mana abilities, then
all of it, CR 509.1d-f), the payment naming its blockers (`RequestKind::PayCosts::blockers`); given up, it is taken back (CR
734) and asked again with `BlockRequirements::taken_back`. Only a chosen creature still controlled by the defending player
then becomes a blocking creature (CR 509.1g) - one a mana ability sacrificed while paying does not - and the attacker it was
declared blocking is blocked all the same (CR 509.1h). Camouflage's procedure, which declares and pays nothing, makes no block
that costs something. `turn::block_rules` puts the requirements, each attacker's fewest and most
blockers (`limits`), the costs and the bands in the question, and `BlockRequirements::solve` (`crates/cantrip-state/src/blocks.rs`)
finds the most of them any declaration that breaks no restriction obeys by a cut search over the blocks of the attackers a
requirement can be obeyed through, with one such declaration (`suggested`). A branch is bounded by what the creatures still
to come could obey and by what the attackers' room for blockers lets them obey, whichever is less, and the search ends once a
declaration reaches the bound - so Lured attackers that can't be blocked by more than one creature each stay quick at any
size hand play builds.

One validator judges every declaration: `BlockRequirements::judge` gives a `BlockVerdict` - `complete` (it may be declared as it
is), `issue` (why not: the creature, the words, the other creature, the CR rule, for a caption), `cost` and, when asked,
`addable`, the blocks some legal declaration extending it has, each found by `solve` with the declared blocks fixed. The core
checks every answer with it (without `addable`, a walk over the blocks), the scenario harness picks among like-named blockers
and judges refusals with it, and the host gives it to a client as the player declares (`CheckBlocks`, docs/host-protocol.md).
The web client holds any set of blocks and offers exactly what the verdict adds, and every client's declaration is settled
with the host by `GameClient.Answer`, so a new restriction, requirement or cost changes the engine alone. Not built, as no card
in content needs it: the static "blocks each combat if able" (a source of the same no-attacker requirement), "must be blocked if
able" (whose requirement already fits), "this combat" durations, a resolved effect that makes blocking cost something (War
Cadence), a cost to block other than mana, and a creature that can block additional creatures (the validator's
one-attacker-per-blocker rule, CR 509.1a).

### Banding

Banding (CR 702.22) is a core keyword, `Keyword::Banding`. Parameterized
"bands with other" abilities use `AbilityDef::BandsWithOthers` and a `BandQuality`
predicate, constructed by `cantrip_mechanics::banding::with_others`. They occupy
ordinary ability slots; there is no extra per-object state. A named quality
(legendary creatures or creatures named Wolves of the Hunt) is independent of
which permanent grants or holds the ability.

As attackers are declared (CR 508.1e, before they tap), `turn::declare_bands`
asks qualifying providers which unbanded attackers attacking the same defender
join them. `banding::selection` accepts either ordinary banding with at most
one nonbander, or a qualifying provider plus any number of creatures matching
its quality (CR 702.22c-d). A partial selection may be completed by an unused
provider. Declining forms no band. Each `Attacker` retains its band number after
ability loss (CR 702.22e); leaving combat removes it from the band (702.22f).
Blocking one member blocks every member, with restrictions judged on the
declared block alone (702.22h).

`banding::controls_assignment` moves a damage division to the other player:
ordinary banding suffices, while a parameterized ability requires a qualifying
holder and one other creature of the named quality. Unrelated members of the
combat group do not invalidate that pair (CR 702.22j-k). The controller of the
banding creatures assigns the opposing creature's damage without the usual
lethal-order or trample constraints. The active player divides first, then each
defending player (CR 510.1). The client receives the existing `DamageDivision`
and band number. Suggestions still spare a creature where possible.

`EffectKind::LoseBandsWithOthers` removes only the parameterized instances, at
its layer 6 timestamp (Shelkin Brownie). Losing ordinary banding also removes
them, even when the creature had no ordinary banding instance (CR 702.22b). Later grants work
normally; copying and losing all abilities use the ordinary ability list.

### Becoming blocked and rampage

Becoming blocked (CR 509.3c) is a transition of an attacker, `Event::BecameBlocked`, distinct from each
`Event::Blocks` relationship (CR 509.3d). Declaring several blockers records one transition for each newly blocked
attacker, including every affected member of an attacking band; the whole declaration is in state before triggers
are collected. `Game::become_blocked` performs the same transition when an effect makes an attacker blocked without
adding a blocker (Dazzling Beauty, Curtain of Light). An already blocked creature causes no further transition.
The event shares the `BLOCKS` mask bit; matchers distinguish its variant.

Rampage (CR 702.23) is a shared keyword recipe, `cantrip_mechanics::rampage::trigger::<N>(text)`. Each printed or granted
instance triggers once on the transition, counts the creatures still blocking the source as it resolves, and creates
one ordinary end-of-turn pump. Later changes to blockers do not change that bonus.

`Game::remove_from_combat` exposes the core's existing removal operation (CR 506.4): in particular, removing the last
blocker leaves an attacker blocked. `Game::become_unblocked` is the separate operation for an effect that changes that
status. It does not emit the declare-blockers `Unblocked` event: "attacks and isn't blocked" abilities do not trigger
when a later effect makes the creature unblocked (CR 509.3g). The printed False Orders / Imprison / Ydwen Efreet recipe
lives in `cantrip_mechanics::combat::remove_from_combat_and_unblock`: it consults this combat's `Blocks` history to
identify attackers that had become blocked by only the removed creature. A second blocker that left earlier still
prevents this unblocking. Removal and unblocking are separate instructions; the attackers becoming unblocked together
are one instruction. Moving through the search tree restores both the blocked flags and the transition history.

`Game::change_blocks` is the separate authority for effects assigning or changing blocking relationships. Its inputs
name creatures to remove from combat, pairs to end, and pairs to establish. Ending a pair alone preserves blocking
and blocked status. Establishing a pair expands an attacking band and records per-creature block events, with the
generic `declared` marker only when that creature becomes a blocker. A retained pair does not trigger again; removing
and reassigning a blocker does, even if the new attacker is the same. The complete graph is installed before trigger
collection. False Orders, Balduvian Warlord, General Jarkeld and Sorrow's Path need these distinctions. This mutation
does not declare blockers or apply a declaration's costs and requirements; explicit "could block" checks belong
before it, and are not supplied by this mutation API.

`Game::block_reassignment_allowed` supplies those explicit conditions at resolution. It uses the existing
`BlockRequirements` solver with every desired relationship as a required fact of the hypothetical assignment.
Changed pairs use current evasion, protection and other pair restrictions; changed blockers use current capacities,
and changed attackers use their current group limits. Band representatives satisfy automatic relationships without
using extra block allowances. Unrelated existing pairs are retained without demanding that they could still be
declared. Whole-blocker restrictions are checked, but declaration requirements, payments and untapped eligibility
are not imposed anew. The query asks no player a question and changes no state.

The shared `combat::swap_blocks` recipe reads the two cohorts and checks this authority before performing either
exchange. `combat::choose_attacker_to_block` makes the non-target resolution choice for False Orders and Balduvian
Warlord; its caller owns the preceding removal/unblocking instruction and any optional choice.

### The regular combat damage step

The quantity assigned is read by the core (`static_rules::combat_damage_of`, CR 510.1a), shared by attackers, blockers
and assignment choices. `CardDef::damage_by_absolute_power` selects creatures that assign as though negative power
were positive (CR 609.4, Loot, the Anomaly); only this combat calculation uses the unsigned magnitude, with actual
power unchanged everywhere else (CR 107.1b). A rule assigning by toughness uses toughness instead, without applying
an exception about power to it. Three things say so, as they do for "can't be sacrificed": the creature has the ability
(`Keyword::AssignsDamageByToughness`, printed or granted - backup gives Streetwise Negotiator's - so the layers decide it
and "loses all abilities" takes it in timestamp order), another permanent's static ability does
(`CardDef::damage_by_toughness`, read while that permanent has its abilities), or a resolved effect about the player does
(`EffectKind::CreaturesAssignDamageByToughness`). A rule in a `CardDef` list is its source's, found by walking the battlefield
(`static_rules::sources`), which sees a card's text and nothing granted; an ability that is about its holder alone is a
characteristic of the holder, so a grant needs no such walk.

Combat assignments themselves leave out a departed player (CR 800.4e), not merely the later damage operation.
`turn::combat_defender_present` and `combat_assignments` exclude that defender from an unblocked or blocker-free
trample assignment and from a trample division's options; remaining creatures still receive assignments normally.
Both damage steps use the same procedure.

Blocking status is independent of remaining attacker relationships (CR 509.1g, 510.1d): a creature keeps blocking when
all creatures it blocked leave combat. `GameState::blockers` holds those creatures and `blocks` holds their remaining
attacker associations. `set_blocks` starts blocking for newly assigned creatures without clearing the independent
status of other blockers. Removal from combat, regeneration, control or type changes, and combat ending clear that
status at the rules-defined time. A card asks `Query::is_blocking` (Righteousness and Rally); targeting helpers use the
same query. A blocker with no remaining attacker assigns no combat damage, but its first strike or double strike still
creates a first-strike damage step and the priority window before regular combat damage (CR 510.4). The step decision
reads the independent blockers list, even when no block associations remain. The state journal, exact state hash and
normalized loop key include blocking status; scenarios can assert `Combat.Blockers` and its count separately from
`Combat.Blocks`. Last-known relationships of a departed blocker are a separate question.

The combat state is the one truth of what is attacked. An `Attacker` names what it attacks (`target`) and its defending
player (`defending`, CR 508.5), fixed as it begins attacking. A planeswalker or battle being attacked is removed from
combat the moment the rules say (CR 506.4), and the creatures attacking it go on attacking nothing - `target` becomes
`Target::None`, `defending` stays - so they may still be blocked (by that player, `declare_blocks_of`) and, unblocked,
assign no combat damage (CR 506.4c, 510.1b): the damage step asks nothing of the permanent again, and one that is a
planeswalker again, or its first controller's again, by then is still not attacked. `ops::remove_from_combat` is the
one place combat forgets a permanent - leaving the battlefield, phasing out, regenerating while attacking or blocking,
a change of controller (`ops::write_controller`, CR 613.1b) or of a battle's protector (the state-based action of CR
704.5x-y); `ops::settle_combat` removes one that has stopped being what it is attacked as, by its card types as the layers have
them. `Attacker::attacked_as` records that - planeswalker, battle or both, as it was attacked, kept up to date while it
stays attacked (one that becomes both is attacked as both) - because CR 506.4e is about a permanent that is both as it
changes: one that was both stays while it is either (a planeswalker no longer a battle only while its protector controls
it), while one that was only a planeswalker and becomes only a battle, or the reverse, is removed (CR 506.4). It is asked
wherever control is settled - every event, every effect begun, the end of an instruction,
the state-based actions (`settle_lasting_and_control`) - and at every change with no event (`Cx::state_changed`), free
while nothing attacks or blocks. The same check removes an attacking or blocking creature that has stopped being a creature (CR
506.4: an artifact Ensoul Artifact or March of the Machines animated, once the enchantment leaves), for good, though it
be a creature again before damage; its blocks end with it, and a creature it blocked stays blocked. The two are apart
(CR 506.4d): a planeswalker creature that blocks and is attacked keeps being attacked once it is no longer a creature,
and keeps blocking once it is no longer a planeswalker. A battle still being attacked
keeps its departed protector through combat (CR 704.5x). A card asks a creature's defending player of the creature, never of what it attacks
(`Query::defending_player(attacker)`, CR 508.5): its `Attacker::defending` while it attacks, else the one recorded on
its last `Event::Attacks` - so a planeswalker that has changed controller since does not make its new controller, or
the attacking player, the defending player (Annihilator, Generous Plunderer, Greatsword of Tyr, Outland Liberator,
Robber of the Rich). `defending_player_of(state, target)` is only the core's, as a creature begins attacking.
The departed-recipient and assignment checks measured 13.86 us per decision before and 14.05 after on 128 games, in
back-to-back runs of the two builds (2026-10-24; shared-machine load, no speed claim).

CR 510.4: the regular combat damage step after a first-strike step is for the attackers and blockers that had neither first
strike nor double strike as the first-strike step began, and those that have double strike now. `Attacker::first_strike` and
`Block::first_strike` record which had one of them as that step began; a creature that loses first strike after dealing
first-strike damage deals no more, and one that gains it only afterwards deals its damage in the regular step.
The first-strike step also records `CombatFirstStrike` for battlefield creatures that have either ability then.
It is history-only, with no trigger mask and no additional per-object state. Changing a block reads that combat's
record when its old association is gone, preserving eligibility when Sorrow's Path reassigns a surviving blocker
after its attacker left. New incarnations and a later combat do not inherit the fact.

### Landwalk

Landwalk (CR 702.14) is an evasion ability, represented by exact core keywords: a landwalk of each of the seventeen
land types (CR 205.3i; `Keyword::LAND_TYPE_LANDWALKS`, `landwalk_of`; the five basic ones, `Keyword::LANDWALKS`, are
what a text change of a basic land type word moves between), a snow landwalk of each of them (`Keyword::SNOW_LANDWALKS`,
`snow_landwalk_of`), snow landwalk, nonbasic landwalk and legendary landwalk. Rime Dryad and
Legions of Lim-Dûl print snow forestwalk and snow swampwalk; Barbarian Guides gives "snow landwalk of the chosen type"
and Illusionary Presence "landwalk of the chosen type" for any land type chosen, and a snow land can have any land type
(Glittering Frost's "enchanted land is snow" on a Gate);
Zombie Musher prints snow landwalk, Desert Nomads
desertwalk, Dryad Sophisticate nonbasic landwalk, and Livonya Silone and Ayumi, the Last Visitor legendary landwalk.
`turn::can_block` reads the defending player's current lands (CR 702.14c), including their current land type,
controller and basic, snow or legendary supertypes. A non-snow Forest does not qualify for snow forestwalk; a
blocker's own landwalk never cancels the attacker's (CR 702.14d). The scan is guarded on the attacker's landwalk bits.

`Keywords::has` remains exact. `Keywords::matches` and `Keywords::for_effect` interpret an effect's named keyword
reference, including snow islandwalk when islandwalk is named (Merfolk Assassin's official ruling, 2006-10-15).
`Keywords::LANDWALKS` and `has_landwalk` cover the entire supported family for an unqualified reference. Keyword
removal expands named references; granting an ability uses only the exact supplied bits. Layer 3 changes a printed
landwalk's land type word while preserving its snow restriction (CR 612.2); grants read their source's words.

Keyword IDs remain append-only. `Keywords` is a 128-bit mask so the appended variants do not reuse existing IDs.
The copy-value layout (`Option<Copiable>`) grows from 168 to 176 bytes for that additional keyword word; rare copy
exceptions remain packed into its existing space. The raw AI observation schema is 3, with a 128-bit keyword field; postcard and typed JSON retain high bits. The
existing fixed tensor's 48 keyword features still represent only bits 0 through 47. The host protocol continues
to expose keyword text, including granted and lost variants, without a numeric-mask wire change. The Oracle build
reads the exact standalone printed landwalk phrase even when external metadata tags it only as “Landwalk”; a
reference or grant in another ability does not give its source landwalk.

### Can't attack unless, and can't attack you

A static ability that keeps a creature from attacking (CR 508.1c) - "this creature can't attack unless ...", or "can't
attack" a given player, planeswalker or battle - is a `CardDef::attack_rules` entry (`AttackRule`, `fn(q, asker, creature,
at)`), the counterpart of `block_rules` (CR 509.1b), which "can't block unless ..." is and which is asked of a pair the same
way. It is asked of each attack: the creature and each player, planeswalker or battle it could attack, with the `Asker` of
the permanent that has it, so "you" is `asker.controller` as it is for an attack cost (`AttackCostRule`) or cap
(`AttackLimitRule`). A rule that does not care what is attacked ignores `at` (Patchwork Beastie's delirium, Moat, Ensnaring
Bridge; Sea Serpent's and Dandân's "unless defending player controls an Island" too, in a duel); one that does names it:
Storm, Windrider's "creatures with flying can't attack you" and Blazing Archon's "creatures can't attack you" refuse an attack
on their controller and leave that player's planeswalkers and battles open (CR 506.2, 508.1b), Sandwurm Convergence's and the
Vows' "... can't attack you or planeswalkers you control" refuse both
(`cantrip_mechanics::statics::attacks_you_or_your_planeswalker`). `static_rules::attacks_barred` asks the permanents on the
battlefield that have one and have not lost their abilities (CR 613.1f) - collected once, and nothing more is done on a board
with none - of each eligible creature and each target, as attackers are declared (`turn::declare_attackers`). A creature
refused every attack is not offered as an attacker, so no seat can declare it, and the host lists "Can't attack." with its
granted abilities while that holds (`Game::attack_rules_allow`, over what its controller could attack now). The rest are
`AttackRules::barred`, the attacks one creature is forbidden: `judge` refuses a declaration with one (508.1c), an attack
forbidden obeys no requirement, so the most a declaration must obey (508.1d) counts only the attacks left - a goaded flier
under Storm attacks Storm's controller's planeswalker, and must where it can - and `addable`, `solve` and the assignment
under caps never offer or choose one; the brute-force tests in `cantrip_state::attacks` check all of it against every
declaration there is, with and without forbidden attacks. The host fills the prompt's `Forbidden` pairs with them, which the
clients already read (`AttacksFor`, the tactical bot, "Attack with all"), and the AI's ask carries them (`barred`) to mask
those attacks. It is judged as attackers are declared: an attacking creature whose condition fails later, or that gains
flying, stays attacking what it attacks (CR 506.4, Patchwork Beastie's ruling). A resolved restriction enters the same `barred` through `EffectKind::CantAttackPlayer`: a fixed creature and player,
optionally that player's current planeswalkers (Promise of Loyalty). It is a rule, survives losing abilities and
changing control, and never restricts battles. `Duration::WhileCounter` permanently removes it when the last vow
counter is removed; readding a counter cannot restart an ended duration (CR 611.2b). The canonical Chronomantic Escape
reader uses `LastingRuleKind::CantAttackYou` for an open set of creatures and the fixed player alone (CR 611.2c). A creature's
own "this creature can't attack", granted with "gains" (CR 113.1a: Johan's "Johan gains 'Johan can't attack' until end of
combat"), is `Keyword::CantAttack`, read off its characteristics as the eligible attackers are found, so "loses all abilities"
takes it (CR 613.1f); "it can't attack this turn" is `EffectKind::CantAttack`, which outlasts its abilities. The benchmark, three runs alternating with origin/main on a shared machine (2026-10-29): 15.10, 14.83, 14.73 us per
decision after against 14.39, 15.32, 14.49 us before - lost in the noise, as nothing new runs while no permanent restricts
attacking.

### Attacking as though it didn't have defender

A creature with defender can't attack (CR 702.3b). "Can attack as though it didn't have defender" is a permission about
that one rule (CR 609.4): the creature keeps defender for every other purpose (a "target creature with defender" may still
choose it), and nothing else that stops an attack is lifted - tapped, summoning sick (CR 508.1a), an effect saying it can't
attack (CR 508.1c). `static_rules::may_attack_despite_defender` is the one place it is asked, of a creature and one thing it
could attack (a player, planeswalker or battle, CR 508.1b), by the declaration of attackers (`turn::declare_attackers`, last
among the checks, so only of a creature that could otherwise attack) and by the host (`Game::attackable_despite_defender`):
a resolved effect about the creature (`EffectKind::CanAttackDespiteDefender`, Assault Formation's {G} ability), which permits
every attack, or a static ability of a permanent on the battlefield with its abilities (`CardDef::attacks_despite_defender`,
an `AttackDespiteDefenderRule` asked of the creature and the attack: Demon Wall's "as long as this creature has a counter on
it", of every attack; Rolling Stones' "Wall creatures", High Alert's and Ghalta's "creatures you control", Animate Wall's
"enchanted Wall" and Skyclave Sentinel's "as long as it has a +1/+1 counter" are the same rule; Weathered Sentinels' "players
who attacked you during their last turn" names those players alone, not their planeswalkers or battles). A creature with
defender is offered as an attacker when some attack is permitted, and every attack no permission names is barred
(`AttackRules::barred`), so a requirement ("attacks each combat if able", goad) counts only the permitted attacks as ones
it is able to make (CR 508.1d). It is judged as attackers are declared: a creature whose permission ends after it attacks
stays attacking (CR 506.4). The host lists "Can attack as though it didn't have defender" with the creature's granted
abilities while it applies to everything its controller could attack (with the effect's duration), and "Can attack Bot2 as
though it didn't have defender" naming them where it applies to only some; the tactical bot reads the first where it
guesses who can attack. The benchmark is unchanged within the noise (2026-12-07, the permission asked per defender, on a
loaded machine: 26.52 us before and 26.97 us after per decision).

### Rad counters

Rad counters (CR 122.1i, 729) are a player's counters like poison, energy and experience (`Player::rad`, `PlayerCounter::Rad`):
given through the put path (`Game::give_rad`, and `give_rad_together` for "each player gets N", one simultaneous placement -
`cantrip_mechanics::rad::each_player_gets`), so the replacements of counters put on a player, "can't get counters",
proliferate and `Event::PlayerCountersPut` apply to them as to the others; taken off with `Game::remove_player_counters`. Their
inherent triggered ability has no source and is controlled by the active player (CR 729.1, an exception to CR 113.8): the
rules' own `intrinsic::RADIATION`, found by `designations::inherent_triggers` at `StepBegan { PrecombatMain }` (only the
first main phase of a turn, CR 505.1a) when the active player has a rad counter, and asked again as it resolves (its
intervening "if", CR 603.4). It mills through `Game::mill`, so mill replacements (The Water Crystal) and triggers see it, and
counts the nonland cards among those the mill returns - the ones in a graveyard or, by a replacement, in exile (CR
701.17c) - losing that much life at once and removing that many rad counters, at most those there are. The check is one
comparison of the active player's count at the beginning of each precombat main phase. The engine has no shared team turns,
so the ruling's one trigger for each player of the active team does not arise. The host sends rad counters among a player's
named counters (`PlayerSummaryView::counters`, "rad"), which the client draws beside the life total; the dump key is
`BotN.Rad`.

### Speed

Speed (CR 702.179) is `Player::speed`, `None` until something sets it (CR 702.179b). Start your engines! is
`CardDef::start_your_engines`, a static ability read by a state-based action (CR 704.5aa, `speed::engines_start`): a player
with no speed who controls such a permanent that has not lost its abilities gets speed 1, so gaining control of one counts
and losing it changes nothing (the rulings). The player's inherent triggered ability (CR 702.179d) has no source: it is the
rules' own, `intrinsic::SPEED_UP`, queued from `ops::change_life` when an opponent of the active player loses life and the
active player's speed is below 4, from an object in no zone as the monarch's are (`designations::queue`). "Only once each
turn" is asked of the history: the turn's `Event::Triggered` records of that ability (only the active player's can trigger in
a turn). "If your speed is less than 4" is its intervening "if" (CR 603.4). `Game::increase_speed` raises speed, never past 4
(CR 702.179c, e; the release notes), and `Game::reduce_speed(player, amount, minimum)` lowers it, never below `minimum` (only a
card's effect does, e.g. Spikeshell Harrier's "can't reduce their speed below 1"; a player with no speed has none to reduce);
each change records `Event::SpeedChanged`. Effects read it with
`cantrip_mechanics::start_your_engines::{speed, has_max_speed}` (0 for none, CR 702.179f); "Max speed — [ability]" is
`max_speed::max_speed(text)`, a layer-6 static granting the card's `delayed[0]` while its controller has speed 4
(CR 702.178a), so below that the permanent has no such ability at all. A max speed ability granting one that works from
another zone (CR 702.178b) waits for a card. The host sends `PlayerSummaryView::speed` and the client draws "Speed N" or "Max
speed" beside the life total. The benchmark is unchanged within the noise (2026-10-16, a very busy machine, alternating
with the build before: 13.54, 22.13, 16.20, 18.59 us before and 12.16, 22.53, 14.30, 13.31 us after).

### Cases and the solved designation; suspect

Solved (CR 720.3b) is a designation, `Marks::solved`: no ability and no copiable value, so a permanent that becomes a copy of
a solved Case is not solved, a solved Case that becomes a copy of another Case stays solved, and a Case that leaves and
returns is a new object without it (CR 400.7). `Game::solve` (CR 720.3a) gives it to a permanent on the battlefield that
lacks it and records `Event::Solved`; `Query::is_solved` reads it, and a static ability of the layers reads it off its source's
row. `cantrip_mechanics::solved` is every Case's two keyword abilities (CR 702.169): `to_solve(condition, text)` is "At the
beginning of your end step, if [condition] and this Case is not solved, this Case becomes solved", both halves an intervening
"if" (CR 603.4); a "Solved" triggered ability is `solved::triggered`, which triggers only if the Case is solved
(`TriggeredDef::only_if`, asked with the trigger event and never again, CR 702.169c); an activated one is `solved::ability`
("Activate only if this Case is solved", CR 702.169d); a static one of play rules is `solved::play_rules(&[..])`, a
`PlayRule::While` ("as long as", CR 702.169b) that every reader of play rules walks through (`permissions::each_play_rule`). The
host greys a Case's "To solve" line once it is solved and its "Solved" line while it is not, and says SOLVED on the card.

Suspect (CR 701.60) is `Game::suspect`: an `EffectKind::Suspected` on the permanent until it leaves the battlefield, read as
the designation (`Query::is_suspected`), whose layer-6 grant is menace and "This creature can't block" (CR 701.60c) at the
effect's timestamp, so "loses all abilities" later takes them while the creature stays suspected (the rulings). A suspected
permanent is not suspected again (CR 701.60d). `Event::Suspected` is recorded. Nothing yet ends the designation early ("is no
longer suspected"): no card in content says so.

"You may look at the top card of your library any time" (CR 401.2) is `PlayRule::LookAtLibraryTop` (Bolas's Citadel, Mystic
Forge, a solved Case of the Locked Hothouse): the host shows that card to its player (`Game::may_look_at_library_top`).
### The Ring tempts you

"The Ring tempts you" (CR 701.54) is a keyword action, `cantrip_mechanics::the_ring` (`the_ring_tempts_you`, `tempts`): the
player gets an emblem named The Ring if they have none (CR 701.54c, `the_ring::THE_RING`, registered once in every table
`cantrip_cards::all` makes), chooses a creature they control with the shared choice of cards (`choose::select`, asked even when there is one
and not when there is none), and the core's `Game::the_ring_tempts` (`designations::ring_tempts`) does the rest. Ring-bearer
is a designation (CR 701.54b), `Marks::ring_bearer`: no ability and no copiable value, so a copy of a Ring-bearer is not
one; it ends as another creature becomes that player's Ring-bearer (a phased-out one included), as another player gains
control of it (layer 2's write of the controller clears it, for good), or as it leaves the battlefield (CR 400.7). So a
permanent that has it is always its controller's: `Query::is_ring_bearer`, and "your Ring-bearer" (CR 701.54e) is
`Query::ring_bearer(player)`. Two events are recorded: `Event::RingBearerChosen` (even for the creature that already was) and
then `Event::RingTempted` (with the creature chosen, or none - the Ring tempts a player who controls no creature too, CR
701.54d); `the_ring::RING_TEMPTS_YOU` and `YOU_CHOOSE_A_RING_BEARER` trigger on them. How many times the Ring has tempted a
player is the history's count of the second (`History::times_ring_tempted`), never a counter: the Ring's abilities past the
first are triggered abilities that ask it as their event happens (the Ring has them only from that many temptations on, and the
count never falls), Frodo's "two or more times this game" asks it, and the host greys the lines of the Ring's text it has not
gained. The Ring's first ability is a layer-4 static ability ("legendary") and a blocking rule (`CardDef::block_rules`), which
are asked of emblems in the command zone as of permanents (CR 114.4, `turn::blocking_rule_sources`). The host says
RING-BEARER on the creature (`ObjectView::ring_bearer`); the dump writes `BotN.Battlefield.<Name>.RingBearer` and
`BotN.RingTempted`.

### Soulbond and pairing

Soulbond (CR 702.95) is two triggered abilities, `cantrip_mechanics::soulbond` (`SOULBOND`, a card's `abilities`): "when this
creature enters" and "whenever another creature you control enters", each with its intervening "if" (both unpaired and
yours, CR 603.4), each asking up to one creature to pair with as it resolves (`Purpose::Pair`; none is no pair). The pair
itself is the core's: `GameState::pairs`, a journalled list kept apart from the object rows (empty in a game where nothing is
paired, so free), made only by `Game::pair` (`pairing::pair`: two unpaired creatures on the battlefield under the soulbond
ability's controller's control, CR 702.95c-d) and read with `Query::paired_with` (also on `LayerQuery`, for "as long as
this creature is paired" statics over `soulbond::each_of_the_pair`). A pair is broken the moment CR 702.95e says, not at the
state-based actions: another player gaining control of either is layer 2's write of the controller (`ops::write_controller`,
as the Ring-bearer's), for good; one that stops being a creature, leaves the battlefield or phases out (CR 702.26f) is found
where combat is settled for the same changes (`pairing::settle` beside `ops::settle_combat`, at every event, every effect
begun and every change with no event), so a creature that stops being one partway through a resolution is unpaired before
the resolution reads on. The host gives each creature of a pair the other (`ObjectView::paired_with`), the page writes
"Paired with ..." over its art, and the dump writes `BotN.Battlefield.<Name>.PairedWith`.

### Preparation

Prepared (CR 723.1) is a designation, `Obj::prepared`, given and removed by core procedures (`Game::become_prepared` /
`become_unprepared`, CR 723.3a-c). Becoming prepared creates a copy of the permanent's prepare spell in exile, linked to it
by `Obj::prepared_from`: its controller may cast that copy, and it is exempt from ceasing to exist (CR 704.5e), for as long
as the link lasts. Becoming unprepared, or phasing out, severs the link of the old copy for good (`ops::expire_prepared_copies`,
CR 723.3c, 611.2b, 702.26f) without ending it in the middle of an effect: the next state-based check ends it, and becoming
prepared again or phasing in prepared before then creates a fresh copy and never revives the old one.

Casting the copy consumes the preparation (CR 723.3c, 601.2i). The copy's old object keeps its `prepared_from` link
through the shared casting procedure; its permanent remains prepared throughout announcement and payment, and after the
as-cast observations and the completed cast record the live original permanent loses preparation, before cast triggers
are collected. Cancelling reverts the whole announcement, including the mana abilities but those that may not be
(see "Taking back an illegal action"). A copy cast by a stolen permanent's
current controller is controlled by its caster (CR 601.2a), not its exile zone's owner.

### Graveyard order

A graveyard is kept in order (CR 404.2), and "if an effect or rule puts two or more cards into the same graveyard at the
same time, the owner of those cards may arrange them in any order" (CR 404.3). Every simultaneous move goes through
`ops::move_together`, so that is where it is asked (`arrange_graveyards`), whatever the cause - a mill, a discard, a
destruction, a state-based action, "put the rest into your graveyard" - and no card can put cards in together without it:
card code has no verb that orders a graveyard. Once the cards have arrived, in the order the move listed them, each owner
with two or more of them, in APNAP order (CR 101.4), is asked with the ordering question the library's ends use, a
`DistributeCards` with one destination, `DestinationKind::GraveyardOrder`, the cards listed top first (the host shows it as
an ordered graveyard pile); they are rearranged as answered before the move is announced. A token or a copy of a card
ceases to exist there (CR 111.7, 704.5d-e) and is not among them. A card's own question with a graveyard destination
(surveil's, Underrealm Lich's) chooses which cards go, not their order.

It is asked only while the order can be told apart: while some object of the game - in any zone, outside the game
included, or a copy - is a card whose text reads a graveyard's order (`CardDef::reads_graveyard_order`: Corpse Dance,
Shallow Grave; `cantrip-cards/tests/graveyard_order_matches_oracle.rs` holds it to the Oracle text). That is a guard on the
game state, every object row the game has had, not on the card table: without such an object nothing that can happen in
the game distinguishes one order of those cards from another, so the order they arrived in is as good as any the owner
could choose, as several effects that each prevent all of some damage are not ordered (CR 616.1, `replace::prevents_all`).
The question is the rules' own (`Cx::ask_rule`): a run that reaches it unanswered goes on with the order they arrived in and
is replayed with the answer. The bots answer it as they answer any placement, in one pass over the cards.

A library's order always matters, so the same rule for a library (CR 401.4) is asked without such a guard where the move
itself puts the cards there: two or more cards a replacement effect puts on the same end of a library in place of another
zone in one move (Library of Leng's discards, `ops::arrange_redirected_into_libraries`) are ordered by their owner, in
APNAP order, with a `DistributeCards` of one `LibraryTop` or `LibraryBottom` destination, top first; they take the places
they arrived at. A move asked for into a library is ordered by the instruction that makes it (`put_into_library`, the
mechanics' `library::ask_library_order`), a merged permanent's cards by CR 731.3a. A replacement that shuffles a card into
its library (Darksteel Colossus, an Omen) shuffles once every card of the move has arrived, and the library is randomized
except the cards the same move put in a certain position in it - on its top or bottom, by a replacement or by the move's
own instruction - which keep their end (CR 701.24g: Darksteel Colossus shuffled in while Gravebane Zombie goes on top;
`ops::shuffle_except_placed`), whatever order the move listed its cards in. Those cards are then ordered by their owner as
above, the question naming only them. The library is randomized once, in seat order among libraries, however many effects
shuffle it, but each effect's shuffle is its own event: two Colossi shuffled in together are two `Shuffled` records, and
what triggers on a shuffle triggers twice (CR 701.24f). A scenario shows what a shuffle did with `[Shuffles] Reverse`
or `Keep` (`Rng::fixed_shuffles`), never by where a random shuffle happened to put a card.

### Cards outside the game

Outside the game is not a zone (CR 400.11), but the cards a player owns outside it - in a match, their sideboard (CR 100.4,
400.11a), whose owner is the player who started the game with it there (CR 108.3b) - are what "a card you own from outside
the game" chooses among, so the state keeps them as objects in a per-player `ZoneKind::Sideboard` (`Zone::sideboard(p)`),
dealt from `Setup::sideboards`. Nothing walks it but what brings a card in (CR 400.11c): `Query::outside_the_game(p)` lists
it, and `Game::bring_into_hand` moves cards from it to their owners' hands (CR 400.11b), each a new object with a
`ZoneChange` from the sideboard, in the game until it ends. Only its owner may look at it: it is a hidden zone, and the host
shows its contents to that seat alone (a `ZoneKindView::Sideboard` zone per seat, the other seat told only the count). A
Limited sideboard also holds any number of basic lands (Magic Tournament Rules, and North Wind Avatar's ruling):
`Setup::basic_lands_outside` names the event's basics, each sideboard gets one of each, and one brought in is replaced
there by another (`GameState::outside_supply`, fixed at the deal). The server sends each seat's sideboard with its deck, and
the Limited events (`BoosterPod`, `DraftPod`) the five basics; a card the engine does not have refuses the deal, in the
sideboard as in the deck. `cantrip_mechanics::outside::may_put_card_into_hand` is North Wind Avatar's and Death Wish's "you may
put a card you own from outside the game into your hand", asked as `Purpose::PutIntoHand` over the sideboard's cards, which
the client captions as coming from outside the game. Not built, because no card in content needs them: a revealed fetch of
a quality (Burning Wish, Living Wish, Karn, the Great Creator), learn (CR 701.48: a Lesson card from outside the game,
revealed, `Subtype::Lesson`, which would bring it in with this same verb), and casting from outside the game (Spawnsire of
Ulamog). A companion is below. The
benchmark is unchanged within the noise (2026-10-16, alternating: 57.4 (an outlier), 12.06, 14.10 us before and 13.87,
12.45, 11.12 us after).

### Companion

Companion (CR 702.139) is a keyword ability that functions outside the game. A card with it declares its condition,
`CardDef::companion`, a `CompanionCondition` over the `StartingDeck` (its cards and the format's minimum deck size, CR
702.139b), and a test (`companion_matches_oracle`) holds every card whose text has a "Companion -" line to declaring one;
what several conditions say alike is `cantrip_mechanics::companion` (`each_permanent_card`: Lurrus of the Dream-Den, Zirda,
the Dawnwaker). The player's choice to reveal a companion (CR 103.2b) is made at deck building: a deck names its companion
(`Setup::companions`), dealt into the sideboard beside the rest, and the server refuses a deck whose companion has no
companion or whose condition the deck does not fulfil (`DeckValidation`, asking the host's `Companions`, which runs the
card's own condition through `eligible_companions`). `Game::new` judges the condition against the library as dealt and keeps
the companion to reveal (`Player::companion_to_reveal`); once the starting player is known (CR 103.1) the opening reveals each
in turn order (`turn::reveal_companions`): `Player::companion` and an `Event::Revealed`, nothing asked of anyone, so no question
or its absence says anything of a sideboard. One whose condition the deck does not fulfil is a sideboard card, unrevealed. The
revealed card stays outside the game, and every seat sees it there (`revealed_companion`, `visibility::observable`). Once
during the game, with priority in a main phase of their turn and the stack empty, its owner may pay {3} and put it into their
hand (`ActionKind::TakeCompanion`, CR 116.2g): a special action, no ability, so nothing that changes or forbids activations
touches it and mana for abilities only can't pay it; offered only where the {3} can be paid, and only while the revealed card
is still outside the game - once it is in the game it is a new object (CR 400.7), so the action is had once, and a card a wish
fetched instead is no longer there to take. It is brought in by `bring_into_hand` (CR 400.11b) and stays (CR 702.139c). The
format's minimum deck size, which Yorion, Sky Nomad's condition names, is `GameState::minimum_deck_size`, which the server says
outright (`Setup::minimum_deck_size`, the host's `MinimumDeckSize`): sixty in Constructed, forty in Limited or the event's own,
a hundred in Commander (CR 100.2a-b), and none in Freeform - the default format, with no deck size restriction at all (a deck of
no cards is a Freeform deck), so Yorion's "twenty cards more than the minimum" is twenty there. The server checks every deck against its table's format before dealing it, and each
game of a match after sideboarding (`DeckRules`, shared with the deck editor, and `DeckValidation`).

The benchmark is unchanged within the noise (2026-10-23, four alternating rounds, engine answering: 9.50, 9.53, 9.37, 9.20 us per decision before and 9.48, 9.32, 9.23, 9.28 us
after).

### Commander games

`Setup::commander` selects Commander rules for a game and `Setup::commanders` gives each seat's designated commander cards
separately from its library. They begin in the shared command zone marked as commanders; the library remains an ordinary
deck. Scenario scripts use `[Format] Commander` and `[BotN Commander]` to exercise this setup. Commander deck construction
and color identity remain the server/deck-editor's responsibility; in-game Commander rules belong to the engine.

### Power/toughness counters

Every P/T counter is named separately in `counter_kinds!`, with its own stable number, Oracle name, scenario token, and
signed `(power, toughness)` deltas (CR 122.1a). `CounterKind::POWER_TOUGHNESS` contains only those rows: an ordinary
named counter has no intrinsic P/T effect. Armor Thrull's +1/+2, Clockwork Avian's +1/+0, Essence Flare's -0/-1, and
Spirit Shackle's -0/-2 all use the same layer rule. Adding a named counter still requires only its ordinary table row.
The additional printed P/T kinds are appended after existing ids; none of those ids changes.

`layers::counters` adds each kind's count times its deltas in layer 7c (CR 613.4c), after base-setting effects and before
switching power and toughness. The calculation sums unlike counters at a wider integer width before clamping to the
engine's stored P/T width, so large opposite modifiers can offset without an intermediate wrap or clamp. Counters
continue to apply after abilities are lost and to creature cards in zones other than the battlefield. An artifact or
Vehicle's counters do not modify it while it is not a creature, and begin applying when it becomes one.

Unlike counters remain different kinds even if their P/T changes cancel numerically. Only the +1/+1 and -1/-1 pair
annihilates as a state-based action (CR 704.5q); +2/+2 and -2/-2 counters remain for costs, removal, and proliferate.
The existing counter put/remove paths, event records, journal, replacement effects, and layer-cache invalidation are
shared by the new kinds. `Obj::has_counters` caches whether the private counter array is nonempty; only the existing
put/remove/clear paths maintain it, avoiding a scan of every kind on each layer query. The flag follows the array
through the journal. Focused native regressions cover each printed delta, mixed counters, animation, ability loss,
base-setting and switching, graveyard cards, numerical boundaries, annihilation, and undo/redo.

### Keyword counters

A keyword counter gives its permanent the keyword it is named for (CR 122.1b): flying, first strike, double strike,
deathtouch, decayed, haste, hexproof, indestructible, lifelink, menace, reach, shadow, trample and vigilance
(`CounterKind::KEYWORDS`). The ability is a layer-6 effect (CR 613.1f) with the timestamp of its counters: each counter
gets one as it is put on, and every counter of its kind already there gets the same (CR 613.7c). `counters::put_together`
stamps the kind (`GameState::counter_stamps`, written only when a keyword counter is put on a permanent, and empty in
nearly every game); a kind the permanent entered with has the permanent's own timestamp. `layers::keyword_counters` puts
each kind the object has among its layer-6 effects as "gains [keyword]" at that timestamp, so "loses all abilities" takes
the keyword of a counter put on before it and not of one put on after (Abigale, Eloquent First-Year's ruling), and a
second counter of the kind put on after the loss gives the keyword back to them all. Counters of one kind give the
keyword once. Decayed (CR 702.147a) is a core keyword for this reason: the blocking rule reads its "can't block", and
the layers give an object that has decayed once layer 6 is done the rules' triggered ability (`intrinsic::DECAYED`:
"when this creature attacks, sacrifice it at end of combat", a delayed trigger at the next end of combat step), whether
the keyword is printed, granted or a counter's. Suspend (CR 702.62a) is a core keyword the same way: printed (a card's
`CardDef::suspend`, which holds its number and cost) or gained (Delay, Epochrasite), the layers give an object that has it
suspend's upkeep and last-counter abilities (`intrinsic::SUSPEND_UPKEEP`, `SUSPEND_CAST`), which function in exile with
their intervening "if"s as conditions (CR 603.4), so "suspended" (CR 702.62b) is the object's, not its card's. Not built, because no card in content needs them: exalted counters
(exalted is a triggered ability each card prints, `triggers::EXALTED`), counters of a keyword's variants ("hexproof from
white", CR 122.1b), and keyword counters on a card in a zone other than the battlefield. Adding ten counter kinds made
every object 20 bytes larger (the dense counter array); the benchmark measured 6.12-6.56 us per decision before and
6.28-7.12 us after, alternating the two builds on a busy machine (2026-10-16), and as much with the layer-6 work turned
off, so the cost is the larger row.

### Merged permanents and mutate

A mutate card's way is `WayKind::Mutate` (`cantrip_mechanics::mutate::way`): cast for it, the card is its mutating face
(`cantrip_api::mutating_face`, registered by every card table after its card, as the prototyped face is), the card itself
with `CardDef::mutating`, whose one target is `intrinsic::MUTATE_TARGET`, "a non-Human creature with the same owner as this
spell" (CR 702.140a); the spell has the face as its copiable values, so a copy of it is mutating too (CR 707.10). As it
resolves (`resolve`, `merge`): with its target illegal it is its card again and enters (CR 702.140b, 608.3b); with it legal
its controller chooses over or under (`Label::Mutate`), it leaves the stack - its row followed to the permanent by `became`, so
what modifies the spell modifies the permanent (CR 702.140f) - and merges, recorded as `Event::Mutated` (CR 702.140d,
`mutate::THIS_MUTATES`, `mutate::times_mutated`). Nothing enters.

A merged permanent (CR 731) is the row it was (CR 731.2c): its own card stays its card. What else represents it is its `Merge`
(`GameState::merges`, append-only, journalled, named by `GameState::merged_objects`): its own face and token-ness, its own card's face-down
values while a face-up card lies over it (CR 731.2e), and each `MergedPart` - card, face, token (a copy of a spell is one,
CR 707.10f), over or under, its timestamp, and the copiable values just below it. A merge is a copiable effect at its timestamp
(CR 731.2a): `GameState::rechain_merged` works the copy chain out again whenever a merge is made, a component turns (CR
731.2i, `merge::turn_components`) or a copy effect below a merge ends (`effect_remove`). Each merge applies over the values just
below it: on top, the part's values and every ability of what was below; under, what was below and every ability of the part
(the release notes: "if a creature that's a copy of another creature mutates, the characteristics it gains from mutating apply
after applying the copy effect"); a later copy effect replaces it all. The result is `Obj::copy`, the topmost values with
`Copiable::merged` naming the other components' values in `GameState::merged_sources` - copiable, so a copy of a merged
permanent has every ability and is one object of one card. The layers add those values' abilities, keywords, protections,
toxic and riot to the topmost's in layer 1 (`layers::merged_abilities`, CR 702.140e). Every rule a card lists beside its abilities is
read off every definition the object has (`CardTable::texts`): static abilities (`layers::statics_of`), replacement and
prevention effects (`replace::source_texts`, a printed effect's index counting through them all), cost changes, play, trigger,
activation, attack, block, untap and turn rules, each named by the card it is printed on and asked with that card's link
(`CardTable::texts_linked`, `component_link`; the layers' `LayerQuery::text_of`, a cost change's `merge::AsText`), so a component
under another reads what its own card chose and exiled and gives what its own card lists. A merged permanent is a token only while its
topmost component is (CR 731.2d), and no double-faced permanent (CR 731.2i: `copiable_values` gives no faces).

Leaving the battlefield (`ops::move_together`, `merge::components`): one permanent leaves, its topmost component's new object the
permanent's own move (`Event::ZoneChange` from the battlefield, which "dies" and "leaves" see once), and each other component
arrives in the same zone as a new object of its own, recorded as a `ZoneChange` with `part` set, from `Zone::GONE`, with the
permanent as `old`: what triggers on a card put into a zone sees each, what asks where a card came from asks
`Event::moved_from` (the battlefield, for a part), and what triggers on a permanent leaving sees one (the release notes: "one
creature died, three cards were put into the graveyard"). A token permanent's card components go where a replacement effect for
cards alone would send them (CR 731.3e). Into a library, the owner orders them, unrevealed (CR 731.3a,
`merge::arrange_in_library`); into a graveyard, with the other cards arriving (CR 404.3); face down, each is revealed (CR 708.9).
The move returns every new object, the components' after the moves asked for, and `Query::became_all` / `found_all_after_move`
find them all from the permanent (CR 731.3c), read from the history. Not built, as nothing the engine has can reach them: turning
a permanent face down (CR 731.2f, 731.2j: no card does), flip cards (CR 731.2h), and the relative timestamp order of exiled
components (CR 731.3b), which nothing in exile reads.

Meld (CR 701.42, 713.1) is built on the same merge. A meld card's `CardDef::meld` names its counterpart and the pair's combined back face, a `CardDef` registered in the card table by itself so it can be named (CR 201.4e), and never a back face (`back`): a meld card is no double-faced card (CR 713.1), so neither it nor the melded permanent is one to what asks (`Query::double_faced`), nor is a token copy of either, and it can't transform or convert (CR 713.1c). `Game::meld` (`ops::meld`) checks that the two objects are the two cards of one pair - no token, no copy of a card (CR 701.42b-c) - and puts the first onto the battlefield entering as the combined face (`Entering::copy`, so its own "enters" replacements are that face's, CR 614.12) with `Entering::melded` naming the second. As the first arrives (CR 713.6) `merge::meld_with` makes the second a `MergedPart` with `melded` set - no object any more, followed to the permanent by `became` (CR 400.7) - and gives the permanent a `Merge` whose own face is the combined face, recorded as `Event::Melded` after the one zone change. The permanent has only that face's characteristics (CR 713.5c), and its mana value is the sum of its two cards' front faces' (`mana_value_of`), while it has them - and as it is judged before it enters, too. Leaving, it is a merged permanent leaving: one permanent, two cards (CR 713.8). The host shows the meld card, not either card, while nothing is placed over it.

### Speculative resolution

"Counter target spell if it would destroy a land you control" (Equinox) asks what a stack object would do if it resolved
now (CR 608.2), as it is and wherever it is on the stack. `Query::speculate_resolution` (`cantrip_api::speculate`, and
`speculate_settled`; the core in `cantrip-rules/src/speculate.rs`) answers it by resolving the object for real on a hidden
copy (`Game::hypothetical`), with the engine's own runs: a `Resolve` frame for the object goes on top of the copy's agenda,
over a sentinel frame waiting on a question no one answers, so `Game::run` stops once the resolution is done - before
state-based actions and before triggered abilities are put on the stack (CR 704.3, 603.3), where the resolution ends - and
`Game::answer` gives it its answers, replayed as a frame's run replays them. Each way it can go is a branch: each legal
answer to each question (`mana::yields::answers_to_try`, shared with the mana-capability judge and checked by `validate::check`)
and each chance outcome (`mana::yields::HypotheticalChance`, also shared; an operation is known by its place in its frame's run,
so a run redone meets the outcomes it had). Each branch is played from the copy's start, the copy rolled back to it by its
journal between branches. A branch played to the end is an outcome, handed to the caller's visitor, whose `Break` ends the
search; a part-way branch the caller's `settled` says is decided ("a land has been destroyed") is visited in place of every
outcome below it.

What the search does not tell apart it does not try: a shuffle chooses only the places of its new order that a record or a
question after it names (every way of learning a hidden card is an event), the rest left as they were, and a branch that
reads another place is played again choosing it; the order an owner arranges cards put into a graveyard together (CR
404.3) is asked only where the resolving object reads it; and a payment met again in the same position, after the same
answers before it began, with the same pool as a set, is not followed twice (the order mana abilities were activated in).
The search is depth first, each question's answers tried in the order it offers them (a choice of cards: none first, then
each set by the cards' places, each in every order), and a question's answers are produced lot by lot as the search
reaches them - sixteen, then as many again as all before - so a visitor that breaks off early pays only for what it
reached. The work is bounded (KI-179), counting the runs played and the answers given, never the answers not reached.

Nothing reaches the game: the copy is the only thing played on and is thrown away; its questions are asked of no one and
its records are its own; its chance comes from no generator; and the reads of the past its runs make are counted for the
game's run under way as one. Nothing runs unless a card asks, so an ordinary game pays nothing for it.

### Legal moves as a first-class output

Every pending request comes with its legal answers enumerated, cheaply and in a stable order. The client's prompt
and the AI's move list are the same data.

### Regeneration prohibitions and static regeneration

A resolved “can't be regenerated” uses `EffectKind::CantBeRegenerated` on the
permanent; a printed static rule uses `CardDef::regeneration_bans`. A rule granted
as an ability uses `granted_regeneration_ban`, in the granting card's `delayed`
table, and the usual `EffectKind::AddAbility`. Its holder supplies the source and
controller. Layer 6 determines whether the granted ability remains: losing it
ends its prohibition, while a later grant functions again. These are rules about
regeneration, not a prohibition on casting, activating or resolving effects that
create shields (CR 701.19c). Incinerate, Hurr Jackal and Bone Shaman use the same
native prohibition check, whether destruction comes from an effect or a lethal
or deathtouch state-based action.

A static ability can replace destruction with regeneration directly (Clergy of
the Holy Nimbus, CR 701.19b). `ZoneChange::regenerated` requests that outcome;
`regeneration_shield` records only that the core's shield replacement applied.
The move regenerates either kind, but consumes a shield only for that second
case. Before considering further replacements, the core rejects a regeneration
request barred by either a continuous rule or one-shot no-regeneration
destruction. This leaves the original destruction available to other applicable
replacements, including shield counters. Proposals are judged before any
simultaneous moves, so destroying a prohibition's source with its affected
creatures does not lift it for that destruction event.

## Interfaces

**The server.** `cantrip-host` implements the `IRulesHost` protocol as a sidecar (JSON lines over stdio,
[host-protocol.md](host-protocol.md)), so `GameSession`, events, the Discord bot and the web client do not depend on
the engine's language. The server finds the binary under `target/` when it runs from the repository, or by
`CANTRIP_NATIVE_HOST`. Calling the engine in-process through FFI is possible later if the sidecar shows up in
profiles; for human play it will not. The same requests are served in a web page by `cantrip-wasm`, the engine built for
WebAssembly, which answers them byte for byte as the sidecar does ([engine-in-the-browser.md](engine-in-the-browser.md));
both serve `cantrip_host::serve`.

**Python (step 6).** `cantrip-py` exposes batches of games to a training loop: create N games, step them with a batch
of answers, branch, and encode each game's state for a seat into tensors. It encodes a redacted view, with hidden
cards masked or filled in from a belief model, never the true hidden state.

**Scenarios.** `cantrip-script` runs the `.cantrip` corpus in `scenarios/`; `cargo test` makes one test per file in
`scenarios/` (its build script lists the folder; nothing is registered). A scenario whose decks name a card the
engine does not have yet is skipped; one that can run must pass.

## Correctness

- **Phased-out source information (CR 113.7a, 608.2h, 702.15c, 702.26b,d,g).** Before any permanent in a simultaneous
  phase-out changes status, its complete characteristics, controller and text words are captured in the existing
  LKI arena. The phasing status links that row, not the object's zone-change identity. Rules queries and damage source
  quality/controller checks use it while the source is absent; projected characteristics and layer queries remain
  current. Phasing in clears the status/link and recomputes current effects; each later phase-out takes a fresh snapshot.
  The game-log tree journals the link/row and loop canonicalization hashes its contents, not its arena index.
- **The scenarios are the reference.** A card is done when it is exact and its scenarios pass; a scenario that is
  wrong by the rules is fixed, with the rule.
- **`CANTRIP_VERIFY=1`** runs the engine's own consistency checks while it plays; `tools\test.cmd` sets it.
- **Seeds are not swept.** Positions come from scenarios (CLAUDE.md); random self-play is fuzzing, kept separate.

## Performance

The C# engine measured 261 us and 380 KB allocated per decision on one thread, scaling to only 4.5x across 16 cores,
0.8 ms for a deep copy and 25-93 ms to branch at a prompt by replay; 58% of its time was the deep copy per
zone-change batch and 28% the layer recompute. The targets set then: 10 us per decision, no allocation per step,
14x on 16 cores, a 10 us copy.

`cargo run --release -p cantrip-bench -- --games 128` measures the engine on the same games every run ("engine
answering ... us per decision", one thread). The spike
(nineteen cards, no features) answered in 1.95 us. With every card and every rules feature it is **5.06 us** per
decision (2026-10-15), 5.90 us after ending the turn (CR 725) and the exact cleanup step (2026-10-16, 5.99 us before); 6.03-6.45 us after mana
restricted to abilities of [type] sources (CR 106.6), against 6.08-6.14 us before on the same, noisy, machine. Costs that depend
on the targets (CR 601.2c, 601.2f) and hexproof from a quality (CR 702.11d), 2026-10-16, three runs alternating with
origin/main: 5.80, 6.03, 5.83 us before and 5.95, 5.89, 5.82 us after (5.89 mean both). Craft's materials as a cost (CR 702.167a): 5.65-5.94 us against 5.52-6.24 us before, interleaved on a busy machine. The enduring story's look at the board as each event happens (CR 702.195c, 2026-10-16) measured 6.15-6.55 us against 6.01-6.37 us before, alternating the two builds. Stack items record each target's slot (`StackItem::spec_of`, 16 bytes more per stack item): 5.92-6.42 us (best 5.92) against 5.87-5.99 us (best 5.87) before (2026-10-16). The solved designation, suspect and the play-rule walk (`each_play_rule`), alternating with the build before them: 6.38, 6.83, 6.33 us against 6.36, 6.50, 6.08 us (2026-10-16, a busy machine). Damage redirection and damage that stays (CR 614.1a, 616.1, 514.2), seven runs alternating with origin/main on a busy machine: best 6.46 us against 6.36 us before, medians lost in the noise (2026-10-16). Static abilities reading the event history (the log handed to every layers entry point, CR 611.3a), six runs alternating with the build before on a busy machine: best 6.43 us against 6.34 us before, medians 7.0 and 8.1 us (2026-10-16). Static "loses all abilities", "blocked by at most one creature" and "can't attack unless" (CR 613.1f, 509.1b, 508.1c), alternating with the build before on a machine shared with other builds (2026-10-16): 14.72, 27.31, 10.57, 28.13 us after against 14.53, 25.60, 11.08, 147.72 us before - lost in the noise, as nothing new runs while no card with such an ability is on the battlefield. Blight in activated abilities, counters removed from among permanents and permanents' permissions to cast from exile (CR 701.68a, 118.3, 601.3), alternating with main on a machine shared with other builds (2026-10-16): 11.20, 10.97, 10.05, 15.58 us after against 10.91, 11.32 us before - lost in the noise. Ways given to cards in a hand (a lookup of granted ways for each card in hand), life and special actions in cost changes, sacrifice-any-number and `move_together`'s check for an object named twice (CR 118.9, 118.8, 116.2k, 601.2f), three back-to-back pairs against main on a machine shared with about twenty agents' builds (2026-10-17): 10.71, 14.05, 13.69 us after against 10.83, 20.86, 14.08 us before - no cost that the noise shows. Counters put by an effect
apart from a cost's or a turn-based action's, loyalty costs through the counter replacements and costs a counter ban makes
unpayable, with "can't lose life" (CR 614.1a, 606.4, 118.3, 119.8: the two changes measured together), against the build before on
a shared machine (2026-10-17): 10.88, 10.60, 12.39 us after against 10.56, 10.91 us before - lost in the noise. The last six feature landings had taken it from 6.93 to 7.5-7.8 us; a sampling profile found
the cost in the layers, not in the new features' own code:

- `chars()` rebuilt a card's printed values for every object on every question, and scanned the battlefield for
  static-ability sources on every call. Printed characteristics are now made once per card, and the source list once
  per position (the epoch cache). 7.76 -> 5.34 us.
- The journal is never dropped (the game-log tree keeps it) and an `Undo` was as large as an `Obj` (296 bytes); the
  big rows are boxed in it (192 bytes), 5.30 -> 5.06 us. The frame entries stay inline: boxing them too measured
  slower.

Left on the profile: `chars()` is still about a fifth of the time, mostly the 170-byte `Chars` copied out per call
(callers that read one field could borrow the printed values instead); `mana_ability_options`, `castable` and
`available` call it per permanent per priority pass; the journal's `Vec<Undo>` regrowth (a chunked journal) and
`Frame` clones (184 bytes with heap parts) are the next costs; `Obj` is 288 bytes, 112 of them a `Copiable` that
nearly every object leaves empty. A game allocates about 13 MB, because the path's journal is kept; per-field undo
would shrink it.

## Plan

1. **Measure the C# engine.** Done (the numbers above).
2. **Spike.** Done: nineteen cards passed all 49 of their scenarios at 1.95 us per decision, 143 times faster than
   the C# engine, and the spike chose re-run-with-recorded-answers for card code.
3. **The rest of the rules bricks** and
4. **the cards,** together. Done (October 2026): feature agents built one rules area each and ported the cards
   waiting on it; card agents ported cards with the core closed to them and reported what it lacked. Every card in
   content is ported.
5. **Switch the server** to the engine behind `IRulesHost`. Done; the C# engine is deleted.
6. **Python bindings and the AI work.** Next.

Cost reductions by colored mana (`CostDelta::less_mana`, CR 118.7) take off the cost's plain symbols of that color and
then generic mana. A reduction by hybrid mana is split by the payer as it is applied (CR 118.7e, `announce_reduction`,
`Label::ReduceAs`, `Label::ReduceGeneric`): one half of each of its hybrid and {2/C} symbols, and the advice tries every
split (`change_any`). A colored reduction that meets a two-color hybrid symbol of the cost (CR 118.7c: more of that color than
the plain symbols take) asks how that symbol is announced (CR 601.2b, `announce_hybrids`, `Label::PayHybridAs`): as the
color the reduction takes, it comes off; as its other half, it is paid and the reduction takes generic mana. Asked once
the targets are, since a reduction may read them; the advice tries every announcement (`announcements`,
`change_any`). {2/C} and Phyrexian symbols are announced before the cost changes (`announce_twobrids`,
`announce_life`); the advice tries the announcements of them a reduction meets too (as {2}, generic mana a reduction
takes off; as the color, colored mana). A hybrid Phyrexian symbol ({G/U/P}, CR 107.4f; `ManaCost::hybrid_phyrexian`,
counted by the rules' ten pairs, `HYBRID_PHYREXIAN`) is announced with the Phyrexian ones (`Label::PayLifeHybrid`, after
the single-color ones); one not paid with life becomes the two-color hybrid symbol of its colors, whose half is chosen
as any hybrid symbol's is - as the mana pays it, or announced where a reduction meets it. Its life counts in
`Event::PaidPhyrexianLife` with the rest. The advice pays as many Phyrexian symbols of either kind with life as the life
total covers, trying each choice of which where it covers some but not all (`phyrexian_with_life`).

Life a cost pays is judged as it is paid, after the mana abilities' window and the cost's other parts (CR 601.2g-h): a
Phyrexian symbol's is only announced (601.2b), so before a window every symbol may be announced for life whatever may be
paid then (`announce_life_for`, its advice within the life payable now), and the payment refuses what is then not allowed
and takes the action back (`rest_payable`, the `SpellPayment::Life` step). The offer counts, where the life payable now
falls short, what could be paid by then (`life_by_payment` for Phyrexian symbols, `life_payable_fed` for printed life): a
mana ability that may gain life (`ManaFeed::opaque`; `mana_may_gain_life` rules it out by running its effect on
the advice copy), or one whose cost or the cost's own that takes a permanent off the
battlefield (`ManaFeed::leaves`, `takes_a_permanent`), which may take away a ban on paying life or a life total that can't
change (Platinum Emperion sacrificed to Phyrexian Altar) - but not a life total a resolved effect keeps from changing for
a time (`life_fixed`: Teferi's Protection), which nothing in the window ends, so no life is announced or offered then. A
step that pays life while something stops it now rests on
every permanent (`life_footprint`), so a sacrifice in the same cost is ordered by the payer. A cost paid as a spell
resolves, its window over, is announced within the life left.

A total cost is the mana cost plus every additional cost and increase (CR 601.2f), and every such sum is one function,
`ManaCost::plus` (a kicker's, a splice's, an additional cost's, a mode's, `Cost::and`, `Cost::total_mana`), every
multiple one, `ManaCost::times` (a multikicker kicked `n` times, escalate, squad, replicate, cumulative upkeep). Both
destructure the whole struct, so a field added to `ManaCost` does not compile until it is added and multiplied too. A
cost's two-color and {C/x} hybrid symbols are `Hybrids`: a 32-bit count of each of the fifteen kinds (`HYBRID`, CR 107.4
order), kept in the order the kinds first came so a printed cost reads, pays and is asked about as it always was
(Leyline of the Guildpact's {G/W}{G/U}{B/G}{R/G}); its words (`Debug`, which a label's name carries) are the six slots it
once was wherever it has six or fewer. Zethi, Arcane Blademaster's multikicker {W/U} kicked any number of times is that
many symbols. Only the byte counts - {X} symbols and hybrid Phyrexian ones of a pair - can be passed by `times`, which then
answers `None` and the announcement is taken back: never a cheaper total (KI-181).

A reduction that "reduces only the amount of colored mana you pay" (Morophon, Bard Class, Edgewalker, Ragemonger, the
Defilers: `CostDelta::less_colored`) takes up to its count of each color off that color's mana of the total cost and
nothing else - never generic mana, so what the cost lacks of a color is lost - and meets a symbol announced as its color
like any colored reduction. CR 601.2f lets the player order reductions; only against a colored reduction that spills into
generic mana (Avatar Aang, Eluge) does the order matter. Where the orders lock in different totals the cast asks which
(`announce_order`, `Label::ReductionOrder`; default the cheapest, the colored-only reductions first), once every other
reduction the cast makes is known (harmonize, a sacrifice or an exile for each, emerge's sacrifice), so each option names
the total it locks in; and the advice tries every order (`order_losses`: every interleaving, not only the two ends).

Known gaps:

- Power-up abilities are not yet a class other cards can name ("power-up abilities of other creatures you control cost
  {3} less", "whenever you activate a power-up ability"): Hulk, Gamma Goliath, Marvel Boy, Kang, Advancing the Spirit
  and Quinjet Technician wait on it.
- The web client cannot name colorless mana for a sacrificed land that could also produce a color (KI-114).
- Serving a scenario's handed-over position to the web client, to look at or play on from, went with the C# engine
  and is not rebuilt.
- Web-slinging cards that wait: Spider-UK ("if two or more creatures entered the battlefield under your control this
  turn") needs the controller a creature entered under, which the history cannot answer once control has changed (no
  event records a change of control); Arachne, Psionic Weaver needs a card type chosen as it enters (`Entering` has a
  color, a subtype, a player, a name, odd or even, no card type) and a prompt for it; Peter Parker // Amazing
  Spider-Man's back face grants web-slinging to the legendary spells its controller casts, a way a permanent gives to
  cards in hand (`GrantedWay::from` the hand), as Tannuk, Steadfast Second gives warp.
- `web_slinging::way` is a way from the hand (`ZoneKind::Hand`), like every printed alternative cost. Cast from
  elsewhere at priority by a permission or the card's own say-so, a hand way is offered too (`castable`'s `elsewhere`;
  Spider-Sense from the graveyard under Yawgmoth's Will is a scenario, and sneak's instant-speed way likewise), unless its
  text names the hand (`WayDef::only_from`: warp, CR 702.185a, so a warped card is cast from exile for its mana cost); a cast
  made while an effect resolves paying its costs is offered the card's own ways open from where it is too (`Label::Way`).
- Mandatory costs to attack are mana only: one that asks for life (Sivitri, Dragon Master's +1), a Phyrexian symbol paid
  with life (Norn's Annex), tapping or sacrificing is not built, nor anything that changes a cost to attack. Optional costs
  to attack are enlist and exert (above). `TriggeredDef::attack_condition` limits choosing the optional cost
  (CR 508.1g), independently of the linked trigger: Combat Celebrant queries this turn's `Exerted` history
  for its exact object. `Event::Exerted` records every exertion, including activated costs and repeats;
  exert's active untap prohibitions keep one bit per exerting player and expire in that player's next
  untap step (CR 701.43a-b), including surviving phased-out objects: phasing preserves identity
  and timed effects continue to expire (CR 702.26d,f). Only that exerting player's bit is cleared.
  A mana part would further extend `AttackOption`.
- No scenario reaches Questing Beast's unpreventable damage, Emrakul's extra turn on cast, or Tamiyo's -7 emblem.
- Several permanents one effect puts
  onto the battlefield enter together (`ops::put_onto_battlefield`, `Game::put_all_onto_battlefield*`: Show and Tell,
  Redshift's exhaust, Ghost Vacuum), each judged by its entering replacements against the battlefield as it was (CR 614.12)
  and each seeing the others enter (CR 603.6a). Cloaking or manifesting several cards from a single library is one at a time,
  as the rules say (CR 701.58e, 701.40e); cloaking cards from anywhere else (a hand, a face-down exile pile) puts them onto
  the battlefield together (`cloak::cloak`).
- Rooms (CR 709.5) are built: `Marks::doors` holds the unlocked designations, `layers::doors` gives a Room on the
  battlefield the name, mana cost and abilities of its unlocked doors (a copy effect's "except its name is X" keeps its
  name, CR 707.9b: the rule takes away only the halves' names), and the unlock special action (CR 709.5e, 116.2m) is given
  once layer 6 is done, one per locked door, as turning a face-down permanent face up is (`layers::unlock_actions`,
  `intrinsic::UNLOCK_LEFT`/`UNLOCK_RIGHT`, cost read off the door), so an effect that takes all abilities (Humility over
  an Opalescence-animated Room) does not take it. `Event::DoorUnlocked` is what "when you unlock this door" listens for.
  An unlocked door's rules text is the permanent's (CR 709.5): `CardTable::texts` walks each unlocked door right after
  the Room's own card, so a door's static abilities (Porcelain Gallery, Lecture Hall), its play rules (Steaming Sauna's
  "You have no maximum hand size") and every standing rule a card lists apply while it is unlocked, at the Room's
  timestamp (CR 613.7a), and a locked door's do not. A Room spell's permanent enters with the cast door unlocked
  (CR 709.5d, `ops::spell_door`), and so does the token a copy of a Room spell becomes (CR 707.10f), its copiable values the
  whole card's with the exceptions the spell had (`resolve_copy_as_token`): the door is the token's as it is made
  (`ops::HandedOn`), so it is judged as it enters with that door's name, mana value and abilities (CR 614.12), and
  the unlock is recorded with its entry. A token an effect creates as a copy of a Room has both doors locked. Not yet: what
  the walk can't give a door (`CardDef::door_unsupported`: a characteristic-defining, ability-removing or land-type static,
  replacement effects, an enters rule, among others; the card table refuses one).

## Open questions

- **Checkpoints:** how often the live game keeps a full state checkpoint, so that resuming or jumping far through the
  tree does not replay from the root.
- **What a step is for search:** whether the engine exposes plan-level moves (a whole combat) or only primitive
  answers, with plans built above it.
- **Multiplayer:** the rules are written for two players today, and multiplayer (CR 800) must not be designed out.
- **Determinism across machines:** the same results on every platform the server and training run on, which rules
  out depending on hash map iteration order or unordered floating point.

### X in activated mana abilities

A mana activation announces its own X, including the amount removed by
`pay::source::REMOVE_X_COUNTERS` (`remove_any_number_of_counters`). The cost removes exactly that many
counters before its effect resolves immediately. The source's casting X remains
independent (CR 107.3k, 602.2b, 605.3a). `Query::mana_ability_x` reads the
activation's value after sacrifice or exile; a nested mana activation temporarily
replaces it and restores the outer value on return or suspension.

`x_is_mana_amount` declares that positive X only changes the amount or number of
mana colors chosen. Production queries ignore cost payability (CR 106.7) and
retain zero, one, and multiple-mana outcomes, including Damping Sphere's
replacement at two mana. Color questions use chunks of at most 255 while the
mana amount keeps its full width; Wizard's Rockets no longer truncates X.


### Snow-source mana and {S} (CR 107.4h)

`ManaCost::snow` counts {S} separately from generic and the six mana types. Icehide Troll and Rime Transfusion
use the same requirement; Snow-Covered Island and Snow-Covered Mountain produce ordinary blue/red mana whose
source has the snow supertype. The source's current characteristics (or LKI for a sacrificed source) are captured
when mana is produced, as `SourceKind::Snow` in `ManaFrom::kinds` ("Where mana came from"). Spending never consults the now-live source to reconstruct that quality.
Replacement production retains the original producer's quality; a triggered mana ability has its own source.
Nested activation costs preserve the enclosing source and are included in the staged availability flow.

The existing mana flow has a snow-only demand and independently tagged supplies. Generic reductions, convoke,
delve and improvise do not pay {S}. Explicit AssignMana options identify both the captured quality (`snow`) and
whether that unit pays {S} (`pay_snow`), alongside its ordinary mana type, source and spending restriction.
The shared script payment planner uses the same exact matching to avoid consuming a snow unit needed elsewhere.
`Spend: {U} Snow for {S}` selects it explicitly. Undo, cancellation and goto retain the journaled quality.
`ManaSpent::kinds` says whether the record's mana came from a snow source (each record is all snow or none), and
its `ManaTally` counts each kind in 32 bits. `History::mana_from_spent_to_cast(spell, SourceKind::Snow)` sums the snow
records' mana (Blood on the Snow).

The host exposes snow pool chips and both allocation choices, including restricted snow mana. Protocol 230
carries Snow/PaySnow flags and RemainingSnow. Raw observation schema 7 includes snow pool, cost, and option
fields. Its per-type snow pool sums independently stored `u32` restricted pools using a wider local
intermediate and caps the observed value at `u32::MAX`. Encoded schema 4 retains the tensor dimensions
and assigns player cells 25–30, game cell 31 and option cells 29–30 to snow. Snow payment windows use
the existing Option/Act factoring; ordinary payment factoring remains AutoPay.

Exact known schema-2 production graphs use `LegacySnowInputV2`, and the exact known prior schema-3 layout
uses `LegacyCostInputV3`. Their adapters mask features and categories absent from those layouts by token
kind. Model manifests, weights and saved references retain their original provenance; acceptance depends
on the schema and encoder hash, not a retag. These adapters do not claim that older policies were trained
for snow strategy.

### Combined blocked-card foundation

Snow mana, bounded number choices, final counter-placement limits, Aura graveyard identity and independent
acquired abilities share one local foundation. Its native damage and X channels are `u32`, permanent counter
and power/toughness channels are `i32`, and life totals and changes are `i32`. Wider local arithmetic is used
where needed before returning to those bounds. Layout guards and the event limit apply to the composed
engine; isolated-feature measurements are not a combined memory budget.

The composed protocol is 230, with computed wire shape `FDFD567263987444`. Raw observation schema 7 and
encoded schema 4 include the composed cost-payment and blocking features; the non-snow payload is compared
with the historical schema-2 byte golden using its historical header. The number-choice and snow-allocation
controls use the same protocol.

A copy that permits new targets chooses them before it is placed on the stack (CR 707.10c). The shared retarget procedure keeps each original occurrence on an empty answer, even if that object has left or become illegal; a different target is judged under the item's controller and the completed target set is checked together (CR 115.7d-e). Modes, target counts and divisions stay as copied. An invalid final set leaves the item unchanged and is offered again. The host names the occurrence without offering the stale target as a candidate; protocol 230 tells the client that the empty answer means “Keep current target.” The question about an activated or triggered ability on the stack names that ability by its serial (`RequestKind::ChooseTarget::ability`), not only its source, which two abilities on the stack may share and which may have left (CR 113.7a); the host sends it as the prompt's `Ability`, the handle of its stack entry. A copy whose targets are chosen as it is made names none, being on no stack yet, and its question's words say the targets are the copy's.

### Additional phases

The core schedules additional phases by CR 500.8: a group is inserted in printed order directly after an individual
current or future phase; a later group at the same anchor goes first. Ordinary turns use the normal step transition
without an allocated schedule. The first insertion materialises the current and remaining phases in
GameState::phase_schedule, journalled for Game::goto undo/redo. Whole phases run their usual steps and turn-based
actions; PhaseSpec::Only creates the containing phase and skips its other steps (CR 500.10). An upkeep-only
beginning phase therefore neither untaps nor draws. A whole additional beginning phase does untap and draw but does
not start another turn or reset land plays. Main phases after the first are postcombat main phases (CR 505.1a).

Game::add_phases accepts the current phase, a main-phase ordinal (CR 505.1b), or an individual phase identity.
Returned identities support DelayedWhen::PhaseStep, such as World at War's "at the beginning of that combat".
Game::add_combat_phase uses the same schedule. Combat boundaries expire combat-duration effects and mana before
the next phase; ending the turn discards the remaining phase schedule and proceeds to cleanup.

## Commander designation and fixed color identity (CR 903)

`Setup::commanders` supplies the physical cards designated by each owner before the game. Its outer vector is empty
for ordinary games. Otherwise setup puts those cards face up in the shared command zone before shuffling the remaining
libraries and dealing, and starts each player at 40 life (CR 903.6–903.7). `Outside::commanders`, native `NewGame` seat
`Commanders`, and C# `RulesSeat.Commanders` expose this to real callers. They are separate from the remaining `Deck`.
The caller validates format legality, commander eligibility and pairing, as it already validates other deck formats;
short deterministic scenarios exercise runtime rules without claiming legal tournament decklists.

Designation is physical-card metadata, never a name, subtype, zone test or copiable characteristic (CR 903.3).
`Obj::commander` carries the setup root through new objects; merged components carry their own roots. Query exposes
`is_commander`, `commander_roots`, `commanders(owner)` (current objects in every zone), and
`commander_color_identity(owner)` (the fixed union, `None` without a commander, `Some(NONE)` for a colorless one).
Oracle generation includes colored cost/text symbols outside reminder text, color indicators, color-defining text,
both faces and alternative characteristics (CR 903.4). Current colors, copying, face-down status, control changes and
zone changes do not recompute identity. Arcane Signet and Command Tower use the same printed identity clause;
Commander's Sphere and the mana portion of Path of Ancestry also consume it. Command Beacon can filter the current
owned designations to command; Collective Override can test designated permanents controlled on the battlefield.
Their card packets remain separate.

Command casts use the ordinary casting routes and timing. Additional tax is computed from prior command-zone
`SpellCast` records for the same physical root and caster, before reductions (CR 903.8); hand casts do not add tax.
Hand/library return is ordered as a replacement effect, repeatable after another replacement changes the destination
(CR 903.9b). Merged noncommander components keep that original destination (903.9c). The verbs that put objects into a hand
or a library answer with those that arrived (614.6), which a text naming the zone counts ("put into your hand this way").
"That many", and a "returned this way" that names no zone, count every object the instruction moved wherever it ended up,
such a commander too (the rulings of Settle the Wreckage, 2026-06-29, Glimpse of Tomorrow and Flood of Tears):
`effects::moved_this_way` in `cantrip-mechanics`. "If you do" asks only whether the action was chosen or begun (118.12) and
reads neither. Graveyard/exile return is an owner
choice at the first subsequent state-based check, after the whole resolving spell completes (903.9a), with APNAP
choices and simultaneous moves. A checkpoint event records that opportunity, including a decline. Combat damage
records freeze each physical commander root at the actual damage event, then history totals the 21-damage loss
separately per commander and victim (903.10a); prevention and loss-prevention remain the ordinary core procedures.
Ordinary outside-game selectors return no cards in Commander (903.11); the companion special action keeps its explicit
rules permission, and starting-deck companion conditions include designated commanders (702.139b).

This API supplies ordinary Commander gameplay and Commander Draft's identical gameplay rules (903.13g), not the
Brawl options. Deck construction is not engine-enforced. Pregame chosen-color commanders (903.4b) and meld cards are
not currently implemented in the card registry and require their own rules/card support before they can be dealt;
this change does not invent a color choice or meld behavior for them.

### Simultaneous untaps

`Game::untap_together` owns simultaneous untapping (CR 502.3, 608.2c, 701.26b). It selects eligible
live battlefield objects, their prohibitions and intrinsic stun replacements from the pre-event state,
then writes all tap states and counter removals before expiring durations or settling control.
A restriction source untapping or losing a stun counter in that event cannot enable another recipient.
Duplicate object IDs describe one untap. Single-object untaps use the same procedure. Optional untap-step
choices and the active player's exert prohibitions are collected before the simultaneous operation.

The shared recipes for Combat Celebrant and Ahn-Crop Champion, Own the Day and World at War,
untapping legal targets, and untapping all controlled lands call that authority. The recipes still
select their own printed sets; simultaneous legality and replacement timing belong to the core.

### Becoming tapped and assigning combat damage as replaceable events; a face-down cast by an effect

Illusionary Mask's "if the creature that spell becomes as it resolves has not been turned face up and would assign or deal
damage, be dealt damage, or become tapped, instead it's turned face up and ..." (CR 614.1) is three lasting replacement effects
(`EffectKind::Replacement`) of three kinds, each leaving its event as it is and turning the creature up as it applies
(`GrantedReplacementDef::turns_face_up`, CR 614.6), so whatever else would modify the same event is ordered with it (CR 616.1):

- **Damage** is `Proposal::Damage`, as it was.
- **Becoming tapped** (CR 701.26a) is `Proposal::Tap` (`ReplacementKind::Tap`), met in `ops::tap_quietly`, which every tap
  goes through - a cost's {T}, convoke, crew, an attack declaration (CR 508.1f), an effect - before the permanent is tapped and
  before anything is announced. No static ability replaces a tap, so only lasting effects are looked for, and none in a game
  with no lasting effect: the tap's one guard is `GameState::effects` being empty, the rest `#[cold]` (`replace::tap`).
- **Assigning combat damage** (CR 510.1) is `Proposal::CombatDamageAssignment`. With such an effect in the game
  (`replace::lasting_replaces`, a scan of the lasting effects once a damage step) the step is taken announcement by
  announcement (`turn::combat_damage_announced_in_turn`, `#[cold]`): each attacker that would assign damage (CR 510.1a-c) meets
  the effects, the attackers' divisions are asked and fixed, then each blocker that would assign meets them, and the blockers'
  are asked - so an attacker divides its damage among the blockers as they were before any of them turned up (a trampler's
  lethal damage for a face-down 2/2 is 2), and each creature assigns as it is once turned up. Without one, the step is as it
  always was.

The cast is `Game::cast_face_down_during_resolution` (CR 708.4, 608.2g): the card cast face down by `WAY_FACE_DOWN` with no way
of its own, as the 2/2 of CR 708.2a with no text, name, subtypes or mana cost (`intrinsic::MORPHED`, whose morph action a
face-down permanent that would have morph face up has, CR 702.37e), judged as that face-down spell (`could_cast_face_down_
during_resolution`). The effects are made about the spell and carried onto the permanent it becomes as it resolves
(`GrantedReplacementDef::becomes`, `ops::carry_effects`, CR 608.3); "has not been turned face up" is asked of the history
(`Event::TurnedFaceUp`). "Mana spent on {X}" that "could pay" a mana cost is `Query::mana_could_pay`, the payment's own flow
(`Demand::of`), with Phyrexian symbols paid by their color and monocolored hybrid either way, and a bound on how many of the mana
it may use: where an increase made the Mask's ability cost more, no part of the mana spent is told apart as X's, and a card
qualifies if at most X of it, in any combination, could pay its mana cost (owner ruling 2026-11-27) - a payment spends one unit
for each symbol and generic mana, so the bound is on what the cost asks. Each `Event::ManaSpent` is all snow mana or none
(`record_spent`), so {S} reads back by type.

### Blocking exceptions for landwalk (CR 609.4)

`CardDef::landwalk_exceptions` names the landwalk abilities ignored for a particular
blocker/attacker pair. Great Wall, Deadfall and Staff of the Ages use this same
rules hook. The declaration's existing live blocking-rule sources supply it;
loss of abilities and phasing therefore remove the exception, and copies retain
it. The exception changes only the local landwalk test: it never edits the
attacker's keywords or lifts flying, protection or other blocking restrictions.
Named basic-landwalk references include their snow counterparts, consistently
with the engine's other ability references. The source's `Asker` carries the
controller and linked component for card predicates and text changes.


### An ability's explicit activators

CR 602.2 permissions belong to `ActivatedDef::activators`, set by
`.activated_by` or `.any_player_may_activate`. The permission callback reads the
source's controller and a separate candidate player; the activated ability's
condition, costs, stack controller and effect use the actual activator. Regular
and mana activation, payment-window options and affordability share that
authority. Per-definition metadata is checked on live texts, with acquired
abilities supplied by the layers; unrelated opposing permanents need no
characteristics calculation. Permission changes no timing, cost or activation
limit, never allows sacrificing an opponent's permanent, and never lets it pay
convoke/improvise. The source's own {T} uses its controller's summoning sickness.

### Step-bound lifetimes

The core owns CR 500.4 step deadlines. `UntilNextStepOf` expires before the step's
beginning triggers; `UntilEndOfNextStepOf` changes to `EndOfStep` when it begins.
The latter expires before the following step, including an early turn/combat
end, and settles control before that step's triggers. Skipped steps do nothing.
A play permission's `UntilYourNextStep` uses the same start boundary. Counted
`DuringControllersNextUntapSteps` durations consume future untap steps in
parallel, under the affected object's current controller, even when it is
already untapped. These are journalled duration transitions, never card-owned
counts of past events. Numeric representation and observation dimensions do not
change.

### Explicit unspent-mana loss

`Game::empty_mana_pool` uses the existing state emptying authority at its longest
intrinsic lifetime, ignoring static rules that keep mana only at step/phase
boundaries. It clears ordinary/restricted pools and their duration, source and
snow provenance together, and returns the lost types within native per-type
bounds. It is separate from producing/doubling mana and from asking a player
to activate a land's mana abilities. All state changes are journalled.

### A mana ability an effect has a player activate

"[Player] activates a mana ability of [a permanent]" during a resolution (CR 117.2e, 605.3a) is
`Game::activate_a_mana_ability_of(player, source, of)`: one activation, of one of the permanents `of`
names, asked as `RequestKind::ActivateManaAbility` - the mana abilities of those permanents that can be
activated now (`mana_ability_options` in the payment window: no priority, so no activate-only-as-an-instant
ability, CR 602.5e), with no declining - and made by `pay::window::activate_mana`, so its whole cost is paid
(a mana cost with the usual payment, mana abilities allowed, CR 605.3a) and its tapping for mana triggers
and is replaced (CR 106.12). A given-up or failed activation is taken back (`takeback::take_back`, CR 734.1)
and asked again; one refused with nothing asked is not offered again. It returns the permanent activated,
or none when nothing can be. Which permanents, how many times and what follows are the card's: Drain
Power's file loops over the lands its target controlled as it began (CR 608.2h), asking the history which
have had a mana ability activated since, until none still owed can be. The client takes the question as a
priority's mana abilities (`ActivateManaAbilityPromptMessage`, protocol 247); the AI player observes it as
a priority offering only those options, so no trained model's input changes. Benchmark (`cantrip-bench
--games 128`, "engine answering", 2026-11-27, main 07f0e179 against the change, alternating on a loaded shared
machine): 21.50/21.89, 22.04/21.28 us - within the noise.

### Static characteristic effects with an extended lifetime

`StaticDef::lingers_until_end_of_turn` marks the first printed part, a layer-4 one (the builder refuses any other), of a static characteristic effect whose text expressly continues after its source leaves (Titania’s Song; CR 611.3a). Later parts use the existing `continues()` relationship (CR 613.6). These are distinct lifetimes: `continues()` alone does not extend an effect beyond its source.

Immediately before an actual simultaneous departure, the layers identify the first part at its original stage, before that entry applies. A source that lost its text before that stage contributes nothing; a first part that starts before ability loss in layer6 retains its later parts. The existing journaled continuous-effect list keeps the printed definition, linked context, acquisition identity and original timestamp until cleanup. It evaluates the current affected objects on every pass, including later arrivals and an initially empty affected set. It never snapshots that set or preserves unrelated abilities of the departed source. Copies and merged text retain the definition they actually had. Prospective entry projects the surviving effect before excluding simultaneously departing sources. Phasing is not a departure.

The existing epoch-derived static-source cache guards departure work on a live source with this lifetime and notes the retained parts’ layer and ability-loss interests. Ordinary games allocate no extra list; there is no new per-object field or persistent game-state collection. Retained effects are journaled and expire through the existing end-of-turn cleanup.

### Typed triggered-keyword families

The cumulative-upkeep factory tags its `TriggeredDef` with a compact
`KeywordFamily` (Balduvian Shaman's "doesn't have cumulative upkeep"). Queries inspect current layered ability references;
labels and callback identity are never classifiers. Shared factories also tag
instances granted from a card's delayed list. An Oracle-consistency test holds
all implemented printed keywords to those tags. No historical counts or
per-object family collections are stored.
### Random discard as a cost

A discard at random is a part (`pay::chosen::DISCARD_AT_RANDOM`, `discard_cards_at_random(n)`), whose
`Does::last` schedules it after all nonrandom costs (CR 601.2h), and whose `What::Random` has the core select
exact distinct cards with the recorded random-choice authority rather than asking the payer. The special-action path separates
ordinary and random discards for the same ordering. Random discards cannot
feed an earlier nonrandom graveyard cost. Selection, discard and typed payment
receipts use the existing journal, movement and cost infrastructure.

### World intervals and state-based actions

World permanents obey CR 704.5k. Their current continuous world-supertype interval
has its own journalled `Obj::world_since` timestamp: ordinary layer timestamps
can change while a permanent remains World. Acquisitions in a simultaneous batch
share a value. The state-based action keeps the unique newest interval, or puts
all Worlds into their owners' graveyards if newest is tied. World age is
preserved through phasing and refreshed after actually losing and regaining the
supertype. The interval's relative order and ties are included in canonical loop
identity; absolute timestamp magnitudes are not, nor is the interval of a
permanent that has left, which no rule reads.

Synchronization follows whole instructions, ungrouped characteristics changes
and recorded event batches. History-sensitive type-layer abilities are
recalculated after history changes. Synchronization is skipped unless a World
could be involved: a permanent or emblem with a World interval, one whose text
is a World card's, or one whose static ability can make something a World
(`StaticDef::makes_world`, which the layers check in debug builds). Nothing is
cached: the guard reads those objects as it is asked, after every event, as
`library_visibility::sync` does, and inspects game objects rather than asking
whether the global card table contains any World.

### Captured group departures

`DelayedWhen::AnyOfObjectsLeaves` watches the real object identities in a delayed ability's existing members span
(CR 603.7b-e, 603.10a). A battlefield departure of any member triggers it once with no event-specific payload; the
trigger uses the normal stack and retains its creating source, controller, text and captured members. Independent
creations remain independent. Stangg uses this fixed-outcome procedure (Mechtitan Core, not yet implemented, prints the same) for the token group an
instruction creates, including additional tokens made by replacement effects. Simultaneous matches have the same
outcome; this mode does not expose an event choice or implement general event-specific delayed-trigger selection.

### Cumulative-upkeep mana

Cumulative upkeep pays through `Game::may_pay_cumulative_upkeep`, used by the shared keyword procedure (CR 702.24a). Its immutable payment purpose passes through resolving-cost advice, mana assignment and payment; a nested mana ability pays its activation cost with its own activation purpose (CR 605.3a). The restricted pool, provenance and journal are unchanged.
