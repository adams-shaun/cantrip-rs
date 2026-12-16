# Known issues

Problems being tracked in the client, the tooling and the harness, and engine paths no scenario runs yet, in one place.
A scenario that shows a bug is still committed with a `# Known bug:` line (`scenarios/README.md`, "Known bugs"); this
file is where that bug is described, ranked and followed. When it is fixed, delete the entry in the fixing commit (the
history keeps it).

**This file never accepts a deviation from the game's rules** (`CLAUDE.md`, "No rules deviations"). A rules deviation
found in review blocks the change that has it. One found in existing code is fixed, or reported to a human at once; it
appears here only while its fix is under way, marked as such, and is never left to wait for "a card that needs it". A
path no scenario runs gets a test - a Rust test with test-only cards when no printed card reaches it - rather than an
entry. The only allowed deviations are the human decisions in `docs/rules-exceptions.md`, and limits of scale beyond
any practical game or card (`CLAUDE.md`, "Scale is the one standing exception"), each listed here as "Won't fix:
beyond practical scale" with the limit, what happens past it, and why play cannot reach it.

## Priority

| Priority | Meaning |
| --- | --- |
| Pri-0 | A crash, a hang, a desync between engine and client, or a game that cannot go on. A blocker. |
| Pri-1 | Any rules violation, however rare, that cards the engine implements (legal or not) can reach. A blocker. One only a card not yet implemented could reach is no bug until that card is added. |
| Pri-2 | A choice the client cannot offer or show, or a wrong display of a right game state. |
| Pri-3 | Cosmetic, a harness or tooling gap, or a path no scenario runs yet. |

Pri-0 and pri-1 are fixed before any other work is started or landed (`CLAUDE.md`, "Bug priority"); one is listed here
only while its fix is under way ("Fix queued" or "Fix under way"), and the list of them is kept at zero. A limit of scale
beyond any practical game or card is "Won't fix" (`CLAUDE.md`, "Scale is the one standing exception"). The tactical bot's
own judgement is pri-3: the engine is right, and the bot only plays less well.

## Entry template

```

### KI-<n>: <one-line description of what is wrong>

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Open / Suspected / Unexercised | engine / mechanics / card / client / harness | YYYY-MM-DD, how |

**Notes.** What happens, what the rules require (CR numbers, rulings), where in the code, and what a fix needs.

**Scenarios.**
- [`scenarios/<name>.cantrip`](../scenarios/<name>.cantrip) - what it shows (marked `# Known bug`), or "none yet" and
  which implemented card could reach it.
```

## Summary

| ID | Issue | Priority | Status |
| --- | --- | --- | --- |
| [KI-179](#ki-179-a-speculative-resolution-follows-at-most-262144-runs-and-answers-and-burning-of-xinye-can-pass-it) | A speculative resolution follows at most 262,144 runs and answers, and Burning of Xinye can pass it | Pri-1 | Open: owed by Burning of Xinye's implementation |
| [KI-98](#ki-98-a-station-permanent-lists-its-reached-striations-keyword-again-as-granted) | A station permanent lists its reached striation's keyword again, as granted | Pri-2 | Open |
| [KI-101](#ki-101-a-player-out-of-a-game-that-goes-on-sees-it-a-step-late) | A player out of a game that goes on sees it a step late | Pri-2 | Open |
| [KI-108](#ki-108-what-looks-payable-is-over-guessed-where-a-mana-abilitys-yield-is-unknown-or-its-cost-is-shared) | What looks payable is over-guessed where a mana ability's yield is unknown or its cost is shared | Pri-2 | Open |
| [KI-114](#ki-114-the-web-client-cannot-name-colorless-mana-for-a-sacrificed-land-that-could-also-produce-a-color) | The web client cannot name colorless mana for a sacrificed land that could also produce a color | Pri-2 | Open |
| [KI-116](#ki-116-a-resolutions-unless-pays-question-shows-only-the-mana-and-life-parts-of-its-cost) | A resolution's "unless pays" question shows only the mana and life parts of its cost | Pri-2 | Open |
| [KI-148](#ki-148-a-waiting-when-event-delayed-trigger-is-shown-beside-its-controllers-life-not-on-the-object-it-watches) | A waiting "when [event]" delayed trigger is shown beside its controller's life, not on the object it watches | Pri-2 | Open |
| [KI-186](#ki-186-a-triggered-ability-on-the-stack-does-not-say-which-object-it-is-about) | A triggered ability on the stack does not say which object it is about | Pri-2 | Open |
| [KI-149](#ki-149-no-test-reads-a-noncreature-permanents-printed-power-and-toughness-off-the-wire) | No test reads a noncreature permanent's printed power and toughness off the wire | Pri-2 | Open |
| [KI-158](#ki-158-the-client-shows-no-melded-faces-text-for-a-meld-card-outside-the-battlefield) | The client shows no melded face's text for a meld card outside the battlefield | Pri-2 | Open |
| [KI-177](#ki-177-the-simple-auto-player-stops-mid-payment-with-gaeas-cradle-and-mox-emerald) | The simple auto player stops mid-payment with Gaea's Cradle and Mox Emerald | Pri-3 | Open |
| [KI-3](#ki-3-engine-paths-no-scenario-runs) | Engine paths no scenario runs | Pri-3 | Fix queued |
| [KI-35](#ki-35-the-tactical-bot-counts-no-summoning-sick-creature-as-a-mana-source-under-shang-chi) | The tactical bot counts no summoning-sick creature as a mana source under Shang-Chi | Pri-3 | Open |
| [KI-49](#ki-49-the-tactical-bot-does-not-know-infect-or-poison) | The tactical bot does not know infect or poison | Pri-3 | Open |
| [KI-57](#ki-57-the-tactical-bot-does-not-know-islandwalk) | The tactical bot does not know islandwalk | Pri-3 | Open |
| [KI-71](#ki-71-the-tactical-bots-combat-planning-ignores-bands) | The tactical bot's combat planning ignores bands | Pri-3 | Open |
| [KI-78](#ki-78-the-tactical-bot-attacks-a-player-whom-protection-keeps-from-being-dealt-damage) | The tactical bot attacks a player whom protection keeps from being dealt damage | Pri-3 | Open |
| [KI-117](#ki-117-a-searchs-world-keeps-what-the-real-game-did-with-hidden-cards-it-cannot-resample) | A search's world keeps what the real game did with hidden cards it cannot resample | Pri-3 | Open |
| [KI-118](#ki-118-a-fix-agents-report-can-be-empty-or-claim-work-its-commit-does-not-hold) | A fix agent's report can be empty or claim work its commit does not hold | Pri-3 | Open |
| [KI-119](#ki-119-a-triggered-abilitys-text-in-a-card-file-is-not-always-its-oracle-text) | A triggered ability's text in a card file is not always its Oracle text | Pri-2 | Open |
| [KI-121](#ki-121-the-host-never-marks-a-kicker-x-as-variable) | The host never marks a kicker {X} as variable | Pri-2 | Open |
| [KI-122](#ki-122-a-declaration-taken-back-for-an-enlisted-creature-tapped-for-mana-says-nothing) | A declaration taken back for an enlisted creature tapped for mana says nothing | Pri-2 | Open |
| [KI-124](#ki-124-what-a-permanent-could-produce-is-judged-for-at-most-4096-answers-to-its-abilitys-questions) | What a permanent could produce is judged for at most 4,096 answers to its ability's questions | Pri-3 | Won't fix: beyond practical scale |
| [KI-125](#ki-125-a-mana-abilitys-row-can-show-what-its-ability-lists-or-the-best-of-several-outcomes-under-replacement-effects-on-its-mana) | A mana ability's row can show what its ability lists, or the best of several outcomes, under replacement effects on its mana | Pri-2 | Open |
| [KI-128](#ki-128-the-non-tactical-bots-drop-an-attack-whose-phyrexian-cost-only-life-could-pay) | The non-tactical bots drop an attack whose Phyrexian cost only life could pay | Pri-2 | Open |
| [KI-129](#ki-129-a-cost-holds-at-most-four-parts) | A cost holds at most four parts | Pri-3 | Won't fix: beyond practical scale |
| [KI-130](#ki-130-an-unless-pays-prompts-remaining-hint-lists-a-phyrexian-symbol-under-its-color-when-any-color-may-pay-it) | An "unless pays" prompt's remaining hint lists a Phyrexian symbol under its color when any color may pay it | Pri-2 | Open |
| [KI-131](#ki-131-harmonizes-tap-a-creature-caption-says-up-to-or-an-exact-amount-a-little-off-in-rare-costs) | Harmonize's tap-a-creature caption says "up to", or an exact amount, a little off in rare costs | Pri-2 | Open |
| [KI-134](#ki-134-the-browser-scenario-for-lands-planned-for-x-fails-on-main) | The browser scenario for lands planned for X fails on main | Pri-2 | Open |
| [KI-136](#ki-136-a-choice-listing-an-opponents-face-down-permanent-records-it-as-shown-to-the-chooser) | A choice listing an opponent's face-down permanent records it as shown to the chooser | Pri-2 | Open |
| [KI-135](#ki-135-a-permanent-keeps-at-most-two-names-objects-or-players-its-abilities-chose) | A permanent keeps at most two names, objects or players its abilities chose | Pri-3 | Won't fix: beyond practical scale |
| [KI-137](#ki-137-the-host-shows-an-attacker-attacking-nothing-as-attacking-a-player-at-seat-0) | The host shows an attacker attacking nothing as attacking a player at seat 0 | Pri-2 | Open |
| [KI-138](#ki-138-a-cast-menu-rows-cost-reads-the-card-where-it-is-not-the-spell-it-would-be) | A cast menu row's cost reads the card where it is, not the spell it would be | Pri-2 | Open |
| [KI-139](#ki-139-the-language-model-clients-dack-fayden-prompt-runs-words-together) | The language-model client's Dack Fayden prompt runs words together | Pri-2 | Open |
| [KI-140](#ki-140-every-pending-effect-tooltip-says-it-ends-with-the-turn-if-no-spell-is-cast) | Every pending-effect tooltip says it ends with the turn if no spell is cast | Pri-2 | Open |
| [KI-141](#ki-141-an-option-chosen-past-the-encoders-128-tokens-makes-no-training-sample) | An option chosen past the encoder's 128 tokens makes no training sample | Pri-3 | Open |
| [KI-142](#ki-142-the-ai-encoder-cannot-tell-apart-options-that-differ-only-by-their-grant-or-a-companion-from-exiling-to-pay) | The AI encoder cannot tell apart options that differ only by their grant, or a companion from exiling to pay | Pri-3 | Open |
| [KI-143](#ki-143-a-scenario-check-right-after-an-activation-can-read-the-pool-before-its-payment-finishes) | A scenario check right after an activation can read the pool before its payment finishes | Pri-2 | Open |
| [KI-144](#ki-144-mathemagics-with-an-x-of-32-or-more-draws-at-most-4294967295-cards) | Mathemagics with an X of 32 or more draws at most 4,294,967,295 cards | Pri-3 | Won't fix: beyond practical scale |
| [KI-150](#ki-150-text-changes-are-interned-for-at-most-4294967295-distinct-lists-in-a-process) | Text changes are interned for at most 4,294,967,295 distinct lists in a process | Pri-3 | Won't fix: beyond practical scale |
| [KI-146](#ki-146-the-booster-drafts-dragged-pick-test-once-saw-the-pick-fly-from-the-pack) | The booster draft's dragged-pick test once saw the pick fly from the pack | Pri-3 | Suspected |
| [KI-147](#ki-147-two-tablet-browser-tests-wait-forever-for-unos-splash-to-go) | Two tablet browser tests wait forever for Uno's splash to go | Pri-3 | Open |
| [KI-159](#ki-159-a-scenarios-spend-that-no-payment-asks-about-is-ignored) | A scenario's `Spend:` that no payment asks about is ignored | Pri-3 | Open |
| [KI-160](#ki-160-a-granted-replicate-cost-is-announced-at-most-tens-of-millions-of-times) | A granted replicate cost is announced at most tens of millions of times | Pri-3 | Won't fix: beyond practical scale |
| [KI-162](#ki-162-the-client-shows-no-duration-for-an-effect-that-changes-a-lands-types) | The client shows no duration for an effect that changes a land's types | Pri-2 | Open |
| [KI-163](#ki-163-a-choose-question-offering-one-card-drops-its-rules-words-from-the-caption) | A choose question offering one card drops its rule's words from the caption | Pri-2 | Open |
| [KI-164](#ki-164-an-x-paid-in-mana-is-announced-at-most-about-two-billion) | An X paid in mana is announced at most about two billion | Pri-3 | Won't fix: beyond practical scale |
| [KI-165](#ki-165-a-player-is-offered-at-most-136-actions-effects-let-them-take-at-a-later-time) | A player is offered at most 136 actions effects let them take at a later time | Pri-3 | Won't fix: beyond practical scale |
| [KI-167](#ki-167-jotun-grunts-graveyard-choice-is-captioned-as-choosing-an-opponent) | Jötun Grunt's graveyard choice is captioned as choosing an opponent | Pri-2 | Open |
| [KI-168](#ki-168-card-mutate-hangs-on-a-mutant-that-loops-forever) | card-mutate hangs on a mutant that loops forever | Pri-3 | Open |
| [KI-169](#ki-169-raging-rivers-piles-and-labels-dont-show-which-resolution-they-belong-to) | Raging River's piles and labels don't show which resolution they belong to | Pri-2 | Open |
| [KI-170](#ki-170-a-top-of-library-permission-tries-an-x-only-up-to-a-mana-value-of-64) | A top-of-library permission tries an X only up to a mana value of 64 | Pri-3 | Won't fix: beyond practical scale |
| [KI-171](#ki-171-a-resolution-cost-that-exiles-a-merged-permanent-is-labelled-with-the-source-alone) | A resolution cost that exiles a merged permanent is labelled with the source alone | Pri-2 | Open |
| [KI-172](#ki-172-a-resolutions-unless-pays-question-for-a-tap-cost-reads-pay-0) | A resolution's "unless pays" question for a tap cost reads "pay {0}?" | Pri-2 | Open |
| [KI-173](#ki-173-a-scenarios-casttap--key-is-ignored-for-an-additional-tap-cost) | A scenario's `Cast(Tap: ...)` key is ignored for an additional tap cost | Pri-2 | Open |
| [KI-174](#ki-174-vizier-of-the-menageries-any-type-rule-has-no-scenario-that-tells-it-from-any-color) | Vizier of the Menagerie's any-type rule has no scenario that tells it from any-color | Pri-2 | Open |
| [KI-175](#ki-175-an-x-paid-in-both-mana-and-life-is-announced-as-mana-alone) | An X paid in both mana and life is announced as mana alone | Pri-2 | Open |
| [KI-183](#ki-183-the-choices-a-cast-announces-are-marked-payable-by-mana-alone-and-without-north-star) | The choices a cast announces are marked payable by mana alone, and without North Star | Pri-2 | Open |
| [KI-178](#ki-178-a-hideaway-cards-play-question-says-it-uses-a-land-play-when-the-card-may-instead-be-cast) | A hideaway card's "Play?" question says it uses a land play when the card may instead be cast | Pri-2 | Open |
| [KI-180](#ki-180-a-creation-makes-a-player-no-more-tokens-than-bring-them-to-512-tokens) | A creation makes a player no more tokens than bring them to 512 tokens | Pri-3 | Allowed exception (RX-11) |
| [KI-181](#ki-181-a-costs-x-symbols-and-hybrid-phyrexian-symbols-of-one-pair-are-counted-to-255) | A cost's {X} symbols, and hybrid Phyrexian symbols of one pair, are counted to 255 | Pri-3 | Won't fix: beyond practical scale |
| [KI-184](#ki-184-a-permanent-whose-own-text-says-protection-from-doesnt-show-protection-another-permanent-gives-it) | A permanent whose own text says "protection from" doesn't show protection another permanent gives it | Pri-2 | Open |
| [KI-185](#ki-185-the-order-of-two-replacements-of-a-mill-is-asked-without-saying-what-is-replaced) | The order of two replacements of a mill is asked without saying what is replaced | Pri-2 | Open |
| [KI-188](#ki-188-the-prompt-that-orders-triggers-and-the-summarys-waiting-effects-show-an-abilitys-printed-words) | The prompt that orders triggers, and the summary's waiting effects, show an ability's printed words | Pri-2 | Open |
| [KI-190](#ki-190-a-bestowed-aura-with-32-abilities-already-gets-no-enchant-creature) | A bestowed Aura with 32 abilities already gets no "enchant creature" | Pri-3 | Won't fix: beyond practical scale |
| [KI-191](#ki-191-a-play-that-mana-abilities-acting-make-payable-looks-unpayable) | A play that mana abilities acting make payable looks unpayable | Pri-2 | By design |
| [KI-192](#ki-192-the-naive-guess-of-what-looks-payable-misses-some-one-step-cost-facts) | The naive guess of what looks payable misses some one-step cost facts | Pri-2 | Open |

## Issues

### KI-192: The naive guess of what looks payable misses some one-step cost facts

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | engine (`crates/cantrip-rules/src/advice.rs`, `looks_payable`, `option_costs`) | 2026-12-15, review of the payments redesign's stage 3 |

**Notes.** The guess judges each part of a cost once against the board as it stands (docs/engine-design.md, "Payments as parts"); what
takes more than one step is not accounted for by design (KI-191). It also says unpayable where one step would do, so the
client does not light the play up and the in-process seats skip it (it is still offered, and paid when tried): an activation
with {X} under a cost change, whose total `option_costs` leaves at its base while X waits to be announced (Stature, Size
Shifter's power-up the turn she enters, its {U} off not applied; the `Cost` sent to the client is that base too); Asinine
Antics cast under Teferi, Time Raveler's flash for sorceries, judged as owing its own {2} for flash; a bargained spell's
reduction (Hamlet Glutton, Johann's Stopgap). Nothing in the rules depends on it.

**Scenarios.** Each takes the play with `Looks: unpayable` and pays it:
`stature-size-shifter-power-up-the-turn-it-enters-takes-a-blue-off-and-puts-x-counters`,
`asinine-antics-under-teferi-time-ravelers-flash-for-sorceries-owes-nothing-and-is-cast-for-2uu`,
`hamlet-glutton-bargained-costs-two-less-and-gains-three-life-when-it-enters`,
`johanns-stopgap-bargained-costs-two-less-so-two-mana-bounces-and-draws`.

### KI-191: A play that mana abilities acting make payable looks unpayable

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | By design | engine (`crates/cantrip-rules/src/advice.rs`, `looks_payable`) | 2026-12-14, review of the payments redesign's stage 3 |

**Notes.** Every play the rules let be begun is offered whatever it costs (the owner's decision of 2026-12-14), and the
payment finds what the mana abilities make as they are activated, so the rules are kept; but the guess beside each option
(`ActionOption::looks`), which the web client outlines by and the bots prune with, says `Unpayable` - not `Unsure` - where
the mana is there only once another mana ability has acted: Llanowar Wastes's damage growing The Last Ride for Fanatic of
Rhonas's ferocious ability (#4230), the spell's own announcement growing Carnage Interpreter (#4230), Nykthos's devotion
(#4232), Woodland Weavemaster's power after The Great Henge and Thornfist Striker (#4241), and an escape's exile of the
creature its additional cost sacrificed (#4231). The client does not light those plays up and the bots never try them.

**Resolution, 2026-12-15 (the owner's decision).** Offers carry no guess any more; the guess is a naive check off the offer
path (`advice::looks_payable`, docs/engine-design.md, "Payments as parts"), each part judged once against the board as it stands, the
mana abilities in no order. A play the mana abilities make payable only once one has acted is therefore not lit up, by
design: the play is offered, and paid when tried. Nothing in the rules depends on the guess.

**Scenarios.** Each takes the play with `Looks: unpayable` and pays it, and stays as the proof that it is offered and paid:
`a-spell-a-mana-abilitys-damage-makes-payable-is-offered-and-paid-the-last-ride-fanatic-of-rhonas`,
`a-spell-whose-announcement-makes-a-mana-ability-payable-is-offered-and-paid-carnage-interpreter-fanatic-of-rhonas`,
`a-mana-ability-that-adds-more-than-one-pays-a-spell-nykthos-devotion`,
`a-mana-ability-that-adds-its-sources-power-pays-after-another-raised-it-woodland-weavemaster-great-henge`,
`an-escaped-spell-exiles-the-creature-its-additional-cost-sacrificed-underworld-breach-village-rites`.

### KI-190: A bestowed Aura with 32 abilities already gets no "enchant creature"

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Won't fix: beyond practical scale | engine (`crates/cantrip-rules/src/layers.rs`, `GKind::Bestow`) | 2026-12-14, review of #4236 |

**Notes.** Bestow's effect gives the permanent "enchant creature" in layer 6 (CR 702.103b), and an object holds at most
32 abilities, after which it is granted no more (CLAUDE.md, "Scale"). Before bestow's entry only the card's own abilities
(Springheart Nantuko has one, Detective's Phoenix none) and grants older than the Aura's timestamp fill the slots, one
each: about 31 permanents granting a non-keyword ability to it, in play at once under one Aura. Past that the Aura has no
enchant ability, so nothing restricts what it is attached to. No implemented card grants a non-keyword ability to a
noncreature permanent by a resolved effect, so play cannot reach it.

**Scenarios.** None: no game reaches it.

### KI-188: The prompt that orders triggers, and the summary's waiting effects, show an ability's printed words

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | host prompt and view (`crates/cantrip-host/src/prompt.rs`, `view.rs`) | 2026-12-13, the text of given abilities (#4136) |

**Notes.** After a text change (CR 612.1), or for an ability another object gave (CR 612.3), the engine asks the ability in the
words of its text, and its menu row, its line on the card and the log show them. `OrderTriggersPrompt::texts` still shows each
trigger's printed text, as do two lines of the player summary's `pending_effects`: a waiting delayed trigger and a permission a
resolved effect gave the player. So does the line of an ability a permanent has lost (`lost_abilities`). Display only. The
triggers' words are on `PendingTrigger::words`, so the request has to carry them; a delayed trigger's are `Delayed::words` and an effect's `ContinuousEffect::words`.

### KI-185: The order of two replacements of a mill is asked without saying what is replaced

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | host prompt (`crates/cantrip-host/src/prompt.rs`) | 2026-12-13, reviewing Bruvac the Grandiloquent (#4137) |

**Notes.** A player who would mill under Bruvac the Grandiloquent and The Water Crystal is asked which applies first, and
each button names its source and what it does, but the title reads "it: which applies first?": the prompt has words for
damage and for an entry, none for a mill. Two sources of one name (Bruvac and a Spark Double of him) have the same button
twice, as only damage and a tapped source tell them apart. "You would mill N cards" needs the number on the core's request.

### KI-184: A permanent whose own text says "protection from" doesn't show protection another permanent gives it

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | host view (`crates/cantrip-host/src/view.rs`) | 2026-12-13, reviewing Serra's Emissary (#4085) |

**Notes.** The view lists protection a permanent was given as a granted ability, unless its own Oracle text already says
"protection from". Then only what resolved effects gave it is listed; what a static ability of another permanent gives is
not told apart. With two Emissaries of different chosen types under one controller, each has protection from both types and
the engine applies both, but neither shows the other's. Display only. The fix compares what the permanent has with what its
own text gives it, which the layers know, instead of reading the words of its text.

### KI-181: A cost's {X} symbols, and hybrid Phyrexian symbols of one pair, are counted to 255

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Won't fix: beyond practical scale | engine (`cantrip_state::ManaCost::x`, `hybrid_phyrexian`, `plus`, `times`; `cantrip_api::Cost::times`) | 2026-12-04, #3668 (hybrid Phyrexian symbols); #3718 |

**Notes.** Every other count of a cost is 32 bits, the two-color and {C/x} hybrid symbols among them (`Hybrids`, a count
of each kind since #3718: Zethi, Arcane Blademaster's multikicker {W/U} kicked any number of times is that many). Two
counts stay a byte each, which keeps the cost - copied on every judgement of a payment - small: how many {X} symbols it has
(`ManaCost::x`), and how many hybrid Phyrexian symbols of each pair (`ManaCost::hybrid_phyrexian`). A cost paid many times
over (`ManaCost::times`: a multikicker, escalate, squad, replicate, a repeated optional cost, cumulative upkeep) whose count
of either would pass 255 is `None`: the announcement is taken back and the advice offers no such payment - never a cheaper
cost. Costs added together (`ManaCost::plus`, `Cost::and`) past 255 of either would overflow the byte: the count wraps
past 255 - a wrong, smaller cost - in the release, cards and checked profiles, and a debug build, which checks overflow, panics.

Play cannot reach either. {X} symbols are printed - two or three at most on a cost - and come only from a mana cost, an
alternative cost or a waterbend {X} additional cost; the one cost paid over with an {X} (a kicker {X}) is paid once for the
X announced (`kicker_x_total`). Hybrid Phyrexian symbols are on four printed mana costs (Tamiyo, Compleated Sage; Ajani,
Sleeper Agent; Lukka, Bound to Ruin; Nahiri, the Unforgiving), one each, and no printed additional cost, cost increase or
cost paid over has one (Scryfall: kicker, multikicker, splice, buyback, replicate, entwine, escalate, strive, squad,
offspring, conspire, "costs ... more" and "as an additional cost" - Zethi's {W/U} is the only hybrid symbol among them, and
no Phyrexian one), so a total adds at most a handful.

**Scenarios.** None: no printed card reaches it.

### KI-180: A creation makes a player no more tokens than bring them to 512 tokens

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Allowed exception (RX-11) | engine (`crates/cantrip-rules/src/ops.rs`, `MOST_TOKENS_A_PLAYER_CONTROLS`, `token_room`, `create_tokens_entering`; `replace::token_batch`, `replace::normalize`) | 2026-11-29, #3435 (review of Anointed Procession, #3431) |

**Notes.** This is a deviation the repository owner allowed on 2026-11-29: `docs/rules-exceptions.md`, RX-11, says what
the rules say, what the engine does and why. It is not "beyond practical scale": the limit is low enough that a game can
reach it, by design. It is listed here for the figures it was decided on and the tests that hold it.

Doublers of token doublers grow without any bound a machine can hold: Extravagant Replication copying Doubling Season
each upkeep takes the Doubling Seasons 1, 3, 11, 2,059, and the fourth upkeep asks for 2^2059 tokens (Anointed
Procession, Parallel Lives, Exalted Sunborn with a token-copy effect reach the same); before #3435 the count saturated at
`u32::MAX` and the engine ran out of memory making the list of them. Now a creation makes a player tokens only while they
control fewer than 512 tokens, phased-out ones among them (`token_room`): the first of theirs that enter, in the order
asked for and then the ones effects added, and none at the limit; the game goes on. Each player's room is their own, a
token that is not created takes none, nontoken permanents are not counted, and a token taken by a control-changing effect
is kept (the limit is on creating). A token count is held at 512 as each replacement effect applies (`replace::normalize`,
and a `PlusCount::ForTheGroup`), and a count a card asks for is made a list no longer than that (`tokens_asked`), so
"twice that many" and "three times that many" stay plain arithmetic.

The engine's figures behind the owner's decision ("Make the cap account not just for engine perf but rendering perf. It
should be pretty low, like 255 or 512 tokens."): a creation's cost grows with the square of the tokens it makes - 1,000
plain tokens in one creation take 0.07 s, 5,000 take 1.7 s and 10,000 take 6.8 s (checked profile, 2026-11-29; the
release build is barely faster, 0.05 s, 1.3 s and 5.3 s, since each token's entry costs in proportion to the permanents
already there: one token on a battlefield of 10,000 takes 2.5 ms, on an empty one 20 us). A player's priority options over
10,000 tokens take 1.5 ms. An object is never reused once it leaves (CR 400.7) and the game keeps what each creation did
(some 16 KB a token, measured on copies of Doubling Season). What the client can draw was the owner's further reason for a
low figure. 512 and "per player" were the coordinator's choices within the decision (512, not 255, so that a player's
counts past 255 - where a narrow type would wrap - stay reachable in play and in the scenarios that test them); each is
one constant or one function to change.

**Tests.** `token_capacity_tests` (cantrip-rules): eight doublers make 256, seven 384 of three, nine 512 and ten 512 of
1,024, forty never wrap, a tripler after thirty-one never overflows; a creation of 256 is whole; real creations one and
two short of the limit and at it, with a replacement and
without; the tokens asked for before the ones an effect adds; an opponent unaffected by a player at the limit; several
players' tokens in one creation; phased-out tokens counted; nontoken permanents not counted; a token taken past the limit
kept; a token that is not created (a copy of an instant) taking no room. In a real game,
[`scenarios/krenko-mob-boss-makes-no-tokens-past-the-512-token-limit-and-the-opponent-still-makes-them.cantrip`](../scenarios/krenko-mob-boss-makes-no-tokens-past-the-512-token-limit-and-the-opponent-still-makes-them.cantrip):
Krenko under Doubling Season is made 270 of 486 Goblins, reaching 512, then none, while the opponent's Krenko still makes
its Goblin. The scenarios that show counts past 255 (Altar of the Wretched's craft, Everflowing Chalice's 300 kicks, Guide
of Souls' energy, Rabid Attack's targets, Ulamog's annihilator) make 323 tokens, under the limit.

### KI-178: A hideaway card's "Play?" question says it uses a land play when the card may instead be cast

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | client | 2026-11-27, review of the hideaway modal double-faced card fix (#3316) |

**Notes.** When the card a hideaway permanent exiled has a land face it may be played as and a face it may be cast as (a
modal double-faced card such as Valakut Awakening // Valakut Stoneforge, with a land play left), "you may play the exiled
card" asks one question, verb `PlayLandDuringResolution` (`cantrip_mechanics::hideaway_play::PLAY_EXILED_LAND`), and then
which way. The web client captions that verb with its own words (`MainPage.Prompts.cs`, `case "PlayLandDuringResolution"`):
"It uses one of your land plays this turn", which is untrue of casting the front face (CR 305.2a counts only a land
played). The engine's own caption, "As a land, it uses your land play this turn", is right. The rules are right: the
choice that follows offers both ways. A fix captions the verb conditionally (or by the engine's hint) when the card may
also be cast.

**Scenarios.**
- [`scenarios/windbrisk-heights-casts-a-hidden-modal-double-faced-cards-front-face.cantrip`](../scenarios/windbrisk-heights-casts-a-hidden-modal-double-faced-cards-front-face.cantrip) -
  the question that shows it; no `Client.` key checks the caption.
### KI-179: A speculative resolution follows at most 262,144 runs and answers, and Burning of Xinye can pass it

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-1 | Open: owed by Burning of Xinye's implementation | engine (`crates/cantrip-rules/src/speculate.rs`) | 2026-11-15, building Equinox's speculative resolution; reach measured 2026-11-28 |

**Notes.** What a stack object would do if it resolved now (`Query::speculate_resolution`, CR 608.2) is found by playing
its resolution on a hidden copy once for each legal answer and each chance outcome. Each run of the resolution, and each
answer it is given (an answer plays the run again from its start), counts one; past 262,144 the outcomes visited stand and
the speculation is `Unjudged`, and with `CANTRIP_VERIFY` it panics naming the object, so a scenario reaching it fails.
Equinox does not counter an `Unjudged` spell: it has not found that every way of resolving destroys a land you control.

The visitor's break (Equinox's, at the first way that destroys none of your lands) and its `settled` cut (a way that has
destroyed one already) end most searches at once, so what reaches the bound is a resolution whose questions come before it
destroys your land and every answer of which destroys it. Two printed spells do, both legal in Commander:

- **Cleansing** ("For each land, destroy that land unless any player pays 1 life"): each player chooses the lands they pay
  for, and nothing is destroyed until the end, so every combination of choices is an outcome (both players at 3 life with
  13 lands is some 110,000; at 4 life with 17 lands some six million). Equinox's own file answers Cleansing by a rule
  instead, reading off a single outcome with no life paid how many of your lands it would really destroy (the owner's
  decisions of 2026-11-27 and 2026-11-28, `crates/cantrip-cards/src/cards/equinox.rs`; scenarios
  `equinox-counters-cleansing-on-seventeen-lands-*` and `equinox-lets-cleansing-on-seventeen-lands-*`).
- **Burning of Xinye** ("You destroy four lands you control, then target opponent destroys four lands they control"), not
  implemented: for Equinox's controller as the target opponent, the caster's choice of four lands (each order of each set,
  since the probe cannot know the order is unread) comes before their own, so the work is about three times the product of
  the two choices' orders. A test-only copy of its text measured (checked profile): caster 5 lands and opponent 6 is 43,200
  outcomes in 1.5 s, judged; 6 lands each is `Unjudged` after 87,120 outcomes in 4.5 s, and Equinox wrongly lets it resolve
  (it destroys four of that player's lands whatever is chosen, so the rulings have it countered). Six lands each is an
  ordinary game.

A rules deviation reachable in play, so not beyond practical scale. The owner decided (jschibel, 2026-11-28) that Burning of
Xinye is answered as Cleansing is: a by-name special case in Equinox's file that skips the speculation, its rule worked
out and proven against the probe at small sizes. It can't be written or tested before the card exists, so it is owed by
Burning of Xinye's implementation: `docs/card-notes/burning_of_xinye.md`, which `new-card.py` prints for that card, says
so and sketches the rule. The bound itself stays as it is.

**Scenarios.** None yet: Burning of Xinye is not implemented.

### KI-177: The simple auto player stops mid-payment with Gaea's Cradle and Mox Emerald

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Open | harness | 2026-11-23, the browser's local game (`?local`) |

**Notes.** `?local&deck=3-green-red&opponent=1-black-red&seed=5&auto` (the page playing its own seat with the simple
`AutoPlayer`, not `bot=tactical`): on turn one the seat plays Gaea's Cradle, casts Mox Emerald and taps it while paying for
a spell, and then answers nothing more. The page shows no question, and the game waits on the seat for good. With
`&bot=tactical` the same deal plays to its end, as do other deals with the simple player, so the engine and the table
are not what stops. Not yet tried on a server's table, which would say whether the loopback transport has any part in it.
The local game's browser test plays a deal the simple player finishes.

**Scenarios.** None: this is a test player's gap, not a position of the rules.

### KI-183: The choices a cast announces are marked payable by mana alone, and without North Star

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | engine | 2026-12-12, reading the code for #4111 |

**Notes.** As a spell's modes, {2/W} symbols, Phyrexian symbols, hybrid symbols, and a reduction's split and order are
announced, and its symbols paid with life, the prompt marks which choices could be paid. That mark counts neither what pays
instead of mana (convoke, delve, improvise, assist) nor the mana North Star lets pay the mana cost's share of the total
(CR 609.4b), so a choice that could be paid can be marked as one that can't. Every choice may still be made, and the offer,
the X and the payment are right. A fix has `announcement_affordable` and `announce_symbol_life` judge a spell by
`covers_spell`, with the share `cast` keeps (`mana_cost_share`).

**Scenarios.** None yet.

### KI-176: A creature that can convoke or pay a waterbend shows two identical "tap to pay {1}" rows

- **Severity:** pri-2 (display and harness; the rules are right).
- **What happens:** paying a spell that has convoke and a waterbend cost (Hama, the Bloodbender casting a convoke card), each creature is offered twice: once for convoke and once for the waterbend, while waterbend mana is left. Both rows read "Tap X to pay {1}", so the player can't tell them apart.
- **Harness gap:** the script's `Convoke:` key always takes the first option for a named permanent, so no scenario proves the second choice (tap the creature for the waterbend instead, CR 701.67b, 702.51c).
- **Fix:** caption the two rows differently in the host prompt, and let the payment key name which one.
- **Scenarios:** `hama-the-bloodbender-waterbends-for-a-convoke-spell-tapping-noncreature-artifacts` (the convoke path only).

### KI-175: An X paid in both mana and life is announced as mana alone

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | client | 2026-11-21, review of PR #3243 |

**Notes.** The host sets `PayCostsPrompt.x_paid_in_life` for an X paid in life alone (Toxic Deluge, Fire Covenant), with
as much as leaves the player alive as `most_affordable` (`crates/cantrip-host/src/prompt.rs`, `x_paid_in_life`). An X paid
in mana as well (Krumar Initiate's "{X}{B}, {T}, Pay X life") is still sent as mana's, because the client reads
`XPaidInLife` as "the total does not change with X" (`Announcement.TotalAt`) and its reach as the life's
(`MainPage.Prompts.cs`): the caption says the mana and its reach but not the X life. The engine pays the right cost; the
client should show both, the mana's total at each X and the life beside it, with the lesser reach.

### KI-174: Vizier of the Menagerie's any-type rule has no scenario that tells it from any-color

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | coverage | 2026-11-21, review of PR #3242 |

**Notes.** Vizier of the Menagerie lets its controller spend mana as though it were mana of any *type* to cast creature
spells (CR 609.4b), which pays a {C} symbol; "any color" would not. Its file answers `AnyMana::Type`, but changing it to
`AnyMana::Color` passes both of its scenarios, because no card in content has {C} in a creature's mana cost. The engine
side is covered by the Rust test `a_static_rule_for_mana_of_any_type_pays_a_creature_spells_colorless_symbol`. When a {C}
creature (Thought-Knot Seer, Matter Reshaper) is added, it gets a Vizier scenario and this closes.

### KI-173: A scenario's `Cast(Tap: ...)` key is ignored for an additional tap cost

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | harness | 2026-11-19, review of PR #3205 |

**Notes.** For an additional cost such as Guardian of the Great Door's "tap four untapped artifacts, creatures, and/or lands
you control", the scenario runner ignores the `Tap:` key of a `Cast(...)` line: the engine taps what it chooses, and a
refusal naming a `Tap:` set passes whatever the set is. Scenarios that name the tapped permanents with `Choose(...)` prove
the choice; those that use `Cast(Tap: ...)` for such a cost (Fear of Exposure's may) prove less than they say. The engine
is right; the harness should either honour the key or reject it.

### KI-172: A resolution's "unless pays" question for a tap cost reads "pay {0}?"

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | client | 2026-11-18, review of PR #3193 |

**Notes.** `effects::sacrifice_this_unless_pay` asks "pay {cost}?", and the client's `CostText` renders a cost with no mana
part (such as Hecatomb's "tap an untapped Swamp you control") as "{0}", so the question reads "pay {0}?". The engine
pays the right cost; the caption should name the tap. Public Thoroughfare asks its own question for this reason. Settled with
KI-116: once the tap is a part of its own (`docs/engine-design.md`, "Payments as parts"), its words are in the question.

**Scenarios.**
- none checks the caption; Hecatomb's scenarios cover the engine side.

### KI-171: A resolution cost that exiles a merged permanent is labelled with the source alone

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | client | 2026-11-18, review of PR #3184 |

**Notes.** Lamplight Phoenix's "you may exile it and collect evidence 4" exiles every card a merged permanent became (CR 731.3c,
`Game::may_pay_exiling`), but the cost step is still captioned "Exile <source name>", naming only the card the ability belongs
to. The engine is right; the caption should name every card the exile takes.

**Scenarios.**
- [`scenarios/lamplight-phoenix-mutated-with-cubwarden-exiles-and-returns-both-cards.cantrip`](../scenarios/lamplight-phoenix-mutated-with-cubwarden-exiles-and-returns-both-cards.cantrip)
  - the engine side; the caption is not checked.

### KI-170: A top-of-library permission, and a ban on casting spells, try an X only up to a mana value of 64

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Won't fix: beyond practical scale | engine (`crates/cantrip-rules/src/permissions.rs`, `allowed_with_some_x`, `MOST_MANA_VALUE_TRIED`, and `cast/as_cast.rs`, `allowed_with_some_x_as_cast`) | 2026-11-18, review of PR #3155 (Glarb, Calamity's Augur); the bans 2026-12-07 (Gisela, the Broken Blade, #4049) |

**Notes.** A `PlayRule::LibraryTopSpells` filter that reads mana value lets an {X} card on top be begun to be cast where some
X would give it what the filter asks (Glarb's ruling, CR 601.3a by analogy). The X values tried stop once the mana value
reaches 64. Past that, a card whose only qualifying X makes its mana value greater than 64 is not offered. The cast of a
spell that is offered is still judged exactly, with its X announced (CR 601.6). Play cannot reach it: the filter's own text
would have to ask for a mana value above 64, and no printed card can do that. The only printed top-of-library permission
keyed on mana value is Glarb's "mana value 4 or greater", which an X of a few already meets. Numbers in rules text are not
words a text-changing effect can change (CR 612.2).

A ban on casting spells with some qualities (`SpellRule`) that reads mana value is lifted the same way for a cast that
announces an X (CR 601.3a: Brisela, Voice of Nightmares' "mana value 3 or less" lets Walking Ballista be begun). The X values
tried stop at the most any payment could reach (`x_bound`) and at a mana value of 64, whichever comes first. Past 64, a card
whose only X the ban allows makes its mana value greater than 64 is not offered; an offered cast is still judged exactly with
its X announced (CR 601.6). Play cannot reach it: the ban would have to forbid every mana value up to 64, and the printed bans
on low mana values name small numbers in their text (Brisela's 3), which no text-changing effect changes (CR 612.2).

**Scenarios.** None: no game played by hand reaches it.

### KI-169: Raging River's piles and labels don't show which resolution they belong to

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | client / host view (`crates/cantrip-cards/src/cards/raging_river.rs` rule texts) | 2026-11-15, reviewing Raging River (#1043) |

**Notes.** Raging River marks each defending creature's pile ("In the "left" pile") and each attacker's label as effects
lasting the combat, and the rules pair a label with its own resolution's piles by effect timestamp. The rule texts are fixed
strings, so with two resolutions in one combat (a copied trigger, Isshin) or two Rivers, a creature can show both "In the
"left" pile" and "In the "right" pile" and the player can't see which pile goes with which label. The game itself is right;
only the display is ambiguous. A fix names the resolution (or its River) in the shown text. The extra "Labelled by Raging
River" start mark shown on attackers is true but redundant with the label line. Display only.

### KI-168: card-mutate hangs on a mutant that loops forever

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Open | tooling (`tools/maintenance/card-mutate.py`) | 2026-11-15, reviewing Wildwood Scourge (#3055) |

**Notes.** `card-mutate.py` runs each mutant's corpus with no timeout. A mutant that makes a trigger feed itself
(Wildwood Scourge with its "non-Hydra" check removed, two Scourges feeding each other) never finishes, so the run hangs
until `target/mutate/corpus.exe` is killed by hand. Such a mutant is caught, not survived. A fix gives each mutant run
a timeout and counts a timeout as caught. Tooling only.

### KI-167: Jötun Grunt's graveyard choice is captioned as choosing an opponent

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | client (`dotnet/src/Cantrip.Client.Web/MainPage.Prompts.cs`) | 2026-11-15, reviewing Night Soil (#3087) |

**Notes.** Jötun Grunt's cumulative upkeep asks which graveyard to put two cards from with a player choice whose verb is
`PutOnBottom` (`crates/cantrip-mechanics/src/cumulative_upkeep.rs`, the Jötun Grunt payment branch). The web client has no
caption for that verb, so `FillChoosePlayer` falls through to its default near line 1412: "Jötun Grunt: choose an opponent"
and "The player you choose PutOnBottom". It is wrong twice: the graveyard may be the payer's own, and the verb key shows raw.
A fix gives the verb its own caption ("choose a graveyard to put two cards from on the bottom of their owner's library").
Display only.

### KI-165: A player is offered at most 136 actions effects let them take at a later time

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Won't fix: beyond practical scale | engine (`crates/cantrip-rules/src/special.rs`, `player_special_action_options`) | 2026-11-14, Guardian Angel |

**Notes.** An action an effect lets a player take at a later time (CR 116.2c, `EffectKind::PlayerSpecialAction`) is offered
as an `ActivateAbility` option numbered `PLAYER_SPECIAL_ACTION + n`, below `PLAYER_SPECIAL_ACTION_END`: 136 of them. A player
with more such effects at once is offered the first 136, and the later ones not at all - never another effect's action.
Each is one Guardian Angel or Channel (or a copy of one) resolved this turn, since the effect lasts until end of turn (a
Channel's is offered in the mana-ability windows, under the same numbering): 137 in a turn, by hand on a clock, is out of
reach.

**Scenarios.** None: no game played by hand reaches it.

### KI-164: An X paid in mana is announced at most about two billion

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Won't fix: beyond practical scale | engine (`crates/cantrip-rules/src/cast/announce.rs`, `most_x`) | 2026-11-14, review of PR #3021 (Balduvian Hydra) |

**Notes.** Where nothing else bounds it, an X paid in mana (a spell's, an activation's, a morph or disguise cost's, or
one chosen as it is paid while a spell or ability resolves, "you may pay {X}"), a multikicker's count and a "{1} less for each" sacrifice count are announced up to `i32::MAX` less the rest of the cost's
mana value, divided by the mana each X adds: 2,147,483,646 for Fireball, half that for an {X}{X}. A larger X is not
offered. The bound keeps the total within the announcement's signed controls on the wire and leaves a `ManaCost`'s 32 bits
as much room again for whatever raises the cost later, so the arithmetic on it stays plain. Play cannot reach it: an X
past it needs more than two billion mana in a pool, made by hand on a clock. The bots step to no more than 1000
(`AutoPlay.MostStepped`), where the advice cannot bound what some mana makes.

### KI-163: A choose question offering one card drops its rule's words from the caption

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | client (`dotnet/src/Cantrip.Client/CardChoicePresentation.cs`) | 2026-11-14, reviewing Camouflage (#1011) |

**Notes.** A `Purpose::Choose` question whose selection rule has words reads, with two or more cards offered, "Camouflage:
choose up to N creatures you control to put in the next pile". With exactly one card offered, the caption code near line 130
drops the rule's words and reads "Camouflage: choose up to a creature", which is not false but no longer says what the choice
is for. Camouflage meets it whenever only one creature still has room for a pile (a defender with one creature), and it
affects every `Choose` question with words and one card offered. A fix keeps the rule's words in the one-card caption.
Display only.

### KI-162: The client shows no duration for an effect that changes a land's types

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | client | 2026-11-14, reviewing Orcish Farmer (PR #3010) |

**Notes.** The host's per-permanent effect list (`crates/cantrip-host/src/view.rs`, the `EffectKind` match around lines
1650-1756) skips `EffectKind::SetLandType` (`_ => continue`), so a land made a Swamp by Orcish Farmer, or another basic land
type by Vision Charm or Phantasmal Terrain-style effects with a duration, shows its new type in its characteristics but no
line saying how long that lasts ("until its controller's next untap step", "until end of turn"). `until_text` already words
every duration; a fix lists `SetLandType` effects with it.

**Scenarios.** None yet; Orcish Farmer's and Vision Charm's are the cards that reach it.

### KI-160: A granted replicate cost is announced at most tens of millions of times

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Won't fix: beyond practical scale | engine (`crates/cantrip-rules/src/cast/announce.rs`, `repeatable_payments`) | 2026-11-12, review of PR #2855 |

**Notes.** A cost a spell may pay any number of times (CR 702.56a: the replicate Hugh, First of Many gives) is announced
as a count up to `u32::MAX / 64` divided by the largest number of any one symbol in a single payment - 33,554,431 payments
of {2}{U} - so that the total of every instance (an object has at most 32 abilities) and the spell's own cost stays a
number a `ManaCost` holds. A count past it is not offered. Play cannot reach it: each payment of {2}{U} is three mana, so the
bound is a hundred million mana in a pool, made by hand on a clock (Grim Monolith untapped by Power Artifact makes one
mana a loop).

**Scenarios.** None: `repeated_option_tests::a_repeated_cost_may_be_paid_as_many_times_as_the_caster_can_pay` checks the
count is offered past a million.

### KI-159: A scenario's `Spend:` that no payment asks about is ignored

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Open | harness | 2026-11-05, fixing the choice between two restricted kinds of one type of mana |

**Notes.** `cantrip_engine::pay::auto_pay` only reads a line's `Spend:` when the payment offers `AssignMana`. A payment the pool
pays one way asks nothing, so what the line said is dropped without a word, and the scenario goes on with whatever the engine
spent. That is how a `Spend:` naming a restricted kind passed unheard until a later check on the mana said otherwise. A fix
fails the line when a cast or activation ends with `Spend:` unread (in `cantrip-script`'s `Run::intend`, where the next priority
drops `casting` and `assisting`). Tried on 2026-11-05, that check failed 49 of the corpus's 16,943 scenarios, each with a
`Spend:` its payment never asked about: the echo-paid-exactly scenarios, the restricted-mana pages (Flamebraider, Sunken
Citadel, Ronin Shadow Stalker, Maelstrom of the Spirit Dragon), and others. Several are `# Browser` scenarios whose `Spend:`
may still drive a click on the page, so each needs looking at - dropped where it says nothing, kept and the check taught why
where the browser reads it - before the check can go in.

**Scenarios.** Any `Spend:` on a payment with one way shows it; `acridian-echo-paid-exactly` is one.

### KI-150: Text changes are interned for at most 4,294,967,295 distinct lists in a process

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Won't fix: beyond practical scale | engine (`crates/cantrip-state/src/vocab.rs`, `Words`) | 2026-11-01, review of `Words` |

**Notes.** An object's text changes (`Words`, CR 612) are every change it has, in order: the first four in the value
itself, and those past four as a `u32` naming an interned list, one entry for each distinct such list the process has
ever made, never freed. Past 2^32 - 1 entries a further change is not kept (the words stay as they were). Play cannot
reach it: an entry is a list of at least one change and its key, so 2^32 of them take hundreds of gigabytes of memory,
which no server or bot process holds; a game makes an entry only for a fifth or later text-changing effect on one object
with a list not yet seen, which no real game has more than a handful of, and one for each list of changes a choice made in
turn is recorded in (`WordsKey`: the words of the text offering an option, `ChoiceMade::Option`), a list no longer than
the changes on one object. Past the bound a key keeps the changes interned before it.

**Scenarios.** None: `vocab::tests::every_text_change_is_kept` keeps six changes on one object.

### KI-186: A triggered ability on the stack does not say which object it is about

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | client | 2026-12-13, review of Amulet of Vigor |

**Notes.** An ability that triggers on another object ("whenever a permanent you control enters tapped, untap it": Amulet of
Vigor, Charismatic Conqueror) is sent to the client with its source, its text and its targets (`describe_ability`,
`crates/cantrip-host/src/view.rs`), never with the object it triggered for. Two such triggers of one source look alike on the
stack and in the question that orders them (`OrderTriggers`, `prompt.rs`). Rules are unaffected; a fix sends the subject where
it is an object the player may see, and the client names it and points at it.

**Scenarios.**
- none needed (display only); `amulet-of-vigor-entering-tapped-itself-untaps-itself-and-what-enters-beside-it` shows two.

### KI-187: The proliferate question says "targets", though proliferating targets nothing

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | client, host | 2026-12-13, review of Unnatural Restoration |

**Notes.** `ops::proliferate` asks with `Purpose::Targets` (`crates/cantrip-rules/src/ops.rs`), so the host sends the question with
`targeted: true` (`prompt.rs`) and the client captions it "Any number of targets for ..." (`MainPage.Prompts.cs`). Proliferating
chooses permanents and players and targets none (CR 701.34a). Rules are unaffected: hexproof and shroud stop nothing there. The
client's fixture `choose-any-number` assumes `Targeted = false`, so it hides this. A fix asks with a purpose of its own and reads
the other places that use `Purpose::Targets` for a choice that isn't one (`ops.rs`, `settle.rs`, `loops.rs`).

**Scenarios.**
- none needed (display only).

### KI-149: No test reads a noncreature permanent's printed power and toughness off the wire

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | host (`crates/cantrip-host/src/view.rs`, `printed_box`) | 2026-11-01, review of the CR 208.3 change |

**Notes.** A noncreature permanent has no power or toughness (CR 208.3), so the host sends `Power`/`Toughness` null for
it and the card's printed box as `PrintedPower`/`PrintedToughness`, which the face draws (an uncrewed Vehicle's box).
Nothing checks that the host fills them: `printed_box` returning `None` always passes the whole suite (the tactical
tests set `PrintedPower` by hand). Rules are unaffected; a fix is a host or projection test of an uncrewed Vehicle's view.

**Scenarios.**
- none (a host view test, not a scenario).

### KI-148: A waiting "when [event]" delayed trigger is shown beside its controller's life, not on the object it watches

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | client | 2026-11-01, review of `DelayedWhen::WhenEvent` (earthbend's return) |

**Notes.** Earthbend's return is now a delayed triggered ability (CR 603.7, 701.66a) that watches the earthbent land.
The host view lists it beside its controller's life total, named for its source (Badgermole Cub, Dai Li
Indoctrination); nothing on the land shows that it will return, and the text does not say which land is watched. Rules
are unaffected; a fix shows the waiting ability on (or pointing at) its watched object.

**Scenarios.**
- none needed (display only); any earthbend scenario shows the state.

### KI-146: The booster draft's dragged-pick test once saw the pick fly from the pack

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Suspected | client | 2026-10-30, the in-person phone work, on origin/main |

**Notes.** `BoosterDraftTests.A_pick_is_double_clicked_from_the_pack_and_the_round_is_paired_once_decks_are_in` failed
once at "The dragged pick flew from ..., not from where it was let go": the card dragged out of the pack onto the pool
flew into its column from somewhere other than the drop point. It has passed in four runs since (2026-10-30), alone and
beside the other draft tests, so it is timing. The likeliest path is in `MainPage.Event.cs`/`MainPage.Pool.cs`: the
pool lays a card dragged in where it was put and tosses it from `_pickInto.From` only when the pool that holds it comes
while `_pickInto` is still set; a booster `DraftMessage` that reaches the page between the drop and the pick's answer
(a pack passed by a bot, `_packSentFor != draft.Decision`) unparks the pick, and if the next view no longer pairs the
handle with `_pickInto` the card is laid by default and flies from its place in the pack. Needs a failing run's
`TestResults\web\BoosterDraftTests` pictures and trace to confirm; a fake clock for the bots' picks would make it
reproducible.

**Scenarios.** None: the browser test named above.

### KI-114: The web client cannot name colorless mana for a sacrificed land that could also produce a color

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | client | 2026-10-21, moved from `docs/engine-design.md`'s known gaps |

**Notes.** Squandered Resources adds a type the land it sacrifices could produce (CR 106.7). The page offers {C} only where
colorless is the land's only type (`CardActions.ChoosesColorless`); a land that could produce {C} and a color is offered
its colors alone. No one is stuck: the ability is offered, as a mana ability is, and its other types answer it. Choosing
which kind of counter to remove (`Label::Counter`, Glen Elendra Guardian) is a modes question the page's modes dock answers,
and turning a face-down permanent face up is a card action it offers (`MainPage.Prompts.cs`, `TurnFaceUp`).

**Scenarios.** None.

### KI-3: Engine paths no scenario runs

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Fix queued | engine | 2026-10-15/16, fixes in the U-B-R-G Prowess run and the known-bug fixes |

**Notes.** Code written for every card the rule describes, where no implemented card reaches it yet. Each is a
candidate bug until something runs it; when a card that reaches one is implemented, its scenarios cover the path and
the line goes. So does a line whose path a Rust test drives through the real engine with test cards (the tests under
`crates/cantrip-script/tests`, `real_cards` among them with every card the engine has, and the rules crate's own), where
no printed card can reach it.

| Path | Covered instead by | Why no scenario |
| --- | --- | --- |
| A fused split spell no longer allowed once its proposal is complete (CR 601.6: `cast::cast` asks `CardDef::spell_rules` again of the spell on the stack), its mana value the sum of its halves' | the check before the cast (every Gaddock Teeg scenario); a back face cast transformed, whose spell has its front face's mana value (CR 712.6b), in a Rust test (`transformed_cast_tests.rs`) | Fuse is built (Turn // Burn): a scenario casting it fused under Gaddock Teeg-style rule now covers this, queued. |

**Scenarios.** None, by definition.

### KI-35: The tactical bot counts no summoning-sick creature as a mana source under Shang-Chi

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Open | client | 2026-10-16, review of Shang-Chi, Master of Kung Fu |

**Notes.** Under Shang-Chi, Master of Kung Fu ("You may activate abilities of creatures you control as though those creatures
had haste", CR 302.6; `CardDef::activate_as_though_haste`) the engine offers the {T} mana abilities of creatures that came
this turn, Shang-Chi's own among them, but the tactical bot's mana planning
(`dotnet/src/Cantrip.Client/Tactics/TacticalPlay.Priority.cs`, the source counts that skip `SummoningSick` creatures) leaves
them out, so it plans with less mana than it has. The view has no word for the permission; a fix counts a sick creature as
a source when the actions offered for it include a mana ability, or the view says its {T} abilities may be activated.

**Scenarios.** none: a bot's plan is not scenario'd. Shang-Chi's scenarios show the engine side.

### KI-49: The tactical bot does not know infect or poison

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Open | client | 2026-10-17, review of Inkmoth Nexus |

**Notes.** The engine is right: damage from a source with infect is -1/-1 counters to a creature and poison counters to a
player (CR 702.90b-c, 120.3b, 120.3d), and ten poison counters lose the game (CR 704.5c). The tactical bot
(`dotnet/src/Cantrip.Client/Tactics`) has no notion of either: `CardReading.cs` passes "infect" over as a keyword it does
not know, and nothing in the bot reads a player's poison counters, so it scores an infect creature's damage (Inkmoth
Nexus, Blightsteel Colossus) as life lost, races and blocks as if it were, and does not see a player near ten poison. A fix
reads infect into `Keywords` and gives the bot's damage and race arithmetic a poison clock beside the life one. The web
client shows poison on the player rail and the language-model client in its text, so a person and the model are not
affected.

**Scenarios.** none: a bot's judgement is not a rules outcome; a bot-lab duel with infect decks would show it.

### KI-57: The tactical bot does not know islandwalk

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Open | client | 2026-10-17, adding Lord of Atlantis |

**Notes.** The engine is right: a creature with islandwalk can't be blocked while the defending player controls an Island
(CR 702.14c, `turn::can_block`), and the blockers question offers only the pairs the rules allow, which the bots follow. The
tactical bot's own combat arithmetic (`dotnet/src/Cantrip.Client/Tactics`, `Unit.CouldBlock` and `Exposure`) reads no
landwalk: `CardReading.cs` passes "Islandwalk" over, and a unit knows nothing of the defending player's lands, so the bot
plans its attacks as if an islandwalker could be blocked by an opponent with an Island, and counts its own blockers against
one. A fix reads islandwalk into `Keywords` and makes a landwalker unblockable in the bot's planning when the defending
seat controls a land of its type. The web client shows the keyword on the card, and the language-model client reads it.

**Scenarios.** none: a bot's judgement is not a rules outcome.

### KI-71: The tactical bot's combat planning ignores bands

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Open | client | 2026-10-17, review of banding |

**Notes.** The engine is right (CR 702.22h-k). The tactical bot's blocks and attacks (`TacticalPlay.Combat.cs`, `Combat`) are
judged pair by pair: it does not know that blocking one member of a band blocks all of it, nor that the opponent divides its
blocker's damage among the band (702.22k) or its attacker's damage among banding blockers (702.22j). Its band choice and the
divisions it makes are on purpose (`TacticalPlay.Choices.cs`, the engine's sparing suggestion).

**Scenarios.** none: a bot's judgement is not a rules outcome.

### KI-78: The tactical bot attacks a player whom protection keeps from being dealt damage

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Open | client | 2026-10-18, Absolute Virtue |

**Notes.** The engine is right: damage from an opponent's sources to a player with protection from them, or from everything,
is prevented (CR 702.16e, 702.16j, 702.16k: Absolute Virtue, Teferi's Protection, The One Ring), and the host tells both seats
("They have protection from Bot1."). Targeting is the engine's, so the bot never aims a spell at such a player. But its attack
planning (`TacticalPlay.Combat.cs`, `Combat`) scores the damage an unblocked attacker would deal that player as life lost, so it
may attack into a protected player for nothing and leave itself open. A fix tells the bot, in the view, whom each player is
protected from (a field on `PlayerSummaryView` rather than the text), and has the attack plan count no damage to them.

**Scenarios.** none yet.

### KI-98: A station permanent lists its reached striation's keyword again, as granted

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | client / host | 2026-10-20, Wurmwall Sweeper's browser scenario (KI-25) |

**Notes.** A wrong display of a right game state. A station card's striation abilities (CR 722.2a) are its own static
abilities, which give the permanent the keyword while it has the charge counters (`station::charged`,
`statics::have_flying`). The host's `ability_changes` counts every keyword the permanent has and its card definition does
not as granted, so Wurmwall Sweeper at four or more charge counters reads "... / 4+ | Flying | 2/2 / Flying": the
striation's flying said a second time, as though another effect gave it. A fix leaves out of `granted_abilities` what the
permanent's own reached striation prints.

**Scenarios.** `wurmwall-sweeper-shows-its-striation-power-and-toughness-in-the-browser` (browser) checks the face in hand and
below the threshold only, for this reason.

### KI-101: A player out of a game that goes on sees it a step late

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | host / client | 2026-10-21, a player out of time in a game of four (`TableClockTests`) |

**Notes.** A wrong display of a right game state. When a player of a game of more than two leaves it - their clock ran out
(`GameSession.TimeOut`), or they lost - the game goes on for the rest (CR 800.4a), but that player's own page is told only
once the run being played is published: the host shows a run in progress to its answering seat alone, and every other seat
keeps the position from before it (`session.rs`, `view_for`). Until then the page shows the player still in, and its last
question; `GameClient` drops the question once its own view shows it out. The server judges who is still in from every
seat's view and its own leaves, so the rules are unaffected (`GameSession.InGame`, `TimeOutTests`). A fix sends a seat that
has left its own view at once, as the answering seat's is.

**Scenarios.** None; `TableClockTests.In_a_game_of_four_a_player_out_of_time_leaves_and_the_others_play_on` answers the others'
questions until the departed seat is told.

### KI-108: What looks payable is over-guessed where a mana ability's yield is unknown or its cost is shared

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | engine | 2026-10-21, review of the exact payability check |

**Notes.** Every play the rules let be begun is offered whatever it costs (the owner's decision of 2026-12-14,
`docs/engine-design.md`, "Payments as parts"), and a naive guess off the offer path says how payable it looks (`advice::looks_payable`), which gates nothing: a play that looks
payable, or can't be told, and then can't be paid is tried and taken back (CR 734.1), so no game state is wrong. What follows
is where that guess says payable (or unsure) of a cost that can't be paid: it lights up what the client shows and what the
bots try, nothing else; "offered" and "counts as payable" below mean the guess says so. A mana ability whose yield is not stated (Sunken Ruins, X costs, Phyrexian or {2/W} symbols in its cost) makes
every cost count as payable. Life and energy that several mana abilities would share are judged for each alone: three
Mana Confluences at 1 or 2 life count as three mana, so Raffine is offered. So is a permanent sacrificed by a mana ability
whose cost is more than that one sacrifice - {T}, mana, or more than one permanent ("{T}, Sacrifice a creature: Add ...",
Phyrexian Tower): it is not shared with the permanent's own uses; and where such a cost sacrifices more than one, the
triggered mana their sacrifice brings (Crime Novelist's) is counted for each as the most any one could bring
(`mana::available::sacrificed_alternatives`). One sacrificed by an ability whose cost is that sacrifice alone (Ashnod's Altar, Krark-Clan
Ironworks, Skirk Prospector) is: sacrificed once, for its own mana or to one of them, and tapped first if it may be
(`mana::available::source_units`). And the search's time budget
falls back to offering the cast where the mana is hard to judge (about 1 ms of search: several Caverns of Souls and
Chromatic Stars under two Mana Flares with a Black Lotus), as the walk over the target announcements a cost change could
read does past `ANNOUNCEMENT_BUDGET` (`some_cast`): only where a cost change tells apart the candidates of a slot of many
targets among more than a dozen (one that reads each target, as "{1} less for each target you control" does), since
candidates no change tells apart are judged by how many of them there are (Fireball). A kicker's
or optional cost's parts other than mana are left out of that judgment, which may offer a kicked announcement whose
life or other cost then can't be paid. The permanents a cast's or activation's own cost taps - an alternative cost's
(Sephara's fliers), an additional cost's (Fear of Exposure's), an ability's ("{1}, {T}, Tap another untapped creature you
control") - are kept for it out of what pays its mana (`mana::available::Claim`), one use each, and the creature a harmonize
cost taps to reduce it is judged apart from the mana it could make (`way_covered`: the cast looks payable with no creature
tapped, or with one tapped and its mana gone; `the_creature_harmonize_taps_is_not_also_mana_in_what_looks_payable`); but not:
the permanents a cost sacrifices or returns (each judged apart from the mana, as before), a tap of X permanents, and an
optional cost's taps (conspire's question is asked when its creatures are there, not whether they
and the mana could both be paid). Each of those may still offer a payment that then fails.

What a cost takes of what is only there, or only is what it asks for, once the mana abilities have been activated (Natural
Order's green creature under Pinnacle Starcage) is not worked out: no board after a mana ability's activation is made. Wherever
a mana ability that can still be activated could change what the cost hangs on - take a permanent, tap one where taps are read,
change a permanent, life or cards that something reads (`mana::unsure::may_change_by_then`) - the guess is unsure; a creature
that is sacrificed for the mana may count for the cost too, and a cast that comes to no mana at all, and so has no mana
abilities before it, is guessed as one that does.

A permanent that lets a cost be paid (mana spent as though it were of any color, a symbol paid with life, convoke given to spells)
counts as there beside the mana of its own sacrifice, which takes it away before the cost is paid: the artifact that says so under
Krark-Clan Ironworks is offered as both.

What a permanent taken for mana lets be made by leaving (Collector Ouphe's ban, Pinnacle Starcage's Sol Ring) is not worked out
either: where a mana ability that can be activated could take a permanent that may hold mana back or lend some from the graveyard
(`mana::unsure::may_free`), every cost counts as payable, unsure. Two abilities with {T} that each exile a graveyard card (two Molt
Tenders) may share the one card. A
card that an ability takes as its whole cost (Skirge Familiar's discard, Cadaverous Bloom, Titans' Nest) is taken once by one of
them, but not kept apart from one whose cost is more than that card (Bog Witch, Overeager Apprentice, Molt Tender), nor is it, or a
card in the player's hand that makes mana (Elvish Spirit Guide), from what the cost itself discards, exiles or delves away; what is
made of a card discarded or a permanent sacrificed for an ability with mana in its cost (Bog Witch) is counted though that mana may not
be there; and beside an ability that takes cards, one that mills or draws one (Millikin) leaves every cost payable. And a spell with assist (Charging Binox, Magma Hellion) is offered as if each card in another
player's hand made one mana for it, since any of them may (a Spirit Guide) and the offer must not tell which (CR 400.2); and
whatever it costs, where that player could sacrifice a face-down permanent for mana, or one whose leaving brings back a card in
exile face down, since what it is may matter (a Necrotic Ooze beside it) and the offer must not tell. A permanent that player controls
by one they sacrifice (Control Magic, to Krark-Clan Ironworks under Mycosynth Lattice) counts as both players' to make mana with. And
delve counts each card a mana ability could put into the graveyard, though only one of them could go (a Phyrexian Tower with two
creatures), and as paying all the generic mana beside one whose effect is the card's own (Gemstone Mine's), which could put anything
there (`mana_feed`).

The filter lands now share this unstated yield: `lands::filter_two` (Sunken Ruins, Mystic Gate, Fetid Heath, Cascade
Bluffs, Fire-Lit Thicket, Flooded Grove, Graven Cairns, Rugged Prairie, Twilight Mire, Wooded Bastion) and Cascading
Cataracts' {5} ability set no `yields_any`, so each counts every cost as payable while it is untapped. A plain
`yields_any(2)` would misdescribe the {X}{X}/{X}{Y}/{Y}{Y} choice, so a fix needs a yield the payability check can read
for a choice of colour pairs. The review of PR #564 saw it at its sharpest: Mystic Gate's filter edited to cost `{W/U}`
without {T} was offered with only a Swamp and the Gate on the battlefield, though nothing there could pay {W/U} - the
unknown yield counted the filter as able to pay its own cost.

A static ability that lets colored symbols be paid with life (K'rrik, Son of Yawgmoth's, `More::symbol_life`) is judged
with the most life the player could pay for what the cost is for (a ban's included: none under Yasharn), unless a mana
ability they could activate in the window may take a permanent off the battlefield or does more than its listing says
(Phyrexian Altar, `SymbolBudget`'s `leaves`): then a ban or a life total that can't change (Platinum Emperion) is not
counted, whether or not that permanent is what imposes it, and a cost payable only with that life is offered though the
ban may stay (Yasharn with an Altar and nothing to sacrifice but other creatures). So is a cast or activation one of
whose costs takes a permanent (`Available::covers_taking`), whichever permanent that is: the card's own additional, optional
and kicker costs (Village Rites' sacrifice, `spell_takes_a_permanent`), the way it is cast by (Crabomination's emerge), an
alternative cost or way another object gives or what a permission adds (web-slinging, Exploration Broodship; the cast's
`taking`), an additional cost a static ability applies (Drought, `imposed_takes`), an ability's own cost and ways of paying
it (`activation_takes_a_permanent`); and wherever some static ability applies an additional cost to mana abilities
(`imposed_any`). And the choice of which symbols are paid
with life is asked before every mana abilities' window with every symbol reached choosable, whatever life may be paid then
(`announce_symbol_life`; its advice never counts more than may be paid then). Both are refused as the life is paid
(`pay_mana_used`'s `rest_payable`) and the action taken back whole, as
`krrik-son-of-yawgmoth-pays-life-once-phyrexian-altar-sacrifices-its-own-platinum-emperion-in-the-mana-window` shows. The
life is also judged beside, not
after, the life the same cost's Phyrexian symbols and life parts take, so a cost whose life together exceeds the life
total may be offered; and an activation's budget is the larger of a mana ability's and another ability's, so under Karn's
Sylex an ability that isn't a mana ability may be offered with its {B} to be paid with life. Taking that life off first
would under-offer instead: a Phyrexian symbol of another color paid with life may be the one better paid with mana. The
payment itself is exact (`announce_symbol_life`). And a mana ability whose own mana cost has a symbol such an ability
reaches (a {B}, a {W/B}) is not judged, as one with a Phyrexian or {2/W} symbol is not (`available_judged`): with it on the
battlefield every cost counts as payable. Judging it exactly would mean the search spending life beside mana for each mana
ability it activates, the life shared with the cost's own; today's filter lands that have such a cost (Fetid Heath, Graven
Cairns, Twilight Mire, Sunken Ruins) already count every cost as payable for their unstated yield (above).

Life a cost pays - a Phyrexian symbol's 2, a printed "Pay N life" - is judged as it is paid, after the mana abilities'
window and the cost's other parts (CR 601.2g-h), and the offer judges it as an upper bound, so these are offered and then
refused as the life is paid, the action taken back whole (display only):
- Where the life that may be paid now falls short, a Phyrexian symbol is counted payable with the life it could have by
  then (`life_by_payment`), and a printed life cost likewise (`life_payable_fed`): the first, and the life a mana ability or
  Channel's action costs (`available_judged`), unbounded where a mana ability the payer could activate may gain them life
  (`mana_may_gain_life`). So beside The Great Henge any amount of life counts as payable: how much is gained is not told, since
  a gain may grow while the cost is paid (Phial of Galadriel doubles it at 5 or less life). And so does it beside a mana
  ability that only does more than its listing says (a pain land's damage) and another that takes a permanent - Treasonous
  Ogre, a pain land and a Treasure - since a permanent that leaves may return what it had exiled (CR 610.3); and beside one
  whose effect meets a card hidden from the payer, or a chance, which the offer must not tell of (`advised_productions`).
  The second is unbounded where one of them does more than its listing says (`ManaFeed::opaque`). And no ban or life total that
  can't change is counted where one of those mana abilities does, or where their costs or the cost's own takes a
  permanent off the battlefield (`ManaFeed::leaves`, `takes_a_permanent`) - whether or not that permanent is what imposes
  it (Yasharn with Phyrexian Altar and only other creatures to sacrifice; Flooded Strand's own sacrifice under Platinum
  Emperion). A life total a resolved effect keeps from changing for a time (`life_fixed`: Teferi's Protection), which
  nothing in the window ends, counts as no life at all, exactly. Where one part of a cost is judged alone
  (`can_pay_other_judged`: a spell's additional cost, an ability's cost totalled with a way of paying it, whose total keeps
  no permanents), what the rest may take is counted as it might be: for a spell, every way it could be cast by and every
  alternative cost, way or permission another object gives (`granted_takes`); for an ability, every activated ability of
  its source whose cost names a choice among ways of paying it (`ActivatedDef::cost_choice`); and any additional cost a static
  ability applies (`imposed_any`). The X a spell may announce is judged with the way it is cast by (`StackItem::way`) and, as
  the spell records no other, every one another object gives.
- Every Phyrexian symbol may be announced for life before a mana abilities' window, whatever life may be paid then
  (`announce_life_for`; its advice never counts more than may be paid then), so at 1 life, or under Yasharn, the choice is
  still asked (not under `life_fixed`). A cost paid as a spell resolves, whose window is over, is announced within the life left.
The lines are `dismember-under-its-casters-own-platinum-emperion-pays-its-life-once-phyrexian-altar-sacrifices-it`,
`dismember-at-3-life-pays-4-once-the-great-henge-gains-2-in-the-mana-window`,
`mondrak-under-its-own-platinum-emperion-pays-its-life-once-the-emperion-is-sacrificed-for-the-ability-first` and
`greed-under-its-controllers-own-platinum-emperion-pays-its-life-once-phyrexian-altar-sacrifices-it`, each with a line
refused and taken back.

**Scenarios.** None yet.

### KI-116: A resolution's "unless pays" question shows only the mana and life parts of its cost

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | client | 2026-10-21, KI-113's fix (resolution costs with any part) |

**Notes.** A wrong display of a right game state. The engine now pays every part of a cost a resolving spell or ability
asks for (`pay_during_resolution`, KI-113's fix): permanents, discard, exile, counters, behold and the rest. But the
client's `{cost}` text in the `UnlessPays` question is built from the mana and life parts alone (`Messages.cs`,
`CostText`), so a card whose cost has other parts must spell them out in its own question text. The prompt now sends the parts
that are rules of their own (`UnlessPays::parts`: collect evidence), and the client writes them; every other part
is sent once it is one too, with its family (`docs/engine-design.md`, "Payments as parts").

Spelling a part out in the card's own text also fixes its wording: Mold Demon's "sacrifice two Swamps, or sacrifice
{subject}?" (`mold_demon.rs`, PR #2597) still says Swamps after a text-changing effect makes its filter read Islands. The
engine asks for the right lands (`q.words`), only the caption is stale. The same fix covers it: a sacrifice part sent with
its noun, read through the card's words.

**Scenarios.** None yet. Mold Demon with Magical Hack (Swamp to Island) shows it.

### KI-117: A search's world keeps what the real game did with hidden cards it cannot resample

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Open | harness | 2026-10-18, building `cantrip_ai::determinize` |

**Notes.** `determinize` (`crates/cantrip-ai/src/worlds.rs`, docs/ai-player-plan.md "Worlds") deals the hidden cards of a
fork again, without journalling, and asks the waiting question again (`Game::ask_again`). Some facts of the real game stay
in the world, and a seat's search could read them:
- **Which hidden object an event named.** If the opponent discards a card, the history says whether it was the card just
  drawn or one it had kept (two different objects). The world keeps that object, with a new card. Two real games that
  differ only there make different worlds. The redaction test skips dealing a world for such a pair ("histories apart":
  10 positions of 176 pairs, `accumulate-wisdom` among them). A fix renumbers the seat's unseen hand objects too, or
  deals the hidden objects as a set.
- In hidden mode, the cards that began outside the game (sideboards) stay what they are when the prior has no list for
  them.
- A face-down object (morph, manifest) may be rebound to a card that could not have been face down that way.
- A staged question (`Game::ask_then`, Duress's choice) is not asked again, so its options are those of the real cards.
  So are the runs of the lower frames, and the answers `ask_again` replays may not fit the new cards.
- What the opponent has looked at in its library (Ponder) is not kept as a constraint. The seat does not know it either,
  but the opponent's play in the world assumes a library it never looked at.
- A creature type the opponent chose in secret (`Kept::SecretSubtype`, A Killer Among Us) stays the real one, so the seat's
  search plays against the choice it was never shown. Dealing it again needs the types that were offered kept with it (one
  of Human, Merfolk or Goblin, not any type), as `forget_companion_to_reveal` deals a hidden companion. Every host view hides
  it; only the search reads it.
- `loop_watch` keeps the hashes of the real positions, so a world catches only loops that begin after the fork.
- Dead rows the seat never saw keep their real timestamps. On live objects, a timestamp whose move an event
  recorded is kept, and an unrecorded one becomes 0.
- Under `CANTRIP_VERIFY`, the pool sizes are asserted. An object from a library that went to a zone no seat sees (Gone)
  would make that assert fire. Whether any card in content does that has not been checked.

**Scenarios.** none: these are properties of a search's world, checked by `crates/cantrip-ai/tests/redaction.rs`.


### KI-118: A fix agent's report can be empty or claim work its commit does not hold

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Open | tooling (agents) | 2026-10-22, reviewing the card pull requests #547-#564 (`review-card-pr`) |

**Notes.** The Sonnet agents that apply review fixes (`review-card-pr` step 3, `coordinator.md` step 2) do not always
report what they did. Twice (Sulfurous Springs, PR #553; Underground River, PR #554) the final report was the single word
"placeholder", though the commit was right and the issue log written - the second time after the prompt asked for "the
actual report, not a placeholder". Once (Hunter's Axe, PR #547) the report said the content JSON's reminder text was
fixed and the commit held only the scenario changes; the re-review caught it, and the agent then made the edit. Nothing
wrong landed: the coordinator read each commit (`git show --stat`, the diff, `git status --short`, the issue log) before
landing. A fix makes that check part of the procedure rather than the coordinator's habit: `review-card-pr` and
`coordinator.md` say to verify every fix commit's contents against the findings before the re-review and the landing,
whatever the report says - and find why the hand-back carries "placeholder" (the agent's final message, or the harness).

**Scenarios.** None: a property of the agent workflow, not of the engine.

### KI-119: A triggered ability's text in a card file is not always its Oracle text

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | cards | 2026-10-22, writing the CR 603.10 look-back change |

**Notes.** The text a card file gives a triggered ability (what the client shows on the stack and in prompts) differs
from the card's Oracle text for 159 abilities: an old self-reference instead of "this creature", one Oracle sentence
split into two abilities ("When X enters or dies"), modal bullets flattened into a line, reminder text, and granted or
delayed abilities' texts. Look-back now reads "from anywhere", "leaves a graveyard" and losing control (or an opponent
gaining control "from you") from that text (CR 603.6c, 603.10a, 603.10d); `crates/cantrip-cards/tests/zone_words_match_oracle.rs` holds those words to the Oracle text, so the rules
are safe. Whether a waiting delayed ability or granted effect refers to its own source (CR 609.7a) is read from its text
too, and `crates/cantrip-cards/tests/waiting_texts_match_oracle.rs` already holds every delayed ability's and granted
replacement and prevention effect's text to a passage of its card's Oracle text. A fix makes every other ability's text a
sentence or clause of its card's Oracle text and tightens the zone-words test to say so.

**Scenarios.** None: display text.

### KI-121: The host never marks a kicker {X} as variable

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | host, client | 2026-10-22, building "X can't be 0" (CR 107.3a) |

**Notes.** `PayCostsPrompt.variable_kicker` (`crates/cantrip-host/src/protocol.rs`) is never set, so it is always
false. The web client reads it for a kicker {X} (`Announcement.TotalAt`, the stepper's labels in
`MainPage.Prompts.cs`), so Thieving Skydiver's kicker is shown as a fixed kicker: its totals and button captions are
likely wrong. The engine's announcement itself is right; what is paid and put on the stack does not change.

**Scenarios.** None: display.

### KI-122: A declaration taken back for an enlisted creature tapped for mana says nothing

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | client | 2026-10-22, reviewing optional costs to attack (CR 508.1g-j) |

**Notes.** While the mana costs to attack are paid (CR 508.1i), the payment offers the mana abilities of a creature
chosen to be enlisted. Using one is legal and makes the declaration illegal, so the engine takes it back and asks for
attackers again (CR 508.1, 734.1) - correctly, but the page starts the declaration over without saying why. The page
should say the enlisted creature was tapped.

**Scenarios.** None: display.

### KI-124: What a permanent could produce is judged for at most 4,096 answers to its ability's questions

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Won't fix: beyond practical scale | engine | 2026-10-22, review of the CR 106.7 effect-decided yields; brought up to date 2026-11-10, review of PR #2649 |

**Notes.** The types a permanent could produce (CR 106.7, `mana::yields::producible_types`) count an ability whose mana is its
own effect's - a mana ability's, or a stack ability's that produces mana (Deathrite Shaman, Lotus Cobra's landfall,
Quintorius Kand's -6) - by running the effect on a copy of the position for every answer that can make a difference to
it (`effect_productions`): each color the activation may name, each set of targets for a slot, each set of cards, each
set (or, where one may repeat, multiset) of modes, each multiset of "N mana in any combination of colors", each "you
may", number or player, and each outcome of a die, coin or random pick. Past 4,096 runs of one ability, or a question
with more answers than the runs left, the rest is not tried: what the runs found stands, with what the ability lists
(never a type it could not produce), and with `CANTRIP_VERIFY` it panics naming the card, so a scenario reaching it fails.
So do a question kind it does not try, an X no target bounds on an ability that does not declare X its mana amount, and
a counted cost other than X - none of which any implemented card asks of this query (every card's ability, judged on a
board of lands, creatures and cards in every zone, under Ritual of Subdual and under Damping Sphere, reaches none). An
announced X in any combination of colors (Wizard's Rockets' recipe) is judged without trying amounts: one mana and two
of each color, and each threshold of a fixed-output replacement (Damping Sphere), through the replacement effects.

"Could produce" is asked of lands (Exotic Orchard, Squandered Resources' sacrifice): no printed land comes near the
bound - the most is Cascading Cataracts' five mana in any combination of five colors, 126 runs. Past it takes a
permanent with a many-answered ability made a land: Quintorius Kand's "exile any number of target cards from your
graveyard" with twelve or more cards there (2^12 sets), on a Quintorius that Mycosynth Lattice, March of the Machines and
an effect that makes creatures Forests (Life and Limb with its creature made a Saproling) have made a land, while an
opponent asks. Even then the first sets tried find the {R} it would add.

**Scenarios.** `exotic-orchard-asks-what-wizards-rockets-made-a-land-could-produce-under-deep-water` (the replacement
path that once panicked); the bound itself in `mana_producible_tests::an_ability_with_too_many_answers_is_judged_in_bounded_time`.

### KI-129: A cost holds at most four parts

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Won't fix: beyond practical scale | engine (`cantrip_api::pay::PayParts::MOST`, `Cost::and`, `Cost::try_and`; `cantrip_rules`' `add_extra_totals`) | 2026-10-24, review of the CR 701.9c discard costs; 2026-12-15, payments 4b |

**Notes.** A cost keeps what it asks besides mana as parts (`docs/engine-design.md`, "Payments as parts"), four at most (`PayParts::MOST`). Two
parts that say only how many they take add into one ("discard a card" and escalate's "discard a card" are "discard two
cards"); a filtered one ("discard a land card", retrace's, CR 702.81a), a part of another kind, each takes its own place.
Where costs are joined past four the join is no cost: `Cost::try_and` says `None`, and `Cost::and` gives a cost marked
`overflowed`, which the payment refuses (`pay_scheduled_costs`). A cast or an activation whose costs can't be held together
(`add_extra_totals`: its additional costs, a permission's, a chosen one, an optional one, its kickers', escalate's, the cost
its targets define) is taken back, and the advice of a mode, a kicker or a way of paying judges it unpayable: never a
panic, and never paid or judged as less than it asks. A cost printed with more than four is marked `overflowed` as it is
built, and refused as any such join is.

Play cannot reach it. A printed cost has three parts at most (the fetch lands' "{T}, Pay 1 life, Sacrifice this land"; a
card's test holds every printed cost to four, `printed_costs_hold_their_parts`), and a join, permanents chosen apart (which
each cost keeps on its own), comes to three at most for every card implemented, cast every way any permission allows
(counted 2026-12-15, behold, forage, blight, craft and counters from among counted as the parts they become). The same test
proves it on the whole card table (`every_join_a_cast_or_an_activation_makes_holds_all_its_parts`): each card's additional cost
joined with what every permission in the table adds, escalate's, each of its ways of paying, its optional cost, its kicker's
(each paid once and paid again: multikicker, replicate and escalate pay one cost so many times, `Cost::times`, never one more
part for each) and the cost its targets define, and each activated ability's cost with each of its ways of paying it - more
than any game allows: two at most today, held to three. Splice onto Arcane adds mana alone (`CardDef::splice`), and a copy
pays no cost (CR 707.10).

**Scenarios.** None: no printed card reaches it. Unit tests: `costs_joined_past_what_a_cost_holds_are_refused_without_a_panic`
(`cantrip-api`), `a_cast_whose_costs_join_past_what_a_cost_holds_is_taken_back` and
`a_cost_joined_past_what_a_cost_holds_is_never_paid` (`cost_parts_tests`).

### KI-125: A mana ability's row can show what its ability lists, or the best of several outcomes, under replacement effects on its mana

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | host, client | 2026-10-22, building replacement effects on a tap for mana (CR 106.12b) |

**Notes.** The host's row for a mana ability (`prompt.rs`, `row_yield` over `replaced_mana_yields`) says what a tap would
produce once the replacement effects on its mana apply, where its `produces` and `produces_of_any_one_color` can say it:
fixed mana, and N of the color the activation names. Two cases they can't:
- the color named changes nothing the ability adds (Contamination's or Infernal Darkness's {B} for an any-color land): the
  activation must still name a color, and the client names one only while `ProducesOfAnyOneColor > 0`, so the row keeps
  what the ability lists ("1 of W/U/B/R/G");
- the order the player chooses the effects in gives different mana (Damping Sphere and Mana Reflection on Ancient Tomb:
  {C}{C} or {C}): the row shows the outcome with the most mana.

The engine is exact in both: the mana produced, the order asked (CR 616.1) and what the player has to pay with
(`available_without`) all go through the same effects. Only what the row says, and the client's auto-tapping hints that
read it (`AutoMana`, `AutoPlay`, the tactical bot), can be off. A fix is a protocol field for "the activation names a
color" apart from how much of it the ability adds, or the outcomes listed per color.

**Scenarios.** None: display. `prompt::row_yield_tests` shows which rows fall back.

### KI-130: An "unless pays" prompt's remaining hint lists a Phyrexian symbol under its color when any color may pay it

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | engine (display) | 2026-10-24, review of Oath of Nissa |

**Notes.** Whether an "unless pays" cost is offered as payable is right: `pay_during_resolution` asks
`spend_any_mana_for(.., SpendingFor::Other)` and `pool_pays` converts the cost to any color after its Phyrexian and {2/C}
symbols are announced (CR 609.4b, 118.12). But the prompt's `remaining` hint, the mana still owed that the client and bots
read, is built with `paid_with_any_color`, which leaves Phyrexian symbols alone, so under Mycosynth Lattice a {B/P} is still
listed as needing black. A fix converts the Phyrexian symbols' colored halves too when any color may pay them.

**Scenarios.** None: display.

### KI-131: Harmonize's tap-a-creature caption says "up to", or an exact amount, a little off in rare costs

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | engine (display) | 2026-10-24, review of Nature's Rhythm |

**Notes.** The reduction harmonize's tapped creature makes is right (its power off the total cost after X and increases,
before a minimum; CR 702.180a, 601.2f); only what its question (`cast::announce::announce_less`) shows can be imprecise. (1) A targeted harmonize spell
says "up to" whenever any cost changer is in play, though most changers don't read targets; `Watching` / `deltas_watched`
already knows which do. A spell with the Arcane subtype says "up to" with no splice card in hand. (2) It shows an exact
amount though the cost can still change when the harmonize cost has {2/C} symbols, a "{2} less for each card exiled"
reduction or a `Cost::less_each` sacrifice. No printed harmonize card reaches (2), and (1) is never
false, only less precise.

**Scenarios.** None: display. `HarmonizeTests` covers the X case.

### KI-139: The language-model client's Dack Fayden prompt runs words together

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | language-model client | 2026-10-25, PR #576 (Dack Fayden, Helping Hand) |

**Notes.** The ChoosePlayer prompt's new `subject` reads "...to gaincontrolof Llanowar Elves" in
`dotnet/src/Cantrip.Client.Llm/Decisions.cs` (~1581): the caption's words are joined without spaces. The web client's
caption is right. A fix builds the sentence with its spaces.

**Scenarios.** None: the language-model client has no scenario runner.

### KI-138: A cast menu row's cost reads the card where it is, not the spell it would be

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | host / client | 2026-10-25, review of the as-cast cost changes |

**Notes.** What the engine offers and what a cast is paid with read the spell the card would be on the stack (CR
601.3e, 601.2f). The menu's cost figures - `option_costs` and `cast_total`, read by
`crates/cantrip-host/src/prompt.rs` - still read the card where it is, so a reduction that applies only to the spell
(Herald's Horn with Arcane Adaptation, on an opponent's card you cast) shows the unreduced figure on the row. Goreclaw,
Terror of Qal Sisma with Psychosis Crawler reaches it: with four cards in the hand, the Crawler among them, the row says
{3} where the cast costs {5}, since the spell's power is 3. A fix reads those helpers through the same `AsSpell`
judgement.

**Scenarios.** `goreclaw-reads-the-power-a-creature-spell-has-on-the-stack-not-in-the-hand` plays that hand with four mana,
where the cast is rightly not offered; with five it is, and the row is wrong.

### KI-137: The host shows an attacker attacking nothing as attacking a player at seat 0

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | host / client | 2026-10-24, review of the CR 506.4c removal from combat |

**Notes.** A creature attacking a planeswalker or battle that is removed from combat goes on attacking nothing (CR
506.4c; `Attacker::target` is `Target::None`). `crates/cantrip-host/src/view.rs` (`combat`, ~857) sends it to the client
through its catch-all arm as `AttackTargetKindView::Player` with seat 0, so the client is told it attacks a player, at a
seat no player has. The game state is right; only the display is wrong. A fix adds a "nothing" kind to
`AttackTargetKindView` (and its C# mirror) and has the client draw the attacker as attacking nothing.

**Scenarios.** None: the engine's own tests (`removed_from_combat_tests.rs`) show the state; a host view test can pin it.

### KI-136: A choice listing an opponent's face-down permanent records it as shown to the chooser

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | engine (AI knowledge) | 2026-10-24, review of PR #565 |

**Notes.** When a `ChooseCards` or `ChooseTarget` request lists an opponent's face-down permanent, the engine records
`Event::Shown` for the chooser (`crates/cantrip-rules/src/lib.rs` ~1068-1072 and ~2327-2335), though `hidden_from` already
treats that permanent as hidden from them (CR 708.5): Liliana of the Veil's controller separating piles that include an
opponent's morphs "learns" them in the history. Only `cantrip-ai` (`knowledge.rs`, `worlds.rs`) reads `Shown`, and
nothing that plays a real game uses its search; the host and the client never read it. A fix leaves out of `shown`
whatever `hidden_from` hides from the chooser.

**Scenarios.** None: the history record only; a `cantrip-ai` redaction test can pin it.
### KI-135: A permanent keeps at most two names, objects or players its abilities chose

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Won't fix: beyond practical scale | engine | 2026-10-24, review of the chosen-choice links |

**Notes.** A card name, an object or a player chosen for a permanent by an ability of it is kept with the ability that
chose it (`cantrip_state::Choices`, CR 607.2d), one place for each such ability and kind of choice, `CHOSEN_KEPT` (two) in
all; the same ability choosing again replaces its own choice of that kind. A third choice is not kept, so the ability that
made it reads none: never another ability's. An ability is told apart by its text and how the permanent acquired it, so
the same card's ability given at two different times - two effects, two timestamps - is two abilities, each with its own
place, the earlier one's never read again once its effect has ended. Reaching it takes three such choices on one permanent
that stays the same object: a name chosen as it entered (Anointed Peacekeeper) and as abilities of it resolved (Petrified
Hamlet's, Medomai's Prophecy's), or Zenos yae Galvus's creature and Shinryu's opponent with a third such ability granted
to it - a copy effect does not make it enter or its enters abilities trigger again. No printed card reaches it.

**Scenarios.** None: no printed card reaches it.

### KI-134: The browser scenario for lands planned for X fails on main

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | client | 2026-10-24, the Dauntless Bodyguard work (`test.cmd` browser run) |

**Notes.** `ScenarioInBrowserTests.Lands_planned_for_x_raise_it_and_are_tapped_as_the_spell_is_paid_for` fails on a clean
origin/main (a3276106b), with the host rebuilt: the page does not tap the Mountains it planned for X itself
("Mountain#2.Activate ... answered by the page itself"). The engine side is unaffected; what the page does with lands it
planned for X as the spell is paid for has regressed. Needs bisecting.

**Scenarios.** The browser scenario named above.

### KI-128: The non-tactical bots drop an attack whose Phyrexian cost only life could pay

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | client | 2026-10-23, review of Norn's Annex |

**Notes.** The engine is right: a cost to attack's {W/P} (Norn's Annex) is paid with {W} or 2 life (CR 107.4f), asked as the
attack is paid. But the declare-attackers prompt's `CanPay` is the mana the player could make (`turn.rs`,
`available(..).most_unrestricted()`), and `AttackCosts.Within` (used by `AutoPlay` and `RandomPlay`) trims an attack to it
by mana value, so those bots never attack into Norn's Annex with no white mana though 2 life would pay. The web client's
attackers dock says "(you can make up to N mana)", which is true but says nothing of life. A fix gives the prompt the life
that could pay the Phyrexian symbols beside the mana, and `Within` counts each symbol payable either way.

### KI-140: Every pending-effect tooltip says it ends with the turn if no spell is cast

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | client | 2026-10-25, review of Way of the Paradox |

**Notes.** `PlayerRail.cs` appends " It ends with the turn if no spell is cast." to the tooltip of every line in a player's
`PendingEffects`, which is true only of "the next spell you cast can't be countered". It is wrong for "You may play an additional
land this turn." (it ends with the turn whether or not a spell is cast), and already for the skip-turn, legend-rule and
control-of-a-player lines. A fix gives each line its own tooltip text (or none), from the host, beside the line.

**Scenarios.** None yet: a browser check of the tooltip would show it; the host test
`an_additional_land_play_is_shown_to_both_seats_and_gone_after_the_turn` covers the line only.

### KI-141: An option chosen past the encoder's 128 tokens makes no training sample

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Open | harness | 2026-10-19, the recorder's whole-corpus test (`crates/cantrip-ai/tests/record.rs`, ignored) |

**Notes.** The engine is right; only what the network sees is short. `cantrip_obs::encode` holds a position in at most
128 tokens and cuts a step's options past what fits (after the game, the players and a token for each place's objects);
when the option chosen is one of those cut, the network cannot be shown the answer, and the recorder
(`cantrip_ai::record`) skips that step with "chosen option cut by the cap". Five kinds reach it, all listed in the
test's `EXPECTED`. A "choose a creature type" question (Arcane Adaptation, Conspiracy, Artificial Evolution and the
like) offers every creature type, some 300 options: 166 answers of the whole corpus's 28,895 scenarios. A choice of
cards among hundreds (Ulamog, the Defiler's annihilator sacrificing past 255 permanents), a discard to hand size from a
hand of hundreds, an "any number of targets" slot among hundreds of candidates (Rabid Attack) and a craft's materials
among hundreds (Altar of the Wretched) each offer a card a step: each pick that falls past the first options of its
step. Generation 0's decks ask no such question. In play nothing breaks: the
network rates only the options it is shown, so its walk picks among those (a cut option gets no policy weight), and the
search keeps every legal option of the step, the cut ones with no prior; the answer is legal either way, only the
choice is narrower. A fix splits a long list into steps (a first letter, then the name) in `cantrip_obs::factor`, or
ranks the options by the game before cutting.

**Scenarios.** the corpus's creature-type choices whose type falls past the cut, which the recorder's ignored
whole-corpus run counts (`cargo test --profile checked -p cantrip-ai --test record -- --ignored`), and
`ulamog-the-defiler-annihilates-past-255-counters-and-permanents`,
`discard-to-hand-size-discards-every-card-past-255-over-the-maximum`,
`rabid-attack-targets-past-255-of-any-number-of-creatures` and `altar-of-the-wretched-crafts-with-past-255-creatures`,
which `scenarios_that_once_failed_record` checks.

### KI-142: The AI encoder cannot tell apart options that differ only by their grant, or a companion from exiling to pay

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Open | harness (AI player) | 2026-10-25, bringing the AI player up to main |

**Notes.** The engine is right; only what the network sees is coarser. `cantrip_obs::encode` gives each option its
kind, source and ability index. Two options that differ only by `granted_by` or `paid_by` (Kili, the Resourceful's free
first equip beside the paid one; two permissions to cast the same card) encode alike, and `ActionKind::TakeCompanion`,
newer than the encoder's action vocabulary (`ACTIONS`, 12 kinds), is encoded as `ExileToPay`. Answers are still exact:
`OptionObs` keeps the kind and both grants, so the canonical order and the way back to the engine's option tell them apart,
and the search plays each out. A fix adds the grants and the companion to the encoding, which changes the layout and
`encoder_hash`, so it waits for the next model that is trained from scratch, and its tiny test model is exported again.

**Scenarios.** `kili-the-resourceful-the-first-equip-each-turn-is-free-with-an-enduring-story` (the factoring's round
trip, `crates/cantrip-ai/tests/factoring.rs`).

### KI-143: A scenario check right after an activation can read the pool before its payment finishes

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | harness (`crates/cantrip-script`) | 2026-10-27, review of the morph and disguise cards |

**Notes.** A `? Bot1.Mana =` line placed right after an `Activate(..)` line whose cost the pool could pay in more than
one way (`Spend: R, G` for a hybrid cost) runs at the payment's pending `AssignMana` question, before the default answers
finish paying, so it reads the whole pool (`{B}{B}{B}{B}{R}{G}`) rather than what is left. The scenarios of Riftburst
Hellion put a refusal line between the activation and the check, which lands at the next priority after the payment.
A fix either finishes the pending payment before a `?` check runs or refuses a check made mid-payment, so a check can't
silently read a state no player would see.

### KI-144: Mathemagics with an X of 32 or more draws at most 4,294,967,295 cards

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Won't fix: beyond practical scale | cards (`mathemagics.rs`) | 2026-10-28, Mathemagics |

**Notes.** "Target player draws 2^X cards" counts its draws in 32 bits (`1u32.checked_shl(X)`), so from an X of 32 the count
is 4,294,967,295 (`u32::MAX`) rather than 2^X. Play cannot tell the difference except in one case: no library holds 2^32
cards, so every such instruction ends in the same state, the library empty and the player having drawn from it (CR 121.4,
704.5b), and once it is empty `ops::draw_cards` stops at the first draw that cannot be made when nothing replaces draws
(the repeats change nothing) instead of looping through the rest. An effect that replaces this player's draws (Hullbreacher; an X of 32
needs {32}{32}{U}{U}, 66 mana) keeps the count running, one replaced draw at a time, to the clamped number; an unrelated
replacement effect in the game (Rest in Peace) does not (`replace::draws_only_repeat_an_attempt_from_an_empty_library`
asks for effects that would apply to this player's draw). Past that
a different count would only follow from a card that puts a library of 2^32 cards into a game.

**Scenarios.** `mathemagics-for-x-two-against-an-empty-library-stops-drawing-at-once-and-loses` (the early end of a
draw against an empty library); an X of 32 is 66 mana and no scenario pays it.

### KI-145: A card exiled to pay a spell's cost is not shown as exiled with the permanent the spell became

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | host view (`crates/cantrip-host/src/view.rs`) | 2026-10-30, review of Champion of the Clachan (PR #831) |

**Notes.** The card a "behold a [quality] and exile it" cost exiles (Champion of the Clachan, Champions of the Shoal) is
linked to the spell (`ExileLink::by` is the stack object, CR 607.2q), and the rules find it from the permanent through the
spell's `became` (`ExileLink::is_by_in`). The view's `exiled_with` names `link.by` only while that object is on the
battlefield, so the client shows the Kithkin or Merfolk in exile with no "exiled with" mark on the Champion, as it shows
for Tidehollow Sculler. The rules are unaffected: the card returns when the permanent leaves. A fix follows `became` once
from a stack object in the view, as `is_by_in` does.

**Scenarios.** `champion-of-the-clachan-exiles-a-kithkin-from-hand-and-returns-it-when-it-leaves` (the rules side).

### KI-147: Two tablet browser tests wait forever for Uno's splash to go

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-3 | Open | harness (`dotnet/tests/Cantrip.Client.Web.Tests`) | 2026-10-31, the wake lock change; fails the same on the commit before it |

**Notes.** `FullScreenTests.A_tablet_enters_and_leaves_full_screen_with_its_button_and_follows_the_browser` and
`InPersonTests.A_tablet_draws_the_public_board_and_sends_only_what_is_tapped` time out after 90 seconds in their first
`TabletDriver.PictureAsync`, which waits for `.uno-loader` to leave the page. Both open a tablet with no relay
(`TabletDriver.OpenAsync` with no `site`); the tablets of `InPersonDraftTests`, at a real relay, lose the splash and
pass. So the tablet's screen-wake-lock check in the first test has not run in a browser yet; the iPhone app's has.
A fix finds why the splash stays on a tablet fed by the test (or why `PictureAsync` should not wait on it there). It is
intermittent, not certain: on 2026-11-01 the shared-board test passed in one run of five, with and without the tablet fed
before the splash would go; the splash, when it stays, is marked `uno-keep-loader` and Uno's `removeLoading` never runs.

**Scenarios.** None: browser tests.

### KI-153: The pass button says "End Turn" in an end step that another end step follows

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | client (`dotnet/src/Cantrip.Client.Web/MainPage.xaml.cs`) | 2026-11-05, reviewing #2195 (Y'shtola Rhul) |

**Notes.** The pass button's label predicts the next step from the current one and takes End to be followed by Cleanup, so in
Y'shtola Rhul's first end step it reads "End Turn" though an additional end step comes next (`Turn::extra_end_steps`); it
ignores additional combat phases the same way. Only the label is wrong: stops are per step, and the client stops in both
end steps. A fix reads the pending additional steps and phases from the turn the table sends.

**Scenarios.** `yshtola-rhul-*` (the engine side); the label has no browser test.

### KI-154: Nothing stops a 65th `Keyword` from being added

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | engine types (`Keyword`, `Keywords::of`) | 2026-11-05, reviewing `Keyword::AssignsDamageByToughness` |

**Notes.** `Keyword` uses 58 of the 64 bits of its set (the highest is 61, `Suspend`). `Keywords::of` fails at compile time only in a const context; at runtime
`1u64 << k` panics with overflow checks on and, without them, aliases Flying. No game can reach it, since each keyword has its own
bit: only a change adding a 65th keyword can. A compile-time assert, or a wider set, closes it before the bits run out.

### KI-155: The observation encoder sees only the first 48 keyword bits

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | AI (`crates/cantrip-obs/src/encode.rs`) | 2026-11-05, reviewing `Keyword::AssignsDamageByToughness` |

**Notes.** The encoder's keyword features stop at bit 47, so the model sees nothing of bits 48 and up. It changes what the AI
sees, never the rules.

### KI-158: The client shows no melded face's text for a meld card outside the battlefield

| Priority | Status | Area | Found |
| --- | --- | --- | --- |
| Pri-2 | Open | client (`dotnet/src/Cantrip.Cards/CardFileReader.cs`) | 2026-11-05, reviewing Vanille, Cheerful l'Cie and Fang, Fearless l'Cie (#2341) |

**Notes.** A meld card's content carries the combined back face it melds into (`"meld": {"with": .., "into": {..}}`), and
whoever may look at a meld card may look at both its sides (CR 713.3). The C# card reader ignores `meld`, so looking at Vanille or
Fang in a hand, library view, graveyard or exile shows no Ragnarok, Divine Deliverance. The melded permanent itself is drawn
from the host's view of it. The fix reads `meld.into` as a face the card view can turn to, as a back face is. Display only.
