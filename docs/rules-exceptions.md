# Rules exceptions

The engine and every card follow the game's rules - the Comprehensive Rules and the official rulings - exactly. This
file lists the only deviations a human has allowed. Nothing else is an exception: a deviation not listed here is a bug,
and blocks any change that would bring it in (`CLAUDE.md`, "No rules deviations").

An automated agent never allows a deviation and never adds an entry here. It asks a human, and only when the rule is
one of these:

- **Nonsensical for the domain:** a rule that only makes sense for paper play (ante, physical card handling).
- **Extremely niche and extremely complicated to build:** sub-games (Shahrazad), stickers and the like.
- **Only reaching banned cards:** a rule that affects only cards banned in every format Cantrip supports.

A decision recorded here may be applied to a later case of the same kind; the later case is added to its entry.

## Entry template

```
### RX-<n>: <the rule, and what the engine does instead>

| Rule | Category | Decided by | Date |
| --- | --- | --- | --- |
| CR <number> | paper-only / niche and complex / banned cards only | <person> | YYYY-MM-DD |

**What the rules say.** ...

**What the engine does instead, and why.** ...

**Cards and cases it covers.** ...
```

## Exceptions

### RX-1: A game that reaches the engine's maximum number of events ends in a draw

| Rule | Category | Decided by | Date |
| --- | --- | --- | --- |
| CR 104.4b, 733.4-5 | niche and complex / beyond practical scale | jschibel | 2026-10-21 |

**What the rules say.** A loop of mandatory actions is a draw (CR 104.4b); a loop the players keep going by their own
choices goes on as long as they choose, and no player can be made to break it with an action outside the loop
(CR 733.5). A run of play that never repeats exactly - a token, an effect or a card more each time round, while the
other players only pass - is neither recognised as a loop nor ever ended by the rules.

**What the engine does instead, and why.** The engine keeps recognising every loop it can tell exactly, as the rules
say. Beyond that it has a practical maximum on the game's history (`MAX_GAME_EVENTS`, in events recorded), sized to
hold the longest and most complicated multiplayer game with headroom; a game that reaches it ends in a draw. The
engine's earlier judgements of "a run going nowhere" (a step-length limit, a forced-run limit) are replaced by this one
bound.

**Cards and cases it covers.** Any combination that grows without repeating while nobody acts to end it.

### RX-2 (not a deviation, recorded as a decision): a "may" declined every time round a loop is left to the clock

| Rule | Category | Decided by | Date |
| --- | --- | --- | --- |
| CR 733.5 | - | jschibel | 2026-10-21 |

**What the rules say.** No player can be forced to perform an action that would end a loop other than those called for
by objects in the loop (CR 733.5); a player who declines a "may" each time round keeps the loop going by choice.

**What the engine does.** It does not end such a loop as a draw after a number of rounds. Every iteration is played by
hand, and the match clock runs down until the player times out, as for any other loop kept going by choice.

### RX-3 (not a deviation, recorded as an interpretation): a dependency loop with a dependency outside it

| Rule | Category | Decided by | Date |
| --- | --- | --- | --- |
| CR 613.8b | - | jschibel | 2026-10-21 |

**What the rules say.** If several dependent effects form a dependency loop, "this rule is ignored and the effects in
the dependency loop are applied in timestamp order" (CR 613.8b). The rules do not say what happens when a member of
the loop also depends on an effect outside it, and no ruling settles it.

**How the engine reads it.** Only the dependencies that make up the loop are set aside: the cycle is broken by falling
back to timestamp order among its members, and every other dependency - including a loop member's dependency on an
effect outside the loop - stays in place, so the order is a DAG. Dependencies are judged on the working state at each
step (CR 613.8c). Example: Life and Limb, Arcane Adaptation naming Saproling, Blood Moon (in that order), Taiga and
Llanowar Elves: Arcane Adaptation, then Life and Limb, then Blood Moon.

### RX-4: Loops are left to the players, the clock and draw offers; only a loop of passes is drawn by the engine

| Rule | Category | Decided by | Date |
| --- | --- | --- | --- |
| CR 104.4b, 733.3-5 | niche and complex | jschibel | 2026-10-21 |

**What the rules say.** A loop of mandatory actions is a draw (CR 104.4b, 733.4). In a loop of optional actions taken by
several players, the active player (or the first player in turn order involved) must make a different choice (CR 733.3).
No player can be made to take an action outside the loop to end it (CR 733.5).

**What the engine does instead, and why.** The engine detects one kind of loop only: the same exact position comes round
again with every player having only passed priority and nothing having read the game's history in between. It lets
such a loop go round a few times - a player holding an answer outside the loop (a Disenchant in hand) may still choose to
end it - and then ends the game in a draw. Every other loop is played by hand: no player is made to choose otherwise
(CR 733.3 is not applied), and the loop goes on while each player's clock runs, until someone runs out of time or the
players agree to a draw. Any player may offer a draw while they have priority (the game menu's "Offer Draw"): the offer
passes priority, and while it stands each of the offering player's later priorities runs no clock for its first three
seconds (a courtesy, so an offer can't be used to run an opponent's clock down); anything other than passing withdraws
it. Each other player is asked to accept or decline when it is made, and may accept later at any priority (the same
menu entry, then "Accept Draw"); the game is a draw when every other player still in it has accepted. A game that
reaches the event cap is a draw (RX-1). A loop detector for the rest would have to catch far too many cases to be
tractable; this is the closest to the spirit of the paper rules.

**Cards and cases it covers.** Fragmented loops (CR 733.3); loops whose players keep choosing to go on; a loop of
mandatory actions while a player holds an unused response outside it (drawn after a few rounds of passes).


### RX-5: Numbers keep their current widths

| Rule | Category | Decided by | Date |
| --- | --- | --- | --- |
| Any rule that counts (toxic; counters, damage, life, mana, kicks and player counters past 32 bits) | beyond practical scale | jschibel | 2026-10-21, 2026-11-29, 2026-12-05 |

**What the rules say.** A number in the game has no upper limit.

**What the engine does instead, and why.** The engine keeps the width it has today for a creature's total toxic value
(`u16`, CR 702.164b; KI-103 and KI-104 were closed by this decision), with no rollover handling. If it rolls over in a
real game, an issue is opened then. A mana cost is no longer part of this: its generic mana and each count of its symbols, the cost changes
added to it and the mana a spell's casting spent (`Obj::spent`) are 32-bit, with plain arithmetic (2026-11-01). Power,
toughness, counters, damage and X are 32-bit, with plain arithmetic (PR #2406, 2026-11-05). The times a kicker or
multikicker cost was paid (`Obj::kicked`, and each part of a multikicker's cost beside mana paid that many times,
`Cost::times`), the mana one payment records from one source (`ManaTally`) and a player's poison, energy and experience
counters are 32-bit, with plain arithmetic (2026-12-05).

The same decision keeps today's capacities (KI-105, closed): an object's 32 abilities (`MAX_ABILITIES`), a copy's six
abilities added by exceptions, and the special actions given once layer 6 is done taking the first free ability slot.
Text-changing effects are no longer part of this: an object keeps every one (`Words`, 2026-11-01). A full list takes
no more and never panics; a repeatable modal counts each mode to 15.

Narrowed 2026-11-01 by jschibel: mana costs and text changes are exact; RX-5 now covers only what it still lists.
Narrowed 2026-11-05 by jschibel: power, toughness, counters, damage and X are exact (32-bit, plain arithmetic, PR #2406);
RX-5 now covers only what it still lists.

Extended 2026-11-29 by jschibel (#3447, closed on it): the counts of counters, damage, life and mana stay 32-bit with plain
arithmetic, and a count pushed past what its 32 bits hold wraps. Only doublers of doublers reach that - Extravagant Replication copying
Doubling Season (counters), Furnace of Rath (damage), Boon Reflection (life) or Mana Reflection (mana) each upkeep - and
the owner's judgement is that it does not happen under practical play. Saturating at every use would be too complicated,
and a wider type only moves the question. Tokens, which the same doublers multiply, are limited instead (RX-11).

Narrowed 2026-12-05 by jschibel (#2405): the times a kicker or multikicker was paid, the mana one payment records from one
source and a player's poison, energy and experience counters are exact (32-bit, plain arithmetic); RX-5 now covers only
what it still lists - toxic's width, today's capacities, and a 32-bit count wrapping past what it holds.

### RX-6: A player keeps after their seventh mulligan

| Rule | Category | Decided by | Date |
| --- | --- | --- | --- |
| CR 103.5 | beyond practical scale | jschibel | 2026-10-21 |

**What the rules say.** A player may mulligan as many times as they like.

**What the engine does instead, and why.** After seven counted mulligans the player keeps (`turn.rs`); in a multiplayer
game the first mulligan is free and does not count (CR 103.5c), so that is after eight there. A player who has taken
seven counted mulligans has an empty opening hand to put cards back from, so another mulligan makes no practical
difference.

### RX-7: A card an ability is activated from in a hidden zone is revealed once, not kept revealed while the ability is on the stack

| Rule | Category | Decided by | Date |
| --- | --- | --- | --- |
| CR 701.20a (with 602.2a) | paper-only | jschibel | 2026-10-31 |

**What the rules say.** Activating an ability from a hidden zone reveals the card that has it (CR 602.2a), and "the card
remains revealed from the time the spell or ability is announced until the time it leaves the stack" (CR 701.20a).

**What the engine does instead, and why.** The reveal is one atomic event, made once by the activation (`Event::Revealed`,
by the activator; `reveal_if_hidden` in `cantrip-rules/src/activate.rs`): a mana ability's card as the ability is announced,
before its costs are paid; any other ability's card as the activation is committed - once its costs are chosen and it can
no longer be cancelled, first of what its payment makes known, before a cost that discards or exiles the card (cycling,
channel, a Spirit Guide's) is carried out (`pay::executor::Later::Reveal`; RX-9). The card is not treated as seen by every player afterwards while the ability waits on the
stack: not by the look-back rule (CR 603.10a, `ops::seen_by_all`) and not by what a seat is shown
(`cantrip-engine/src/visibility.rs`). Keeping the card revealed is a logistical aid for paper games, so players can track
what is on the stack: nothing triggers on it, and everything that must be public is made public by the event, which every
player sees and the history keeps. The one rule that reads the lasting reveal is the look-back of CR 603.10a: a card moved
from the hand or library into a hand or a library while its ability waits is judged hidden as it moves, so an ability that
triggers on an object all players can see being put there does not look back for it. That case does not arise in
practice: nearly every such ability moves its card to a public zone as part of its cost (cycling and channel discard
it, a Spirit Guide exiles it, Urban Retreat and its kind put it onto the battlefield). Ninjutsu is the exception, and a
single reveal serves it fully: a player who wants to respond to it, or stifle it, does so with exactly the information a
lasting reveal would give.

**Cards and cases it covers.** Every activated ability activated from a hand or a library, mana abilities included:
cycling and typecycling, channel, ninjutsu, transmute, the Spirit Guides, Urban Retreat and the other "from your hand"
abilities. The lasting reveals of behold, splice and miracle (also CR 701.20a) are not covered.

### RX-8: Game of Chaos stops offering "flip again" once the doubled stake would take a life total past 2^24

| Rule | Category | Decided by | Date |
| --- | --- | --- | --- |
| CR 119.3, 705.1; Game of Chaos's text | beyond practical scale | jschibel | 2026-11-14 |

**What the rules say.** Game of Chaos goes on for as long as each flip's winner chooses to flip again, and the life
stakes double with each flip, with no limit: after 31 flips a stake no longer fits in 32 bits.

**What the engine does instead, and why.** After each flip, the winner is asked whether to flip again only while the
next, doubled stake - gained or lost by either player - would leave both players' life totals within 2^24 (16,777,216)
of zero; otherwise the spell ends as if the winner had stopped. Every flip that happens is exact. The bound is reached
only after some 23 flips from 20 life, and it keeps each total far inside the engine's 32-bit life totals and life
changes with room for what may follow: the difference of two totals (an exchange of life totals, Mirror Universe), and
several gain or loss doublers (Boon Reflection, Bloodletter of Aclazotz) applied to a stake. The bound is computed in the card's own file
(`game_of_chaos.rs`, `LIFE_BOUND`); nothing shared is widened or changed for it.

**Cards and cases it covers.** Game of Chaos only. A later card whose own doubling stakes can push life past 32 bits
within a game may cite this decision.

### RX-9: What a cost would reveal is chosen as it is paid and carried out only as the action is committed

| Rule | Category | Decided by | Date |
| --- | --- | --- | --- |
| CR 601.2h, 602.2b, 734.1 | paper-only | jschibel | 2026-11-21, 2026-12-05 |

**What the rules say.** A spell's or ability's costs are paid in any order the player chooses, each carried out as it is
paid (CR 601.2h, by way of 602.2b for an ability), and the spell or ability becomes cast or activated once they are all
paid (CR 601.2i). A player who started an action they cannot or will not complete may have it reversed (CR 734.1), but not
a move from a library to another zone, and in paper a card discarded or exiled from a hand has been seen by everyone.

**What the engine does instead, and why.** As Magic Online does, no part of a payment that would make hidden information
known is carried out until the payment is complete and the action can no longer be cancelled. Such a part - a card
discarded, exiled or beheld from a hand, a card put into a library, a face-down permanent moved, the card an ability is
activated from in a hand or a library (CR 602.2a), a creature type chosen in secret and revealed as a cost, life paid that a
replacement effect makes another event (Ashiok, Wicked Manipulator's exile of the top of the library) - is chosen as the
player pays it, with the choice fixed then, and carried out at the commit, after the last question of the payment, all of
them in the order they were paid (`pay::executor::Later`, `pay::executor::commit`). Until then the player may cancel, and nothing hidden
has moved or been shown to anyone; once the commit begins, no question it raises offers a cancel
(`takeback::committing`). The deferral uses CR 601.2h's own freedom of order, and only where no step paid after the part
could tell the difference (`pay::executor::blocks`); where one could (a later cost that exiles from the graveyard the discarded
card would reach, Cosmogoyf counted by Fling, a cost that reads the library Ashiok's exile changes), the part is carried
out at once and the action is past cancelling from then on (`takeback::paid`): the player completes it. A special action's
cost is paid the same way, with its own commit (`pay::executor::pay_bill`). A mana ability's own
cost is not deferred: it has no commit, and one that revealed stays through a take-back (Lion's Eye Diamond). The cancel
is a digital player's undo, not a paper rule: the ruling makes sure it never reveals information and then hides it again.
Where the engine chose the order because it could not matter, a deferred part's cards arrive after those paid with it
(Masked Meower's sacrifice lands under the card discarded with it).

**Cards and cases it covers.** Every cast's, activation's, resolution's ("unless pays", "you may pay") and declaration's
payment: Force of Will and the other pitch spells, discard and hand-exile costs (Bitter Triumph), cycling, channel,
ninjutsu and every ability activated from a hand or a library (with RX-7), behold, a card put into a library as a cost, A
Killer Among Us's revealed creature type, Ashiok, Wicked Manipulator's replaced life, and special actions' costs (a morph
cost that discards, Putrid Raptor).

Extended 2026-12-05 by jschibel (#3583, closed on it): a mana ability whose result was random - a die rolled, a coin
flipped, a choice made at random, as with a shuffle or a random order in a library - is always kept through a take-back
or a cancel, never reversed, although CR 734.1 says its player "may" reverse it (`takeback::reveals`); and a step of an
action's own payment that drew such a result is past cancelling, as a revealing one is (`takeback::paid`). Illegal
actions are generally refused before they happen, so the forced take-back barely arises; the cancel is among the things
the engine can reliably undo, but a player cannot roll a die, see the result and then undo it - a judge would rule the
same in paper. It covers Vexing Puzzlebox's d20 and any mana ability or payment step with a random result.

### RX-10: "Spells and abilities that can target only Walls" is a hand-kept list of named spells and abilities

| Rule | Category | Decided by | Date |
| --- | --- | --- | --- |
| CR 115.1, 612.1-2; Wall of Shadows' text and its ruling (2004-10-04) | niche and complex (archaic targeting-category templating) | jschibel (repository owner) | 2026-11-29 |

**What the rules say.** Wall of Shadows "can't be the target of spells that can target only Walls or of abilities that
can target only Walls": a property of the targeting spell's or ability's own text over all its targets, modes and parts
(the ruling: a modal spell that can target a non-Wall in one of its modes can target it). The word "Walls" in Wall of
Shadows' text is a word a text-changing effect can change (CR 612.1-2: Artificial Evolution making it "Elves", so that it
refuses the spells and abilities that can target only Elves), and "can target only Walls" is to be judged from each
spell's and ability's text as it is.

**What the engine does instead, and why.** The card lists, by name, the spells and abilities that can target only Walls
(`Targeter`, in its `TargetingRuleKind::Forbid` rule), and refuses exactly those; the engine does not read the
requirement off target filters. The list does not follow a text-changing effect on "Walls", and a spell or ability is
judged by the list, not by its text: a card implemented later whose text targets only Walls is refused only once it is
added to the list. The owner's reason: this templating is archaic and no longer printed, so an explicit list is right, and
it keeps such cards from adding markup to every target slot of every card.

**Cards and cases it covers.** Wall of Shadows, and any later card with the same archaic "spells (or abilities) that can
target only [type]" templating.

### RX-11: A creation makes a player no more tokens than bring them to 512 tokens

| Rule | Category | Decided by | Date |
| --- | --- | --- | --- |
| CR 701.7a, 111.1-2, 614.1a | engine and client cost (reachable in play, by design) | jschibel (repository owner) | 2026-11-29 |

**What the rules say.** To create tokens is to put the specified number of them onto the battlefield (CR 701.7a), each
under the control of the player who creates it (CR 111.2), however many that player already has; a replacement effect
that changes how many are created ("twice that many ... instead", CR 614.1a) changes that number, with no upper limit.

**What the engine does instead, and why.** A creation makes a player tokens only while they control fewer than 512
tokens, phased-out ones among them: it makes them the first of their tokens that enter, in the order asked for and then
the ones replacement effects added, up to that room, and none once they are at it; the game goes on. A token that is not
created anyway (a copy of an instant or sorcery, an Aura with nothing to enchant, an entry sent elsewhere) takes no room.
The limit is each player's: one player at it never stops another's tokens (a Treasure, a Food, a blocker) being made,
and a creation for several players judges each player's tokens by their own room. It is a limit on creating only:
nontoken permanents are not counted or limited; the token a copy of a permanent spell becomes is not created (CR 111.13),
so it is not limited, though once there it counts as any token does; and a token that comes under a player's control by
a control-changing effect is never refused or removed, so a player may control more than 512 by taking them. A count
asked for past 512, and a count a replacement effect makes past it, is taken as 512 before any token is made, so doublers
of doublers stay plain arithmetic and never overflow; where some of those 512 are then not created (an effect that sends
only the next one elsewhere), the player is made fewer than their room, though more were asked for. The owner's reason: doublers of token doublers grow past anything a machine holds (Extravagant Replication
copying Doubling Season each upkeep asks for 2^2059 tokens on the fourth), the engine's cost of each entry grows with the
permanents already there (measured in KI-180: a creation of 5,000 tokens takes 1.7 s), and the client must draw what a
player controls - so the limit is set for what can be drawn, not only for the engine: "It should be pretty low, like 255
or 512 tokens." 512, and "per player", were the coordinator's choices within that decision. 512 rather than 255 because
tokens are the only practical way a game takes one player past 255 creatures, and the counts that pass 255 there -
creatures on the battlefield, "any number of" targets, energy banked from creatures entering, counters, annihilator - are
exactly where a narrow type would wrap: at 512 that boundary stays reachable in play and tested by scenarios. The number
is one constant and the rule one function (`MOST_TOKENS_A_PLAYER_CONTROLS` and `token_room`, `crates/cantrip-rules/src/ops.rs`), applied in
`create_tokens_entering`, which every creation goes through.

**Cards and cases it covers.** Every token creation, and every effect that multiplies one: Doubling Season, Parallel
Lives, Anointed Procession, Primal Vigor, Ojer Taq, Chatterfang and the other "plus" effects, and copies of them. Below
the limit every count is exact.

### RX-12: Identical replacement effects with no choice in them are ordered by the engine, not asked

| Rule | Category | Decided by | Date |
| --- | --- | --- | --- |
| CR 616.1, 616.1e-f | owner's ruling on CR 616.1: the engine orders identical effects without asking (issue #3448; not a scale limit) | jschibel (repository owner) | 2026-11-29 |

**What the rules say.** When two or more replacement and/or prevention effects would modify an event, the affected player
(or the affected object's controller) chooses one to apply, then the process repeats with those that still apply
(CR 616.1, 616.1e-f). The rules make no exception for copies of one effect: with N Doubling Seasons the player chooses
N-1 times for one creation of tokens.

**What the engine does instead, and why.** The owner's ruling: "identical replacement effects can be ordered
automatically. any set of identical effects that have no player choice can be automatically stacked." Where the player is
to choose, the applicable effects are grouped into sets of identical ones (`replace::identical_sets`), and a set is one
choice: shown once, with how many it holds ("twice that many tokens are created (3 identical effects)"); where every
applicable effect is in one set, nothing is asked. The player still chooses among distinct effects every time the rules
ask (three Doubling Seasons and a Parallel Lives: Parallel Lives may go between any two of them). Each effect is still
applied one at a time through the same path (CR 614.5, 616.1f): only the question is saved. Reported game: 2,059
Doubling Seasons after Extravagant Replication's fourth upkeep asked 2,058 questions for one creation, each answer
replaying the resolution - hours, and a game that could not go on.

Two effects are identical only if all of these hold; when in doubt they are not, and the player is asked as before:

- Both are a static ability's replacement effect printed on a permanent on the battlefield (`Origin::Printed`), whose
  source is not what the event is about and not the permanent entering. Effects of resolved spells and abilities
  (lasting, "the next time"), prevention effects (each records the source that prevented the damage, CR 615.6:
  observable), and the rules' own (madness, regeneration, shield counters, an entering permanent's own) are always asked.
- The effect does nothing but reshape the event and what its definition says it does as it applies: no "you may"
  (`optional`), no choice of mana (`mana_types`), no card code run on the game as it applies or afterwards
  (`then`), no damage or tokens added beside the event (`damage`, `plus`), not functioning from a graveyard. Its
  controller's draws ("draw two cards instead", `draws`) and win ("you win the game instead", `wins`) depend on nothing
  but the definition and the controller, which identical effects share: K Thought Reflections are ordered unasked.
- The same ability: the same index through the same card texts (so one definition - two Doubling Seasons, or a Doubling
  Season and a token copy of it; never Doubling Season and Parallel Lives, which are different effects even where they do
  the same), asked with the same linked-ability text (CR 607.1), with the same "you" (CR 109.5). The same text and the
  same printed or copied card mean the same 616.1a-d class.
- Sources alike in every characteristic (CR 613), in their text's words (CR 612), and in everything else the permanent
  carries - counters, choices made as it entered, the X and kicker it was cast with, damage, tapped, attachments,
  designations - except what only tells two objects apart: which object it is, its timestamp, whether it is a card or a
  token and its copy row (compared through its characteristics and text instead), when it came under its controller's
  control, and the mana spent to cast it. Nor is anything of the source kept outside its row compared: whether it is
  attacking or blocking, what is attached to it or exiled with it, the history of it. No printed replacement effect that
  can be stacked reads any of those of its own source (checked over every card file when this was decided); one that
  comes to must be told apart in `replace::same_effect`.
- Each makes exactly the same event of the event as it now is, and of every part of it (a token creation's groups), with
  what the engine records of who applied it (`sent_by`, an exile link): an effect that writes its own source into the
  event is never identical to another. In a damage event, they have had their opportunity at the same parts of it.

**Cards and cases it covers.** Every printed replacement effect that meets the conditions above more than once on a
battlefield - several Doubling Seasons, Parallel Lives or Hardened Scales, and their copies (Extravagant Replication's
token copies, Spark Double), Thought Reflections and their copies, two Laboratory Maniacs, and copies of Tekuthal, Inquiry Dominus (its
"proliferate twice instead" is data, `ReplacementDef::proliferates`, as "draw two cards instead" is: the proliferates are
its controller's, about the replaced proliferate's source, which the copies share). The same judgment ends the
draws left from an empty library (`replace::draws_only_repeat_an_attempt_from_an_empty_library`): not making a draw
skips the questions that would order the effects at it, which is allowed only where they are one set of identical
effects. The same question for triggered abilities that trigger at once (CR 603.3b) is not covered: it is one question
already, a whole order at once.

### RX-13: Whether Word of Command's chosen card can be played is judged by a capped search

| Rule | Category | Decided by | Date |
| --- | --- | --- | --- |
| CR 608.2g, 601.2, 605 | niche and complex: one card, played in no format Cantrip supports but Old School | jschibel (repository owner) | 2026-12-15 |

**What the rules say.** Word of Command's chosen player "plays that card if able". The card is playable if there is some
way to pay it, including mana abilities activated in an order where one frees or makes the mana another needs (Phyrexian
Tower sacrificing Collector Ouphe so that Seat of the Synod can make {U}). Whether a card is "able" to be played is exact:
the player must play it whenever any way exists.

**What the engine does instead, and why.** The owner's ruling: "add a very expensive search within Word of Command that
does an exhaustive search of mana ability ordering to determine if the spell is able to be played... it doesn't have to be
perfect. cap the cost, keep it in the code for that god forsaken card. Silo it and NEVER look at word of command again...
just do a best-effort and let's move on." Offers and payments never judge payability by searching (`docs/engine-design.md`, "Payments as parts",
the owner's decision of 2026-12-14); Word of Command alone keeps a search over orders of mana-ability activation, in its own
siloed code, called only as it resolves, under a fixed cap on the boards it tries. Within the cap it is exact; past the cap
it answers "not able", and the card is not played. No other card and no other path uses it, and nothing else pays for it.

**Cards and cases it covers.** Word of Command only. A later card that must be cast "if able" is not covered by this
entry: its own case is put to the owner.
