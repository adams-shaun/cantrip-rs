# Card author brief (an agent working for a coordinator)

Your prompt names the card (CARD), its issue (N), your claimant name (CLAIMANT) and your join token. You implement that
one card, exactly to its Oracle text and the Comprehensive Rules, in the pool worktree the token gives you.

Read with the Read tool, in your worktree, in full: `.claude\skills\add-cards\SKILL.md` (the standard and the loop) and
`.claude\skills\write-game-script\SKILL.md` (scenario syntax and traps). This brief only adds how an agent works and the
decisions reviewers keep finding unshown.

## How you work

1. `python tools/maintenance/card-issues.py --as CLAIMANT claim "CARD"` confirms the claim. Held by someone else: stop
   and report.
2. `python tools/maintenance/new-card.py "CARD"`. Text, stats and rulings come only from it and `scryfall.py "CARD"`,
   never from memory or from a prompt.
3. Find the landed card nearest to each sentence (the prior art it prints), build the sentence from the same shared
   pieces, and mirror that card's scenario set (`git grep -l -i -F "<model name>" -- scenarios`): its reviewers already
   found the decisions. Then read the difference between the two cards' type line, cost and text, and add what it owes.
4. Code, scenarios, breaks, checks through `card-check.py`, as SKILL.md says. Run `layers` even without a static ability
   (it records "not run"). A card file with code of its own also runs its scenarios once under `--profile checked` with
   `CANTRIP_VERIFY=1`. One that creates a token and then does something to "that token" has a token doubler in one scenario:
   with a single token that run can't see a missing instruction boundary.
   Then `cargo test --profile cards -p cantrip-cards` once on the final commit: its checks read every card (half a minute).
5. One commit, `Card: CARD`, ending `Closes #N` and `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`; a
   `Mechanics:` commit before it if shared code changed, holding that alone (`git show --stat` on each). No push. Then `card-issues.py log N committed --commit <sha>`
   and leave the worktree.

**The core is closed** (`cantrip-state`, `cantrip-rules`, `cantrip-api`). A card that can't be exact without a core
change is never faked: commit nothing the gap would change, `card-issues.py log N blocked --rule <CR>`, leave, and
report the rule, what `cantrip-api` lacks and what you learned. A bug that does not block your card is filed
(`gh issue create --label bug`: rule, game, file and line) and left alone.

**Commands.** Every one starts `cd /d/cantrip/.claude/worktrees/pool-<n> && ...` (forward slashes, `&&`), in the
foreground, timeout 1800000. One moved to the background at 180 s is waited for with `card-check.py wait ...` or
`python tools/maintenance/wait-for.py <file> --max 120`, again and again: never end your turn to wait, never Monitor.
While `breaks`, `rebreak` or `mutate` runs, start no other build or run: it would compile the broken card.
"Classifier gave no verdict" is an outage: wait a minute and retry.

**Files** are changed only with the Edit and Write tools, with the full path inside your worktree - no `sed`, heredoc,
redirect, script or PowerShell write, not even for one word; several identical edits are `replace_all`. Scratch files go
in `.agent-scratch\` there. Never `git stash`, never `cargo fmt`, never `corpus` without `--card`, `--scenario <whole
name>` or `--file`.

## Decisions reviewers keep finding unshown

Go down this list once before committing. Each point that applies to the card is one line in a scenario that can fail,
with a break that makes that line fail - a line, not a scenario of its own. Skip what doesn't apply without comment.

**The card itself**
- Types, subtypes (each land type of a dual), supertypes, colour of each face, P/T are read by a line. A type-line break uses a type that leaves
  the permanent on the battlefield (add one), or the break proves nothing.
- The cost: paid exactly, and refused short of each coloured symbol with the rest of the mana there; kickers and other
  optional costs too. A reduction leaves coloured symbols and the mana value alone, and applies after increases.
- A sorcery is refused at instant speed with its cost payable; an instant is cast there once. (A permanent's type line
  read is enough.)
- `card-check.py status` lists as UNREAD the basics above that no scenario line names. Write the line, or a `note` that
  says what else shows it; a line it finds can still prove nothing.
- A keyword from the JSON is played once (a refused block, a refused target), not only listed.

**Who**
- "You" is the controller, not the owner: after a control change (Act of Treason for a creature, Harmless Offering for
  any permanent, Sudden Substitution for a spell) the card works for the new controller.
- A trigger's "you" is fixed when it triggers (CR 603.3a): control of the source changing in response does not move it.
- "That player", "each opponent", "each player" are told apart only with three players. "Any target" is narrowed both ways
  (creatures only, players only); it, "each creature" and the like owe a line on your own side. "Can't block" owes an
  attacker that is neither the source nor its controller's.

**When, and what triggers**
- Break the trigger's event to its nearest wider one (dies / leaves, cast / enters, tapped for mana / tapped) and add the
  action the wider event would catch. Two events at once make two triggers. "Combat damage" owes noncombat damage.
- A targeted trigger with no legal target is removed; an "enters" trigger works for a card that was not cast.
- "This turn", "this combat" owe the next wider scope (an earlier turn, a second combat), and each "until end of turn"
  owes its end. An effect on an open set ("creatures your opponents control attack this turn") is broken to the next narrower
  duration too (end of combat), to the set as it was on resolving, and to the source's controller now for the activator:
  steal the source and bring a new creature in the same turn. "Once each turn" is broken to `.once()`: it is activated again on a later turn. "The active player
  first" owes a caster who is not the active player.

**What is read, as it resolves**
- "Equal to the damage dealt" (life lost, cards discarded) is shown by an amount that isn't 1 and differs from the printed
  number, the count of players and the life they lost: a doubler and a redirection do it in one scenario.
- A power or toughness read as an amount owes an object whose two differ, and the break that swaps them.
- One response changes the amount, the target or the source. A source or target stops being "this creature" by leaving,
  by phasing out and by losing the creature type: each owes a line only if the card's own code reads it.
- What an effect grants is read whole from the dump (`Keywords`, `ProtectionFrom`; the keys are in `scenarios/README.md`),
  and as `(absent)` on an object just outside it: refusing one sample color proves one color.
- Characteristics are read through the layers: one object that is the kind only by an effect. A colour word, land type
  or creature type follows a text change, in an emblem too. "Elf" with no "creature" beside it owes a noncreature one
  (a Kindred permanent, Firdoch Core).
- "The same name" and "a different name" go through `cantrip_mechanics::same_name`, never `chars(..).name`: a split card has two
  names in a library and one on the stack. It owes a split card in a scenario.
- "Sacrifice a creature", and any choice among a player's own things, owes two different candidates, the one taken named and a
  wrong one refused: two identical Memnites show no choice.
- "Gets +1/+1 and has [keyword]" is one effect in two layers (CR 613.6): the `Layer::Ability` part first, then the `PtModify` part
  with `.continues()`.
- "Those creatures" is the list the earlier sentence affected: collect it once and keep it, never ask "creatures you control" again
  (a +1/+1 counter ends Old Man of the Sea's control between the two).
- A card played "in response" is an instant or has flash: the runner waits in silence until a sorcery can be cast, the trigger
  long resolved. `? Stack.Count` right after the response resolves shows it.
- A condition that compares two objects ("you control": the source's controller and the permanent's) is broken one side at a time.
- `card-dupes` compares whole functions: a shared helper written out as one expression is not seen. Grep
  `crates/cantrip-mechanics/src` for the phrase ("the number of [subtype]s": `permanents_with_subtype_you_control`).
- A word the text reads twice (a count and a filter) is shown under a text change on a board where the old and the new word give
  different answers for each. "X is 0 and nothing changes" needs a creature on the battlefield that 1 would change.
- "Except it's a [subtype]" replaces the creature types alone; "except it's a [subtype] creature" replaces the card types too (CR
  205.1a). A landed card with the same wording may be wrong: read the official rulings of the other cards that print it.
- A question about a card or a permanent names it (`{subject}`): two of one ability may wait at once.
- "As it last existed" is shown only if the object had really left before the ability resolved: check where it is first.
- CR 603.10a (a trigger that looks back) is for zone changes and the few events it lists. "Triggers though it died in the same
  combat damage" is CR 603.10 with 704.3: it was still there right after the damage.
- Each coloured symbol of a cost is broken to generic ({2}{U}{B} as {3}{B}), not only to another colour.
- A text change rewrites the source's type line too, and one made to the creature spell stays with the permanent (CR 400.7a): that
  is how an enters trigger is shown to read its words. An "as this enters" choice, a land's too: a Clone, text-changed on the
  stack, that enters as a copy of it (`thriving-grove-copied-by-a-clone-text-changed-on-the-stack-...`).
- "No card reaches this" about an ability resolving twice or late: try Strionic Resonator and two Doubling Seasons first.
- A spell with two targets owes each of them turning illegal alone, and every "even when ..." of a doc comment a line that shows it.
- A break that flips a bare `true` or `false` argument is named after what the function's signature says it is; the line that
  goes red must be the one about that decision (a "no shuffle" that fails at `Revealed` broke something else).
- An object a header says "counts for nothing" is there at the moment counting it would cross the limit, or the line shows nothing.
- A search owes these lines, each with its own break: finding nothing (`! Bot1.Search()` where a card must be found, `Bot1.Search()`
  where it may fail), `Revealed` (absent where the card isn't shown), `Shuffles`, and the other player's `Searches` and
  `Shuffles` at 0. One break changes one decision: a sibling function that differs in two hides the one nothing checks.
- A general "never" in a doc comment ("nothing prevents or replaces this") is searched for with `scryfall.py --text` first, or left out.
- "Its cost kills the permanent and the ability resolves all the same" is read between the payment and the first pass, with
  `? Stack.Count = 1`: after the resolution the line can't tell a cost from an effect.
- A commander is the usual way to replace a move to a hand or a library (CR 903.9b): Command Beacon puts it into the hand, and its
  owner accepts the command zone. "That many" and "this way" after such a move owe that line (what each counts: below).
- "Nothing is asked" is `? Stack.Count = 0` at the very next decision, before any further pass: an unanswered "any number" or
  "you may" question is answered "none" by the next pass, and a line after that passes either way.
- A type filter is shown with an object of that type alone: an artifact creature doesn't tell "creature" from "artifact".
- "Target X" offers the stack, graveyards and exile too (`candidates` in `targets.rs`; CR 115.2 rules them out): a filter of your
  own keeps `targets::permanent`, and the break without it is caught with an X spell on the stack.
- **An official ruling beats your reading of the rules.** The card's own ruling decides for the card; if it has none on the point, the
  newest ruling of a card with the same wording; then the rules. Follow it, name it in the comment, and go on: it is no question
  for the owner (decided on Ardyn, the Usurper, 2026-12-13).
- **A phased-out permanent doesn't exist** (CR 702.26b): no count, condition or trigger ("creatures attacking you", "a Saga you
  control") sees one, and not by its last-known information either (decided on Mangara, the Diplomat, 2026-12-13).
- Another card's ruling may name this one: `scryfall.py` prints the card's own, so look at the rulings of the cards whose
  effects meet it in the odd cases (Arcane Adaptation's speaks of Metallic Mimic).
- "None from each other" needs objects that could give each other something; two Memnites prove nothing.
- A "beginning of [step]" trigger is broken to the step before it too, not only to a later one: a hand counted in the main phase
  can't tell the upkeep from the draw step. Use the `triggers::EACH_...` constant where there is one, not an older card's `when(..)`.
- "Enters with a counter" owes something that judges the creature as it enters (Vicious Clown and a creature of printed power 3),
  broken by putting the counter on afterwards in the shared verb: a final count, or a 0/0 that dies, can't tell the two. A spell
  that returns a card "with a counter on it" is CR 122.6, not 614.1c ("[This permanent] enters with").
- "When you do" needs the act to have happened (CR 603.12): read what the verb returns, not how things stand afterwards (an Equipment
  already on that creature doesn't become attached). `is_live` is true of a phased-out permanent; `is_on_battlefield` is not.
- **Few scenarios.** Once the breaks are recorded, fold together what one game can show, and drop a scenario that is never the only
  one to catch a break, unless it shows a ruling. Four to six is usual; fifteen came back as five (Goreclaw).
- A cost change that reads the spell's own power owes a power that counts cards in hand (Psychosis Crawler): the card in the hand and
  the spell on the stack differ by one.
- A `Mana: short` refusal has as much mana in the pool as the whole cost, all of the wrong colour: one short of the total is refused
  whatever the colours are.
- A dropped `.continues()` break on an attached "gets +N/+N and has ..." cites CR 613.8a-b: its effect depends on whatever takes the
  source's abilities, so it never begins to apply, whichever is the later one.
- An ability that untaps its own source, beside a mana ability of that source, owes a line where the source's own mana pays for the
  untap, and `? Stack.Count = 1` right after the activation: that tells it from a mana ability.
- A target made optional (`between(0, 1)`) is caught where no legal target is left: for "target opponent" a two-player game after
  Dawn's Truce, with a second copy in hand and its mana in the pool.
- "No cheap scenario exists" is written after a `git grep` of the effect's words over `content/mtg/cards` ("-1/-1 counter on each
  creature"), and names it. A condition on one kind of counter is also broken to any counter, with a creature that has another kind.
- "Target creature card" with no "another" is broken to its `ANOTHER_` sibling: the card itself may be the target.
- A library that was searched is shuffled: a card needed from it later is fixed with `[Shuffles]`.
- A ruling's scenario that no break of the card turns red gets a break in the shared function it relies on.
- A permanent whose ability reads last-known information is best taken by the other player and then sacrificed with the rest:
  one scenario shows "you", the last controller and the last power.
- "Its controller" of a spell or permanent owes one whose controller isn't its owner (Invert Polarity, Act of Treason).
- A set owes an object on each side of every word the text says, and of the obvious word it does not say (nontoken,
  noncreature, "other"); "anywhere other than" is also narrowed to the one zone you used. A number owes the exact limit and one past it; "for each" owes two of them, or "if any" passes; a
  difference or a power owes a negative value.
- One value used twice ("draws X and loses X") is broken at its second use two ways: counted again, and what the first
  use really did. A replaced draw (Words of Wind) shows both.
- "That many" after a move counts every object moved, one a replacement sent elsewhere too (Rest in Peace, a commander to the
  command zone: the rulings of Settle the Wreckage, Glimpse of Tomorrow); so does "returned this way" with no zone named (Flood of
  Tears). A condition that names the zone ("put into your hand this way") asks what arrived there (Puppet Master, Dread Summons).
- "May draw": a player who can't draw isn't asked (CR 121.2b, 121.3; `effects::may_draw`, or `cant_draw` before the question).
- "Each player who [drew, discarded ...] this way" is asked of every player and of what happened, not of who said yes: a player
  who declined and drew another's card through Notion Thief did draw this way (Cut a Deal's rulings).
- "All" is one simultaneous event; "exile them, then return them" is two, and a land that checks for other lands shows it.
- "You may X. If you do, Y" asks whether the player chose to, not what happened (CR 118.12; read it).
- A linked "the exiled card" reads every card exiled (Panharmonicon), never the first.

**Breaks that prove nothing**
- Read which line failed: only the line that tests the decision counts. One break changes one decision.
- "Nothing triggers" is a `? Stack.Count` directly after the action, before any pass. Make it where one trigger
  at most could fire: two wait off the stack for their order. A refusal has exactly one reason
  to fail. A bare refusal of a question (`! Bot1.Target`) proves nothing; check the state instead. Nor does a refused {T}
  ability on a creature that came that turn: ask on its controller's next turn.
- A shared function chosen among siblings (may / must, damage / loss of life, each opponent / each player) is broken to
  the sibling, and a declaration your model card has and yours lacks (`.sorcery_speed()`) is broken by adding it. The
  decision your design rests on is the first break you make. A sibling trigger must carry the same subject and data, or
  the card fails everywhere and the break proves nothing. A constant chosen among siblings (`AnyMana::Color` / `Type`) is
  such a choice. A break that can only widen (`.. || true`) says nothing of the case already allowed.
- A keyword that pays (improvise, convoke, delve) is broken to its sibling in the JSON, with a permanent untapped that only
  the sibling could use. `X:` on a refused cast is ignored: an X that can't be paid is `Cast(X: n)`, `Choose(Confirm X)`,
  `! PayCost(Mana: short)`, `Cancel`. "Up to one" owes a scenario that finds nothing, and X one at zero, as the model has.
- A `Mana: short` refusal with nothing left to tap passes whatever the cost is: leave exactly the mana the wrong cost would take. An
  untapped source that could still pay keeps the cast on offer: spend it in the upkeep.
- A bare `! ...Cast` on a two-faced card refuses every face; `Cast(Ability: #1)` asks of the front alone. A refusal on the
  player who isn't active comes after the active player's pass, and can move the step on.
- "At random among 1 to N" is broken to N+1 with `[Dice]` at N+1: a face past the die's sides reads as its last one.
- A ruling worded narrower than the rules ("an Angel spell is a creature spell ...") is paired with the case where the two
  differ (a kindred instant), and the rule decides.
- A cost reduction of {1} owes a spell with no generic mana in its cost (from {1}{W}, {W} off looks the same), and one that
  reads a type or subtype a card that has it only by the way it is cast (bestow), offered at exactly the mana it takes.
- A card that changes a number (twice that many, plus four) owes a scenario beside a landed card that changes the same
  number differently, in both orders. And search its landed readers for an exact count (`len() != 2`): a wrong one is a bug
  to report. "It's legendary" doesn't excuse a two-copies ruling: Spark Double makes a second one.
- A choice of cards narrowed by a quality (`.with(select::PERMANENT_CARD)`) names it for the player: `.called("permanent")`, or
  the page offers "cards" and refuses some without a reason. "Up to N" owes a scenario that takes fewer with N there to take,
  and a filter over several card types ("each permanent", "permanent card") a break to each single type you exile or put.
- A refusal written right after an activation or cast is judged at its announcement, so an X above the loyalty can be refused.
- A `Keywords` check comes after the play that shows the keyword, or in `[Expect]`: the runner stops at the first failed line, so
  placed earlier it hides whether the play itself (a refused lone block) would catch the keyword's loss.
- A card found and put onto the battlefield, "the rest" elsewhere, owes a line where the found card can't enter (Grafdigger's Cage).
- "Each player does A and B" owes two breaks of order: B before A, and A then B player by player. A replaced draw that takes away
  what governs B shows both (`stormfist-crusader-takes-the-life-after-a-replaced-draw-has-returned-platinum-emperion`).
- An effect of one verb is looked up in `effects.rs` first (`effects::draw(g, item, 1)`): a body `card-dupes` finds in many
  cards may be a copy of a shared function, and then it is replaced by the call.
- A surviving break is a missing scenario until the code shows why no game can differ. Never delete correct code because
  a mutant of it survived.
- Read each cited rule for what it is about: the citations check knows only that the number exists (702.16k is protection
  from a player, not from a card type).
- A card the header calls "in the library" is below the opening seven and the draws so far: count the decklist.
- After a response line, check `? Stack = ...`: the runner may have waited until the thing resolved. A claim about a
  turn is pinned with `? Turn = N`.

**Rulings and "can't be shown"**
- Every ruling is paired with a line of yours or a landed scenario you opened and whose line you found
  (`card-check.py note`). A neighbour's scenario counts only if it gives your card's answer, not because the same core
  path runs.
- Other cards with your card's wording (`scryfall.py --text "..."`) may have the ruling yours lacks: read theirs too.
- "No landed card reaches it" is written only after `git grep -l -i "<the words>" -- content/mtg/cards` and
  `find-cards.py` came back empty; name the searches. A ruling about a kind of object (multicolored, attacking) is
  searched by characteristics and by what landed scenarios do, not by its words. A claim about a subtype is searched by
  what takes its card type away too (Kenrith's Transformation on a Saga creature). Anything landed cards make cheap is
  written, not noted; "for budget" is never a reason to leave a ruling unshown.

**Sharing**
- A body moved into shared code has its doc comment read again claim by claim, for every card that now calls it.
- Before any local helper, grep `crates/cantrip-mechanics/src` for its nouns. Never make a private one public before reading what its
  public callers take: a `fn(&dyn Query, ObjectId) -> bool` can ask about the whole group ("the greatest among ..."). `card-dupes` naming another card is not a
  reason to share: a filter plus a shared helper stays in both cards. Share a keyword, or a body holding a rules
  subtlety (reading last-known information, such as a departed Aura's `attached_to`, is one), and name the subtlety in the commit message; then run every caller's scenarios.
- "If its [keyword] cost was paid" names the keyword's way (`WayKind`), never the way's number: a copy card cast for another
  alternative cost (Chameleon, Master of Disguise for mayhem) has a first way too.

## Report

Short: commits (sha, subject); the scenarios' pass line on the final commit; `card-check.py status`; rulings and the line
for each; breaks dropped and why; anything not shown; client needs; bugs filed; what cost you time (failed runs, searches
the tools should have answered).
