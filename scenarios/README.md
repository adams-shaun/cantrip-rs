# Game scripts

Each `*.cantrip` file here is one test case of the engine's scenario corpus. A script is two ordered decklists, a
sparse list of actions, and the state the game should end in. The harness is `crates/cantrip-script`
(parser, runner, state dump): `cargo test --profile cards --workspace` plays every scenario whose cards the engine has
(`crates/cantrip-script/tests/scenarios.rs`), and `cargo run --profile cards -p cantrip-script --bin corpus -- --card "Name"` runs one card's
scenarios and prints the full report of any that fail (`docs/adding-cards.md`). The corpus began as the C# engine's
test suite; the C# engine and its harness are gone, and this folder is the engine-independent record of what a card does.

```
# comment lines start with #

[Bot1 Deck]            top of the library first; the first seven cards are the opening hand
Island
4 Island               (or: Island x4)

[Bot2 Deck]
...

[Actions]
Bot1.Hand.Island.Play
Bot2.Hand.Duress.Cast(Bot1)
[T5 Bot1.Main2]        wait for a step: [Bot1.Main2], or with a turn number
? Stack.Count = 1      check the state right here
! Bot1.Hand.Island.Play   Bot1's next priority must not offer this

[Expect]
Bot1.Graveyard = Counterspell
```

Bot1 goes first and libraries are not shuffled, unless the script has an `[Opening]` section (below).

A line answers for the player it names, as the rules ask that player: while another player controls them (CR 724:
Mindslaver), `Bot2.Hand.Shock.Cast(Bot2)` is still Bot2's line, though Bot1 makes the choice; a table drives it from
the seat answering (Bot1's, when Bot1 is a page).

A game of three to eight players (the most a game deals, `MAX_SEATS`) names more decks, `[Bot3 Deck]` to `[Bot8 Deck]`, and
everything that names a player (`Bot3.Hand.Island.Play`, `Bot1.ChoosePlayer(Bot4)`, `Bot3.Life`) takes them in turn order
after Bot2, as do `[Life]`, `[Variant]`, `[Auto Mana]` and each player's sideboard, companion and commander. The first player of a
game of more than two draws on their first turn (CR 103.8a). A script with no `[Bot3 Deck]` is the duel it always was.

## One card's scenarios

`corpus -- --card "Name"` runs the scenarios that **use** the card: those where a line of a section that gives a player
cards - `[BotN Deck]`, `[BotN Sideboard]`, `[BotN Companion]`, `[BotN Commander]`, `[Basic Lands Outside]` - deals it,
by its whole name (any count, `4 Name` or `Name x4`, ASCII case aside) or, for a double-faced card, either face's name,
or for a split card either half's (CR 709.4a). A deck holds cards, so a name that is no card's is refused as the game is
dealt, saying what it is and what to list: an Adventure's, an Omen's or a prepare spell's (list its card), a meld pair's
back face (list the two cards; CR 713.1b), a dungeon (CR 309.2), a token's.
Every card in a game comes from those sections, so a line that plays the card always has one of them behind it. A
comment, a line of the actions or the expectations, or another card whose name holds this one's (`Grapeshot Catapult`
for Grapeshot, `Altar of the Wretched` for The Wretched) is no use of it. Neither is another card that is built from
this one's definition - a prepare spell, a token or a spell made of it (Emeritus of Woe prepares Demonic Tutor, Mutable
Explorer makes a Mutavault token, Diabolic Tutor casts Demonic Tutor's spell): those scenarios run this card's code but
are the other card's, so a change to a definition another card reuses runs that card's scenarios too. A card no line
deals, because it only ever comes of other cards, is used by the scenarios that deal **every** card it is made of: a
meld card's combined back face (CR 713.1), which exists only as the two cards of its pair melded, so `--card "Ragnarok,
Divine Deliverance"` runs the scenarios that deal both Vanille, Cheerful l'Cie and Fang, Fearless l'Cie. A file whose
text names the card but does not parse is run too, and reported failing. The total the run prints is exactly what it
ran - `N scenarios: N pass` when all is well. A run that finds none says why on the line after it and fails: exit 2
for a name no card of the engine has (a misspelling, or a card not implemented yet), 1 for a card no scenario uses
yet. The card tools that list a card's scenarios without running them (`new-card.py`, `card-check.py`,
`card-mutate.py`) name the same files (`crates/cantrip-script/src/select.rs`, `tools/maintenance/card_scenarios.py`).

## Commander games

`[Format] Commander` starts a Commander game (CR 903), including the format's 40 starting life and command-zone rules.
Designated commanders are separate from library decks and named one per line under `[BotN Commander]`; a seat may name
two commanders for a partner pair. Scenario setup does not validate deck construction or commander eligibility; it only
passes the chosen commanders and Commander format flag to the game engine. Color identity, singleton construction, and
partner eligibility remain deck-building checks outside the scenario harness.

```
[Format]
Commander
[Bot1 Commander]
Probe Commander
[Bot2 Commander]
Partner A
Partner B
```

`BotN.Command` is the list of that player's designated commanders still in the shared command zone; it is empty after
they leave it. `BotN.Commanders` is every card of theirs that carries a commander designation wherever it is, named as
it currently is (a merged permanent by the name it shows), and `BotN.CommanderColorIdentity` is their commanders'
combined color identity in WUBRG order, `(none)` for a seat with no commander. `BotN.Commander.<Name>.CastCount` counts
successful casts of that commander from the command zone, and
`BotN.Commander.<Name>.DamageTo.BotM` is the combat damage that physical commander dealt to BotM across zone changes.
For a same-named pair, labels include `#1` and `#2`. These totals come from the event history, so replay and undo restore
them with the rest of the game.


## In the browser: `# Browser` and `Client.`

A scenario also plays at a real table with Bot1 a browser page (`docs/scenarios-in-the-browser.md`): the table plays the
script, and the page is clicked through each of Bot1's answers, which must be exactly what the line means - so every
line is shown to be reachable by a person clicking. A `# Browser` line puts a scenario in that suite (a wall-clock test:
`tools\test.cmd /filter "FullyQualifiedName~ScenarioInBrowser"`); `tools\scenario-in-browser.cmd name` plays any one in a
window to watch.

A key starting `Client.` is about what the page shows, not the game's state, and is skipped by a headless run. Only the
browser suite judges it, so a scenario with one must be marked `# Browser` (a line of its own) and played there once: the
parser refuses a `Client.` check in an unmarked scenario, which nothing would run:

```
? Client.Bot1.Stack.Count = 1            while an equip ability is paid for, the stack row shows it alone
? Client.Bot1.Arrows = player 2; Blood Token   what a resolving ability's arrows point at
```

| Key | The page for that player shows |
| --- | --- |
| `Client.Bot1.Stack`, `.Hand`, `.Battlefield`, `.OpponentBattlefield` | the cards in that row, compared as a set; each with `.Count` |
| `Client.Bot1.OpponentHand` | the cards known in the opponent's hand: empty when nothing in it has been shown |
| `Client.Bot1.Button.Undo` | `shown` or `absent`: a button whose label holds the text |
| `Client.Bot1.Button.No blocks.Enabled` | `true` or `false`: whether the dock's button whose label holds the text can be pressed (a disabled one is drawn but waits, as the blockers' button does for a requirement unmet); with no such dock button, a button in view labelled exactly so (a resolving payment's X stepper: `Button.+.Enabled`); `absent` with neither |
| `Client.Bot1.Arrows` | what the latest resolution's arrows point at: card names, or `player 2` |
| `Client.Bot1.TargetLabels` | the labels on the arrows from the spell on the stack to its targets, as drawn: which part of the spell each target is for (`Turn; Burn` for a fused split spell's halves), empty where none says |
| `Client.Bot1.Over` | `true` once the page says the game is over |
| `Client.Bot1.Prompt.Title`, `.Detail` | the dock's caption and its line under it for the question asked now: what the choice says it does |
| `Client.Bot1.Prompt.Modes` | the options of a choice of modes, as buttons: an additional cost's, with its cost in words |
| `Client.Bot1.Choices` | the cards the choice window offers for the question asked now, compared as a set: a library searched, a hand chosen from, an object that has left its zone (shown as it last existed) beside one still on the battlefield |
| `Client.Bot1.Confirm` | the label of the button the last choice of cards was confirmed with ("Behold it"); nothing when the last click answered by itself |
| `Client.Bot1.Log.Has` | the game log has a line with exactly this text (cards in it in brackets), shown as the value or as nothing |
| `Client.Bot1.<Row>.<Card>.TypeLine`, `.Rules`, `.Status`, `.Annotation`, `.Counters`, `.Damage`, `.FaceDownName`, `.Halves` | what the face of that card says: its type line (`Kindred Artifact - Shapeshifter, every creature type`), its rules lines joined by ` / ` (granted keywords after the printed text, a printed line that was lost prefixed `(grey) `, any other lost ability as `Lost: ...`), the status words at its foot (`CAN'T BE COUNTERED`), the line over its art (`Playable this turn`, or a permanent's one chosen quality: the name Petrified Hamlet chose). `.Counters` is the pills drawn across its art, `3 × incubation` (several joined by `; `), empty with none. `.FaceDownName` is what a face-down card really is, to the page that may look at it (CR 406.3; empty to one that may not). `.Damage` is the marked damage drawn beside its power and toughness, `-3`, empty with none. `.Halves` is a split card's halves as its face draws them side by side, `Turn; Burn`: a fused split spell on the stack is both, a half cast alone none. `<Row>` is `Stack`, `Hand`, `Battlefield`, `OpponentBattlefield`, `Exile`, `OpponentExile` (a hidden card is `(hidden)`) or `Graveyard`, which the page opens to read, as a player does |
| `Client.Bot1.Battlefield.<Card>.Pile` (and `OpponentBattlefield.`) | how many cards share the pile it is drawn in, itself included: `1` for a card no other on its row looks like, `2` for one piled with a twin (`Memnite#2.Pile`) |
| `Client.Bot1.Mana` | the mana pool's chips as drawn, `2 Blue (land abilities); 1 Red`: how many of each kind, and the caption of mana a restriction limits (CR 106.6) |
| `Client.Bot1.Facts`, `.OpponentFacts` | the facts beside a player's life total, as a set: `The next spell you cast this turn can't be countered` |
| `Client.Bot1.Own`, `.Own.Tooltip` | the abilities and actions the player has of their own, which no card offers, on their rail (CR 605.1a, 611.2a; CR 116.2c): the buttons over the piles and the chips beside the pool as they read, `Guardian Angel · {1}; Channel · 1 life`; a button's tooltip says what it does |
| `Client.Bot1.Exile.Lit`, `.Open`, `.Caption`, `.Tooltip` (and `OpponentExile.`) | the Exile button over a player's piles: `true` when a card in it may be played, `true` when its window is open (it opens on its own when every target is in exile), what it says, its tooltip |
| `Client.Bot1.Command.Lit`, `.Caption`, `.Tooltip` | the Command zone button over a player's piles: `true` when a commander in it is offered an action (a cast, or an ability that functions there: commander ninjutsu), what it says (`Command zone  1  ·  1 playable`) and its tooltip |
| `Client.Bot1.Sideboard.Caption`, `.Tooltip` (and `OpponentSideboard.Caption`) | the Sideboard button over a player's piles, into the cards they own outside the game: what it says (`Sideboard  2`) and its tooltip; nothing where there is no button, as on the opponent's rail, whose sideboard is hidden |
| `Client.Bot1.Graveyard.Lit`, `.Note` | the graveyard pile: lit when a card in it can be cast, and the note its tooltip adds |
| `Client.Bot1.Dock` | the dock's buttons in order |
| `Client.Bot1.Menu` | the rows of the menu the last card action opened, empty when it opened none (a card with one thing to do); a row is judged when the menu opens, not after the click |
| `Client.Bot1.Targeting` | what the dock said while the last card action's targets were picked, its title and its line: `Target for Dragonfire Blade / Costs {1} targeting Dwarven Mauler  ·  1 possible target`; empty for an action with no targets |

Only Bot1 is a page for now, so only `Client.Bot1.` keys can be judged, and the parser refuses any other; what another
player sees is a key of the game's state (`BotN.Sees.BotM.Hand`).

## Known bugs

A scenario asserts what the rules require, never what the engine happens to do. When the engine or a card gets it
wrong, the scenario is still committed - asserting the correct outcome - with a marker line at the top:

```
# Known bug: Clarion Conqueror bars an ability of a card in hand (CR 109.2).
```

A marked scenario is expected to fail (a panic counts): `cargo test` passes it while it fails, and `corpus` counts it
under "known bugs", apart from the failures. The day it passes, both report it as fixed - an error until the marker
line is removed in the same change as the fix. A scenario is never deleted, weakened or rewritten to pass because the
engine is wrong, and never kept outside `scenarios/`.

Every known bug also has an entry in `docs/known-issues.md` - its severity, notes and the scenarios that show it -
added with the marked scenario and deleted with the fix.

## Outside the game: `[Bot1 Sideboard]` and `[Basic Lands Outside]`

```
[Bot1 Sideboard]       the cards Bot1 owns outside the game (CR 100.4, 400.11a), as a deck is written
Lightning Bolt
2 Counterspell

[Basic Lands Outside]  a Limited game: every sideboard holds any number of these basic lands
Island
Mountain
```

A player's sideboard is what an effect that brings a card into the game from outside it chooses among (CR 400.11b: North
Wind Avatar). Only its owner may look at it (`BotN.Sideboard` is the dump's, which sees everything). A card brought in is
in the game until it ends; a basic land of `[Basic Lands Outside]` brought in leaves another of it outside, since a Limited
sideboard holds any number (Magic Tournament Rules). A player with no section has nothing outside the game.

```
[Bot1 Companion]       the companion Bot1 chose at deck building (CR 702.139a): one card, dealt into its sideboard
Lurrus of the Dream-Den

[Minimum Deck Size]    the format's minimum deck size, which a companion's condition may name: sixty in Constructed
60
```

A companion chosen at deck building is revealed before the game, nothing asked, if the deck fulfils its condition (CR 103.2b);
otherwise it stays a sideboard card. A scenario names no format: it is Freeform, with no deck-construction restriction and
no minimum deck size, unless a `[Minimum Deck Size]` section gives one (sixty in Constructed, CR 100.2a; forty in Limited,
CR 100.2b). `Bot1.Sideboard.Lurrus of the Dream-Den.TakeCompanion` takes the special action that puts the revealed
companion into the hand for {3} (CR 116.2g), paid with the mana abilities that follow as a cast is; `BotN.Companion` is the
card BotN revealed, empty for none. In the browser, `Client.Bot1.Companion` and `OpponentCompanion` are the cards in the
companion windows, and their `.Corner` where each stands.

## A real start: `[Opening]`

```
[Opening]
Chooser: Bot2          optional; Bot1 chooses otherwise
```

With an `[Opening]` section the game starts as a real one does (CR 103): nobody is fixed to go first, the chooser is
asked to play or draw first **before any hand is dealt**, and then each player, the starting player first, keeps or
mulligans (CR 103.5, the London mulligan). The hands are still the first seven of each decklist; a mulligan shuffles
the hand back with the game's own generator, so after one a script names counts, not cards — or uses a deck of one card
repeated, so the shuffle cannot matter.

| Line | Answers |
| --- | --- |
| `Bot1.PlayFirst` · `Bot1.DrawFirst` | who takes the first turn, asked of the chooser (default: play first); `DrawFirst` hands it to the next seat, which in a duel is the other player |
| `Bot1.Keep` · `Bot1.Mulligan` | keep the hand or take a mulligan (default: keep) |
| `Bot1.Choose(Island)` | after keeping with mulligans taken, the cards put on the bottom, the last named lowest (default: the first in hand) |

`[Handover Bot1.PlayFirst]` and `[Handover Bot1.Mulligan]` stop on those questions for the web client.

## Dice: `[Dice]`

Randomness belongs in fuzzing, so a scenario says what a die shows. A `[Dice]` section lists the faces (1 to 20) the dice show
in the order they are rolled, `6; 1; 3`; once they are used up dice are random again. Comet, Stellar Pup rolls one.
A coin flip is a two-sided die (CR 705.1) and takes its face from the same list: face 1 wins the flip, face 2 loses it. So does a
choice made at random (CR 701.9c): one of N things is a die of N sides (up to 20), face k choosing the k-th (the first card of
a graveyard, the first opponent in turn order). Every roll, flip and random choice goes through the game (`roll_die`, `flip_coin`,
`choose_at_random`) and is recorded as `DieRolled`, `CoinFlipped` or `ChosenAtRandom` in the event history, where triggers
("whenever you flip a coin", "win a flip", "roll a die") see it.

## Shuffles: `[Shuffles]`

A shuffle's result is random, so a scenario never asserts where one put a card. Where it must show that a shuffle came after
a move or left a card where the move put it (CR 701.24g: Darksteel Colossus shuffled in under the cards Library of Leng put on top in the same discard), a
`[Shuffles]` section fixes the game's first shuffles, one line each, in order (at most 32): `Reverse` reverses the order of
what it shuffles instead - the cards on top before it end at the bottom - and `Keep` leaves that order as it is, so a card
put on top as it is shuffled in stays on top (a token Chaos Warp shuffles into a library, over the card it reveals). The
draws or the library then show where the cards are. Once they are used up shuffles are random again.

## Starting life: `[Life]`

A scenario that needs a player near death says so instead of playing the life away: a `[Life]` section gives a starting life
total (not the starting life of the format, so "half your starting life total" is unchanged), one player per line, `Bot1: 1`.
A player it does not name starts at 20.

## A variant's start: `[Variant]`

```
[Variant]
Bot1: life 30; hand 5; maximum 9; emblem Chandra, Awakened Inferno emblem
Bot2: hand 9
```

What a variant sets of a seat's start, the way Vanguard does (CR 902.3-902.5), one player per line, each part optional and
separated by `;`: `life` is its starting life total, which "half your starting life total" reads (CR 103.4); `hand` its
starting hand size, the cards it draws for its opening hand and for each mulligan (CR 103.5a); `maximum` its maximum hand
size before any effect sets one (CR 402.2, 902.5b; Reliquary Tower's "no maximum" still replaces it); and each `emblem`
an emblem it begins the game with in its command zone, by name (CR 114.4). A player it does not name starts as the format
says. Unlike `[Life]`, which sets a life total after the deal, this is the start itself.

## The event limit: `[Event Limit]`

A game that reaches the most events the engine records (`MAX_GAME_EVENTS`) is a draw (`docs/rules-exceptions.md`, RX-1),
which only a loop played for a very long time reaches. A scenario of such a loop sets a small limit instead, one number,
`5000`: the game is drawn between two frames once its history is that long, with `DrawReason = EventLimit`.

## Auto-mana: `[Auto Mana]`

A payment's window for mana abilities is the player's until they close it, whether or not the pool already covers the cost
(CR 601.2g). With auto-mana - the web client's setting, said with each action a seat takes (`Player::manual_mana`) - a
covered cost is paid from the pool at once and nothing is asked (owner ruling 2026-12-06, #3838). Every scenario seat plays
with auto-mana unless the scenario says otherwise, and a scenario fails where a seat with auto-mana is asked a window its
pool covers, whatever its life total. An `[Auto Mana]` section says which seats play without it, one player per line, `Bot1: off`
(`on` is the default): the seat starts the game so (`Setup::manual_mana`), and every window of its whose cost the pool
covers is asked and answered by its lines - a mana ability's `Activate`, `Bot1.Choose(Close mana window)`, `Bot1.Cancel` -
its checks read there; one no line answers fails the scenario, saying so. Such a window is asked only where a mana
ability can be activated in it, one that works from the hand included, and closes by itself where none can
(`simian-spirit-guide-in-hand-the-covered-window-of-a-seat-without-auto-mana-is-asked`,
`an-island-in-hand-the-covered-window-of-a-seat-without-auto-mana-is-not-asked`). A page playing the seat in the browser
says with each action what its own Auto-mana setting is; the table gives the script's answer, which says nothing, so the
seat plays as the scenario says.

## Starting conditions and the board

A scenario may set its starting conditions - life totals (`[Life]`), a variant's start (`[Variant]`) and dice (`[Dice]`) - but every counter and every
piece of board state comes from game actions: a player near ten poison counters gets them from infect or toxic damage or
a card that gives them, played in the script, never from a section that writes them.

## How lines are played

There is **one cursor for the whole list**. When the engine asks a player something, the line under the cursor is
tried. If the line belongs to that player and the prompt offers what it describes, it is taken and the cursor moves on.
Otherwise the player gives a default answer: pass, no attackers or blockers, decline to pay, discard the newest cards.

Because of that, a line happens **as soon as it can**. Use a wait (`[Bot1.Main2]`) when that is too early, or
`Bot1.Pass` to give up priority once. For example, to tap lands while Mana Leak resolves rather than in response to it.

A `? Key = Value` check runs at the next prompt after the line before it. Right after a cast, the spell is still on
the stack, so check the battlefield after a later line or a wait. A cast with `X:` or `Kicked:` stops first where
X or the kicks are announced (CR 601.2b), before anything is paid, even from a pool that covers the cost: the pool is
untouched, and the card has left the hand for the stack (CR 601.2a) but is not yet among the spells `Stack` lists, so the
dump shows it in no zone. A check written straight after such a cast reads that; write `BotN.Choose(Confirm X)` before it
(the pool is then paid and the spell listed on the stack), or check after the mana abilities that pay it or a wait.

Every answer a line gives must be taken by a question. A line under the cursor that is never asked fails once it has waited
four turns, or when the game ends first. What a cast or activation line names for the questions it brings - `X:`, `Kicked:`,
`Convoke:`, `Delve:`, `Sacrifice:`, `Colors:` - fails the line if any of it is still untaken when that cast or activation is
over (its player's next priority, or the end of the game): an `X:` on a spell that announces no X, a `Kicked:` its cost offers
no kicker for, a `Delve:` of more cards than the payment offers, `Colors:` on a mana ability that asks none, or a `Bot1.Cancel`
that takes the cast back at its announcement, before the X the line names (write `Bot1.Choose(Confirm X)` before the
`Cancel` to cancel at the payment, and `! Bot1.PayCost(Mana: short)` between them to show the payment can't be finished). `Colors:` answers the "any combination of colors" question of the mana ability the line
activates, at priority or while paying (`Bot1.Battlefield.Orcish Lumberjack.Activate(Sacrifice: Forest; Colors: R,R,G)`), and
fails the line where it is no answer to it: more or fewer colors than the mana it adds, or a color it cannot add. `Spend:`
units are taken one per question that asks which mana to spend; where the pool pays a cost one way only, the engine asks
nothing and spends it at once (CR 601.2h), and the units left must then agree with the mana the payment spent, as the
history records it (`Event::ManaSpent`): every unit named for a payment is matched with a unit of mana its player spent on
that payment - a mana ability's line's units with what its own mana cost took, the cast's or activation's line's with what
the spell or ability took, not what the mana abilities activated while paying for it took - of its type, from the source its `from` names, of a source that was or was not what it says as it produced the mana (`Snow` or `NonSnow`, `Cave` or `NonCave`),
`Riding` or `NonRiding` as it says - in any order, since
mana spent one way is spent all at once. A unit that matches nothing spent - another type, a unit more than the payment
spent - fails the line once the cast or activation is over, naming the mana spent. What restricts it is judged too (a bare `R` is ordinary mana, `R GainsHaste` only mana that restriction
limits, CR 106.6): the record does not say it, so it is read back from the pool, the entries the payment took its mana
from, each with its source and restriction; where that can't be told - the mana of one source of more than one restriction
taken out and put back - the line fails as unjudgeable. Which units paid {S} and the type a unit was spent as though it
were are in neither the record nor the pool: a unit no question took that says `for {S}` or `for mana`, and one of a type
the payment may spend as though it were another (Sunglasses of Urza's white as red, CR 609.4b, as the engine reads it
where the payment began and where it ended; `as` or bare), fails as unjudgeable - name such units where the payment asks
which mana to spend (give the pool a choice), or leave them out. An `as` that no rule allowed in the payment fails as
wrong. Mana spent "as though it were mana of any color" or "of any type" (Mycosynth Lattice, a permission to cast a
spell) is named by its own type, bare: such a payment pays the cost's colored symbols as generic mana, and offers no
`as`. A line
after a handover is never played, and fails too. To show that a question is not
asked, refuse it (`! Bot1.Hand.Walking Ballista.Cast(X: 1)` after the cast, see [Refusals](#refusals)); never answer it.

A cast an effect makes as it resolves — cascade's, Etali's — has no `Cast` line to say an X or a kicker on, so it is
announced with X of 0 and unkicked, and paid out of the pool; its other questions (a target, teamwork's creatures)
are answered by lines as usual. Where a "you may" makes the cast, `Bot1.Accept(X: 5)` announces that X (a miracle cost
that includes {X}, CR 107.3a), and where an effect requires it with no "you may" (Word of Command's "the player plays that
card if able"), `Bot2.PayCost(X: 1)` does, and `! Bot2.PayCost(X: 2)` before it says X can't be announced as 2 there.

A **refusal**, `! Bot1.Graveyard.Embereth Shieldbreaker.Cast`, says what must *not* be offered; see [Refusals](#refusals).

An **answer the engine must refuse**, `~ Bot2.PayCost(X: 3)` or `~ Bot2.Target(Bot1.Battlefield.Ornithopter)`, is given as the line
says, and the script fails unless the engine refuses it; the question is then asked again, for the next line to answer. A
required cast's search refuses an answer an attempt has already failed by that its question could not leave out (Word of
Command: a set of targets, an X between live ones; `cantrip_rules::required`). Only that refusal passes: an answer the engine
refuses for anything else - one that is no legal answer to the question at all - fails the line, with the engine's reason.
On a resolving payment that chooses X, `~ Bot1.PayCost(X: 4)` raises (or lowers) X toward 4 a step at a time, as
`PayCost(X: 4)` does, until the payment offers no step further - X can't be 4, past the bound the text gives it ("X can't be
greater than the life you gained", CR 107.3f) - and the payment is asked again where X stopped, for the next line: a
`? Client.` check of the stepper at the bound, then the X paid. It fails if X reaches 4.

`Bot1.Undo` takes back the latest mana ability Bot1 activated, as the table offers it (`cantrip_engine::undo`): the
game goes back to before it and Bot1 is asked again. It is offered while that activation and everything since only
tapped, sacrificed from the battlefield, removed counters, added mana or cost life (a land, Black Lotus, Lotus Petal,
Pentad Prism, a Treasure); never for an ability whose cost discards (Lion's Eye Diamond) or one that triggered
anything (Chromatic Star). Any other answer clears it, a pass or a cast spell included, so tap after the spell you
want to pay with has resolved. `! Bot1.Undo` says nothing may be taken back at Bot1's next priority or payment. `! Bot1.PayCost` says Bot1's next "unless pays" question does not offer paying (the mana they hold cannot pay it), and `! Bot1.PayCost(Mana: short)` says so too there, and at the payment of a cast or activation that it can't be finished (see Actions). The bare refusal - and its `X:` and `Times:` forms below - judges only an "unless pays" question: met first by Bot1's payment for a cast, an activation or a cost to attack or block, which offers no `PayCost` to refuse, it fails as proving nothing - write it after that payment, once the spell or ability asking "unless pays" is resolving, or say `Mana: short` if that payment is the one that can't be finished; `! Bot1.PayCost(Times: 4)` says the next question to pay a cost a number of times does not allow that many (past "up to three"). `! Bot1.PayCost(X: 1)` instead says that X cannot be chosen at the next payment: a fixed cost has no X choice, even when paying it is offered. On an X question it tests the actual picker on an isolated fork, including its limits, without changing the real question. This asserts the choice of X, independently of whether the current pool could pay that amount. An explicit `X:` on an ordinary positive `PayCost` fails rather than being ignored.

The script ends when every line is played and the stack is empty. A line that isn't possible within 4 turns fails.
The failure report shows what each player was last offered, written as script lines, followed by a trace and a full
state dump.

The cursor is matched against whatever question is outstanding, not against a turn, so the **opening-hand window**
(CR 103.6) is scripted with ordinary lines placed before any turn's. A card in an opening hand that offers an action
— Gemstone Caverns' "you may begin the game with this card on the battlefield" — asks its holder before turn one
begins, and `Bot2.Accept` / `Bot2.Decline` answers it; the trace writes those moments as `T0 Untap`. Unanswered, the
default declines, so a scenario that does not care about such a card need say nothing.

## Actions

| Line | Answers |
| --- | --- |
| `Bot1.Hand.Island.Play` | play a land |
| `Bot1.Hand.Lightning Bolt.Cast(Bot2)` | cast; arguments are targets |
| `Bot1.Hand.Mind Twist.Cast(Bot2; X: 3)` | X is raised and pool mana applied automatically |
| `Bot1.Hand.Wheel of Fortune.Cast` with `{R}{R}{R}{B}` floating | when the pool could pay in more than one way, the engine asks which mana; a script takes the first kind offered, which is the engine's own preference (restricted mana, then colourless, then colours the cost does not name) |
| `Bot1.Battlefield.Chromatic Star.Activate(Color: Red; Spend: B)` | `Spend:` (on any cast or activation) names the pool mana to put towards a cost the pool could pay in more than one way, one per question in the order asked, comma-separated — a symbol (`W U B R G C`) for unrestricted mana, or the symbol and what restricts it (`R GainsHaste`, `C ArtifactSpells`, `R InstantOrSorcerySpells`, `B PlaneswalkerSpells`, `U Abilities`, `U LandAbilities`, `C ArtifactAbilities`, and for subtypes `R DragonSpells`, `G DragonOrOmenSpells`, `G ElfCreatureSpells`, `G ElfCreatureSpells, CantBeCountered`, `G LegendarySpells`, `G LegendarySpells, CantBeCountered`, `G NoTypeCreatureSpells` for a chosen type never chosen, `U NoncreatureSpells`, `B ManaValue4OrGreaterSpells`, `G ManaValue5OrGreaterOrXSpells`, `R ElementalSpellsOrAbilities`, `W EquipmentSpellsOrEquipAbilities`, `G ElementalCreatureSpellsOrAbilities`, `R CreatureSpells`, `G CreatureAbilities`, `C AbilitiesOfArtifacts`, `G CreatureSpellsOrAbilitiesOfCreatures`, `G CreatureSpellsOrAbilities`, `C ArtifactSpellsOrAbilitiesOfArtifacts`, `R AnyOf(ArtifactSpells+Abilities)`, `R ElementalSpellsOrAbilitiesOfPermanents`, `C ColorlessEldraziSpellsOrAbilitiesOfPermanents`, `C ColorlessSpells`, `G Spells`, `R SpellsFromExile`, `C NotSpellsFromHand`, `C XCosts`; the dump writes `Mana` the same way), or for ordinary mana a rule tells apart by the permanent that produced it (CR 106.3) the symbol and `from` that permanent (`W from Barracks of the Thousand`; a bare `W` is then the mana no rule tells apart), or, where the rule asks only what its source was and not which one it was, what that was (`C Cave`, `G Creature`, `C Artifact`; the mana of several Caves is one option) - mana a "when that mana is spent" delayed ability rides (Path of Ancestry's, CR 603.7a) is always told apart by its source - each rider's mana apart from every other's - and `Riding` or `NonRiding` before `from` says which of a source's mana when both are (`W Riding from Path of Ancestry`; `Riding` takes the first of that source's riders offered), and `as` a type the unit is spent as though it were where a static ability lets it be (`W as R`, Sunglasses of Urza, CR 609.4b; a bare `W` is spent as white; mana spent "as though it were mana of any color" or "of any type" - Mycosynth Lattice's, a permission's - is named bare, by its own type, as the payment offers it: such a payment pays the cost's colored symbols as generic, so `Spend: W` on a Bolt there says only that a white unit was spent, and the cast going through is what shows the {W} could pay the {R}) — for a spell's cost, a mana ability's own mana cost (CR 602.2b), or an "unless pays" cost on `PayCost(Spend: B, R)`; unsaid takes the first kind offered. A unit no question asks for, where the pool pays the cost one way, must agree with the mana spent (see [How lines are played](#how-lines-are-played)) |
| `Bot1.Battlefield.Island.Activate` | activate an ability, including a mana ability while paying: a mana ability the line under the cursor offers is activated before the pool pays anything, so it can change what the pool's mana may pay for (a source it sacrifices or changes). A sacrifice or return cost's permanents are asked before its mana: their `Choose(..)` comes right after the `Cast`/`Activate` line, and the mana abilities that pay come after it - or tap them before the line, leaving the mana floating. The cards a cost discards or exiles from a hand or a graveyard, and tapped permanents, are asked once the mana is paid, since a mana ability activated while paying may have put them there or tapped them (CR 601.2g-h): their `Choose(..)` comes after the mana abilities |
| `Bot2.Battlefield.Shivan Reef.Activate(Ability: {U} or {R}; Color: Red)` at a resolution | a mana ability a resolving effect has the player activate (CR 117.2e: Drain Power's "activates a mana ability of each land they control", `RequestKind::ActivateManaAbility`): the line names the permanent, the ability and its color as at priority. There is no declining it; unanswered by a line, the first ability offered is activated, of the first color it may add. A refusal (`! Bot2.Battlefield.Forest.Activate`) says the next such question does not offer it |
| `Bot1.Sideboard.Lurrus of the Dream-Den.TakeCompanion` | pay {3} and put the companion Bot1 revealed into its hand (CR 116.2g), then pay with lines as for a cast; also in a refusal |
| `Bot1.Battlefield.Cathar Commando.Activate(Bot2.Battlefield.Sol Ring)` | arguments are targets, as for `Cast` |
| `Bot1.Battlefield.Tundra.Activate(Ability: {U})` | pick one of several abilities by part of its text |
| `Bot1.Battlefield.Basking Rootwalla.Activate(Ability: #2)` | pick the source's Nth ability, mana abilities first, where two read the same — one it prints and an identical one it acquired (CR 602.5c); for a cast, the card's Nth own way (`#1` its mana cost), not one paying an alternative cost another permanent gives; also in a refusal |
| `Bot1.Battlefield.Candelabra of Tawnos.Activate(X: 2)` | X in an ability's cost, raised the way a cast's is |
| `Bot1.Hand.Batroc the Leaper.Cast(Kicked: 2)` | kicker or multikicker paid that many times; unsaid is not kicked |
| `Bot1.Hand.Hogaak, Arisen Necropolis.Cast(Convoke: Llanowar Elves, Ornithopter; Delve: 2)` | what pays a cost instead of mana (CR 601.2h): `Convoke:` taps the named creatures (and improvise's artifacts), one per question in the order given (CR 702.51a), each name read as a target's is: `Goblin Token#2` is the second Goblin Token its controller has on the battlefield, numbered in the order the dump lists them (`Bot1.Battlefield.Goblin Token#2.Tapped`), and a bare name the first of that name the payment offers; a name the payment may not tap - an index past the permanents of that name, or one already tapped - fails the line, saying what it may tap (a name with a comma in it, `Eirdu, Carrier of Dawn`, is written as it is: a piece that names nothing offered is joined to the pieces after it until it does). `Delve:` exiles that many graveyard cards, the first offered each time (CR 702.66a). `Sacrifice:` and `Tap:` read `#n` the same way |
| `Bot1.Graveyard.Unholy Annex // Ritual Chamber.Cast(Ability: Unholy Annex: Once during each of your turns)` | a cast a permanent grants (Serra Paragon, Lurrus, Underworld Breach) of a card with more than one face is offered once per face (a Room's two doors, an Adventure) and judged on that face, so its text reads `Face name: the way's text`; name the face first |
| `Bot1.Hand.Daze.Cast(Duress; Ability: Return)` | cast for an alternative cost by part of its text, as its Adventure with `Ability: Adventure`, or as one half of a split card with `Ability: Death`; without `Ability:`, the mana cost — which a split card, never cast as itself, does not offer |
| `Bot1.Battlefield.Black Lotus.Activate(Color: Blue)` | mana of any one color |
| `Bot1.Battlefield.Urza, Lord High Artificer.Activate(Ability: Add; Tap: Sol Ring)` | choose the untapped permanent paying a mana ability's tap cost; a cost of several (Supportive Parents' two creatures) repeats the key: `Tap: Supportive Parents; Tap: Ornithopter` |
| `Bot1.Channel.Activate` | an action an effect lets the player take at a later time (CR 116.2c: Channel's "pay 1 life", any time they could activate a mana ability, CR 117.1d; `Bot1.Guardian Angel.Activate`, paying {1}), or a mana ability the player has of their own (CR 611.2a), named by the card that gave it and no zone: it has no source, so it is offered wherever that card has gone |
| `Bot1.Battlefield.Squandered Resources.Activate(Sacrifice: Strip Mine; Color: C)` | a cost that sacrifices one of several permanents names which; `Color: C` (or `Colorless`) answers colorless where the ability's type can be it (CR 106.7). A mana ability's sacrifice comes with the activation, a lone candidate taken unnamed; one whose cost chooses no permanent (Black Lotus sacrificing itself) fails the line with `Sacrifice:`. Any other ability's is asked as its cost is paid (CR 601.2h, 602.2b), and `Sacrifice:` answers that question for it: `Bot1.Battlefield.Goblin Bombardment.Activate(Bot2; Sacrifice: Ornithopter)` sacrifices Ornithopter, not the first creature offered, with no `Choose(..)` line, and a check written after the line sees it sacrificed. A cost of several repeats the key, `Sacrifice: A; Sacrifice: B`, in the order the cost asks. The line fails where a name is not among the permanents the cost may take, where the cost asks for more than it names, and where it names one the cost never asks for. It answers only that ability's questions, not those of a mana ability activated while it is paid for |
| `Bot3.Concede` | the player concedes the game (CR 104.3a: at any time) the moment the cursor reaches the line, whoever is asked; the question outstanding is asked again of the players left. Fails if the player has already left. Place it after the passes that bring the game to the question it is to interrupt |
| `! Bot3.Choose(Gone.Forest)` | `Gone.` names an object that is no longer the object it was (CR 400.7): one that left the game with a player who left (CR 800.4a). In a refusal it shows the question does not offer it |
| `Bot1.Pass` · `Bot1.PayCost` · `Bot1.Decline` · `Bot1.Undo` · `Bot1.Cancel` | priority, unless-costs, mana undo, cancel a spell or ability at any question before it is on the stack |
| `Bot1.PayCost(X: 3)` | "you may pay {X}" with X chosen as it is paid (CR 107.3f): X is raised (or lowered) to the number one step at a time, then paid from the pool like any `PayCost`. Where the text bounds X ("X can't be greater than the life you gained"), an X past the bound fails the line ("X cannot be chosen as 4"), and `! Bot1.PayCost(X: 4)` says it can't be chosen; an X the text defines ("where X is the number of +1/+1 counters on it", CR 107.3c) is no choice at all: a bare `Bot1.PayCost` pays it, and any `X:` on it fails |
| `Bot1.PayCost(Times: 2)` | "you may pay {G} up to three times" / "any number of times" (CR 603.12a): the number of times is raised (or lowered) from 1 to the number one step at a time, then the cost that many times over is paid like any `PayCost`; `Times:` on an X question, or `X:` on a number of times, fails |
| `! Bot1.PayCost(Delve: 1)` | written after a cast that names `Delve:` (`Cast(X: 1; Delve: 2)`): once those cards are exiled, the payment offers no further graveyard card to exile - the spell's generic mana is paid, or the graveyard is empty (CR 702.66a, 601.2f-h). Judged at the player's next payment or priority; fails if a card is offered. After a cast with no `Delve:` it says the payment offers no graveyard card at all (an opponent's spell, which Teval's "spells you cast have delve" does not reach), judged at the first payment question after the window for mana abilities: give the player mana to choose among, so that the payment is asked; one that reaches priority unasked proves nothing, and so does one whose payment owes no generic mana or whose player's graveyard holds no card but the spell, where delve would offer nothing either way |
| `! Bot1.PayCost(Mana: short)` | written after a cast or activation (and its `Choose(Confirm X)`): its payment can't be finished from what the player has (CR 601.2g-h). Judged at the player's next payment question past the announcement and the targets, by trying on a fork of the game every way of answering it short of taking it back - each unit of pool mana it offers to spend, each artifact or creature it offers to tap (convoke, improvise, waterbend), a graveyard card to exile (delve), the pool's one way of paying - it fails if one finishes the payment; if the player's priority comes first (a payment the pool makes one way is made without a question: it was finished); and if the window for mana abilities still offers one, which it does not try: activate before the cast every source the payment is to have, so that the pool holds it. It can't be judged, and fails,
where the payment offers any other kind of answer, which it does not try, or where more than 20,000 answers would have to
be tried. Follow it with `Bot1.Cancel`, which takes the cast back (CR 734.1). At an "unless pays" question it is the bare `! Bot1.PayCost` |
| `Bot1.PayCost(Convoke: Memnite, Ornithopter)` | the artifacts and creatures tapped to pay a waterbend cost (CR 701.67a-b) that is paid as a spell or ability resolves ("unless you waterbend {2}", ward--waterbend), one per question in the order given, as for a cast; what the cost still owes is paid from the pool |
| `Bot1.Accept` · `Bot1.Decline` | a "you may" choice, such as Path to Exile's search (default: decline); `Accept` also pays a payment of life alone (a shockland's 2 life, ward's), which has no mana to make first |
| `Bot1.Choose(Opalescence)` | the one of several permanents entering, becoming attached or turning over at one time that has the earliest timestamp (CR 613.7m): "permanent to enter first", then, while the order of the rest could matter, a `Choose` for each next one (default: the order the effect lists them in). Asked only where their effects could conflict, right before they enter |
| `Bot1.Choose(Lightning Bolt; Island)` | Duress, Brainstorm (last chosen ends on top) |
| `Bot1.Choose(Close mana window)` | close the pre-cost mana ability window without spending floating mana; subsequent `Choose` lines order the costs. A seat with auto-mana (every seat but those [`[Auto Mana]`](#auto-mana-auto-mana) turns off) is never asked a window whose mana its pool covers, whatever its life total: the pool pays at once (owner rulings 2026-12-06, #3838), a mana-ability `Activate` line waits for the next priority, and life the cost asks besides that can't be paid has the action taken back. A seat without auto-mana is asked it, covered or not, while a mana ability can be activated in it (one from the hand included), until a `Choose(Close mana window)` line closes it - the way to activate The Great Henge for the life a cost asks |
| `Bot1.Choose(Silverquill, the Disputant)` | choose a cost operation by a unique part of its label; the next `Choose` selects objects for that operation |
| `Bot1.Choose(Cost: 1)` | choose the first cost operation when labels are identical; the number is one-based |
| `Bot1.Choose(Assign mana)` | explicitly assign the next planned mana unit once the mana window is closed |
| `Bot1.Choose(Confirm X)` | finish the cast's planned X announcement before a following check |
| `Bot1.Choose(Burst Lightning; Kicked: 1)` | the card chosen to be cast as an effect resolves ("you may cast a spell from your hand without paying its mana cost", Buster Sword) announces that X or those kicks, paid from the pool like any cast's additional cost (CR 118.9d); unsaid, X is 0 and it is unkicked |
| `Bot1.Choose(Conclave Tribunal; Convoke: Savannah Lions)` | the card chosen for a player to play (Word of Command) is cast with those creatures and artifacts of that player's tapped for it, as `Cast(Convoke: ...)` does |
| `Bot1.Choose(Dragonhawk, Fate's Tempest)` | "a source of your choice" (CR 609.7a) may be an object that has since become another (a permanent that died while its delayed ability waits): named by its name when no object of that name now in play may be chosen |
| `Bot1.Choose(Graveyard.Black Lotus)` | craft's materials (CR 702.167a), permanents and graveyard cards in one question: qualify the zone where a name is in both (default: the fewest it takes, the first offered); a refusal `! Bot1.Choose(Ornithopter)` holds when no such material may be chosen, and one naming only choosable materials holds when that is no answer the question accepts (one of "two creatures") |
| `Bot1.Choose(Doomsday Excruciator; Pox Plague; Griselbrand)` | the cards exiled to collect evidence (CR 701.59a), or for a cost that totals their mana symbols (Baron Helmut Zemo's boast); `! Bot1.Choose(A; B)` holds when those cards are not an answer (their total falls short) or one of them is not offered |
| `Bot1.Discard(Island)` · `Bot1.Search(Black Lotus)` | hand size, library search (`Search()` finds nothing) |
| `Bot1.Arrange(Top1; Top2 \| Bottom1)` · `Bot1.Arrange(Shuffle)` | cards looked at and placed: one `\|`-separated group per destination, in the order the prompt lists them — scry (top \| bottom), surveil (top \| graveyard), Ponder (top), Stock Up (hand \| bottom); and the order of cards put into a graveyard together, top first, which their owner is asked while a card in the game reads a graveyard's order (CR 404.3: `Bot1.Arrange(Llanowar Elves; Ornithopter)`) |
| `Bot1.Attack(Grizzly Bears; Hill Giant > Bot2)` | attackers |
| `Bot2.Block(Serra Angel > Grizzly Bears)` | blockers |
| `Bot1.AssignDamage(Ox > Lurker: 1; Ox > Raider: 3)` · `Bot1.AssignDamage(Ox > Bot2: 3)` | how a gang-blocked attacker, a trampler, or a blocker on two attackers divides its combat damage (CR 510.1); a creature the line leaves out keeps the engine's own division (default: the engine's division, lethal to each in turn) |
| `Bot1.Divide(Grizzly Bears: 2; Bot2.Battlefield.Hill Giant: 1)` · `Bot1.Divide()` | a divided slot's targets and each one's share, chosen together as the spell or ability is announced (CR 601.2d): Fire Covenant's damage, Court of Garenbrig's counters; the shares add up to the total, and an empty line chooses no target where the slot says "up to" (default: the whole total on the first candidate) |
| `Bot1.RemoveCounters(Sylvan Caryatid: 2; Walking Ballista: 1)` · `Bot1.RemoveCounters(Sylvan Caryatid: Flying 1; Dawnhand Dissident: 1)` | counters removed from among permanents as a cost (CR 118.3: the casts Dawnhand Dissident permits, "removing three counters from among creatures you control"): each permanent with how many come off it, and the kind as the dump spells it (`PlusOnePlusOne`, `MinusOneMinusOne`, `Flying`) where it has more than one kind; the amounts add up to the total (default: as many as there are from each kind on each permanent in turn, the first offered first). For an effect's "remove up to N counters" (CR 608.2d: Heartless Act), the amounts add up to N or fewer, and `Bot1.RemoveCounters()` removes none |
| `Bot1.Target(Sol Ring)` · `Bot1.Target()` | a triggered ability's target as it goes on the stack, or a chosen mode's as a modal spell is cast; `Target()` chooses none for "up to one" (default: none if optional, else the first candidate) |
| `Bot1.Target()` | when choosing a new target, keep the original, even if it became illegal; naming the current target also means keep |
| `Bot1.Target(Island; Mountain)` | a slot that takes several — "Untap X target lands", asked once the mana is paid — takes exactly that many, and they must be different permanents; "up to two target creatures" takes as many as the line gives, at most two |
| `Bot1.Modes(1; 4)` · `Bot1.Modes(Destroy target artifact)` | a modal spell's modes as it is cast, or a modal triggered ability's as it goes on the stack, by number from 1 or part of their text (default: the first eligible); also the next room of a dungeon when there are two, `Bot1.Modes(Lost Well)`; and the order a cast's cost reductions apply in (CR 601.2f), asked only where the orders leave different totals, each option named by what it leaves, `Bot1.Modes(so {2} is left)` (default: the cheapest); and which of a cost's Phyrexian symbols are paid with 2 life (CR 107.4f, 601.2b), asked as the cost is announced whenever its player can pay 2 life, the symbols numbered from 1 in WUBRG order and the hybrid Phyrexian ones after them in the order the rules list them ({W/U/P}, {W/B/P}, {U/B/P}, {U/R/P}, {B/R/P}, {B/G/P}, {R/G/P}, {R/W/P}, {G/W/P}, {G/U/P}; CR 107.4): `Bot1.Modes(1)` pays the first with 2 life, `Bot1.Modes(Pay 2 life for {G/U/P})` names one by its text, `Bot1.Modes()` pays every one with mana - a Phyrexian symbol with its color's, a hybrid Phyrexian one with either color's, as any hybrid symbol is paid (default: every one with mana); and which of a cost's symbols a static ability lets its payer pay with life rather than mana are (CR 601.2h: K'rrik, Son of Yawgmoth's "For each {B} in a cost"), asked once the total is locked in and before the mana abilities' window (for a resolution's cost, as it is paid), the colored symbols numbered from 1 in WUBRG order and the hybrid ones with a reached half after them in the cost's order: `Bot1.Modes(1)` pays the first with life, `Bot1.Modes(Pay 2 life for {B/R})` names one by its text (default: every one with mana) |
| `Bot1.Name(Lightning Bolt)` | a card name, chosen as a permanent enters (Anointed Peacekeeper) or as a spell or ability resolves (Petrified Hamlet's land card name); any card the game knows of the kind asked for (default: the name the card suggests, such as the costliest nonland card in the hand looked at) |
| `Bot1.Colors(Red; Green)` | colors chosen as a spell or ability resolves (CR 202.2b), by name and in the order asked for; a color repeats where the ability allows it, as Coalition Relic's one mana per charge counter does (default: the first on offer) |
| `Bot1.Number(7)` | a number chosen between the least and the most offered, both included (CR 107.1, 614.12a: Nyota Uhura's "choose a number between 0 and 10"); `! Bot1.Number(7)` checks that 7 is refused by the current number question, which still needs an answer; `! Bot1.Number`, bare, says the player is not asked a number (default: the least) |
| `Bot1.Replace(Archon of Emeria)` | which of two applicable replacement effects applies first (CR 616.1), by its source card's name or part of its hint (default: the first offered) |
| `Bot1.Replace(2)` | select the second offered replacement effect, or the second simultaneous event with replacement choices (one-based) |
| `Bot1.Triggers(Soul Warden; battle cry)` | the order the player's triggered abilities that triggered together go on the stack (CR 603.3b), the first named put on the stack first and so resolving last: each named by its source's name or part of its text, every one of them once, so two of one source's are named twice, `Bot1.Triggers(Soul Warden; Soul Warden)`; the line fails where a name is not among them or one is left out (default: the order offered) |
| `Bot1.ChoosePlayer(Bot2)` | a player chosen without targeting (CR 608.2d, 614.12a), as True-Name Nemesis asks as it enters (default: the first in turn order) |

A preparation card's spell (CR 723.3c) is named in a line by its own name, `Bot1.Exile.All Aboard.Cast(...)`, though no deck can hold it; it exists only as the copy in exile.

Arguments are separated by `;`, because card names contain commas. Names can be qualified when they are ambiguous:
`Stack.Duress`, `Bot2.Battlefield.Grizzly Bears`, `Island#2`. Copies are numbered in battlefield order, and top first
for libraries, graveyards and the stack (`Stack.Duress#1` is the topmost Duress; unnumbered, a name takes the first
candidate the question offers, which for two spells of that name on the stack is the bottom-most). An activated or
triggered ability on the stack is named for its source, `Stack.Locus of Enlightenment` the topmost of that source's and
`Stack.Locus of Enlightenment#2` the one under it. A target shared by two players' permanents must be qualified. Same-named cards
in one place are interchangeable, so the first one offered is used.

A permanent is named by the name it shows, so a transformed one is written by its **back face's** name:
`Bot1.Battlefield.Concealing Curtains.Activate` turns it over and `Bot1.Battlefield.Revealing Eye.Attack` plays it
afterwards. Either face's name reaches the card in a decklist too.

A token is named by its rules name (CR 111.4), in lines and dump keys alike: the name the text that made it gives it
(`Boo`, `Marit Lage`, `Moloid`, the Roles' `Royal`), and otherwise its subtypes followed by `Token` -
`Bot1.Battlefield.Spirit Token#2`, `Bot1.Attack(Phyrexian Hydra Token > Bot2)`, `Bot1.Battlefield = Treasure Token;
Island`. There is no short alias: a token named for its subtypes never shares a name with a card (Phyrexian Hydra the
card, Phyrexian Hydra Token the token), and the scenario says which. A text change of the text that made it renames it
with its subtypes (CR 612.2a): Artificial Evolution changing Hydra to Elf makes `Phyrexian Elf Token`s. A trigger or an
ability picked by its words (`Triggers(Soldier; battle cry)`, `Activate(Ability: Spirit)`) is still picked by its text.

A face-down permanent (CR 708.2a) has no name: `Bot1.Battlefield.#1.Activate` turns the first one face up for its card's mana cost (a
special action, paid like a spell's cost with the mana abilities that follow), and `#2` the second; its dump keys are
`Bot1.Battlefield.#1.FaceDown` and `.FaceDownName` (what it really is), or with a lone one `Bot1.Battlefield..FaceDown`.

Morph, megamorph and disguise (CR 702.37, 702.168): a card is cast face down for {3} by naming its way,
`Bot1.Hand.Hidden Dragonslayer.Cast(Ability: Megamorph)` (`Ability: Morph`, `Ability: Disguise`: the way's keyword line,
"Megamorph {2}{W}", contains it), paid like any cast. A face-down permanent is turned face up for its morph (megamorph's
included) or disguise cost with `Bot1.Battlefield.#1.Activate(Ability: morph cost)` or `Activate(Ability: disguise cost)` - the
special actions read "Turn this permanent face up by paying its morph cost." and "... its disguise cost."; a manifested or
cloaked one with morph has both that and `Activate(Ability: mana cost)` (CR 701.40c, 701.58c), so name which. A cost that is
not mana ("Morph—Discard a Zombie card", "Return a Bird you control to its owner's hand") is answered by the lines that
follow, as an activated ability's cost is. Refused as any action is: `! Bot1.Battlefield.#1.Activate(Ability: morph cost)`.

Surge and freerunning (CR 702.117a, 702.173a) are alternative costs of the card's own, cast by their keyword line:
`Bot1.Hand.Goblin Freerunner.Cast(Ability: Surge)`, `Bot1.Hand.Brotherhood Ambushers.Cast(Ability: Freerunning)`, offered
only while the condition holds (another spell Bot1 cast this turn; combat damage an Assassin creature Bot1 controlled dealt a
player this turn, as it was then), so `! Bot1.Hand.Goblin Freerunner.Cast(Ability: Surge)` shows it refused before.

Assist (CR 702.132a): after the `Cast` line (and its cost's choices), `Bot1.Accept` chooses another player to help pay
(unsaid, Bot1 chooses no one), and with more than two players `Bot1.ChoosePlayer(Bot3)` says whom. That player's mana
abilities come first: `Bot2.Battlefield.Forest.Activate` lines; then the caster's, `Bot1.Battlefield.Forest.Activate` -
the last chance the caster has (CR 601.2g: once paying begins no mana ability is offered, so tap everything the rest needs
here, or float it before casting); then `Bot2.PayCost(X: 2)` is how much of the generic mana Bot2 pays (at most the generic
mana and what their pool holds; `Spend:` as on any cast), unsaid 0; then Bot1 pays the rest from the pool. A window with no
line for it is closed.

Prototype (CR 702.160, 719): `Bot1.Hand.Blitz Automaton.Cast(Ability: Prototype)` casts it prototyped (the option reads its
keyword line, "Prototype {2}{R} — 3/2"), paid like any cast; with an alternative cost another permanent gives, the option
reads "Prototype {2}{R} — 3/2: Without paying its mana cost". `Stack.Blitz Automaton.Prototyped` and
`Bot1.Battlefield.Blitz Automaton.Prototyped` are `true` for a prototyped spell or permanent, or a copy of one (absent
otherwise); its `.Power`, `.Toughness`, `.Colors` and `.ManaValue` are the prototype's there, the card's anywhere else.

## Refusals

A line starting with `!` says what the game must **not** offer, which no ordinary line can prove — a line never offered
only fails after four turns, without saying why:

```
[T5 Bot1.Main1]
! Bot1.Exile.Lightning Bolt.Cast                      Thor's permission has run out
! Bot1.Battlefield.The Wandering Emperor.Activate     no second loyalty ability this turn
! Bot2.Block(Grizzly Bears > True-Name Nemesis)        protection from Bot2
```

`! Bot1.Cancel` is checked at that player's next question: the spell or ability under way must not be offered to be
taken back there (CR 734.1: a payment that made hidden information known may not be reversed).

A play, cast or activation is checked the next time that player has priority (a refused mana ability sooner, at a
payment that asks for mana, below), without answering it, and fails
listing what was offered, written as script lines. It is matched as the line would be: the card in that zone, and
with `Ability:` the option whose text contains it. A refused `Cast` without `Ability:` refuses every way of casting
the card, not only for its mana cost. Something of that name must be in that zone where it is judged, or nothing could
be offered whatever the rules say, and the refusal fails as proving nothing, saying where the card is: a permanent whose
spell is still on the stack (`Bot1.Hand.Zuran Orb.Cast` then `! Bot1.Battlefield.Zuran Orb.Activate` - write `Bot1.Pass`
between, so that it resolves first), a card not yet or no longer there. To show that a card is not in a zone - it went
to the graveyard instead of exile, a copy ceased to exist - check the zone (`? Exile.Count = 0`, `? Bot1.Graveyard =
...`) rather than refuse a cast from it. A play the rules let the player begin is offered whatever it costs (the owner's
decision of 2026-12-14, `docs/engine-design.md`, "Payments as parts"): one that can't be paid is tried and cancelled (`Bot1.Cancel`), and each
the engine's naive guess says whether it looks payable on the board as it stands (`looks_payable`: each part of the cost
judged once, the mana abilities in no order - advice that gates nothing, and that a cost read off the spell on the stack, a
target or a mana ability acting can make wrong). So a
plain refusal says the play is not offered at all - for its timing, its zone, a permission, a ban, its targets, its
condition - and proves nothing about its cost: each refused cast or activation (special actions too) is judged again with a
thousand mana of every type in the player's pool, and one that would then be offered fails as proving nothing - give the
player the mana, and refuse for the rule in question. Where the cost is what the refusal is about (a cost increase, a
reduction that does not apply, a color no source can make, mana restricted to other things, a filter land with nothing to
pay its hybrid), say so with `Mana: short`: `! Bot1.Hand.Lightning Bolt.Cast(Bot2; Mana: short)` holds only if the action is
offered and looks unpayable now, and looks payable with mana to spare; it fails if it is not offered at all, or looks
payable now, or does not look payable even then. A part of the cost that isn't mana - a sacrifice with
nothing to sacrifice, life the player can't pay, a tapped source's {T}, counters it hasn't - is said with `Cost: short`:
`! Bot1.Battlefield.Goblin Bombardment.Activate(Bot2; Cost: short)` holds only if it is offered and looks unpayable, and is
not judged with mana to spare. To show the attempt itself fails, cast or activate it, show the payment can't be finished
(`! Bot1.PayCost(Mana: short)`, or the question it stops at) and `Bot1.Cancel`, then check the position is as before. An action line
takes an option that looks payable, and waits for one as it waits for one offered at all; to try one that
looks unpayable, write `Mana: short` or `Cost: short` on the line itself (`Bot1.Hand.Lightning Bolt.Cast(Bot2; Mana: short)`),
which fails if what it takes looks payable. `Looks: payable` or `Looks: unpayable` on an action line checks
the guess of the option it takes, and takes it whatever the guess: where the guess is wrong, the line says so and the attempt
shows the rule (`Looks: payable`, `! Bot1.PayCost(Mana: short)`, `Bot1.Cancel`). A refused activation
with `Color:` (`! Bot1.Battlefield.Chrome Mox.Activate(Color: Green)`) is offered only where that color is among the colors the
ability may add: the colors it lets the player choose from, or the fixed mana it adds (`! Bot1.Battlefield.Llanowar Elves.Activate(Color: Blue)`);
`Color: Colorless` (or `C`) likewise asks whether it may add colorless mana. One with `Sacrifice:`
(`! Bot1.Battlefield.Krark-Clan Ironworks.Activate(Sacrifice: Hithlain Rope)`) refuses only a mana ability whose sacrifice
that permanent could pay. Any other ability's sacrifice is asked only as its cost is paid, past where a refused action is
judged, so `Sacrifice:` on a refused activation of an ability offered that is not a mana ability fails the line: refuse the
permanent at the cost's question instead, after the line that activates it -
`Bot1.Battlefield.Metalhead.Activate(Sacrifice: Mox Jet)` then `! Bot1.Choose(Metalhead)`.

A refused question to a player who has lost the game (`! Bot2.Accept`) holds once the stack is empty and they were asked
nothing: a player who has left the game is given no priority and no choice (CR 800.4a).

A refusal with `X:`, `! Bot1.Hand.Fire Covenant.Cast(X: 21)`, written right after the cast or activation that announces X,
says X cannot be announced that high (life to pay, creatures to sacrifice); with `Kicked:`, `! Bot1.Hand.Ruthless Radrat.Cast(Kicked: 3)`,
that the spell cannot be kicked that many times (cards to exile for a squad cost): it is judged there, by the most the announcement
allows, and holds if that is short of the number and fails if it reaches it. The card announcing must be the one named. Written
right after a cast or activation of that card that announces nothing at all - a spell cast without paying its mana cost, whose X
can only be 0 (CR 107.3b: `Bot1.Exile.Walking Ballista.Cast` then `! Bot1.Exile.Walking Ballista.Cast(X: 1)`), a spell with
no kicker or replicate to announce, an ability with no {X} - it holds at the player's next priority, that cast or activation still the one under
way and not taken back (`Bot1.Cancel`): the way to show a number is not asked for, since an `X:` on the cast line itself fails
there (see Actions). It must name that same cast - the card, its zone, its copy number and its `Ability:`, as the cast line does.
Written anywhere else, or naming another cast, it is an ordinary refusal of the action (the `X:` is only part of the line).

A block, `! Bot2.Block(Blocker > Attacker)`, is checked the next time that player declares blockers, and fails if
that pair is allowed. Both creatures must be in the question (an untapped blocker, an attacker attacking that
player), or the refusal fails as proving nothing - except an attacker attacking another player, their planeswalker or a
battle they protect: with several defending players each declares in turn order, asked only about the attackers attacking
them (CR 802.4, 802.4a), so a block of a creature attacking someone else holds as refused, and the lines of the
defenders' declarations are written in that order. The engine does not ask for blockers when no block is possible at
all, so a refusal of the only possible block needs some other attacker the defender could block. The one exception is a
block an effect forbids outright (Headliner Scarlett's "creatures target player controls can't block"): when the question
never comes, the refusal holds if, with priority in the declare-blockers step, the blocker is an untapped creature of that
player, the attacker is attacking that player, a planeswalker they control or a battle they protect, and no such block was
made; otherwise it fails as proving nothing.
The pairs of one refusal are one declaration: `! Bot2.Block(Bear > Moonshadow)` holds for an attacker with menace (a lone blocker is not
legal, CR 702.110b), while naming two blockers for it, `! Bot2.Block(Bear#1 > Moonshadow; Bear#2 > Moonshadow)`, would fail.
Pairs each allowed alone are judged together by the engine's own check of the declaration: `! Bot2.Block(Bear#1 > Rover; Bear#2 >
Rover)` holds for an attacker that "can't be blocked by more than one creature" (CR 509.1b). Where an effect requires blocks
(CR 509.1c: Lure's "all creatures able to block enchanted creature do so"), a line of blocks each allowed alone holds when the
engine's own check refuses the declaration as a whole - it obeys fewer of the requirements than a declaration could - and
`! Bot2.Block(Count: 0)` says declaring no blockers at all is refused at the next declaration. The default answer to a
declaration with requirements is the engine's own, which obeys them.

`! Bot1.Attack()` says declaring no attackers at all is refused at the next declaration (a creature must attack, CR 508.1d).
A refused activation (`! Bot1.Battlefield.Llanowar Elves.Activate`) is checked at the player's next priority, and fails if
that ability is offered then. One that names only mana abilities is checked sooner at a payment that asks for mana, where
mana abilities may be activated (CR 605.3a): a spell's or ability's cost, a cost to attack after an `Attack` line, or an
"unless pays" cost with mana in it. A payment of life alone (a shock land's 2 life) does not count, and a refusal of a
non-mana ability is always checked at priority. Wherever it is checked, it is judged with mana to spare as above, and
needs `Mana: short` where it holds only for want of mana.
An attack, `! Bot1.Attack(Sylvan Caryatid > Bot2)`, is checked at the next declaration of attackers and fails if that attacker may attack the
target. The attacker must be one the question offers, or else one that only a restriction (Defender, "can't attack", summoning sickness) can have left
out: the asked player's own, untapped, with another creature of theirs offered in the same question. A pair the question
offers still holds as a refusal when no declaration can make it: the rules refuse that attack together with every other
creature that must attack sent where attacking is free (a creature that must attack a certain player sent at their
planeswalker while attacking the player costs nothing, CR 508.1d).
The pairs of one refusal are one declaration, judged by the engine's own check: a cap each attack alone obeys
holds as a refusal once they are named together - `! Bot1.Attack(Bear > Wrenn; Giant > Wrenn)` for Tomik's "no more
than one creature can attack this planeswalker" (CR 508.1c). Written as separate refusal lines each would fail, since each attack alone is allowed.
One attack is judged the same way, as the whole declaration, with `Alone: yes`: `! Bot1.Attack(Pet Sehlat > Bot2; Alone: yes)`
refuses declaring Pet Sehlat with no other attacker ("can't attack alone", CR 508.1c), where the plain line would fail
because Pet Sehlat may attack beside another creature. The refusal also holds when
the pairs named fall short of a requirement (a creature that must attack, CR 508.1d), as a refusal of blocks does.

A search, `! Bot1.Search(Plains)`, is checked at that player's next library search, and fails if a Plains is among
the cards it may find. The card must be in the library searched, or the refusal fails as proving nothing. A search for
a quality may always find nothing (CR 701.23b), so this is the only way to show a card is not one; the search itself
is still answered by the next line, `Bot1.Search()` or another card. Several names that are all among the cards it may
find are instead one answer, which the search's rule must refuse: `! Bot1.Search(A; B; C)` for "up to two", or two cards
with a name in common for "with different names". `! Bot1.Search()` says finding nothing is an answer the search must
refuse: "a card", which has no quality to fail at (CR 701.23b), takes one while the library has any. Without parentheses,
`! Bot1.Search` is the bare refusal below: no library search is asked of Bot1 at all.

`Choose(..)` and `Search(..)` lines are answered through the question's own selection rule (docs/engine-design.md,
"Selection rules"), as a player picks: each name is the first card of that name that may be added to the ones named before
it, and the cards named together must be an answer; a refusal of one name holds when no card of that name may be picked
first.

A division, `! Bot1.Divide(Bot1: 0; Bot2: 4)`, checks that the next divided-target question rejects that answer,
using the engine's answer validation (CR 601.2d). `! Bot1.Divide()` checks that choosing no targets is refused.
Follow the refusals with a legal division so the same spell or ability resolves.

A target, `! Bot1.Target(Lightning Bolt)`, is checked at that player's next target question and fails if the named object is among its
candidates; it fails as proving nothing when no such card exists anywhere in the game. It shows a spell or ability cannot target something
(a creature card, not an instant, in "target creature card in your graveyard", or one worth more than a slot's "total mana value X or less" by
itself); pair it with the legal target named on the next line.
Several names that are all among the candidates are instead one answer, which the question must refuse:
`! Bot1.Target(Ornithopter#1; Ornithopter#2; Ornithopter#3)` for "up to two target creatures" (more than the slot takes), or one
object named twice, `! Bot1.Target(Ornithopter#1; Ornithopter#1)`, as many as the slot takes, so that the repetition is what is
refused (CR 115.3), or targets whose mana values add up to more than the slot's total allows (CR 601.2c). The engine's own check of the answer decides (`check_answer`).
A lone name that is a legal target is one answer too when the slot takes at least two, and is refused as too few:
`! Bot1.Target(Bot2.Battlefield.Memnite)` for Kitsune's "two other target creatures" (CR 601.2c, 115.1).
A stack ability can also be refused by its source name, for example `! Bot1.Target(Stack.Thraben Inspector)`; the ability must actually be on the stack. `Stack.Name` identifies the same ability for a positive or negative target, even when that ability is not offered, and `#n` counts all same-named abilities on the stack. If a same-named spell is also there, use `Bot1.Stack.Name` or `Bot2.Stack.Name` to name that spell.
`! Bot1.Target(Count: N)` fails instead if the question takes N targets, and proves nothing when it has fewer candidates than
that; `Count: 0` is choosing none, which no answer naming targets can say. It shows a slot takes at least one target (The Eagles Are Coming! unkicked, where kicked it takes any number).

A mode choice, `! Bot1.Modes(1; 2)`, is checked at that player's next modes question and fails if the question would accept exactly
those modes (too many for "choose one", a mode that is not eligible): the way to show a spell offers fewer modes than another case
does ("choose one, or both if ..."). A mode named by text that the question does not have at all holds too: it is not offered
(`! Bot1.Modes(Fuse)`, a fused cast over a mana-value limit) - but only when it is a mode the question's source could offer
somewhere (its faces and halves, a fuse card's fused cast, its mana cost, its modes, ways, alternative costs and labels); any other text
is a typo, and fails. `! Bot1.Modes(Count: 0)` refuses choosing no mode at all ("choose one or both" takes at least one). Pair it with the same line where the condition holds.
At a subtype question ("choose a land type", a text change's "a different one"), `! Bot1.Modes(Elf)` fails if the question
offers that subtype; a name that is no subtype at all proves nothing, and fails.

A card choice, `! Bot1.Choose(Thopter)`, is checked at that player's next choice of cards (a sacrifice or discard cost, a card
chosen from a revealed hand) and fails if the named card is among those it may take; it fails as proving nothing when no such
card exists in the game. It shows a cost or choice leaves something out (a token as "a nontoken artifact"); pair it with the
`Bot1.Choose(Thopter Foundry)` that takes the legal card on the next line. `! Bot1.Choose()` says choosing no card at all is an answer the question must refuse (a mandatory choice). Without parentheses it is the bare refusal below.
Several names that are all among the cards it may take are instead one answer, which the question must refuse: `! Bot1.Choose(A; B; C)` for "up to two", or `! Bot1.Choose(A; B)` for creatures a crew, saddle or teamwork cost may tap whose total power falls short (`! Bot1.Choose(A)` for a single one) (a negative power takes from it, CR 107.1b).
A list of names that are not all among them (for `Choose(..)` and `Search(..)` alike) is read name by name instead: it fails if any card it names may be taken or found, so a refusal of one card that may not be is written with that name alone.

A removal of counters, `! Bot1.RemoveCounters(Dyadrine, Synthesis Amalgam: 2)`, is checked at that player's next question of counters to remove
(CR 118.3, 122.1) and fails if the rules' own check accepts it as an answer (more counters from one permanent than the question lets come
off it: Dyadrine's one counter from each of two creatures); written like the `RemoveCounters` that answers it, whose next line is the
positive control.

A name, `! Bot1.Name(Lightning Bolt)`, is checked at that player's next card name question and fails if the question would accept
that name (CR 201.4a: a nonland name where a land card name is asked for passes the refusal); pair it with the `Bot1.Name(...)` that
answers it on the next line.

A color choice, `! Bot1.Colors(Blue)`, is checked at that player's next color question and fails if the named color is on offer
(a replacement color that may not be the one being replaced); pair it with the `Bot1.Colors(...)` that answers it on the next line.

A "you may" choice, `! Bot1.Accept`, fails if that player is asked one before their next priority (or before the question
the line after it answers, if that comes first: `! Bot1.Accept` then `Bot1.Choose(Mox Pearl)` for the sacrifice the same
resolution asks): the way to show a choice is *not* offered (a choice made impossible, CR 608.2d), which a default Decline
would otherwise hide. Put `Bot1.Pass` lines before it for the priorities that come first, so it lands on the resolution
that would ask.

The same holds for the other questions, written bare: `! Bot1.Choose`, `! Bot1.Decline`, `! Bot1.Discard`, `! Bot1.Colors`, `! Bot1.Name`,
`! Bot1.Arrange`, `! Bot1.ChoosePlayer`, `! Bot1.Modes` and `! Bot1.Target` (without arguments) fail if that player is asked that kind
of question before their next priority: a discard, a search result, a placement or a target that should not be asked for (an
empty hand, a lone candidate, nothing to reveal). Pair each with a scenario that does ask it. A bare `! Bot1.Replace` is the
same for the order of replacement effects (CR 616.1): it fails if Bot1 is asked which of several applies first, showing that
an effect does not apply to an event alongside another one that does.

`! Bot1.Search`, bare, is the same for a library search: it fails if Bot1 is asked to search a library before their next
priority (or before the question the line after it answers). An unscripted search finds nothing, which an effect that asks a
search and one that asks none can leave looking alike; written after the last `Bot1.Search(..)` a resolution should ask, it
shows no further search was asked (a "for each" that counts one player too many). It is not `! Bot1.Search()`, the refusal
of finding nothing at the next search, nor `! Bot1.Search(Plains)`.

With a player, `! Bot1.ChoosePlayer(Bot1)` is judged at that player's next player choice instead: it fails if the question
would accept that player (Shinryu, Transcendent Rival's "choose an opponent" refuses its controller). Put it before the line
that answers the choice.

Such a refusal must cover a point where its question could have been asked, or it fails as proving nothing. Its window
opens where the game stood before the answer to the line above it (or, under a step header, as the step began; a refusal
straight after another, checks between, shares that one's window) and closes where it is judged. For `Modes` and `Target`,
asked as a triggered ability is put on the stack, anything at all happening in it is such a point, the beginning of the
step under the header too ("at the beginning of"). For every other kind it is one of: a spell or ability leaving the stack
(resolved, countered, or with no legal target) or resolving; a step ending, every player having passed with the stack
empty (a trigger that should not have been there would have resolved first); a spell cast, a non-mana ability activated (a
mana ability only for `Colors`), a land played, a spell copied, a permanent turned face up, a door unlocked; a declaration of
attackers with banding among them, for the attacking player's `Choose` (bands); and the beginning of the step under the
header where its turn-based action asks that question (`Block` in the declare blockers step, `Discard` at cleanup, a draw replacement's `Accept`/`Decline` in the draw step). So
`! Bot1.Accept` written right after a step header, with the trigger that would ask still on the stack, fails: pass priority
first (`Bot1.Pass`, and the other player's `Pass` when the refusal is theirs, since their own priority would judge it). So
does a refusal of a combat damage trigger's question written after the `Attack` or `Block` line: it is judged in the
declare attackers or blockers step; put it under `[T3 Bot1.CombatDamage]` after a `Bot1.Pass`. The rule sees that
something happened, not that it was the thing meant: a refusal of a death trigger's question after the pass that resolves
the removal spell still has the trigger above it, so pass once more.

A bare `! Bot1.Choose` judged at Bot1's priority while a spell or ability its window put on the stack is still there - the
spell just cast, the enters trigger of the land just played - is judged before that object resolves and asks (CR 608.2),
and fails as proving nothing where nothing before it could have asked a choice of cards: a land played (the replacement
effects that ask as a land enters, the reveal lands', ask "you may" first, so a refusal of the reveal is written after the
`Bot1.Accept` that answers it), a spell cast for its mana cost with no additional, optional or kicker cost, an ability whose
cost is mana alone, a mana ability. Pass priority first, a `Pass` line for each player who has priority before it
resolves (`Bot1.Pass`, and `Bot2.Pass` after it for a refusal of Bot2's) - twice for a permanent spell whose enters trigger
is meant. Written right after a cast for another way (an alternative cost: harmonize's creature, CR 702.180a) or an
activation whose cost chooses (a sacrifice), it is about that cost, which is asked before the priority, and holds or fails
by it. To show a cast asks nothing because it is not cast that way, refuse the way instead:
`! Bot1.Hand.Wild Ride.Cast(Ornithopter; Ability: Harmonize)` (harmonize is only from a graveyard). A check of the stack
(`? Stack.Count = 0` after the passes) shows that nothing triggered at all.

A bare refusal still waiting for its player's next priority when the game ends holds: nothing more is asked (its window must
still hold a point where the question could have been asked). But the game ends as state-based actions are checked (CR
704.3, 104.4), before the abilities that triggered are put on the stack: if it ends with a triggered ability waiting, a spell
or ability still on the stack, or a resolution under way, the question the refusal means was never reached, and the refusal
fails as proving nothing (Curiosity's "may" on the damage that killed the opponent) - show it in a game that goes on.

`! Bot1.Arrange(A; B | )` with arguments is a distribution the question must refuse (two cards to a hand that takes one, a
card left unplaced), judged by the rules' own check of the answer at the next placement question; place it before the
`Arrange` that answers, beside which it is the positive control. `! Bot1.Arrange(Shuffle)` says the next placement question
does not let the cards be shuffled instead (Ponder's does, Thassa's Oracle's does not).
`! Bot1.Discard` is the discard to hand size at cleanup (no maximum hand size): a refusal is checked until the player's next priority, so
place it after the `Bot1.Pass` of the end step (`[T5 Bot1.End]`, `Bot1.Pass`) or the end step's own priority ends it first.

A bare `! Bot2.Block` is the same for the declaration of blockers: it fails if Bot2 is asked to declare blockers before their next
priority, which shows that no block is possible at all ("creatures can't block this turn" leaves nothing to refuse with
`! Bot2.Block(Blocker > Attacker)`, since the engine then asks nothing). Put `[T3 Bot1.DeclareBlockers]` before it, because Bot2
gets priority earlier in the turn, in the declare attackers step; pair it with a scenario in which a block is possible.
A bare `! Bot1.Attack` is the same for the declaration of attackers: it fails if Bot1 is asked to declare attackers before
their next priority, which shows that no attack is possible at all (Peace in Our Time's "they can't attack this turn"), unlike
`! Bot1.Attack()`, a declaration of no attackers that the question must refuse. Put `[T3 Bot1.DeclareAttackers]` before it.

A refusal answers nothing, and the player goes on to the next line. Because it lands on the *next* question of its
kind, place it where the action could otherwise be taken, with a wait or `BotN.Pass` before it:

- Any priority counts, upkeep included, and a sorcery-speed action is never offered in an upkeep or with a spell on
  the stack, so a refusal placed there holds for that reason alone.
- Targets are not considered unless the line names them, but a spell with no legal target is not offered at all. Give a
  targeted spell something to target, or it goes unoffered for the wrong reason. A refusal that names its targets,
  `! Bot2.Hand.Lightning Bolt.Cast(Bot1.Battlefield.Figure of Fable)`, refuses only the option that can be announced with
  them (here: protection or hexproof keeps Figure of Fable out of the Bolt's candidates) and fails as proving nothing if no
  object has that name; the Bolt cast at something else is the positive control.
- **Pair every refusal with a positive control**: the same action, or the same pair, taken or offered where the rule
  under test does not apply (Lightning Bolt cast before Teferi arrives; the blocker blocking another attacker). Without
  one, a refusal also passes when the card is simply not where the line says, or never could have done it.

## Expectations

`Key = Value` against the dump. A failing script prints every key. The keys are:

- `Turn`, `Step`, `ActivePlayer`, `PriorityPlayer`, `Result` (`InProgress`, `Bot1 won`, `Draw`)
- `DrawReason` (`MandatoryLoop`, `AllLost`, `EventLimit`, `Effect`), why a drawn game is drawn (a loop every player only
  passed in, come round three times, `docs/rules-exceptions.md` RX-4; CR 104.4a: every player left lost at once; the event
  limit, RX-1; CR 104.4c: an effect said so, Divine Intervention's), from the history; absent for a game not drawn
- `Monarch` (`Bot1`), once a player has become the monarch (CR 726) and absent until then; `Initiative` likewise (CR 727)
- `DayNight` (`Day`, `Night`), once the game has a designation (CR 732.1) and absent while it is neither. The game's
  own, so it names no player.
- `Stack`, `Exile`, `Combat.Attackers`, `Combat.Blocks`, each with `.Count`: an attacker as `Grizzly Bears > Bot2`, one in an
  attacking band (CR 702.22c) as `Benalish Hero > Bot2 (band 1)`, bands numbered in the order announced; a block as
  `Blocker > Attacker`, one for each member of a band a creature blocks (CR 702.22h)
- `Combat.Blockers`, with `.Count`: the blocking creatures by name, including a surviving blocker whose attacker left
  combat (CR 509.1g). Its `Combat.Blocks` relationship is gone, but it remains blocking until removed or combat ends.
- `Stack.<Name>.ManaValue` for each spell on the stack (CR 202.3e: its X counted as announced) and `Stack.<Name>.X`, the X it
  was cast with, absent where there was none; named and numbered as `Stack` lists them, top first. A spell cast face down
  (morph, disguise: CR 708.4) has no name, so it is listed as an empty name and keyed `Stack..ManaValue` (`Stack.#2.ManaValue`
  with two nameless spells, top first), with `Stack..FaceDown` (`true`) and `Stack..FaceDownName` (the card it is)
- `Stack.<Name>.Controller` for each spell and ability on the stack: the player who controls it (`Bot1`), named and numbered as
  `Stack` lists them; a delayed triggered ability's is the player who controlled the spell or ability that made it (CR 603.7d-e)
- `Stack.<Name>.Subtypes` (with `.Count`) for each spell on the stack: its subtypes as the spell it is there, sorted, with what
  an effect makes it on the stack (The Tomb of Aclazotz's "a Vampire in addition to its other types"); absent where it has none
- `Delayed` (with `.Count`): the delayed triggered abilities still waiting (CR 603.7), each named for the object it came from:
  one used up or ended with its turn is gone from it
- `Combat.AttackCost` (`{2}`), `.Remaining` and `.Attackers` (with `.Count`), while a declaration's cost to attack is being
  paid (CR 508.1h-j: "creatures can't attack you unless their controller pays ..."): the total, what the pool has not yet
  covered, and the attackers it is for; absent at any other time. A `? Combat.AttackCost = {2}` right after an `Attack`
  line proves the payment was asked for, and `Bot1.Cancel` then takes the declaration back, to be declared again
- `Combat.BlockCost` (`{1}`), `.Remaining` and `.Blockers` (with `.Count`), the same while a declaration's cost to block is
  being paid (CR 509.1d-f: Hipparion's "can't block creatures with power 3 or greater unless you pay {1}"): a
  `? Combat.BlockCost = {1}` right after a `Block` line proves the payment was asked for, and `Bot2.Cancel` takes the
  declaration back, to be declared again
- `Combat.AttackMana` (`2`) and `Combat.AttackMana.X` (`4`), while a declaration of attackers is asked that some attack
  costs something to make (CR 508.1h): the advice the seats that trim their attacks to it read, the most mana that could
  pay the declaration's total where no cost in it contains {X} and where one does (Sphere of Safety's), restricted mana
  that may be spent on that total counted (CR 106.6: "can't be spent to cast nonartifact spells" in both, Rosheen
  Meanderer's "only on costs that contain {X}" in `.X` alone); `unknown` where some mana ability's yield is not known,
  and absent at any other time. Checked after a wait for the declaration (`[T3 Bot1.DeclareAttackers]`), before its
  `Attack` line. They are the mana as it is before anything attacks: what a declaration has, with its attackers tapped by
  attacking (CR 508.1f), is asked of the game for that declaration (`Game::attack_payment`, a client's `CheckAttacks`)
- `LeftBattlefield` (with `.Count`): every permanent that left the battlefield, in the order the history recorded it, as it
  last was there (CR 608.2h): `Expedition Map (tapped)` when it was tapped as it left. A tap the history records only after
  the permanent had left does not count (CR 701.26a), which is how a cost that taps and moves its source shows it paid the tap
  first (CR 602.2b, 601.2h)
- `Prevented` (with `.Count`): every prevention of damage (CR 615.6), in the order the history recorded it: how much, its source,
  whom it would have been dealt to and whose prevention effect it was, `3 Lightning Bolt > Bot1 by Healing Salve` (protection's is
  the protected permanent's, or the source of a player's protection). Absent until damage has been prevented
- `Attached` (with `.Count`): every time an Aura, Equipment or Fortification became attached to something (CR 701.3a), in the
  order the history recorded it: `Bonesplitter > Grizzly Bears`, a player an Aura enchants as `Bot2`. An attach to what it is
  already attached to does nothing and is not one (CR 701.3b). Absent until something has become attached
- `Exile` lists a card exiled face down as `(face down)` (CR 406.3), and `Exile.FaceDown` says what those cards are (the dump sees
  everything; a player's view does not)
- `BotN.Life`, `.Poison`, `.Energy`, `.Status` (`Lost`, once the player has lost the game and absent until then), `.CantWin` (`true` while an effect keeps the player from winning the game, CR 104.2b - Platinum Angel's "your opponents can't win" - absent otherwise), `.Mana` (`{U}{U}`; restricted mana after it with its restriction, `{R} (GainsHaste)`, and what of it outlasts its step after that, `{G}{G} (InstantOrSorcerySpells lasting {G})` (CR 106.4, 500.5), and mana limited to one card with that card's name, `{R} (Card Lightning Bolt)`, or `(Card none)` for a card that never was - Ice Cauldron's), `.LandsPlayed`
- `BotN.Shuffles`, the number of times that player's library has been shuffled (CR 701.24), from the game history
- `BotN.Searches`, the number of times that player has searched a library (CR 701.23), from the game history: a search a spell
  or ability can't cause (CR 101.2) is not one, and the searches one effect instructs of one library before it is shuffled
  are one (CR 701.23h: Tempt with Discovery's two sentences, Claim Jumper's repeat)
- `BotN.LostTo` (`Life`, `EmptyLibrary`, `Poison`, `Effect`), how the player lost the game (CR 104.3), from the history; absent
  until they have
- `BotN.ManaFrom` (with `.Count`), the pool's mana by the source that produced it (CR 106.3), restricted mana too and without
  its restriction: `{W} Barracks of the Thousand; {W}{W} Plains` (`none` for a player's own mana ability; Channel's {C}, made by its special action, is Channel's); absent while the pool is empty
- `BotN.Experience`, `BotN.Rad` — counters on the player by name (CR 122.1): experience counters, and rad counters (CR
  122.1i, 729), one key per kind and only for a kind they have any of. Poison and energy keep their own keys above.
- `BotN.CitysBlessing` and `BotN.EnduringStory` (`true`), once the player has the designation (CR 702.131c, 702.195b) and
  absent until then
- `BotN.TurnsToSkip` (`3`), the turns an effect still makes the player skip (CR 500.11, 614.10), absent when none
- `BotN.ControlledBy` (`Bot1`), the player controlling them now (CR 724), through a whole turn or only through one combat phase (it is absent again once that combat phase ends), absent while they make their own decisions; and
  `BotN.NextTurnControlledBy` (`Bot1, Bot3+extra, Bot1+combat, Bot1+resolving`), the effects waiting to control them during their next turn or combat phase, or while a spell on the stack resolves (Word of Command), oldest
  first, the last made the one that works wherever their windows overlap (CR 724.1a), `+extra` on one that gives an extra turn after it, `+combat` on one for only their next combat phase; absent when none
- `BotN.Speed` (`1` to `4`), once the player has a speed (CR 702.179) and absent while they have none (CR 702.179b)
- `BotN.Dungeon` (`Undercity: Forge`) while in a dungeon, and `BotN.DungeonsCompleted` once one is completed (CR 309.7)
- `BotN.RingTempted` (`2`), how many times the Ring has tempted the player (CR 701.54d) - how many abilities their Ring
  emblem has (CR 701.54c; the emblem itself is `The Ring` in `BotN.Emblems`) - absent until it first has
- `BotN.MayLookAtLibraryTop` (`true`) while the player may look at the top card of their library any time (CR 401.2; Bolas's
  Citadel, Gwenom, Remorseless), absent while nothing lets them
- `BotN.Looked`, the cards the player has looked at, in the order they looked (a look at one card of a hand, Urza's Bauble),
  once they have looked at any and absent until then
- `BotN.Surveilled`, each completed surveil in order as `<count> requested, <looked> looked` (CR 701.25a, 701.25d),
  absent until the player surveils
- `BotN.DiceRolled`, each die the player rolled, oldest first, as `d<sides>: <result>` - `d20: 17` - with `(natural <n>)`
  after a result a modifier changed (CR 706.2); absent until the player rolls one
- `BotN.Hand`, `.Library`, `.Graveyard`, `.Battlefield`, `.Emblems` (CR 114, from the command zone), each with `.Count`
- `BotN.Emblems.MadeBy`: the object that made each of BotN's emblems whose text names its maker (`Query::made_by`), in
  emblem order, wherever it is now; `BotN.Emblems.ExiledWithMakers`: the cards in exile linked to those makers, each emblem's
  sorted, the emblems' groups in emblem order with a `|` item between them (`Grizzly Bears; Mountain; |; Llanowar Elves`). Both absent with no such emblem.
- `BotN.Companion`: the card the player revealed as their companion before the game (CR 103.2b), wherever it has gone since;
  empty for a player who revealed none.
- `BotN.Sideboard` (with `.Count`): the cards the player owns outside the game (CR 400.11a), in the order the sideboard lists
  them - what `[BotN Sideboard]` and `[Basic Lands Outside]` gave them, less what has been brought into the game - and
  `BotN.Sideboard.<Name>.Colors` for each (CR 400.11c: nothing but its own characteristic-defining abilities changes them)
- `BotN.Hand.<Name>.Power`, `.Toughness` and `.Subtypes` (absent with none), and the same for `BotN.Graveyard.<Name>` and `BotN.Library.<Name>`, for a creature card there (CR 604.3: a characteristic-defining ability such as Sandman's works in every zone; a static ability that works in every zone, Arcane Adaptation's chosen type, too); a name held twice there is `Name#1`, `Name#2` in zone order: a library's top first, a hand's and a graveyard's first arrived first (so a graveyard's bottom first, though the `Graveyard` list is top first)
- `BotN.Hand.<Name>.Colors`, `BotN.Graveyard.<Name>.Colors` and `BotN.Library.<Name>.Colors` (computed, sorted, empty when colorless), for every card there: an effect that works in every zone may change them (Mycosynth Lattice)
- `BotN.Exile.<Name>`, the cards BotN owns in exile, by what each is (face down too), with the same keys as a card in a hand:
  `.Colors`, and `.Power`, `.Toughness`, `.Subtypes` for a creature card
- `BotN.<Zone>.<Name>.Counters.PlusOnePlusOne` (or any `CounterKind`) for a card in a hand, a graveyard, a library, a sideboard
  or exile that has counters of that kind (suspend's time counters in exile); `(absent)` shows a card has none, such as one a
  replacement exiled instead of letting it enter, which "put a counter on each of them" must not reach
- `BotN.Battlefield.<Name>.ManaValue` for every permanent (CR 202.3): a transformed permanent's is its front face's
  (CR 202.3b), a copy of a back face's or a melded permanent's is 0 (CR 202.3b-c), a face-down one's 0 (CR 708.2a)
- `BotN.Battlefield.<Name>.X` for a permanent whose spell was cast with an X above 0 (CR 107.3): absent otherwise
- `BotN.Battlefield.<Name>.Doors` and `.ManaValue` for a Room (CR 709.5): the names of its unlocked doors, left first
  (empty when both are locked), and the mana value they leave it. The Room is named by its unlocked doors (`Unholy Annex`,
  `Unholy Annex // Ritual Chamber`), and by nothing at all when neither is (`Bot1.Battlefield.#1`). A locked door is
  unlocked by `Bot1.Battlefield.Unholy Annex.Activate(Ability: right door)`, a special action paid with the mana abilities that follow.
- `BotN.Revealed` (present once the player has revealed a card): the cards they revealed, sorted by name, from the history; a
  beheld card (CR 701.4a) is revealed from a hand, a beheld permanent is not; a card whose ability they activated from a hand
  or a library is revealed as the ability is announced (CR 602.2a), mana abilities' included (CR 605.3), special actions'
  not (CR 116.2)
- `BotN.Crimes` (present once the player has committed a crime, CR 700.13): the spells, and the sources of the abilities,
  by which they committed one, in order, from the history - one per spell or ability however many of its targets were crimes
- `BotN.Chose` (empty when nothing was told): the choices the player made as one of several players a spell or ability asks
  in turn before acting on them together ("each player sacrifices a creature", CR 101.4), in order, as every player was told
  each the moment it was made (CR 101.4b; `Event::Chose`) - an object by name (a card in a hidden zone too, which the other
  seats were told only as a card, CR 101.4a), a player as `BotN`, a card's option by its text (in the words it was offered
  in: under a text change on the text offering it, the changed words, CR 612.1), a number, a "you may" as `Yes`
  or `No`, a choice that allowed none and chose none as `Nothing`, and a payment asked of them as `Paid` or `Declined`. One
  player's own choice as their spell or ability resolves is told to no one (what it does shows it), nor is a choice made in
  secret, nor one the rules made for them (the only creature they control). Checked between two players' choices
  (`? Bot1.Chose = Memnite` before `Bot2.Choose(..)`), it is what the later player knows as they choose
- `BotN.PhasedOut` (with `.Count`): the phased-out permanents the player controlled as they phased out (CR 702.26b), apart
  from `BotN.Battlefield`, each with the same keys as a permanent there (`BotN.PhasedOut.<Name>.Tapped`, `.Counters...`,
  `.AttachedTo`)
- `BotN.Battlefield.<Name>.Tapped` and `.Types` (computed card types, `Land; Creature` for an animated land); for
  creatures also `.Power`, `.Toughness`, `.Damage` and `.SummoningSick`
- `BotN.Battlefield.<Name>.Token` (`true`) for a token, absent for a card
- `BotN.Battlefield.<Name>.Transformed` (`true`) for a double-faced permanent with its back face up (CR 701.27h), absent
  front face up - shown even where a copy effect makes it look like something else (CR 707.2)
- `BotN.Battlefield.<Name>.Supertypes` (computed: `Legendary`, `Basic; Snow`, `World`), absent when it has none
- `BotN.Battlefield.<Name>.Subtypes` (computed, sorted: `Hero; Wizard`), absent when it has none; every creature type (Changeling) is the one entry `(every creature type)`
- `BotN.Battlefield.<Name>.Colors` (computed, sorted: `Green; White`), absent when it is colorless
- `BotN.Battlefield.<Name>.Counters.PlusOnePlusOne` (or `.Lifelink`, any `CounterKind`), for a permanent that has
  counters of that kind
- `BotN.Battlefield.<Name>.Keywords` (`Indestructible; Lifelink`, sorted), computed keywords, absent when it has none
- `BotN.Battlefield.<Name>.Toxic` (`3`), its total toxic value (CR 702.164b), printed and granted, absent when it has none
- `BotN.Battlefield.<Name>.Riot` (`2`), its instances of riot (CR 702.136b), printed and granted, absent when it has none
- `BotN.Battlefield.<Name>.HexproofFrom` (`Black; White`, `Monocolored`, sorted), the qualities of its "hexproof from"
  abilities (CR 702.11d), printed or granted, absent when it has none
- `BotN.Battlefield.<Name>.ProtectionFrom` (`Black; Red`, sorted), the colors of its "protection from [color]" abilities
  (CR 702.16a), printed or granted, absent when it has none
- `BotN.Battlefield.<Name>.ProtectionFromSubtypes` (`Demon; Dragon`, sorted), the creature types it has protection from
  (CR 702.16a), absent when it has none; `ProtectionFromManaValue`, the least mana value it has protection from ("mana value
  3 or greater" is `3`), absent when it has none; `ProtectionFromColoredSpells`, `true` for protection from spells that are
  one or more colors (Emrakul, the Aeons Torn), absent otherwise
- `BotN.Battlefield.<Name>.Monstrous`, `true` for a monstrous permanent (CR 701.37b) and absent otherwise
- `BotN.Battlefield.<Name>.Solved`, `true` for a solved permanent (a Case, CR 720.3b) and absent otherwise
- `BotN.Battlefield.<Name>.Suspected`, `true` for a suspected permanent (CR 701.60b) and absent otherwise
- `BotN.Battlefield.<Name>.RingBearer`, `true` for its controller's Ring-bearer (CR 701.54b) and absent otherwise
- `BotN.Battlefield.<Name>.PairedWith` (`Grizzly Bears`), the creature a creature is paired with by soulbond (CR 702.95b),
  absent for an unpaired one: the pair is broken the moment either changes controller, stops being a creature or leaves
  the battlefield (CR 702.95e). A soulbond pairing is a choice of up to one creature, `Bot1.Choose(Grizzly Bears)`, or
  none, `Bot1.Choose()` (default: no pair)
- `BotN.Battlefield.<Name>.Saddled`, `true` for a permanent saddled this turn (CR 702.171b) and absent otherwise
- `BotN.Battlefield.<Name>.Prepared`, `true` for a prepared permanent (CR 723.3a) and absent otherwise; while it is
  set, that permanent's preparation card is the copy in `Exile`
- `BotN.Battlefield.<Name>.Chosen<Key>`, one per quality chosen about a permanent and kept on it (CR 614.12a, 607.2d), as an
  ability of the text it has now reads it: a choice made by a text it no longer has as its own (it has since become a copy
  of something else, CR 607.5) is not dumped, and `ChosenPlayer` and `ChosenObject` are the player and the object chosen:
  `ChosenName` for a card name (chosen as it entered, or for it as its ability resolved: Petrified Hamlet), `ChosenOption` for the word chosen as it entered (CR 607.2f: Gollum's `Odd` or `Even`, a Siege's `Khans`), `ChosenNumber` for a chosen number (Nyota Uhura), `ChosenColor` for a chosen colour,
  `ChosenSubtype` for a chosen creature or land type (Three Tree City, Phantasmal Terrain), `FirstChosenSubtype` and `SecondChosenSubtype` for an ordered pair (Illusionary Terrain), `ChosenObject` for the permanent chosen as it entered
  (Dauntless Bodyguard's creature), while that permanent is still on the battlefield (CR 400.7); and `ChosenModes`, the modes its modal abilities have
  chosen, numbered from 1 and read from the history (`1, 3` for Gollum's counter and draw)
- `BotN.Battlefield.<Name>.Exerted`, `true` for an exerted permanent (CR 701.43a) and absent otherwise
- `BotN.Battlefield.<Name>.GoadedBy` (`Bot2`), the players who goaded a creature (CR 701.15a), absent otherwise
- `BotN.Battlefield.<Name>.MustAttack` (`Bot2`, `Bot2; Bot3`, `Gideon, Battle-Forged`), the player or permanent each
  "attacks [that player or permanent] if able" effect on a creature names (CR 508.1d), one entry per effect while it lasts -
  one "during its controller's next turn" before that turn as well - and absent otherwise
- `BotN.Battlefield.<Name>.CantBeBlocked`, `true` while a resolved spell or ability's "it can't be blocked this turn" is on
  a creature (CR 509.1b, 611.2c: an effect, not an ability, so it is not in `Keywords` and losing its abilities leaves it),
  absent otherwise; a printed or granted "can't be blocked" is the `CantBeBlocked` of `Keywords`
- `BotN.Battlefield.<Name>.BlockRestriction` (`Can't be blocked except by creatures with haste`), each restriction on
  blocking a resolved spell or ability put on a permanent (CR 509.1b, 611.2c: Gingerbrute's), in its card's words, sorted
  and joined with `; `, while it lasts, and absent otherwise; like `CantBeBlocked`, an effect and not in `Keywords`
- `BotN.Battlefield.<Name>.DoesntUntap`, `true` while a resolved spell or ability's "it doesn't untap during its
  controller's next untap step" is on a permanent (CR 502.3, 611.2c: Tangle's, Frost Breath's), absent otherwise; an
  effect, not in `Keywords`, whose printed kin is `DoesNotUntap`
- `BotN.Battlefield.<Name>.LastingRules` (`Creatures without flying can't block this turn.`), each rule a resolved spell
  or ability gave an open set of objects that takes the permanent in now (CR 611.2c: Falter's, Goblin Diplomats',
  Exhaustion's), in its card's words, sorted and joined with `; `, while it lasts, and absent otherwise: asked again at
  each dump, so a permanent that arrived later or came to match has it and one that stopped matching does not
- `BotN.Battlefield.<Name>.AttachedTo` (`Grizzly Bears`), what an Aura or Equipment enchants or equips, or the player an
  Aura enchants (`Bot2`, CR 303.4), absent otherwise

Lists use `;`. Library, graveyard and stack are listed top first and compared in order. Hand, battlefield and exile
are compared as sets.

`Key != Value` holds when the key is in the dump with any other value: `Bot2.Library != Lightning Bolt; Island; ...`, the
library's order before a "then shuffle", shows the library was shuffled (Ashiok, Dream Render's forbidden search still
shuffles). Use it only where no positive value can be known; never for a `Client.` key or `(absent)`.

A key described above as absent is asserted absent with `(absent)`, and it holds only for a key the dump could write
there - anything else would be absent whatever the game did, and proves nothing:

- A property of an object: `Bot2.Battlefield.Deep-Cavern Bat.Keywords = (absent)` holds when the Bat is there and has no
  keywords at all, and fails if the key is there. The object must be there (a permanent is there by its `.Tapped`, a card
  in a hand, graveyard, library, sideboard or exile by its `.Colors`), so a misspelt or departed object fails ("the dump
  has no ... to look on"); and the last part must be a property the dump writes of an object in that zone (those listed
  above: a card outside the battlefield has only `.Colors`, `.Power`, `.Toughness`, `.Subtypes` and counters), so a
  misspelt property (`.Taped`) or a parent (`.Counters`) fails ("not a key the dump writes of ...", with the keys the
  object has).
- A counter kind: `Bot1.Battlefield.Wall of Vines.Counters.PlusOnePlusOne = (absent)` holds when the Wall is there with
  no +1/+1 counters. The kind must be one the dump names (`CounterKind`'s dump names: `PlusOnePlusOne`,
  `MinusOneMinusOne`, `Stun`, ...): `Counters.PlusOne` fails ("not a counter kind the dump knows", with the kinds like it),
  as it would be absent even with +1/+1 counters on the Wall.
- An object itself: `Bot1.Battlefield.Ornithopter = (absent)` holds when no object of that name is there (no
  `Ornithopter`, nor `Ornithopter#1`), and the name, without its `#2`, is one an object can have, exactly as written: a
  card's or a token's name (a face's, a door's, a Room's doors joined by ` // `), or none (a face-down permanent). A
  misspelt name (`Ornithoptr`, `ornithopter`) fails ("no card or token is named ..."). A name may hold a `.` (`Dr.
  Madison Li`, `All Good Things...`); which object a longer key is of is the longest such name the dump has there.
- A key of a player or of the game (`Bot1.Speed`, `Monarch`, `Stack.Blitz Automaton.Prototyped`): it must be one the dump
  writes (listed above), and for a player's or a spell's key the dump must have that player or spell.

Anywhere else a missing key fails.

## Handing a position over

`[Handover Bot1.AssignDamage]` stops the script with that question outstanding instead of answering it. Named by the
verb that would otherwise have answered it, and by the player being asked. It is the last line of `[Actions]`: a line or a
check after it would never be played, and fails the script.

A script that ends this way is two things at once. Run as a test it plays to the handover and checks its `[Expect]`
block, which is how it proves it reached the position it describes. It was also a position to deal to a real session for
a person or a bot to answer from, through the C# engine, which is gone; a table plays a scenario now
(`docs/scenarios-in-the-browser.md`), but stopping at a handover for a person to take the seat is not built yet.

Name the question. A bare `[Handover]` stops at whatever is asked next, which is usually one or two questions early
and silently so: priority passes in the declare-blockers step come before combat damage is divided. Until the named
question is asked, the seats go on answering by default, and a handover that never arrives fails the script after
four turns like any other line.

Expectations then describe the position mid-game rather than a finished one, which is the point: `Step = Damage`,
`Combat.Blocks = ...`, and every `.Damage` still `0` says the division is outstanding and not already answered.

Snow source mana (CR 107.4h) retains its production-time quality. `Spend:` items may qualify a mana symbol with `Snow` or `NonSnow`, and with `for {S}` or `for mana` to choose which demand a snow unit pays; for example `Spend: {U} Snow for {S}`. Unqualified items retain the existing payment behavior. Every other kind of source a card asks about (CR 106.3) is said the same way: `ArtifactSource`, `Artifact`, `Creature`, `BasicLand`, `Treasure`, `Cave`, `Desert`, or `Non` and one of them. It is what the source was as it produced the mana, whatever it is now: `Spend: R Cave from Hidden Volcano` is the {R} the Volcano made as a Cave, and not the {R} it made while Blood Moon made it a Mountain. A payment that asks says it only of the kinds some rule asks about there.
`BotN.Library.Top` is the name of the card on top of that player's library (CR 401.1), whoever can see it; absent for an empty library.
`BotN.Sees.BotM.LibraryTop` is the current top card name visible to that viewer, or `(hidden)`; it uses the engine visibility projection, including CR 401.5's announcement barrier.
`BotN.Sees.BotM.LibraryTopObject` is that visible card's object ID, or `(hidden)`. Assert its initial ID beside a later inequality to prove identity renewal (CR 401.6, 701.20d) without exposing a hidden card.
`BotN.Sees.BotM.Hand` (with `.Count`, unordered) lists the cards of another player's hand that viewer sees now, by name, through the same visibility projection: a card a reveal in effect shows everyone (CR 701.20a; Firestorm Phoenix's "plays with that card revealed in their hand"), the hand of a player they control (CR 724.4). Empty while they see none of it; written only for another player's hand.
`BotN.Sees.BotM.FaceDown` (with `.Count`, unordered) lists the face-down permanents another player controls whose faces that viewer knows now, by name, through `visibility::knows_face`: those a rule lets them look at (CR 708.5; Found Footage, Lumbering Laundry's ability), those of a player they control (CR 724.4), every one once the game is over. Empty while they know none; written only for another player's permanents.

`BotN.Exertions` (with `.Count`) lists that player's exertions this turn in event order, one name per
exertion (CR 701.43b). It differs from a permanent's `.Exerted`, which marks a pending missed untap.
`BotN.Taps` (with `.Count`) lists the permanents that player tapped this turn in event order, one name per tap (CR 701.26a):
the player whose effect, cost or attack declaration tapped it, which is not always its controller (Power Sink makes the
countered spell's controller tap their own lands). A permanent that was already tapped is not tapped again, and is not listed.
