---
name: write-game-script
description: Write or fix a scripted game test (*.cantrip) for the Cantrip rules engine — two ordered decklists, a sparse action list per bot, and expected final state. Use when adding or changing a card, mechanic, prompt, or rules interaction and it needs an end-to-end test, or when a .cantrip script is failing.
---

# Writing game scripts

Scripted games are the way to test cards and interactions end to end. The cards are really played, so triggers,
replacement effects and state-based actions all happen. A position is forced by the script, never reached by
sweeping seeds (CLAUDE.md).

- Scripts: `scenarios/*.cantrip`. Each file is its own test case. `scenarios/README.md` has the full syntax and the
  list of dump keys. Read it first.
- Harness: `crates/cantrip-script` — `src/parse.rs` (the parser), `src/run.rs` (the runner: matching lines to the
  engine's questions, the defaults, the failure report), `src/dump.rs` (the state dump `[Expect]` is checked against).
- Card names are the `"name"` of a card file in `content/*/cards/*.json`, matched case-insensitively. A scenario runs
  only when every card in both decks exists in the engine (has a file in `crates/cantrip-cards/src/cards/`, or needs
  none); otherwise `corpus` lists it with the cards it still needs.

## Workflow

1. **Plan the turns on paper.** Bot1 plays on odd turns and Bot2 on even turns, until an extra turn (Time Walk)
   shifts them. Bot1 skips its turn-1 draw. One land per turn, so an N-mana spell is castable on the controller's Nth
   turn at the earliest.
2. **Build the decks top first.** For a card's own scenario, `python tools\maintenance\new-card.py "Card Name"
   --scenario <what-it-shows>` writes the start: both decks, the card cast on turn 1 off free mana (or a land a turn),
   the pool checked right after, and a TODO expectation that fails until replaced. The first 7 lines are the opening hand, and the next lines are the draws in order.
   Give each deck at least 7 cards plus one per draw step the script reaches, and pad generously (`Island x10`). A
   player who draws from an empty library loses and fails the script. For the other cards on the board - a blocker
   of toughness 4, a creature with flying and nothing else, a cheap colorless artifact - take the plainest implemented
   card: `python tools\maintenance\find-cards.py --type creature --toughness 4` (also `--power`, `--mv`, `--color`,
   `--keyword`, `--text`, `--vanilla`) lists them least rules text first. Free mana for a test: the Moxen and Black
   Lotus, cast for nothing.
3. **Write the action list.** Include only what the test needs: land plays, mana taps, casts and choices. Everything
   else passes by default.
4. **Run it:**
   ```
   cargo run --profile cards -p cantrip-script --bin corpus -- --card "Card Name"
   ```
   That runs every scenario whose decks hold the card and prints the full report of any that fail. When it passes,
   the scenario is already a test: `cargo test` makes one test per file in `scenarios/` (nothing to list or
   regenerate), and `corpus` with no arguments runs them all. Run `tools\test.cmd` before finishing.
   A draft anywhere else (a scratchpad) runs with `--file <path>`; `--scenario <part of its name>` runs one scenario
   of `scenarios/` alone.
5. **Read the failure report.** It gives the reason, the outstanding question with every option it offered (as the
   script would name them), a trace of the last lines with the turn each fired on and every default answer given, and
   the full state dump. `--brief` leaves the dump out (the keys nearest a missing one are still named).
   **Writing line by line:** `--next` plays every line, then stops at the next question that is not priority or a
   payment and reports it with its options - the question your next line answers. Write the script up to the card's
   cast, run it with `--next --brief`, add the line it asks for, and again.
6. **Write the expectations from the dump.** `--dump` prints the state each scenario ended in, and `--diff N` the keys
   that changed between just before line N (the card's cast, say) and the end, each with what it was - which keys the
   card moved. Copy only the keys that prove the behaviour, with the values the rules say - a key the diff shows is a
   key to consider, not a value to copy. Do this before writing any key you have not used before rather than
   guessing: keywords are the engine's names (`Keywords = FirstStrike`, not "First strike"), counters
   their kind (`Counters.MinusOneMinusOne`, a planeswalker's `Counters.Loyalty`), counts are a zone's
   (`Bot1.Battlefield.Count`, never `<Name>.Count` or `.Name`), and exile is one list for everyone (`Exile`, not
   `Bot2.Exile`).
7. **Check that the script can fail.** Temporarily break an expectation, or the rule under test, and confirm the
   script goes red. A script that passes vacuously is worse than none. Two places a card's test most often passes
   when it should not:
   - **A numeric limit** ("mana value 2 or less", "power 4 or greater", "up to three"): put an object exactly at the
     limit on the side that qualifies and one just past it on the side that does not, so `<` for `<=` fails.
   - **Whose things it reads** ("each", "all", "target", "you control", "an opponent controls"): give both players
     something it could apply to, so a filter that reads only one side (or the wrong one) fails.
   - **When it reads** ("this turn", "since your last turn", "the first time each turn"): have the thing happen on an
     earlier turn as well, and show it does not count.
   - **A cost or a cost change**: an unaffordable cast or activation is not offered, so a refusal proves it only as
     `! ...Cast(...; Mana: short)` - not offered now, offered with mana to spare - beside the same action paid with
     exactly enough. Better still, make the mana available before the cast and check the pool with `? Bot1.Mana = ...` **right after the cast or activation
     has finished, in the same step** (a `?` on the very next line can run while the cost is still being paid: put it
     after `BotN.Pass` if it reads too early) - the pool empties between steps, so an `[Expect]` of an empty pool proves nothing. Too high a cost fails
     the cast; too low leaves more than the check says.
   - **Every ability the card has, at least once** - a keyword like prowess or flying included: the card's file can
     list it and coverage cannot see it missing (static data runs no lines).
8. **If the change added a shared mechanic or a core feature, write a second script for a second composition** — a
   different card, or a different arrangement of the same one, going through the same code. One caller never
   demonstrates that a capability is general.

## How lines are matched (the gotchas)

- **One cursor for both bots.** A line fires the first time its bot is asked something that offers it. While the
  cursor is on Bot2's line, Bot1 only gives default answers, even if Bot1 could do something useful.
- **As soon as possible means early.**
  - A mana ability is offered at every priority, so `Island.Activate` fires in upkeep if nothing earlier holds it back.
    Mana empties between steps, so the later cast then has nothing to pay with. Put the tap right after something that
    only happens in the main phase, such as the land play, or put a wait first (`[Bot1.Main1]`).
  - To act during a resolution rather than in response, insert `BotN.Pass`. For example, tap lands during Mana Leak's
    unless-cost instead of while it is on the stack.
- **Waits match immediately if already true.** `[Bot1.Main1]` written during Bot1's current main phase is consumed on
  the spot. Add the turn: `[T7 Bot1.Main1]`.
- **The caster keeps priority after casting.** The opponent's response line fires once the caster passes, which
  happens automatically when the next line isn't the caster's.
- **Building a stack.** Every spell waits on the stack while its caster holds priority, permanent spells too: a Mox or
  a Black Lotus is not on the battlefield until both players pass. A line that is not offered yet (tapping that Lotus)
  is reached by default passes, which resolve the stack until it is; but a line that is offered at once - another
  instant, a `? Stack.Count` check, a counterspell's `Target` - sees everything still there, the Moxen included. So
  put `BotN.Pass` after a cast that must have resolved before the next line is answered. Only an instant, or a
  spell with flash, can be cast onto a non-empty stack: a sorcery-speed line waits while everything under it
  resolves. A refusal (`!`) is answered at once too: one naming a permanent that was just cast ("nothing is named")
  needs a `Pass` by each player after the cast, so it is on the battlefield first. To set up several spells for one response (a counterspell choosing among targets), resolve the mana
  first, cast the sorcery-speed spell, then the instants, then the response. A line left waiting for something that
  already happened shows in the trace as "the game ended before line N".
- **Targets gate matching.** A cast waits until every named target is a legal candidate. A spell with no legal
  target is not offered at all, so a line like `Counterspell.Cast(Bot2)` never matches and fails after 4 turns.
- **A refusal can pass for the wrong reason** (each of these cost card agents and reviewers a round):
  - *Too few targets.* For a slot that takes two or more targets, `! BotN.Target(X)` naming one object passes even
    when X is a legal candidate: it is read as "too few". A list mixing a legal name with an illegal one fails on the
    legal one. To show near-misses are not candidates, name only near-misses in one refusal, as many as the slot takes.
  - *A modal spell's target is not part of its cast.* `! ...Cast(Bot2; Mana: short)` on a modal spell matches nothing
    and so refuses nothing; write `! ...Cast(Mana: short)`.
  - *A variable number of targets is not part of its cast either.* On an "up to N target" spell,
    `! ...Cast(<target>)` passes even when that target is legal (Fight On! once refused nothing so); cast it, then
    write `! BotN.Target(...)` naming only near-misses, before the real `BotN.Target(...)`.
  - *A pool check that stops at the payment prompt.* `? BotN.Mana = ...` right after a cast the engine cannot pay
    automatically reads the untouched pool while it asks which mana to spend, so a wrong cost still "fails" there and
    a right one would too. Pin a cost with a refusal on a pool that cannot pay it (the wrong colours, or one mana
    short: `Mana: short`) beside a cast that pays it exactly, with the pool checked after. A cast with `X:` or
    `Kicked:` stops even earlier, at the announcement, whatever the pool holds: the card is then in no zone the dump
    lists and nothing is paid, so write `BotN.Choose(Confirm X)` between the cast and its checks.
  - *A `Mana: short` refusal with a source still untapped.* A cast is offered whenever its cost could be paid during
    payment, by mana in the pool or by any untapped source the player controls. A refusal for want of mana is real
    only when every other source is tapped or still in hand: an untapped land or Mox the script forgot makes the
    engine offer the cast and the refusal fail for a reason that has nothing to do with the cost.
  - *A `Mana: short` refusal the harness rejects as "not offered even with mana to spare".* The cast is being refused
    for another reason, nearly always timing: the passes before it took the game out of the main phase or put
    something on the stack. Never fall back to a bare `! ...Cast` there (it holds for any reason and proves nothing
    of the cost): find the step the line is judged in, put the refusal where the same cast with the right mana is
    offered, and follow it with that cast succeeding.
  - *"Nothing triggers" checked before triggers reach the stack.* A `? Stack.Count = 0` or an unchanged value read
    right after the event is read while a trigger would still be waiting to be put on the stack: it cannot fail. Read
    it after the next priority (a pass, the next step), where a wrong trigger would be on the stack or resolved.
  - *A check that runs before the thing resolved.* After a spell or ability that must have resolved, both players
    pass (`Bot1.Pass`, `Bot2.Pass`) before a `?` line or a refusal about its result.
  - *A trigger that is not on the stack yet.* A spell or ability that resolves, or damage that is dealt, only makes a
    trigger wait; it goes on the stack the next time a player would get priority, and a `? Stack.Count` or a
    refusal (`! Bot1.Accept`) written straight after reads the moment before that (the trigger-order question, or
    the next copy's target question). It needs its own `Bot1.Pass`/`Bot2.Pass` pair first.
  - *An attack refused on a turn with no attackers.* The engine does not ask for attackers when the player has no
    creature that can attack, so `! Bot2.Attack(X > Bot1)` on the turn X entered waits for the next turn it does
    ask - where X can attack. Show summoning sickness by its keywords or by a later, positive attack.
  - *A pool that pays the wrong cost too.* Two Moxen of different colours pay `{1}{R}` and `{1}{B}` alike: a cost's
    colour is pinned by a pool of one colour, and by a second scenario or refusal for the other symbol. A source
    that would pay the symbol under test is taken out of the way by tapping it earlier - in the first main phase, or
    in the upkeep - so its mana is gone from the pool by the step the cost is paid in.
  - *An untapped source whose yield is not stated makes every cost look payable.* A mana ability that adds an amount
    or a colour worked out as it resolves (Cabal Coffers, Everflowing Chalice, Rofellos, a filter land) is counted
    by the offer check as able to pay anything (KI-108), so a `! ...Cast(Mana: short)` refusal with one untapped on
    the battlefield is not refused. Tap it first, or keep it out of the scenario.
  - *A lone legal target is taken without a question.* A `Target(...)` line for a spell or trigger with one legal
    target never matches (the run times out turns later), and a refusal `! BotN.Target(X)` has nothing to be checked
    against. Put a second legal target on the battlefield whenever the choice, or a refusal, is what the line shows.
  - *An action placed to show timing.* A line under `[T2 Bot2.Upkeep]` that the engine does not offer there does not
    fail: it waits for the next moment it is offered - the player's own main phase - and passes. To show an ability
    works at instant speed, follow the action with `? Turn = 2` and `? Step = Upkeep`.
  - *An "unless" cost* is answered with `BotN.PayCost` or `BotN.Decline` (`scenarios/README.md`).
  - Whatever a refusal is there for, break the card that way once and see that line go red.
- **How the dump writes things.** A pool is `{C}{W}{U}{B}{R}{G}` symbols in that order (`{W}{R}`, never `R W` or
  `{R}{W}`); an empty zone is `Exile =` (not `(absent)`, which is for a key that is not there); colour and subtype
  lists are sorted alphabetically and joined with `; ` (`Black; Blue; Red`, `Human; Soldier`); several objects with
  one name in a zone list are written by repeating the name (`Treasure Token; Treasure Token`), and `#n` picks one of
  them only in a key or an action. Cards in exile and in hands have few keys (`.Colors`, `.Power`, `.Subtypes`,
  `.Count`; no `.Name`, `.ManaValue`, `.Owner`, `.Types`): `--dump` shows what there is. An empty mana pool is the
  empty value, `? Bot1.Mana =` with nothing after it - never `(absent)`. A counter kind an object has none of is no
  key either (`Counters.PlusOnePlusOne = 0` matches nothing): check its `Power`, or the key `(absent)`.
- **A question with one answer is not asked.** A trigger or a sacrifice with a single legal target or candidate takes
  it without a prompt, so a `Target(..)` or `Choose(..)` line for it never becomes possible: pin it with the state
  instead (`? Stack.Count = 1`, the object gone). To show a trigger did *not* fire a second time, check
  `? Stack.Count = 0` right after the first answer - a bare `! Bot1.Arrange` is judged at the next priority, too late.
- **Whose priority.** After attackers are declared the attacking player has priority first: when the opponent attacks,
  it is `Bot2.Pass` then `Bot1.Pass`, or the other player's question is answered by the default.
- **Paying.**
  - Tap before casting, or follow the cast with `Activate` lines, which answer the payment prompt - for Bot2's casts
    as much as Bot1's.
  - `X: n` is handled automatically.
  - If a spell is left owing mana, the script fails; it is never quietly cancelled.
- **Defaults.** When the cursor's line doesn't apply, bots:
  - pass priority
  - attack and block with nothing
  - decline unless-costs
  - choose the first eligible cards
  - find nothing when searching
  - leave looked-at cards in place
  - discard the newest cards to hand size

  The defaults are `default` in `crates/cantrip-script/src/run.rs`, and each one given appears in the trace as
  `(default)`. Bots with nothing to do draw and discard every turn, which changes `Hand.Count` and `Graveyard`.
- **Order-sensitive choices.** For Brainstorm-style `Choose`, the last card chosen ends up on top. `Arrange` lists the
  top cards top first, then `|`, then the bottom cards (for surveil, the cards going to the graveyard).
  An "up to" choice (Frantic Search's lands to untap) takes fewer, or none.
- **Ambiguity.**
  - Objects on the stack are named `Stack.<Name>` (e.g. a target `Stack.Lightning Bolt`), as the failure report shows.
  - Same-named cards in one zone are interchangeable, and the first one offered is used.
  - A target name matching permanents of both players must be qualified (`Bot2.Battlefield.Grizzly Bears`).
  - In `[Expect]`, a name that appears more than once in a zone needs an index: `Bot1.Battlefield.Island#1.Tapped`.
    So do two same-named cards chosen together in one answer: `Bot1.Target(Ornithopter#1; Ornithopter#2)`.
  - A nameless object (a face-down permanent) is `#1`: `Bot1.Battlefield.#1.Activate`.
  - A token is named by its rules name (CR 111.4): the name its text gives it (`Boo`), or its subtypes then `Token` (`Spirit Token`, `Phyrexian Hydra Token`, `Blood Token`); `scenarios/README.md` has it.
  - A permanent with several abilities needs `Ability: <part of its text>`, such as `Ability: {U}` for Tundra.
  - A card castable face down (morph, disguise) is still offered for {3} when its own cost is short: refuse the printed way
    by name, `! ...Cast(Ability: #1; Mana: short)`.
  - A modal double-faced card with two land faces is played by face: `Play(Ability: #1)` the front, `Play(Ability: back
    face)` the back (its option reads "as its back face").
  - A cast for an alternative cost names it the same way (`Cast(Duress; Ability: Return)` for Daze).
  - Mana of any one color needs `Color:` (`Color: C` for colorless).
- **Fixed dice.** A `[Dice]` section fixes the faces rolled, in order (README).
- **Starting conditions, not board state.** A scenario may set its starting conditions (life with `[Life]`, dice with
  `[Dice]`), but every counter and every piece of board state comes from game actions played in the script: poison
  counters from infect or toxic damage, never written in.
- **Cards outside the game.** A `[Bot1 Sideboard]` section, written as a deck is, is what Bot1 owns outside the game (CR
  400.11a), for a card that brings one in (North Wind Avatar); `[Basic Lands Outside]` makes it a Limited game whose
  sideboards hold any number of the basic lands it lists. `Bot1.Sideboard` is the dump's key (README).
- **Where scripts end.** A script stops when every line has fired and the stack is empty. It does not play on to
  combat damage or the next turn unless a trailing wait (`[Bot1.Main2]`) says so.
- **Check timing.** `? Key = Value` in the action list is checked at the next question after the previous line.
  After a cast the spell is still on the stack. After a choice made during resolution, the spell has usually
  finished. To check a permanent that a cast puts onto the battlefield, put the check after a later line or a wait.
- **Proving something is not allowed.** `! Bot1.Graveyard.Card.Cast` fails if that player's next priority offers the
  action (a refused `Cast` without `Ability:` covers every way to cast it). An action the player can't pay for is not
  offered, so the runner judges every refused cast or activation again with mana to spare, and fails one that is then
  offered as "proves nothing": give the player the mana, or write `Mana: short` when the cost is the point.
  `! Bot2.Block(Blocker > Attacker)` and `! Bot1.Attack(Attacker > Defender)` fail if that player's next declaration
  allows the pair. `! Bot1.Search(Plains)` fails if their next library search may find a Plains. A refusal lands on
  the *next* question, so place it where the action would otherwise be legal (main phase, empty stack) - a refusal of
  something asked at a resolution (`! Bot1.Accept`, `! Bot1.Target(..)`) needs `BotN.Pass` lines first, or an earlier
  priority answers it and it passes without testing anything (break the card to see it fail) - and give a
  targeted spell a target. Pair each refusal with a positive control — the same action taken where the rule under
  test does not apply — or it can pass for the wrong reason.
- **Refusals that name targets or questions.** `! Bot2.Hand.Lightning Bolt.Cast(Bot1.Battlefield.Figure of Fable)` refuses only the
  option announceable with that target (how a hexproof or protection limit is proved). A bare `! Bot1.Choose` (also `Decline`,
  `Colors`, `Name`, `Arrange`, `ChoosePlayer`, `Modes`, `Target`, `Search`) fails if that question is asked before the player's next
  priority (or the question the next line answers). A bare `! Bot1.Search` after the last `Bot1.Search(..)` a resolution should
  ask shows no further search was asked - an unscripted search finds nothing, so a search too many is otherwise invisible;
  `! Bot1.Search()` (parentheses) is instead the refusal of finding nothing at the next search. It also fails as "proves nothing" unless something since the line above it could
  have asked it (scenarios/README.md, "Refusals"): for `Accept`, `Choose` and the like, something left the stack or resolved,
  a step ended, or a spell or ability was cast or activated - not a priority reached with the trigger that would ask still on
  the stack. Right after a step header or an `Attack`/`Block` line, write `Bot1.Pass` (and the opponent's `Bot2.Pass` when the
  refusal is theirs) before it; a combat damage trigger's question waits under `[T3 Bot1.CombatDamage]` and a `Bot1.Pass`.
  The runner checks only that some such point passed: when two things sit on the stack, pass until the one meant resolves.
- **Zone lists in `[Expect]` have an order.** `Graveyard` and `Library` are top first: the card put into a graveyard
  last comes first, so a spell that resolved and went to the graveyard is listed before what it destroyed, and two
  cards destroyed together keep the order they arrived in, newest first. `Hand`, `Battlefield` and the other lists are
  sorted by name. When the order is not what the test is about, assert `.Count` and the per-card keys instead.
- **Asserting a key is missing.** `Bot2.Battlefield.Bat.Keywords = (absent)`. It holds only for a key the dump could
  write: the object is there, and the last part is a property the dump writes of an object in that zone or a counter
  kind it names. A counter kind at zero is absent from the dump: say which, `Bat.Counters.MinusOneMinusOne = (absent)`.
  It fails on a departed or misspelt object, a misspelt property or counter kind (`Counters.PlusOne` - the kind is
  `PlusOnePlusOne`), and a parent (`Bat.Counters`): those would be absent whatever the game did. `Bot1.Battlefield.Bat =
  (absent)` says no object of that name is there, and fails unless some card or token is named exactly that.
  `scenarios/README.md` has the whole rule.

## When the engine is wrong

Assert what the rules require. If the engine or a card does something else and the fix is not part of this change,
commit the scenario anyway with `# Known bug: <what, and the rule>` as its first line (`scenarios/README.md`, "Known
bugs"): it is expected to fail, and passing reports it fixed. Never delete or weaken a scenario because the engine
gets it wrong.

## When the harness can't express it

Extend it; never reach a position by seed.

- **A new question** (`RequestKind`) gets a default in `run.rs` `default`, so a script runs without a line for it,
  and a verb in `parse.rs` (`ScriptVerb`) plus its matching in `run.rs` only when a script needs to answer it
  deliberately.
- **A new kind of option** (an `ActionOption` slot, modes, several targets) is matched in `run.rs` `matches`.
- **New state worth asserting**, such as counters, attachments or emblems, becomes keys in `dump.rs`. Keep keys
  stable and `;`-separated, and mark unordered lists as such.
- **Update the docs and tests.** Keep `scenarios/README.md` in step, and add a parser test in `parse.rs` for each new
  piece of syntax.

Name scripts as the behaviour they prove, e.g. `mana-leak-paid-by-tapping-while-it-resolves.cantrip`. Start each file
with a `#` comment saying what it shows and why the actions are arranged that way.

## Stopping at a question

A script can stop with a question outstanding instead of answering it:

```
Bot2.Block(Vampire Nighthawk > Hill Giant; Serra Angel > Hill Giant)
[Handover Bot1.AssignDamage]
```

Named by the verb that would have answered it. Its `[Expect]` block then describes the position mid-game
(`Step = Damage`, `Combat.Blocks = ...`, damage still `0`), and `cantrip-bench` measures answering such questions.
Name the question: a bare `[Handover]` takes the next question of any kind, which is usually one or two early.
Until the named question is asked the seats answer by default, and a handover that never arrives fails after four
turns like any other line.

Serving a handed-over position to the web client, to look at or play on from, went with the C# engine and is not
rebuilt yet. Until it is, a client screen is tested in `dotnet/tests/Cantrip.Client.Web.Tests` (`TablePage` finds
cards and controls by name on `globalThis.cantripTest`; `docs/web-client.md`).
