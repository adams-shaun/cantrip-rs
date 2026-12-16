# The native host protocol

`cantrip-native-host` (`crates/cantrip-host`) is one process per server, holding any number of games.
`Cantrip.Server` talks to it over stdin and stdout, one JSON object per line, one reply per request, in order; stderr is
the host's log. Every payload inside is `protocol.rs`'s JSON (PascalCase, `$type` tags), so the C# side deserialises it
into `Cantrip.Protocol` types and forwards. The C# half is `dotnet/src/Cantrip.Server/Rules/NativeRulesHost.cs` over
`NativeHostProcess.cs` (which finds the binary: `CANTRIP_NATIVE_HOST`, else the workspace's `target/cards`), behind
`IRulesHost`, which is the whole of what `GameSession` asks of a rules engine. The rules themselves are the native
engine's: `docs/engine-design.md`.

Requests and replies (a reply is `{"Ok": {...}}` or `{"Rejected": {"Code": "...", "Detail": "..."}}`; codes are
`Cantrip.Protocol.ErrorCode` member names):

| Request | Reply |
| --- | --- |
| `{"Cmd":"NewGame","Seats":[{"Name":"Alice","Deck":["Island", ...],"Sideboard":["Negate", ...],"Companion":"Lurrus of the Dream-Den","Commanders":["...", ...]}, ...],"Seed":123,"Shuffle":true,"FirstPlayer":1,"Chooser":null,"BasicLandsOutside":[],"MinimumDeckSize":60,"Commander":false}` | `{"GameId":1,"Decklists":{"1":[ObjectView, ...], ...}}` - decks are library card names, top first when unshuffled; `Commanders` is the optional per-seat list placed in that seat's command zone, outside its library; `Commander` explicitly enables Commander rules (40 life, commander tax and combat-damage loss), never inferred from deck size; `Sideboard` is the cards the seat owns outside the game (CR 100.4, 400.11a), which only that seat sees (`ZoneKindView.Sideboard`, a zone per seat in each view) and which a card that brings one into the game chooses among (North Wind Avatar); `Companion` (or null) is the seat's companion chosen at deck building, dealt into its sideboard and revealed before the game (below); `BasicLandsOutside` gives a Limited game's sideboards any number of those basic lands; `MinimumDeckSize` is the format's minimum deck size, which the server says from the table's format (CR 100.2a-b) and a deal without is `Rejected` with `InvalidSetup`; `FirstPlayer` fixes who goes first, `Chooser` asks that seat instead (CR 103.1); a seat may say what a variant sets of its start, each optional and the format's where absent (`SeatVariant`): `StartingLife` (CR 103.4), `StartingHandSize` (the cards drawn for the opening hand and each mulligan, 0 to 254; CR 103.5a), `MaximumHandSize` (before any effect sets one, 0 or more; CR 402.2, 902.5b) and `Emblems`, the names of emblems it begins the game with in its command zone (definitions with no card type; CR 902.3, 114.4), a deal naming something else or a size out of range being `Rejected` with `InvalidSetup`; a printed `ObjectView` per library card, in deck order, for the welcome. A card the engine has not ported, in a deck or a sideboard, is `Rejected` with `InvalidSetup`, naming it, as is a deal of fewer than two seats or more than eight (`MAX_SEATS`) |
| `{"Cmd":"NewGame","Seats":[{"Name":"You","Deck":[]}, ...],"Seed":1,"Scenario":{"Name":"...","Text":"...","Driven":[1]}}` | the same: a table playing a `.cantrip` scenario, its decks, order and dice the scenario's; the `Driven` seats are answered by the table and every other by the script, and each step carries a `Scenario` object (`docs/scenarios-in-the-browser.md`) |
| `{"Cmd":"NewGame", ..., "Public":true}` | the same, either kind of deal: every step also carries a `Public` object, the game as a viewer who is no player sees it ("The public view", below). Without it, or with `false`, nothing of that is worked out |
| `{"Cmd":"Start","GameId":1}` | a step |
| `{"Cmd":"Answer","GameId":1,"RequestId":7,"Seat":1,"Answer":{AnswerPayload}}` | a step, or `Rejected` with `IllegalAnswer`, `StaleReply`, `UnknownHandle` or `NotYourTurnToAnswer`, after which the request is still outstanding |
| `{"Cmd":"Check","GameId":1,"RequestId":7,"Seat":1,"Selected":[12, 15]}` | `{"Complete":true,"Addable":[18, 21]}` - what the rule of the outstanding choice of cards says of a partial selection (below); nothing advances. `Rejected` with `StaleReply`, `NotYourTurnToAnswer`, `UnknownHandle`, or `IllegalAnswer` for a question that picks no cards |
| `{"Cmd":"CheckBlocks","GameId":1,"RequestId":7,"Seat":1,"Blocks":[{"Blocker":12,"Attacker":3}]}` | `{"Complete":false,"Addable":[{"Blocker":15,"Attacker":3}],"Issue":{"Creature":3,"Words":"can't be blocked except by two or more creatures","Other":0,"Rule":"509.1b"},"Cost":""}` (captioned "Boggart Brute can't be blocked except by two or more creatures": Grizzly Bears, 12, blocks the menace Boggart Brute, 3, alone, and Llanowar Elves, 15, may join it) - what the rules make of a declaration of blockers for the outstanding declaration (below); nothing advances. `Rejected` with `StaleReply`, `NotYourTurnToAnswer`, `UnknownHandle`, or `IllegalAnswer` for a question that is not a declaration of blockers |
| `{"Cmd":"CheckAttacks","GameId":1,"RequestId":7,"Seat":1,"Attacks":[]}` | `{"Complete":false,"Addable":[{"Attacker":12,"TargetPlayer":2,"TargetPermanent":0},{"Attacker":12,"TargetPlayer":3,"TargetPermanent":0}],"Issue":{"Creature":12,"Words":"must attack","OtherPlayer":0,"OtherPermanent":0,"Rule":"508.1d"},"Cost":""}` (captioned "Ursine Monstrosity must attack": goaded by seat 2 and told to attack seat 2, it may attack either opponent) - what the rules make of a declaration of attackers for the outstanding declaration (below); nothing advances. `Rejected` as for `CheckBlocks` |
| `{"Cmd":"Concede","GameId":1,"Seat":1}` | a step |
| `{"Cmd":"End","GameId":1,"Winner":2}` | a step - the game ended from outside its rules, won by seat `Winner`, or a draw with `"Winner":null` (a draw agreed to, a match clock run out): every face-down permanent and spell is revealed (CR 708.9), told with the game's end. `Rejected` with `IllegalAnswer` for a game already over or a seat not in it |
| `{"Cmd":"View","GameId":1,"Seat":1}` | `{"View":PlayerView}` - the seat's current view, for resynchronising a client |
| `{"Cmd":"Oracle","Name":"Lightning Bolt"}` | `{"Card":ObjectView}` or `{"Card":null}` - a card as printed |
| `{"Cmd":"Companions","Deck":["Swamp", ...],"Sideboard":["Lurrus of the Dream-Den", ...],"MinimumDeckSize":60}` | `{"Companions":[{"Card":"Lurrus of the Dream-Den","Fulfilled":true}]}` - each card with companion in the sideboard, in its order, and whether the deck (a starting deck, CR 702.139b) fulfils its condition: the rules' judgement, which the server asks before it deals a deck with a companion (`DeckValidation`). A card the engine has not ported is `Rejected` with `InvalidSetup` |
| `{"Cmd":"Close","GameId":1}` | `{}` |

A **step** is what one advance of the game produced:

```
{"Requests":[{"RequestId":7,"Seat":1,"ForSeat":1,"Prompt":{PromptPayload},"MayCancel":false}, ...],
 "Views":{"1":{PlayerView},"2":{PlayerView}},
 "Events":{"1":[GameEventView, ...],"2":[...]},
 "Finished":false,"Outcome":"InProgress","WinningTeam":0}
```

`Requests` are every question outstanding, not only new ones; request ids are the host's and never reused within a game.
A run in progress that may yet be taken back - a spell or ability being announced and paid for (CR 601.2a-h, 734.1) - is
told to nobody until it completes: its events wait, and every seat but the one answering is sent the view it was last
sent. An opponent sees no card leave the hand, no land tapped and no spell on the stack until the spell is cast (CR
601.2i), and nothing at all of a cast that is given up. A resolution waiting on a question (CR 608.2) is told as far as
it can no longer be cut back (the engine's `Frame::log_kept`, `visibility::publishable`): what it did before the question
is told at once, and the views are current, but for an action still under way within it - a spell cast or a cost paid as
it resolves, a mana ability activated for one - which waits as a cast does. So a card a player draws into a hand
Revelation reveals (CR 701.20a) reaches every seat, by name, while that player is still choosing. The turn's own
procedures (the opening's mulligans, a step's turn-based actions, triggers put on the stack) are told once each is done.
Each event object carries a `"Sequence"` beside its `$type`, the host's game-wide event number, the same for every seat
told of it: it is what `EventsMessage.Sequences`, `AbilityResolvedEvent.First` and the log's line sharing run on. Events
go out in the order they happened, but for cards a move put on an end of a library for their owner to arrange there
unrevealed (CR 401.4; the engine's `ZoneChange::arranged`): the owner, and a seat seeing as the owner (CR 724.4), are
told them top card first, and every other seat and the public in an order of their own that says nothing of the order
arranged - by the handle the seat holds for each card once the events before the move are told (a card milled earlier in
the same resolution counts, by the order it was milled in), then the card where the move shows it, then where it came from
and why - in the same places and under the same numbers (`Teller::tell_all`). So the cards of such a move are the
one place where one `Sequence` can name a different card for different seats; the log numbers each seat's lines itself
(`PlayerLog`), so no line number tells one seat what another read. A
request may carry a `"Presentation"` (`PromptPresentationContext`); without one the C# side derives what it can from the
prompt and the seat's view. Seats are numbered from one. A game is resumed the way it always was: a fresh `NewGame` with
the same seed and decks, `Start`, and the recorded answers sent again in order, so the host is deterministic for a seed
and nothing in it is a snapshot.

**A question nobody else may know of.** That a player is asked whether to reveal a card for its miracle cost (CR 702.94a),
and then which of its miracle abilities with, says what they drew. To every other seat, and to the public, such a question
(`asked_in_secret` in the host's `session.rs`) looks like an ordinary one, where the game goes on the same without it:

- Of the turn's own draw, it looks like a stop in the draw step: the draw is told at once, and the others' views say that the
  player has priority (`PriorityPlayer`), as they will once they have answered. Their own view says that nobody has.
- Of the seat that gave the last answer - a draw after the same spell's scry, a draw on the seat's own pass - it looks like
  that seat still thinking about what it was asked before: the others keep the view they were last sent and hear nothing until
  it is answered. Not if another seat sees the card drawn (a revealed hand), where there is nothing to hide.

A step that asks or follows such a question names in `"Silent"` the seats for which it changes nothing, `[2]`, and its
`Public` part says `"Silent":true` for the public; absent otherwise. The server sends those nothing of the step
(`GameSession.Publish`, `InPersonRelay`), not even the view again, since a message more is a question more. Their clocks say
what they would for the stop: the same seat's runs.

What it can't hide: what is still to come before the player would have priority - an ability that the draw step or the draw
triggers (Howling Mine, Sheoldred, the Apocalypse), a second card of the same draw - comes only once the question is
answered, so with any to come its absence shows; and a draw made as a spell or ability resolves, with another seat's answer
the last (an opponent lets Think Twice resolve), is a pause no stop explains, as is one of a player drawing in another's draw
step (Notion Thief), who would not have priority first there. A request's `RequestId` counts every question of the game, so a
seat that compares its own can tell that there was one more, as after a cast begun and taken back. While a draw the player
asked has offered stands (docs/rules-exceptions.md, RX-4), their clock runs at once where a priority's waits a moment, their
answer withdraws the offer, as any but a pass does, and a question that follows the pass the offer is made with leaves that
pass without its result. On an in-person table the phone's private prompt is shown as "Choosing on their phone"
(`docs/in-person.md`, issue #4223).
A player who holds no miracle card looks the same by stopping in their draw step; one who never does is told apart from one
who is asked by how quickly they pass.

**The public view.** A game dealt with `"Public":true` (`NativeRulesHostFactory.PublicView`, for in-person play's tablets:
`docs/in-person.md`) is projected each step for a viewer who is no player, `PUBLIC` in `cantrip-engine`'s `visibility.rs`,
with a handle space of its own:

```
"Public":{"View":{PlayerView},"Events":[GameEventView, ...],"Handles":{"1":[[5,12],[6,3], ...],"2":[...]}}
```

The public sees as no player (`GameState::sees_as` is false for it): what every player may see and nothing any one of them
alone may. Its `View` has `Viewer` 0 and holds no hand, no sideboard and no library card - not the top a player may look at
(CR 401.2), not a hand a player controlling another sees (CR 724.4) - and no question names anything to it. A face-down
permanent or spell is a nameless 2/2 to it while its controller knows it, until the game is over (CR 708.5, 708.9); a face-down
card elsewhere is known to it only once every player still in the game has seen it (CR 406.3). A card revealed (CR 701.20a) is
shown to it the step it is revealed; a card looked at (CR 701.20e) is not: it hears that the look happened, naming nothing. While
any seat's run is in progress the public keeps the view it was last sent, as an opponent does, and hears nothing of the run.

Each `PlayerView` partitions the shared command zone into one `ZoneKindView.Command` `ZoneView` per owner. A commander is
an `ObjectView` of kind `Card` with `Commander: true`; `CommanderCastCount` and `CommanderDamage` carry that card's cast
history and combat damage to each player. Emblems remain kind `Emblem`. The
dungeon a player is in is there too (CR 309.2b), of kind `Card` and card type `Dungeon`; the room their venture marker is
on is in their summary (`DungeonRoom`).
Its `Events` carry the same `Sequence` numbers as every seat's copy, and a mana ability taken back restores its handles as it
does a seat's, the retraction told to it too. `Handles` is, by seat, each public handle of an object that seat names by a
handle of its own now, with that handle: `[public, seat]`. An object that no longer exists, has become another (CR 400.7), or
that the seat does not see or names by another handle has no pair. `NativeRulesHost` reads it into `RulesStep.Public`
(`PublicProjection`), the view's objects stamped with their fingerprints as a seat's view is before it is sent, and a resumed
game's public part holds every event of the replay as each seat's does; `GameSession` ignores it.

Each option of a priority, pay-costs or unless-pays prompt carries an `OptionId`, its place among the question's options
from 1, and a `TakeActionAnswer` echoes it. Two options may be alike in `Kind`, `Source` and `AbilityIndex` - a card two
permanents' permissions would each let be cast, or one cast for its mana cost and for an alternative cost another permanent
gives - and the id says which is taken; what makes each possible (the engine's `granted_by` and `paid_by`) stays engine-side,
so nothing about hidden objects goes to the client. An id the question does not have, or one of an option with another kind,
source or index, is refused with `IllegalAnswer`; an answer without one (0) is taken where only one option has its kind,
source and index, and refused where several do. The rows themselves say what tells them apart (`Description`: "Pay {E} rather
than its mana cost (Lurrus of the Dream-Den)", "Mystic Forge"). The C# protocol is version 194 for this.

A number in any answer that does not fit what it names - a negative `AbilityIndex`, mode, replacement index, trigger place
or divided share, one past the engine's range (an `AbilityIndex` or mode over 255, a seat past the last a player can have) -
is refused with `IllegalAnswer`. It is never clamped, wrapped or truncated into another, in-range answer the seat did not
give. A mana restriction in a `TakeActionAnswer` is taken only as it writes back: `Filter`, `Effect`, `SpendSubtypes` and
`SpendManaValue` exactly as the restriction is sent (`RestrictedManaView`, the option's), and unrestricted mana with all four
empty; anything else - a `SpendManaValue` no restriction holds, a subtype the engine does not have, an effect, subtypes or a
mana value beside a filter that has none - is refused with `IllegalAnswer`, never read as the restriction its other fields
name. So is a seat number no player of the game has, wherever a request names one: a `View`, `Concede` or `End`'s `Winner`
for it is `Rejected` (257 is never seat 1), and a `NewGame` whose `FirstPlayer`, `Chooser` or scenario `Driven` seat is no
seat of its game is `Rejected` with `InvalidSetup`.

**What a priority offers is not a promise it can be paid.** Every action the rules let the player begin is offered,
whatever it costs (the owner's decision of 2026-12-14, `docs/engine-design.md`, "Payments as parts"): its timing, zone, permission, bans,
targets and conditions decide it, its mana, life, sacrifices and the rest of its cost don't. Announced and found
unpayable, it is cancelled or taken back as it is paid (CR 601.2h, 734.1), and the seat is asked the same priority again,
with the same action on it and no events (a run given up is told to nobody). An option carries no judgment of its cost: the
host sends what it costs as data (`Cost`, below), and whether it looks payable is the client's to work out (the owner's
ruling of 2026-12-15): `Cantrip.Client.LooksPayable` judges each part one step against the pool, the prompt's mana
abilities and the seat's view, and sets the client's own `Affordable` on each option as the prompt arrives. It is advice,
which gates nothing, and an action that doesn't look affordable may still be paid. A seat that announces actions by itself
must not take one again at the same position: the client's bots leave out what doesn't look affordable, remember an action
taken back with nothing told since
and leave it alone until an event arrives (`Cantrip.Client.TakenBack`), and the web page outlines only what looks
affordable, and says on its dock that an action was taken back, and why as far as it knows (`TakenBack.CameBack`,
`PaymentWords.TakenBack`), so the click does not look as if it did nothing.

**An option's cost fields.** `Cost`, on a cast, an activation (a mana ability's included), a special action or a companion
taken (`OptionCostView`), is what it costs as data, for a client's own look: the mana of the total it comes to now - the
cost changes in play applied, the least of its target candidates' where one decides it, any {X} as none, a {2/W} as its
color - as `Generic`, `Colored`, `Hybrid` (a Phyrexian symbol with its `LifeCost`), `Colorless` and `Snow`; whether it taps
its source (`Tap`); and how many permanents it sacrifices, returns or exiles (`Permanents`), untapped ones it taps
(`TapPermanents`), cards it discards (`Discards`), other cards it exiles from a graveyard (`ExileFromGraveyard`) or the hand
(`ExileFromHand`), energy (`Energy`) and counters of its source (`Counter`, `Counters`; a loyalty cost's too). Facts the
host already has for the row, no verdict: what a part's filter asks of the permanents or cards is not in it. `LifeCost`, on a cast or an activation (a player's own special action and turning a permanent
face up included), is the life the action pays whatever is announced, as the engine reckons it from the parts the payment
pays (`cantrip_rules::option_costs`, #3859): the cost's own life - an activation's (none for an alternative cost paid rather
than it, CR 118.9), a morph cost's, the way a spell is cast by (Snuff Out's "Pay 4 life"), life equal to the mana value a
permission names (Bolas's Citadel), what every cast owes besides (Fumarole's additional "pay 3 life") - and the life the cost
changes in play add (CR 118.8, 601.2f: War Room's own, Terror of the Peaks's). Where those changes read the one target
announced with the action, it is the least its candidates make it (the `Description` says each); what is still to be chosen as
the action is announced is not in it - Phyrexian symbols paid with life, "Pay X life", a choice among ways of paying (Redirect
Lightning's "pay 5 life or pay {2}"), an optional cost or a kicker - so the life paid may be more than `LifeCost`, never less.
The web page's take-back line reads it ("its 5 life is more than your 4"). `CostText` is a mana ability's whole cost as
changed (its mana and its life), a cast's where its row shows one (a face's, a granted way's, one for life); a changed total
for anything else is in the `Description` ("(costs {3} and 5 life)", or with each target candidate where the total depends on it), its life there the whole of
what the action pays, the cost's own and what the changes add (Snuff Out's way at Terror of the Peaks: "{0} and 7 life"). `HasX` is the cost's
{X} as printed. `MaxX`, `DamageToController` and `LifeGained` are not set by the native host.

**Auto-mana is the seat's to say.** A pay-costs prompt with `ManaAbilities` is the chance to activate mana abilities before
a cost is paid (CR 601.2g), for every payment that has one - a cast, an activation, a cost to attack or block, a special
action's - and `ConfirmCasting` closes it. A `TakeActionAnswer` to a priority prompt says with `ManualMana` whether the seat
has auto-mana from then on (owner rulings 2026-12-06, #3838): with it (false, and every seat's until it says otherwise), a
cost the pool covers is paid at once and the window is not asked, whatever the seat's life total (`Life` the cost asks
besides that can't be paid has the action taken back, CR 119.4); without it (true), the window is asked, covered or not,
until the seat closes it - nothing `Remaining`, the pool paying. Null leaves it as it was, as the bots' actions do; it is read
with no other answer. The web client sends its Auto-mana setting with every action, the Auto-mana key held as the card was
pressed turning it the other way for that action, and shows a covered window "Okay pays it from your pool". A window is
asked only where a mana ability can be activated in it, one from the hand included. An "unless pays" prompt offers its mana
abilities beside `PayCost` until the payer pays. Version 259.

A pay-costs prompt that `AnnouncesXOrKicks` (CR 601.2b) is answered with an `AnnounceAnswer` whose `Value` is the X, or the
times kicked, from the prompt's `LeastAnnounced` to its `MostAnnounced` - one answer however high it goes, so a page steps the
value itself and sends nothing until it is chosen. A value past `MostAnnounced` is refused with `IllegalAnswer`. Its `IncreaseX` and
`DecreaseX` options still step it one answer at a time, as the bots do. Version 202. `LeastAnnounced` is 1 for an X that
can't be 0 (CR 107.3a: "X can't be 0"), where the announcement starts at 1, `DecreaseX` stops there, and 0 is refused; else 0.
Version 204. `XGoverns` is, for an X that is not paid in mana, what the cost says X governs - casualty X's "the least power of the
creature you sacrifice" (CR 702.153a) - and empty for any other; a page captions the announcement with it in place of the mana
wording ("not enough mana for it" would be false of a creature's power). Version 206. `MostAffordable`, for an X paid in
mana, is the most X the mana at hand, and what else may pay for the spell (convoke, delve, improvise, assist, waterbend), could pay for (the engine's `most_affordable_x`, advice: the announcement still takes any
X up to `MostAnnounced`), with the cost increases and reductions applied as the total is locked in (CR 601.2f) at some legal
choice of the targets still to come - never more than could be paid - and -1 where the engine can't say. `XMana` is what mana may be spent on X ("Spend only black mana on
X", CR 107.3, 601.2h), empty where any may; `XManaOneEach` is Emblazoned Golem's "no more than one mana of each color", and
`RemainingX` how much of `RemainingGeneric` is X's, which only `XMana` pays. Set for the announcement and the payment alike.
Version 230. `PaysFor` says what the payment - the announcement of X or the cost - is for (`PaysForKinds`): `Cast`, a spell
being cast (CR 601.2) - by the action under way or an effect resolving, never a payment a resolving spell asks of its own;
`Activation`, an activated ability being activated (CR 602.2), `Spell` then its source;
`TurnFaceUp`, a face-down permanent being turned face up (CR 116.2b), `Spell` then the permanent; `SpecialAction`, another
special action (CR 116.2); and empty for anything else (a cost to attack or block says so by `Attackers` and `Blockers`). A
client words the payment by it - "cast with X = 2", "activated with X = 2", "turned face up with X = 1", and what Done takes
back - never "cast" for what is not cast. It names no card: a face-down permanent's real name reaches only the seats whose
view of it says it (`FaceDownName`). Version 257.

**Choosing a number.** A resolving number choice with at most 256 values retains its existing modes prompt and answer.
A wider range uses `ChooseNumberPromptMessage`: `Player`, `Source`, inclusive `Least` and `Most`, and `Heading`, answered
by `NumberChosenAnswer.Value`. All values through 4294967295 are represented exactly, without listing every value.
The client accepts a typed whole number or steps by one within the bounds, and sends only on confirmation; invalid input
is not clamped. The host validates the inclusive bounds. Default answers choose `Least`. New union members are appended
without renumbering existing members; protocol version 230 rejects an older client at the handshake. Small menus near
the unsigned endpoint keep their labels and relative mode indexes; a native bot's answer uses `NumberChosenAnswer`
if the selected value cannot fit the legacy signed `AnnounceAnswer`, so its value is not clipped.

**Checking a selection.** A choice of cards (`ChooseCardsPromptMessage`) and a library search (`SearchLibraryPromptMessage`)
are judged by the question's selection rule (docs/engine-design.md, "Selection rules"), which the client cannot run: the
prompt says how many it takes for its caption (`Count`, `CountKind`: `Exactly`, `UpTo`, `AnyNumber`, `AsManyAsCan`), its
noun and its parts' words (`Kind`, `Words`: "with different names"), a running total a part keeps for the player
(`MaximumTotalManaValue` with each card's `ManaValues`, for "total mana value 6 or less": `Tally`, display alone), and the
rule's `Verdict` on none chosen yet - `Complete`, whether that is an answer, and `Addable`, the cards that may be picked first, and for a
question that takes one card at most `CompleteAlone`, the addable cards that are an answer picked alone (a one-card pick of
those is sent without asking; every other selection waits for the host's verdict as it is made). There is no eligible list beside
it. Every other selection is asked of the host as it changes: the client sends `CheckSelectionMessage { RequestId, Selected }`,
the server asks the host's `Check` and answers `SelectionVerdictMessage { RequestId, Selected, Verdict }`, to that seat
alone. The answer is still checked when it is given. A cost's tapping for power, collecting evidence and crafting, which
the same prompt carries, are checked the same way. `GameClient.Answer` settles any answer to such a question with the host
before sending it - checked, and if refused mended a card at a time from what may be added - so every client, the bots
included, answers what the rules take. A check the host refuses is answered with an `ErrorMessage` whose `RequestId` names the
request, so a client reacts only to the error of its own check. Version 203.

**Targets judged together.** A `ChooseTargetPromptMessage` whose slot judges its targets together (`TargetSpec::together`:
"any number of target creature cards that each have a different mana value X or less") carries its rule's `Words` ("with
different mana values", "with mana value 3 or less") and its `Verdict` on none chosen over the object candidates; a rule that
keeps a running total of mana value still sends `MaximumTotalManaValue` and `ManaValues` beside them, display alone. Every
other selection of the objects among the targets picked is checked as a choice of cards is - `CheckSelectionMessage` with
their handles, answered with `SelectionVerdictMessage` - a player among the targets being no card to the rule.
`GameClient.Answer` settles a `TargetsChosenAnswer` to such a prompt with the host before it sends it, the players chosen
kept as they are. `Verdict` is null for a slot that asks nothing of its targets together. Version 210.

**Checking a declaration of attackers.** A declaration of attackers (`DeclareAttackersPromptMessage`) is judged the same way, by
the engine's one validator (`AttackRules::judge`, `crates/cantrip-state/src/attacks.rs`): each attacker eligible and attacking
something offered, no more creatures attacking a player, planeswalker or battle than a static ability caps it at (CR
508.1c: "No more than one creature can attack you each combat"), none of the attacks a restriction forbids that one creature
(`Forbidden`, CR 508.1c: "creatures with flying can't attack you" refuses a flier's attack on that player, never on their
planeswalkers), and as many of the requirements obeyed as any declaration
within those caps can attacking for free (CR 508.1d). The caps are not in the prompt: a client learns of one from the
verdict, whose `Addable` never offers an attack past a cap and whose `Free` is false wherever a target is capped, or a
creature that can't attack alone (CR 508.1c: Pet Sehlat) is eligible - declared with no other attacker it is refused, and
another attacker beside it mends that. The prompt's
`Requirements` are one per source, for showing the player - an `Attacker` that must attack (`TargetPlayer` `0`,
`TargetPermanent` `0`), that must attack a seat or permanent, or that must attack a player other than `OtherThan` (a goad's,
two per goader) - with `MostRequirements`, the engine's own declaration `Suggested`, and the `Verdict` on no attacks
(`Complete`, `Issue`, `Addable`, `Cost`). Any other declaration is asked with `CheckAttacksMessage { RequestId, Attacks }`,
answered with `AttacksVerdictMessage { RequestId, Attacks, Verdict }`. `GameClient.Answer` settles every declaration of
attackers with the host as it does blocks, and a client offers the attacks the verdict does. Version 205.

**Optional costs to attack.** Once a declaration of attackers is sent and its creatures tapped (CR 508.1f), the attacking
seat is asked about each optional cost to attack its attackers have (CR 508.1g), one question at a time, before any cost is
paid: enlist (CR 702.154a) as a `ChooseCardsPromptMessage` whose `Purpose` is `Enlist` and `Source` the attacker - up to
one of the creatures it may tap, none chosen paying nothing - and "you may exert this creature as it attacks" (CR 701.43d)
as a yes-or-no `MayPromptMessage` whose question's verb is `Exert`. A creature chosen for one enlist ability is not offered
for another. Then the costs are locked in and paid (CR 508.1h-j); a creature to be enlisted that was tapped for mana
meanwhile makes the declaration illegal, and the declaration of attackers is asked again (CR 734.1). Version 207.

**Permanents an attack costs.** An attack may cost permanents to sacrifice beside mana (CR 508.1h: Flooded Woodlands'
"sacrifices a land of their choice for each green creature they control that's attacking"). Its `AttackCostMessage` says
so in `Nonmana`, in words ("sacrifice a land"), with `Cost` its mana alone - empty where it costs none, never "{0}" - and
an `AttackVerdictView`'s `Nonmana` is what the declaration judged costs besides mana, added up ("sacrifice 2 lands"). The
permanents are shared by the attacks and nothing asks before they are paid, so the verdict judges them: a declaration
whose permanents to sacrifice can't each be a different one the player controls is refused (`Issue` "can't attack: the
cost to sacrifice a land for it can't be paid", rule `508.1j`), `Addable` offers no attack the declaration can't spare
them for, and `Free` is false wherever an attack costs permanents. The engine refuses such a declaration with the same
words; `GameClient.Answer` settles it, so no seat sends it. A permanent another step of the same payment chose
already (an enlist ability's creature to tap) is never offered to a sacrifice chosen as it is paid, so no order of
payment strands that step. What a player does while paying can still leave a declaration unpayable (a land sacrificed
for mana, a creature to enlist tapped for mana): it is taken back (CR 734.1), and the `DeclareAttackersPromptMessage`
asked again has `TakenBack` true, which the web client says and with which `AttackCosts.Within` declares only attacks
that cost nothing. Version 237.

**The mana for costs to attack.** While some attack costs mana, a `DeclareAttackersPromptMessage` advises how much mana
could pay a declaration's total (CR 508.1h-j), each -1 where some mana ability's yield is not known. `CanPay` is the
unrestricted mana alone, as it always was. Restricted mana may pay a total too (CR 106.6): mana that "can't be spent to
cast nonartifact spells" (The Mightstone and Weakstone) any total, mana "only on costs that contain {X}" (Rosheen
Meanderer) only a total that contains {X} - one where some attack's cost does (`AttackCostMessage.ContainsX`: Sphere of
Safety's "{X} for each of those creatures"), the whole total then paid as one cost. So `CanPayCosts` is the most mana
for a total with no {X} in it and `CanPayXCosts` the most for one with an {X}, never less; the prompt's `CanPayFor(attacks)`
picks the one for a declaration. These are the mana as it is before anything attacks, and attacking taps creatures whose
mana they count (CR 508.1f), before the total is paid: what a declaration itself has depends on which attack (Supportive
Parents' "tap two untapped creatures" has no second creature once two Memnites attack), so it is the host's to say of each
declaration proposed. The `AttackVerdictView` a `CheckAttacks` answers says it for a declaration that costs mana: `Payable`,
whether its total could be paid as the engine judges a cost (`Game::attack_payment`: read with its attackers that
attacking taps tapped for the moment of the reading, and taken back by the journal, a yield a mana ability doesn't state
worked out as it is while only lands' mana may be spent: Gaea's Cradle's), and `CanPayCosts` and `CanPayXCosts` read so; a
declaration that costs no mana is `Payable` without asking. Where it can't be judged even so (a yield that can't be worked
out, a mana ability whose own cost an effect changes or that has Phyrexian symbols - any source the reading leaves not
known - or the engine's search of the choices running out of steps), `Unjudged` says so and
`Payable` is false: nothing is claimed either way, and a seat sends such a declaration as it proposed it, as it did before
any was judged - one the engine may take back. The seats that keep their attacks within the mana
there is (`AttackCosts.Within`: RandomPlay, AutoPlay, the language-model client) trim to the prompt's amounts first - no
declaration has more - and then have `GameClient` settle the answer so that it is sent only once the host has judged that
very declaration payable or could not judge it, giving up its costliest attack and asking again while it is judged
unpayable. A person's declaration is never trimmed. Advice only: the engine takes any declaration whose total is paid, and takes back one that isn't. Version 258.

**A draw an effect states.** "The game is a draw" (Divine Intervention, CR 104.4c) ends the game with `GameEndedEvent`'s
`Outcome` a draw and its `DrawReason` `Effect`, which the game log and the language model's notes say. Version 238.

**An optional replacement of damage says which damage.** "You may have that damage dealt to you instead" (Blood of the
Martyr, CR 614.1a) is asked once for each part of the damage it could replace - each creature Pyroclasm would damage - as a
worded `MayPromptMessage` (`Purpose::AskDamage` in the engine) whose `Event` is that damage in words, as the effects so far
have left it ("2 damage from Pyroclasm to your opponent's Ornithopter"), and whose `Subject` is the object it would be dealt
to (no handle for a player). Both are empty for any other "you may". The web client shows `Event` as the prompt's detail.
Version 234. An optional replacement of a move is asked the same way, once for each object it could move (Library of
Leng's "you may put it on top of your library", asked for each card one discard discards; `Purpose::AskMove`): `Event` is
the card's name and `Subject` its handle, both only where the seat may look at the card, and empty otherwise. No fields
changed, so no new version.

**A resolving payment of counters says what X removes.** An `UnlessPaysPromptMessage` whose X is "remove any number of
[kind] counters from" the source (Tetravus, CR 118.3) rather than mana has `XCounter`, the counters' kind as the table names
them ("+1/+1"): paying removes `X` of them, and `Total` is `{0}`, the payment having no mana. Empty for any other payment.
The web client captions the X with it ("X = 2, so remove 2 +1/+1 counters from Tetravus"). Version 235.

**A part of a cost says what it is.** A part of a cost that is a rule of its own (`PayRule`, `docs/engine-design.md`, "Payments as parts") goes out in
that rule's words, with its number and its X put in and the words of its source's text as they are now (CR 612): "Collect evidence
4", "Tap creatures with total power 3 or greater". `ChooseCardsPromptMessage.Pays` (key 26) has them where the cards chosen pay
such a part, and is empty for every other choice. `UnlessPaysPromptMessage.Parts` (key 25) lists them for a payment asked as
something resolves, and `CostText` puts them after the mana and the life ("{2} and collect evidence 4"); `XOfPart` (key 26) says
that `X` is the number of one of them and no mana (Incinerator of the Guilty's "collect evidence X", CR 701.59a, 107.3f). The web
client captions that "X = 3, so collect evidence 3"; the language-model client asks for X up to what the graveyard's cards add up
to. `XCollectsEvidence` (key 23), which said it for evidence alone, is gone. Parts that are still fields of `Cost` (a sacrifice, a
tap) are not in `Parts` until they are rules too. Version 264.

**Checking a declaration of blockers.** A declaration of blockers (`DeclareBlockersPromptMessage`) is judged by one validator
in the engine (`BlockRequirements::judge`, `crates/cantrip-state/src/blocks.rs`) against every restriction, requirement and
cost (CR 509.1a-d): each block allowed, each creature blocking as many attackers as it may, each attacker within its fewest
and most blockers (menace, "can't be blocked by more than one creature"), and as many requirements obeyed as any declaration
can without paying a cost. A requirement is a `BlockMessage` in `Requirements`, one for each effect or source: a blocker and an
attacker (Lure), a blocker with `Attacker` `0` ("blocks this turn if able", obeyed by blocking any attacker), or an attacker
with `Blocker` `0` ("must be blocked if able", obeyed by any creature blocking it). The prompt carries the rules' `Verdict` on
no blocks: `Complete`, whether that may be declared; `Issue`, why not (`Creature`, `Words`, `Other` - `0` for none - and
`Rule`, the CR number, to caption as "Grizzly Bears must block Goblin Guide"); `Addable`, the blocks some legal declaration
has; and `Cost`, what the declaration costs (CR 509.1d, "{2}"; empty when free), which is paid once it is sent through the
payment prompt attack costs use. Addable is not "legal now": one blocker of a menace creature is addable where a second can
join it, and a block no legal declaration has alongside those declared is not. Every other declaration is asked of the host
as it changes: the client sends `CheckBlocksMessage { RequestId, Blocks }`, the server asks the host's `CheckBlocks` and
answers `BlocksVerdictMessage { RequestId, Blocks, Verdict }`, to that seat alone. A client holds any set of blocks - a
creature blocking more than one attacker included - and offers exactly the verdict's `Addable`; `GameClient.Answer` settles
every declaration with the host before sending it - checked, and if refused mended a block at a time from what may be added,
the blocks meant first and the engine's own declaration (`Suggested`) next; a check the host refuses sends nothing, and the
question is asked again unless it is no longer outstanding - and answered with the engine's own declaration if it is
answered so again, so an automatic seat never goes round forever. So no client works out a requirement, restriction or cost itself,
and a new one changes the engine alone. `MinimumBlockers`, `MaximumBlockers`, `Requirements` and `MostRequirements` are for
showing the player. The answer is still checked when it is given. Version 205. `BlockCapacities`, index for index with
`Eligible`, is how many attackers each creature can block (CR 509.1a): 1 for most, more for "can block an additional
creature", 0 for "can block any number of creatures"; a creature blocking several is declared with one block of each, and
"blocks each attacking creature if able" (Blaze of Glory) is a requirement for each attacker. Version 230.

**Costs to block.** A declaration whose `Verdict` has a `Cost` (CR 509.1d: Hipparion's "can't block creatures with power 3
or greater unless you pay {1}") is paid once it is sent, through a `PayCostsPromptMessage` whose `Blockers` are the creatures
whose blocks it pays for and whose `Spell` is the permanent asking it (the first, when several do); `Attackers` is empty.
Giving it up (`CancelCasting`) takes the declaration back (CR 734.1), and the `DeclareBlockersPromptMessage` asked again has
`TakenBack` true, which the web client says and with which the automatic seats declare `Suggested`, which costs nothing. The
web client titles the payment "Pay {1} to block with Hipparion". Version 239.

**Mana for one card.** Mana that may be spent only to cast one card (CR 106.6: Ice Cauldron's "the last card exiled with this
artifact", `ManaRestriction::Card`) is the `ManaSpendFilterView` `Card`, with the card beside it as `SpendCard` on the pool's
`RestrictedManaView`, on `AssignMana` options and on the `TakeActionAnswer` that spends it: the seat's handle for the card
where it is, or for the spell it became as it is cast, and none for a card gone anywhere else. The host reads the card back
from the option offered, never from what the handle names now. Version 240.

**Pawprints.** A modal spell whose modes are counted in pawprints (CR 700.2i, 107.18: the Seasons of Bloomburrow, "Choose up
to five {P} worth of modes. You may choose the same mode more than once.") asks a `ChooseModesPromptMessage` with `Pawprints`
(key 14), each mode's {P} index for index, `AtMost` the most they may add up to, `Count` 0 and `MayRepeat` set: any number of
modes, none among them, the same one again, so long as their pawprints add up to no more than `AtMost`; the host refuses an
answer that adds up to more. `Pawprints` is empty for every other choice of modes. The web client counts the {P} spent and
lets a mode be pressed while it still fits; the automatic seats spend them all on a spread of the modes worth most. Version 243.

**Mana for Rooms and doors.** Mana that may be spent only to cast Room spells and unlock doors (CR 106.6, 709.5e: Smoky
Lounge's "Spend this mana only to cast Room spells and unlock doors") is the `ManaSpendFilterView`
`SubtypeSpellsOrUnlockingDoors`, with the subtypes beside it as for `SubtypeSpells`. Unlocking a door is a special action
(CR 116.2), so the restriction says so itself rather than through an ability kind. The pool chip reads "room spells & unlocking
doors", its tooltip "Spend this mana only to cast Room spells or unlock doors." Version 244.

**Mana for special actions and spell classes.** Mana that may be spent only to cast enchantment spells (`EnchantmentSpells`),
to unlock a door (`UnlockingDoors`, CR 709.5e), to turn a permanent face up (`TurningFaceUp`, CR 116.2b, 702.37e, 708) or
to turn a creature face up (`TurningCreaturesFaceUp`: the permanent is a creature as it is turned up, CR 708.2) is the
`ManaSpendFilterView` of that name; "an enchantment spell, unlock a door, or turn a permanent face up" (Creeping Peeper) is the
one union `EnchantmentSpellsOrUnlockingDoorsOrTurningFaceUp`. Mana that may be spent only to cast face-down spells (`FaceDownSpells`, CR 708.4) is that filter, and "cast a face-down spell or turn a creature face up" (Tin Street Gossip) the union `FaceDownSpellsOrTurningCreaturesFaceUp`; mana that may be spent only to cast creature spells with a least mana value, or with {X} in their mana costs (Helga, Skittish Seer), is `CreatureManaValueOrXSpells` with the number in `spend_mana_value`, as `ManaValueSpells` and `ManaValueOrXSpells` have it. Version 245.

**Mana for colorless spells of a subtype.** Mana that may be spent only to cast colorless spells of a subtype or activate
abilities of colorless permanents of it (CR 106.6, 105.2c, 109.2: Eldrazi Temple's "Spend this mana only to cast colorless
Eldrazi spells or activate abilities of colorless Eldrazi") is the `ManaSpendFilterView`
`ColorlessSubtypeSpellsOrAbilitiesOfPermanents`, with the subtypes beside it as for `SubtypeSpells`. The spell is colorless
as it is on the stack, an ability's source as the ability is activated - the layers' colors, an effect's color counted. The
pool chip reads "colorless eldrazi spells & battlefield abilities", its tooltip "Spend this mana only to cast colorless
Eldrazi spells or activate abilities of colorless Eldrazi permanents on the battlefield." Version 249.

**Mana for colorless spells.** Mana that may be spent only to cast colorless spells (CR 106.6, 105.2c: Shrine of the
Forsaken Gods' "Spend this mana only to cast colorless spells") is the `ManaSpendFilterView` `ColorlessSpells`: a spell
colorless as it is on the stack, of any card type and subtype - the layers' colors, a devoid or face-down spell's none, an
effect's color counted - and never an ability. The pool chip reads "colorless spells", its tooltip "Spend this mana only to
cast colorless spells." Version 253.

**Mana for spells.** Mana that may be spent only to cast spells (CR 106.6, 601.2g-h: Klauth, Unrivaled Ancient, Leyline
Immersion and Piracy's "Spend this mana only to cast spells") is the `ManaSpendFilterView` `Spells` (43): any part of the
total cost of casting any spell - its mana cost or alternative cost and every additional cost, a face-down spell's
included - and never an activated ability (a mana ability's included), a special action, cumulative upkeep or a cost paid
as a spell or ability resolves. The pool chip reads "spells", its tooltip "Spend this mana only to cast spells." Version 260.

An unrestricted `SeparatePiles` selection (`AnyNumber`, no parts or candidate restriction) uses the existing non-targeted
`ChooseTargetPromptMessage` presentation; its `TargetsChosenAnswer` is translated to the engine's card selection and
checked by the same validator. A pile-choice mode names its members, with an empty pile named "nothing" (CR 700.3d). The same
holds for a `SeparateFaceDown` selection (the chosen cards are the face-down pile, the prompt says so). A face-up pile is named by its
cards ("Face-up pile: Lightning Bolt, Counterspell") and a face-down pile by how many cards it holds only ("Face-down pile: 2 cards"),
since the player choosing between the piles may not look at them.

A mana ability can be taken back while nothing hidden has been shown and nothing has followed from it. While the last
answer a seat gave activated one, and it and everything since only tapped, sacrificed from the battlefield, removed
counters, added mana or cost life (a land, Black Lotus, Lotus Petal, Pentad Prism, a Treasure), that seat's next priority
or pay-costs prompt offers an `UndoManaAbility` option on the permanent; taking it moves the game back to before the
activation through the game-log tree (`Game::goto`), each seat's handles back with it, and sends an
`EventsRetractedEvent` naming the sequences told of it. Never taken back: an ability whose cost discards (Lion's Eye
Diamond shows the hand), and one that triggered anything (Chromatic Star draws). Any other answer - casting a spell
included - a concession, or anything else happening clears what can be taken back. An undo is an answer like any other,
so a resumed game replays it.

**Controlling another player.** While a player controls another (CR 724: Mindslaver, Emrakul, the Promised End), every
question asked of the controlled player goes to the controlling seat: a request's `Seat` is the seat that answers it and
`ForSeat` the seat whose decision it is (the same seat but for this), its prompt in the answering seat's handles, and an
answer, check or undo from any other seat is `NotYourTurnToAnswer`. The server passes it on as `PromptMessage.ForSeat` (zero
for the seat's own), and never lets the controlling seat offer a draw with the controlled player's priority. Each view says
who controls whom (`PlayerSummaryView.ControlledBy`, and a line in `PendingEffects`, as for an effect still waiting for the
player's next turn), and the controlling seat's view holds what the controlled player sees (CR 724.4): their hand
(`ContentsVisible`), the faces they know, what their questions name - not their sideboard. Conceding is each seat's own (CR
724.6). Nothing in a prompt is specific to the card that gave control, so a later one needs no protocol change. Version 208.

**Companion.** A seat's companion is chosen at deck building (`Companion` on its seat; CR 702.139a) and the server has
checked the deck against its format before the deal, the companion's condition with the `Companions` command. Before the
game, once the starting player is known, each seat's companion whose condition the starting deck fulfils is revealed, with
nothing asked of anyone (CR 103.2b), so nothing a seat sees says what another chose; one whose condition it does not fulfil
stays a hidden sideboard card. A revealed companion stays in its owner's sideboard, revealed: every seat's view holds it as an
object, names it as `PlayerSummaryView.Companion` (none once it is in the game), and another seat's `Sideboard` zone, closed
(`ContentsVisible` false, the whole `Count`), lists it alone in `Contents`. Once a game, with priority in a main phase of
their turn and the stack empty, its owner is offered a `TakeCompanion` option on it (CR 116.2g), described "{3}: Put [card]
in hand."; taking it pays {3} as a special action and puts the card into their hand, where it is a card like any other (CR
702.139c). Version 209.

**Naming a card.** A `NameCardPromptMessage` lists in `Names` only the names the question allows, and its `Kind` is what
the name must be the name of in the card's own words, article and all (CR 201.4a): "a card name", "a nonland card name", "a
card name other than a basic land card name" (Necromentia), "a noncreature, nonland card name". A client captions the question
"[source]: choose [Kind]"; the host refuses a name outside `Names` with `IllegalAnswer`. Version 215.

**A player chosen for one of several objects.** A `ChoosePlayerPromptMessage` whose effect chooses a player for each of
several objects in turn names the one it is asking about as `Subject` (no handle otherwise): Dack Fayden, Helping Hand's "for
each of those permanents, choose a different opponent", verb `GainControlOf`, the permanent the chosen opponent gains
control of. A client captions it with the subject's name, "The player you choose gains control of [Subject]". Version 216.

**Counters moved, not removed.** A `RemoveCountersPromptMessage` whose counters are moved onto a permanent rather than
removed names that permanent as `Onto` (no handle, and left out of the JSON, for a removal): Resourceful Defense's "move any
number of counters from target permanent you control onto a second target permanent you control" (CR 122.5). The choice and
its answer are the same either way. A client captions it as a move onto `Onto`, "Resourceful Defense: move up to 3 counters
onto Memnite", its button "Move 2 counters". Version 261.

**Face down, prototyped, assisted.** A cast by morph or disguise (CR 702.37c, 702.168b) is a `CastSpell` option with
`CastFaceDown`: a 2/2 face-down spell with no name or text (ward {2} for disguise) for `CostText`, {3}, its `Description` the
keyword line ("Morph {3}{W}"), whether the card is in a hand or a permission lets it be cast from elsewhere. The face-down spell
is `FaceDown` on the stack, `Known` with its `FaceDownName` to its controller alone (CR 708.5); a face-down spell or permanent
that leaves for anywhere but the battlefield is revealed (`CardsRevealedEvent`, CR 708.9), to a seat that may never have held a
handle for it. A manifested or cloaked instant or sorcery an effect would turn face up is revealed and stays face down (CR
701.40g, 701.58g): every seat's view of the step that tells its `CardsRevealedEvent` has it `Known` with its `FaceDownName`,
and the opponents' views after that step no longer do (CR 708.5). A face-down permanent offers one `TurnFaceUp` per way to turn it up: for its morph or disguise cost
(`Description` "Turn face up: Morph {3}{W}", `CostText`, `HasX`, `LifeCost` that cost's) or for its mana cost, a manifested or
cloaked creature card's (`Description` the ability's own words, "Turn this permanent face up by paying its mana cost."). A cast prototyped (CR 719.3) has `CastPrototyped`, `Description` the keyword line
("Prototype {2}{R} — 3/2") and `CostText` the prototype's mana cost; `ObjectView.Prototype` is that line for a prototype card in
any zone, and `Prototyped` marks a prototyped spell or permanent, or a copy of one, whose cost, power, toughness and colors in
the view are the prototype's. A cast for a mutate cost (CR 702.140a) is the card's way, its option targeting a non-Human creature
with the same owner; as it resolves with that target legal its controller is asked a `ChooseModesPrompt` of "Put it on top" and
"Put it under" (CR 702.140c). A merged permanent (CR 731.2) is one `ObjectView`, its topmost component's characteristics with
every component's abilities, and `MergedWith` lists its other components, topmost first, each as printed (unknown while face down
to the viewer); the web client writes "Merged with <names>" over a merged permanent's art and in its tooltip. Assist (CR 702.132a) asks the caster a `May` with the verb `Assist` (a `ChoosePlayer`, verb
`Assist`, with more than one other player), then `PayCostsPromptMessage`s with an `AssistStep`: `HelperActivates` and
`CasterActivates` (a window for mana abilities closed by `ConfirmCasting`; `Remaining` is the whole of what is owed),
`HelperAnnounces` (how much of the generic mana the chosen player pays, up to `MostAnnounced`), `HelperPays`, and `CasterPays`
(no mana ability offered; `Assisted` is what the other player paid). The chosen player's steps offer no `CancelCasting`, and
their default answer closes the window, announces nothing more, or assigns the first pool mana offered. Version 217.

**Squad is not kicker.** A `PayCostsPromptMessage` whose optional additional cost is squad (CR 702.157a) sets `Squad`
beside `Multikicker`: `Kicker` is then the whole cost in words, the mana and the rest ("Exile four other cards from your
graveyard"), and the number of times it can be paid is `MostAnnounced`, set by the cards there are, not by mana. A client
says "pay squad for [Spell]", never "kick", and does not speak of mana for it. Version 219.

**A choice that is nothing yet.** `CardChoicePurposeView.Choose` is a card choice an effect asks as it resolves, without
targeting (CR 608.2d), that nothing happens to when it is made ("choose exactly two creatures you control"): the client says
"choose two creatures" and "Choose 2", not a verb of what is done. Version 220.

A draw the players agree to (`docs/rules-exceptions.md`, RX-4) is not a request of the host's: the offer and the answers to it
are the server's (`GameSession.OfferDraw`, `AnswerDraw`, over the C# protocol's `OfferDrawMessage`, `AnswerDrawMessage` and
`DrawOfferMessage`, version 201). Offering passes the offerer's priority, which the host is sent as any `PassAnswer`; once
every other player still in the game has accepted, the session ends the game as a draw from outside the host, as a match
clock running out does (`GameSession.Forfeit`), and nothing more is asked of it.

**Recording for the AI player.** `cantrip-native-host --ai-record DIR` writes every game that ends - won, drawn,
conceded, or closed before its end (a cap: every outcome 0) - into zstd training shards in `DIR`
(`crates/cantrip-ai/src/shard.rs`; `docs/ai-player-plan.md`, "Data"), each decision as the answering seat observed it
and the option it chose, decomposed into the policy's steps. A game still unfinished when the host's input ends is
dropped and counted. Recording is done by worker threads off the request path, and changes no reply
(`crates/cantrip-host/tests/ai_record.rs`); once stdin closes the host finishes the queue, closes its shards, and writes
`DIR/report-<pid>-<ms>.json` (games, samples, bytes, shards, unfinished games, and the answers that made no sample by
request kind and why) before exiting. The recorder is built only with the host's `ai-record` feature (`cargo build -p
cantrip-host --features ai-record`, which `tools/bot-duel.sh`, and `tools\bot-duel.cmd` given `--ai-record`, do), so the
shipping host compiles neither the AI player nor zstd; a host built without it refuses the flags. The flags:

| Flag | Default | |
| --- | --- | --- |
| `--ai-record DIR` | off | where shards go, `cantrip-w<i>-...shard.zst` (a `.part` until closed) |
| `--ai-record-mode full\|decklist\|hidden` | `full` | the information each observation holds; the shard header names it, and the card index its rows are of (`cards`, the engine's own card names) |
| `--ai-record-producer TEXT` | `unknown` | what played the games (the bot lab writes `tactical:<model hash>`) |
| `--ai-record-seeds TEXT` | empty | the seeds the games were dealt from, as the caller describes them |
| `--ai-record-threads N` | 2 | recording workers, each with its own shard |
| `--ai-record-games N` | 0 (no limit) | games a shard holds before the next is started |
| `--ai-record-mb N` | 64 | compressed megabytes a shard holds before the next is started |
| `--ai-record-traces` | off (or `CANTRIP_AI_TRACES=1`, for a table whose command line cannot say it) | each dealt game's trace too, a JSON line each into `DIR/traces/` (`cantrip_ai::trace`, with the table's deal: sideboards, companions, the shuffle, who chooses), so `cantrip-reanalyse` and `cantrip-explore audit` can stand its positions in again. Made from the finished game and written only where it replays as the game up to where it ends; a mana ability activated by hand to pay a cost has no factored form (unless the autotapper would make the same one), so the trace is cut short there and holds the positions before it (`TracesCutShort` in the report) |

A shard recorded here labels each step with the option chosen: its visit field is a one-hot. Self-play shards come
from `cantrip-selfplay` instead (`docs/ai-host.md`, "Self-play"), not from this host. They have the same layout, with
the search's root visit distribution in the visit field and each searched decision's root value in the game's meta
(`root_values`, empty here).

The C# side starts the shared host with `NativeHostProcess.SharedArguments` and stops it with
`NativeHostProcess.CloseShared(wait)`, which the bot lab's `duel --ai-record DIR` uses.

**Playing as the AI.** The AI player answers from a process of its own, `cantrip-ai-host`. It holds a mirror of each
game the table hosts and is sent every command the table is sent. It speaks this protocol plus `AiStart` /
`AiResult`: `docs/ai-host.md`.

The cards a host knows are the ones the native engine has ported (`docs/adding-cards.md`); a deck naming any other
is refused at the deal. The decks under `decks/demo` and `decks/spike` are kept to ported cards, and
`NativeHostGameTests` deals them through the real binary.

**An object offered as it was.** "A source of your choice" (CR 609.7a) may be an object that has since become another by
changing zones (CR 400.7): a permanent that died while a delayed ability naming it waits. A `ChooseCards` that offers one
gives it a handle of its own - not the handle it passed to what it became (`HandleSpace::rebind`), which would answer a
different object - and the view holds it as an `ObjectView` with `Zone` `Gone` (in no zone's `Contents`, so no board or
pile draws it) for as long as the question is outstanding; the client lists it in the choice window with the other
sources. Version 224.

**A merged permanent's cards.** A handle names one object to the seat that holds it, so that the card clicked is the card
answered with. A permanent mutated with, or melded, leaves as one permanent and arrives as several cards (CR 731.3): its
handle goes with its topmost card, and every other card's `ObjectMovedEvent`, from the battlefield as the permanent's own,
names a handle of its own where the seat sees the card arrive, and none (`ViewHandle.None`) where it does not.


Snow mana (protocol 230, CR 107.4h): `RestrictedManaView.Snow` marks mana whose source was snow when it was produced,
including unrestricted units, shown separately from the ordinary `Mana` array. An `AssignMana` option and its
`TakeActionAnswer` carry `Snow` and `PaySnow` independently of the six mana types: the latter chooses a {S} demand
rather than an ordinary symbol. Use `OptionId` and the exact flags/type/restriction/source offered. A mana ability's
`Snow` flag describes its current producer as advice; the engine captures actual quality on production.
`PayCostsPromptMessage` and `UnlessPaysPromptMessage` append `RemainingSnow` as an unsigned count. The oracle-form
`Total` and `Remaining` strings display {S} directly. Ordinary pool/cost behavior keeps false/zero defaults.

When choosing new targets for a spell or ability, protocol 230 sets `ChooseTargetPrompt.KeepOriginal` on the per-target prompt. An empty target answer keeps the identified original target, including one that has become illegal; it is never sent as a candidate solely to represent keeping it (CR 115.7d, 707.10c). The prompt text identifies the original occurrence, and the client labels the empty answer “Keep current target.” For an activated or triggered ability on the stack - choosing its new targets, or changing its target (CR 115.7a) - `Ability` is the handle of that ability's stack entry (the one a "target spell or ability" candidate names it by) and `Source` its source, so a client names and points at that ability apart from another of its source's on the stack and from a source that has left (CR 113.7a). For a spell `Ability` is `Source`, the spell; for a copy of a spell or ability whose targets are chosen as it is made (CR 707.10c), which is on no stack yet, it is `Source` too, and `CopyOf` and the text say the targets are the copy's (protocol 255, below).

For a mana activation, `ColorChoices` names the colors the answer may choose independently of the resulting yield.
`Produces` is fixed mana and `ProducesOfAnyOneColor` is the additional amount of the chosen color. A replacement can
make all choices produce the same fixed mana, leaving `ProducesOfAnyOneColor` zero while a color must still be named.
This meaning is part of protocol version 230.
Cost payment ordering (protocol 230, CR 601.2h): `ChooseCostPaymentPromptMessage` carries `Source` and `Choices`.
Each choice carries a semantic `Label`, the real `Objects` involved (empty for a non-object cost), and an opaque
`Key`. A `CostPaymentChosenAnswer` returns that key exactly. Keys are decimal strings rather than JSON numbers, so
large native ordinals are not rounded by JavaScript or narrowed by a client. The engine rejects malformed or unoffered
keys. The prompt is asked again after each operation, with the still-legal choices; its first choice is the default.
Simultaneous event order (protocol 236, CR 101.4c, 616.1): when one instruction's life changes and zone changes are
replaced together (`Game::pay_life_with_permanents`: Cleansing) and a player has replacement choices to make for more
than one of those events, the engine asks which event's choice they make next with a `ChooseReplacementPromptMessage`
whose `OccurrenceOrder` is true. Its `Sources`, `SourceNames` and `Hints` name the events, not replacement effects: an
object event's source is the object, or `ViewHandle.None` and "Hidden object N" where the seat may not look into its
zone; a life event's source is `ViewHandle.None`, named for whose life total it is. The answer is a
`CostPaymentChosenAnswer` whose `Key` is the event's zero-based index in decimal (not a `ReplacementChosenAnswer`,
whose index is a byte); the first event is the default. The replacement for that event is then asked as usual.

**A mana ability an effect has a player activate.** A resolving spell or ability that instructs a player to activate a mana
ability (CR 117.2e, 605.3a: Drain Power's "target player activates a mana ability of each land they control", asked once for
each activation) asks an `ActivateManaAbilityPromptMessage`: `Source` the spell or ability, `Options` the mana abilities it
allows that can be activated now (`ActivateAbility` options, as a priority's mana abilities are: `ColorChoices`,
`SacrificeCandidates`, `Description`). It is answered with a `TakeActionAnswer` naming one, its color and its sacrifice; there
is no declining it, and its default answer is the first option. A mana cost of the ability is paid in the usual
`PayCostsPromptMessage`. The web client captions it "Drain Power: activate a mana ability" and offers the permanents as
priority does. Version 247.

Protocol 241 adds the cumulative-upkeep-only mana spend filter (CR 106.6, 702.24a); prior filter values are unchanged.

Protocol 242 adds `producesAlternatives` to action options: complete, mutually exclusive mana bundles for one activation. The player chooses the bundle as the ability resolves; existing `produces` contains only mana common to all bundles.

Protocol 243 adds `Pawprints` (key 14) to `ChooseModesPromptMessage` (see **Pawprints** above); every other choice of modes sends it empty.

Protocol 244 adds the Room-spells-and-unlocking-doors mana spend filter (`SubtypeSpellsOrUnlockingDoors`, CR 106.6, 709.5e); prior filter values are unchanged.

Protocol 245 adds the `EnchantmentSpells`, `UnlockingDoors`, `TurningFaceUp`, `TurningCreaturesFaceUp`, `EnchantmentSpellsOrUnlockingDoorsOrTurningFaceUp`, `FaceDownSpells`, `FaceDownSpellsOrTurningCreaturesFaceUp` and `CreatureManaValueOrXSpells` mana spend filters (CR 106.6, 116.2, 702.37e, 708.4, 709.5e); prior filter values are unchanged.

Protocol 249 adds the colorless-spells-of-a-subtype mana spend filter (`ColorlessSubtypeSpellsOrAbilitiesOfPermanents`, CR 106.6, 105.2c, 109.2); prior filter values are unchanged.

Protocol 250 adds soulbond (CR 702.95): `PairedWith` (key 70) on `ObjectView`, the creature a creature on the battlefield is
paired with (each of the two names the other; none for an unpaired creature), and the `Pair` card-choice purpose (39), the
creature a soulbond ability pairs its source with as it resolves - up to one, none chosen being no pair.

**A choice made as one of several players in turn.** Protocol 251 adds `ChoiceMadeEvent` (union key 32), sent to every
seat as the choice is made (the engine's `Event::Chose`), so that a player choosing after another in turn order knows what
was chosen before it is acted on (CR 101.4, 101.4b: "each player sacrifices a creature" is each player's creature chosen in
turn, then all of them sacrificed together). It is sent only for such choices - several players asked in turn by one
instruction before what they chose is done together (the engine's `Game::choosing_in_turn`). One player's own choice as
their spell or ability resolves is not sent (what it does shows it; a "yes" to Nissa, Steward of Elements' 0 with nothing
entering would say what the top card is not), nor is a choice made in secret. `Player` chose, as `Source` resolved; one
question's answer is one event: the `Objects`
chosen, for `Purpose` (a `CardChoicePurposeView`, `Choose` where the question says nothing more), each `ViewHandle.None` to
a seat that may not look at it (a card chosen in a hand is chosen face down, CR 101.4a: the seat learns that a card was
chosen, not which); the `Players` chosen; the `Options` chosen of the card's own answers, by their text ("Lose 4 life"); the
`Number` chosen; with `Paid` set, whether a payment the resolution asked of the player ("unless they pay {3}", CR 118.12)
was made or declined; with `May` set, whether a "you may" was answered yes. All of them empty is a choice that allowed none
and chose none ("you may put a card from your hand onto the battlefield"). Only choices a player was asked are sent: one the
rules made for them (the only creature they control) is none. Among the turns, a color, card name or creature type chosen
is not sent, nor the answer to a question whose meaning rests on a hidden card (a "you may" about one, or an option offered
whether or not the hand holds a card of the kind, CR 400.2): the cards then chosen are, face down.

**A bounded X paid as a spell or ability resolves.** Protocol 252 adds `MostX` (key 24) to `UnlessPaysPromptMessage`:
while `ChoosingX`, the most X may be where the card's text bounds it ("X can't be greater than the amount of life you
gained this turn", "where X is less than or equal to the amount of life you gained", CR 107.3f); `IncreaseX` is not among
the options once `X` is there. Absent where nothing bounds X but what the payer can pay. An X the text defines ("where X
is the number of +1/+1 counters on it", CR 107.3c) is not chosen at all: `ChoosingX` is false, and `Total` is the cost at
that X.

Protocol 253 adds the colorless-spells mana spend filter (`ColorlessSpells`, 41; CR 106.6, 105.2c); prior filter values are unchanged.

**Mana for costs that contain {X}.** Protocol 254 adds the spend filter `XCosts` (42): "Spend this mana only on costs that
contain {X}" (Rosheen Meanderer, CR 106.6, 107.3) - any part of a spell's total cost, an activation cost, a special action's
cost, a cost paid as a spell or ability resolves or a cost to attack, whatever X is. Prior filter values are unchanged.

**New targets for a copy being made.** Protocol 255 adds `CopyOf` (key 16) to `ChooseTargetPromptMessage`, a `CopyOfView`:
when new targets are chosen for a copy as it is made (CR 707.10c), what it copies - `Spell` (Fork, Twincast, storm),
`ActivatedAbility` or `TriggeredAbility` (Rings of Brighthearth, Strionic Resonator) - and `None` for every other question.
The copy is on no stack yet and is not what `Source` names (the spell copied, or the ability's source; `Ability` is `Source`),
so a client words the targets as the copy's: "Choose a new target for the copy of Lightning Bolt", "the copy of the
activated ability of Goblin Bombardment", never as the original's. The text says so too: "Choose a new target for the copy,
or none to keep the one it copied."

**The zones a search searches.** Protocol 256 adds `Zones` (key 12) to `SearchLibraryPromptMessage`: the kinds of `Owner`'s
zones searched (CR 701.23a), in the order `Library` lists their cards - `["Library"]` for most searches;
`["Graveyard","Hand","Library"]` for "search target opponent's graveyard, hand, and library" (Necromentia, Deadly Cover-Up);
`["Sideboard","Library"]` for "your library and/or outside the game" (Turtles Forever); and without `Library` when the library
search can't be made (Ashiok, Dream Render), only the other zones then being searched. A zone searched is named even when
it holds no card, so the client titles the search by the zones searched ("Search Bot2's graveyard, hand and library"),
never by the cards it happens to list. The request's `RequestKind::SearchLibrary` carries them as `zones`.

Protocol 260 adds the spells mana spend filter (`Spells`, 43; CR 106.6, 601.2g-h): "Spend this mana only to cast spells"
(Klauth, Unrivaled Ancient). Prior filter values are unchanged.

**What the source of mana was.** Protocol 263 adds `SourceWas`, a string, to `RestrictedManaView` (key 11) and to an
`AssignMana` option (key 40): what `Source` was as it produced this mana (CR 106.3), of the kinds the rules that tell the mana
apart ask about - "Cave", "creature", "artifact, Treasure" - and empty for none of them, or for mana not told apart by it. The
source may be something else by now and may have made mana as both, so one source's mana of one color can be two chips and two
options that differ in `SourceWas` alone: a client matches a chip to its option by it too, and says it ("from Hidden Volcano
(Cave)"). The answer names the option by its `OptionId`; without one, an answer that could be either lot is refused.
`RestrictedManaView.Source` and the option's `Source` are now also set on mana with a spending restriction, where a rule tells
it apart by its source from other mana of that restriction, and `SourceWas` where it differs from that of any other mana in the pool. `Source` is set only where a rule asks whose mana it is ("mana
produced by Barracks of the Thousand", a "when that mana is spent" ability's); where the rules ask only what the source was,
it is none and the mana of every such source is one chip and one option, named by `SourceWas` ("Cave mana").
