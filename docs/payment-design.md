# Payments as parts

Status 2026-12-14: designed and proved by a prototype. Stage 1 is done, the rest isn't built.

This replaces how a cost is represented, offered and
paid. The goal is the owner's: "make the payments and validations thereof match the targeting and search validation code
shape. it should allow for fully custom payments backed by one-off code whenever it makes sense, and for shared, narrow,
siloed code when it's a common payment mechanism", and complicated payments properly encapsulated, however many cards
that touches.

**What it comes to.** A cost is its mana and a short list of parts. A part is a rule - a static struct of plain
functions - and its number. The core runs the parts and knows none by name. What a part may take is one function, asked
by the offer, the question, the check of the answer (engine, client, harness) and the payment. A part several cards
print is a file of `cantrip-mechanics`; a card with a payment of its own writes the rule in its file. Adding a payment
touches that one file.

Today `Cost` has 47 fields. The question "can this part be paid" is written four times for each (the offer, the executor's
eligibility, `choose_*`, `footprint`), and waterbend's family alone is named in 54 functions of `actions.rs`.

## The part

`cantrip-api/src/pay.rs`, as the prototype compiles it:

```rust
pub struct Cost { pub mana: ManaCost, pub parts: PayParts }              // and nothing else, after the last stage

pub struct PayPart { pub rule: &'static PayRule, pub n: u32, pub x: bool, pub filter: Option<ObjectFilter> }

pub struct PayRule {
    /// The act (nothing, tap, counters, remove), the zones it takes from and puts into, the store it draws on (life, energy),
    /// and whether it is random or moves a library's cards (paid last, CR 601.2h).
    pub does: Does,
    /// Nothing, the source, the permanent that gave the ability, or those chosen: `fn(&dyn Query, &Payment) -> Take`.
    pub takes: Takes,
    /// What else must be so: untapped, that much energy.
    pub able: fn(&dyn Query, &Payment) -> bool,
    /// Pays it with the objects chosen: what they are now, or None where not all of it could be done (CR 734.1).
    pub pay: fn(&mut dyn Game, &Payment, &[ObjectId]) -> Result<Option<Vec<ObjectId>>, Suspend>,
    pub reports: fn(&Payment, &[ObjectId]) -> Vec<Event>,
    pub words: fn(&Payment) -> String,
    /// Asked as the cost is announced (CR 601.2b): a creature type, say. The answer comes back as `Payment::announced`.
    pub announces: Option<fn(&mut dyn Game, &Payment) -> Result<u32, Suspend>>,
    /// The most its X could be (CR 107.3a).
    pub most: Option<fn(&dyn Query, &Payment) -> u32>,
    /// What the total comes down by: such a part is chosen before the total is determined (CR 601.2f).
    pub less: Option<fn(&dyn Query, &Payment, &[ObjectId]) -> ManaCost>,
    /// Each object taken pays one symbol of these colors, or one generic mana.
    pub for_mana: Option<fn(&dyn Query, &Payment, ObjectId) -> ColorSet>,
}

pub struct Take { pub from: Vec<ObjectId>, pub rule: Selection }          // what may be chosen, and the rule of a choice

pub struct Payment<'a> {
    pub payer: PlayerId, pub asker: Asker, pub linked: Option<Linked>, pub giver: Option<ObjectId>,
    pub filter: Option<ObjectFilter>, pub n: u32, pub announced: u32,
    pub taken: &'a [ObjectId],      // what the other parts took (CR 118.3)
    pub arriving: &'a [ObjectId],   // an offer's only: what the announcement, a mana ability or another part could put there first
}
```

- `PayRule::NOTHING` is the base, so a rule states only what it has.
- `Take::rule` is the `Selection` searches and targets use. It gains one thing: `goal: Option<Goal>`, "with total power N or
  more", with each candidate's worth. It can't be a `select::Part`: those are downward-closed by contract, and a total of at
  least N is the opposite.
- The kinds of question that exist for one cost (`TapForPower`, `CollectEvidence`, the craft one) become `ChooseCards`.
- A part whose question is not "which objects" asks it in `pay`, from the same function `takes` uses (counters, below).
- No state type holds a `Cost`, and this keeps it so. The journal, `goto`, hashing and saved positions hold what they do
  now: the answer, the receipt (origin, component, the part's place in the cost) and the events. A replay reads the part
  again from the card. Two parts are the same when they name the same static (`ptr::eq`); no function is ever written
  out.

### How they read

```rust
pub static SACRIFICE: PayRule = PayRule {                                           // sacrifice(2, filters::creature)
    does: Does::new(Act::Remove, Zones::BATTLEFIELD, Zones::GRAVEYARD),
    takes: Takes::Chosen(|q, p| as_many(p.permanents(q), Count::Exactly(p.n))),
    pay: |g, p, chosen| Ok((g.sacrifice(p.payer, chosen).permanents().len() == chosen.len()).then(|| chosen.to_vec())),
    words: |p| format!("Sacrifice {}", p.n),
    ..PayRule::NOTHING
};

pub static CREW: PayRule = PayRule {                                                // part(&CREW, 3)
    does: TAPS,
    takes: Takes::Chosen(|q, p| creatures(q, p, Some(Keyword::CrewsAsThoughPowerTwoGreater))),   // adding_up(.., "power", p.n, ..)
    pay: |g, p, chosen| Ok(p.tap(g, chosen)),
    reports: |p, tapped| tapped.iter().map(|&creature| Event::Crewed { creature, vehicle: p.asker.source }).collect(),
    words: |p| format!("Tap creatures with total power {} or greater", p.n),
    ..PayRule::NOTHING
};
```

A one-off, whole, in `baron_helmut_zemo.rs`, used as `part(&BLACK_SYMBOLS, 15)`:

```rust
static BLACK_SYMBOLS: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::GRAVEYARD, Zones::EXILE),
    takes: Takes::Chosen(|q, p| {
        let black = q.words(p.asker.source).color(Color::Black);
        let cards = p.graveyard(q).into_iter().filter(|&c| q.chars(c).colors.has(black)).collect();
        adding_up(cards, "black mana symbols", p.n, |c| q.mana_symbols(c, black) as i32)
    }),
    pay: |g, p, chosen| Ok(Some(p.exile(g, chosen))),
    words: |p| format!("Exile black cards with {} or more black mana symbols", p.n),
    ..PayRule::NOTHING
};
```

### Claims

`Does::act` says what a part does to what it takes. Two parts can't both tap an object, nor both remove it; tapping it
for one and then sacrificing it for another is legal. `Payment::taken` carries that while paying. The offer asks the
same of the parts together: where every part wants an exact number, by matching on the sets `takes` gives
(`parts_can_be_matched`, kept); where a part has a goal or a rule of the set and shares candidates with another, the
answer is Maybe (below). Life and energy wanted by several parts are added up by `Does::draws` (CR 119.4).

## The five most tangled

Each compiles as a rule of its own in the prototype (`pay_tangled.rs`). "Core functions" are those of `actions.rs` that
name it.

| Payment | Core functions today | The module | What the core no longer knows | What stays, and by which rule |
| --- | --- | --- | --- | --- |
| Convoke, improvise, waterbend, delve | 54 | one rule each: `takes` the untapped creatures, `for_mana` the colors one pays | which permanents, what each pays, waterbend's limit to its own {N} (CR 701.67b: `n`) | that an object may stand for a symbol once the total is locked (CR 601.2f-h) |
| An X or a number measured by what is taken ("Exile X artifact cards", "sacrifice any number") | 39 | `takes` with `n` = X, and `most` | `VariableCost` and its variants | one X for the whole spell (CR 107.3a) |
| Emerge, harmonize, offering, exile a card to pay less | 30 | `takes`, `less`, `pay` | the reducer, its candidates and its step | that the total is locked before anything is paid (CR 601.2f), so a part with `less` is chosen first and paid later |
| Behold, and behold and exile | 22 | `takes` from hand and battlefield; a chosen type through `announces` | revealing, the shared type, the exile | a hand's card is shown only at the commit (RX-9), from `does.from` |
| Counters from among permanents | 14 | `takes` the permanents with a goal of N counters; `pay` asks which | the pools and their question | nothing |

```rust
pub static EMERGE: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::BATTLEFIELD, Zones::GRAVEYARD),
    takes: Takes::Chosen(|q, p| as_many(p.permanents(q), Count::Exactly(1))),
    less: Some(|q, _, chosen| generic(chosen.iter().map(|&id| q.mana_value(id)).sum())),
    pay: |g, p, chosen| Ok((!g.sacrifice(p.payer, chosen).permanents().is_empty()).then(|| chosen.to_vec())),
    words: |_| "Sacrifice a creature for emerge".into(),
    ..PayRule::NOTHING
};
```

None needs a line of its own in the core; nor does craft (two zones, a `Selection`, an exile).

## Who asks and who pays

One executor, `pay/executor.rs`, for a spell, an ability, a mana ability, a special action, a cost paid in a resolution
and a cost to attack or block. (There are three and a tail today: `pay_scheduled_costs`, `special_action`'s fixed order,
the parts `cast` pays after the commit, and the list of fields `pay_during_resolution` leaves out.) For each part, in
the order the payer chooses:

1. `payable`: `able`, and `Take::rule` reachable from `Take::from`. If not, the action is taken back.
2. The question is `ChooseCards { cards: take.from, rule: take.rule }`. The answer is judged by `select::answers`, which the
   client's `Check` and the harness call too.
3. `pay`. None takes the action back. Then `reports`, and the receipt.

**The core keeps**, by rules authority: locking the total (601.2f); the mana-ability window (601.2g); the order, with
random parts last (601.2h); the take-back (734.1, `takeback.rs`); simultaneous moves, replacement effects and last-known
information, which are in the `Game` verbs `pay` calls; summoning sickness for {T} of the source (302.6) and loyalty's
timing (606.3), read from `does`; and assist (702.132a), which is another player's window and no part.

Derived from `does` and `takes`, with no flag on a card: whether the order can matter, what is put off to the commit
because it would show hidden cards (RX-9), how often a mana ability can be paid for, what a sacrifice for mana could
free.

## The offer

`fn judge(..) -> Judged { Yes, Maybe, No }`. Yes and Maybe are offered; the payment decides. **No is a proof. What the
proof doesn't reach is Maybe**, whether or not anyone thought of it:

1. **The board as it stands, exactly**: mana by the search there is now (`Available`), the parts by `payable` and the
   claims above. Payable is Yes.
2. From the decision to the last part paid, three kinds of act change the position and nothing else does: announcing,
   mana abilities (only where mana is owed), the cost's own parts. Each **states what it writes**, from a closed list, and
   the judging **notes what it read**. If nothing read is something written, then after one of them every answer is the
   same but for the mana and the claims, which 1 has counted; and so after the next: **No**.
3. Otherwise, or where a search gives up, **Maybe**.

| CR | What it writes | Payable, and refused today |
| --- | --- | --- |
| 601.2a | the zone the card leaves (of a library, its next top card too), and the stack. An activation: the stack | #4230: Carnage Interpreter's power, two cards in hand, and Fanatic of Rhonas |
| 601.2b-e | the spell: its modes, X (so its mana value), targets; cards shown. No crime: that counts once the spell is cast (ruling of 2024-04-12) | |
| 601.2f | nothing, but the total is read here, on the announced board, and then locked | Ghalta, Primal Hunger: that Interpreter makes it {2} cheaper once it has left the hand |
| 601.2g | for each mana ability and what it triggers: what its cost's parts do, and its effect | #4230: The Last Ride's power, and the damage of a mana ability |
| 601.2h | what each part's `does` says, in the payer's order, so one part can feed another | #4231: Underworld Breach exiles the creature Village Rites sacrificed |
| any | where a replacement applies, what it makes of the act (CR 614.1a) | Rest in Peace exiles a Lotus Petal: Cosmogoyf's power is 4, and Fanatic of Rhonas makes {G}{G}{G}{G} |

Each can write a power too, wherever a static rule reads what it writes. So `chars()` brings, beside the object, what
the static rules read for it, and `arriving` holds what any act could have put in a part's zone by then.

**What a mana ability can state:** what its cost's parts do (`does`, a required field: tap, take from a zone, counters,
life), and an effect that is data the engine carries out: the mana, damage to you, life lost, a counter on this, this
sacrificed when its counters run out. 932 of the 1,059 only add stated mana. A card's own function states nothing.

| Opaque today | Where what it read is something stated |
| --- | --- |
| A mana ability's condition, a ban on it, a part of its cost it can't pay now | it counts as usable: No only if its stated mana isn't enough either |
| Its yield (`add_by`, "for each", X) or effect, where a card's function | Maybe, whatever it reads. Also where the function adds to a listed yield (the mana batteries' counters, #4229) |
| A triggered mana ability, a replacement of mana | as an ability: yield stated and reads noted, or Maybe |
| A static rule up to layer 6: `affects`, `apply` | Maybe. The layers' pass keeps the note beside the one it has of the history |
| A static rule in layer 7 | Maybe where a power was read - by a condition, a part, a yield, a cost change - and an act writes what the rule reads |
| An amount a part of the cost reads (half your life, a power, a count) | Maybe where an act writes it: a pain land's damage, another part's life |
| A change to the total | judged on the present board; Maybe where an act of 601.2a-c writes what it reads |
| A replacement of what an act does | the act writes where it would send it too; everything, where that is a card's function |
| A change to a mana ability's mana cost | Maybe. The total being paid is locked (CR 601.2f) |
| `able` and `takes` of a one-off part | Maybe |
| `takes` of a shared part | zones and a filter of one object, so what leaves takes only itself away: Maybe where the filter read more, or the zone gains cards |
| What a permanent that could leave says | Maybe, unless its card has only harmless kinds of rule and nothing lasts because of it |

**What makes it hold when a card is added:**

- *The type, for reads* (`cantrip-state/src/seen.rs`; "Seen, as built" below). `Query::state()` and `LayerQuery::state()`
  return `&Seen`, a transparent wrapper over `GameState`. A name placed on `Seen` notes what it gives out; every other goes through `Deref`, which notes
  **everything**, so the answer is Maybe. The traits' implementors supply `position()` (about 14 places), and the 104
  other methods of `Query` start the same way: everything, until placed. A read nobody placed costs an offer too many,
  never a wrong No, and no card's code changes. A counter lists who reads everything. A stand-in that answers for a
  spell not yet cast answers through its own `obj`, or it would show the card where it is.
- *The compiler, for rules.* The last row is one function that takes `CardDef` apart by name, all 185 fields and no `..`,
  and matches `Duration`, `ReplacementKind` and `Layer` with no catch-all, as `ops::arrive` does for what enters: a new
  kind of rule doesn't compile until it is placed there.
- *A check, for what is stated.* Under `CANTRIP_VERIFY` a payment's journal may hold only what its acts state, what a
  replacement that applied made of it, and what the rules say again of the board, which `takeback.rs` already tells apart
  (`carry`, `settled`). Every No on the boards `later_boards_tests.rs` deals is played out.

So a wrong No takes a name placed too narrowly or a wrong line in that function, both in the core, or a part's `does`
that says too little, which the check catches as any scenario pays it.

**Where the line falls.** Treasures, Petals, Signets, Talismans and pain lands light up nothing by themselves: the
search counts what they take and their mana cost on the board as it stands, so only what somebody *read* of it matters.

**What it costs**, measured beside today's exploration at f421ee12ff, by a spike on `Seen` with every row above but
`arriving`:

| Games | Offers | Options | Offered besides | No longer offered |
| --- | --- | --- | --- | --- |
| The benchmark's decks, 128 games | 219,982 | 1,022,728 | 0 | 0 |
| 65 pairs of tournament decks, 8 games each | 840,522 | 2,875,148 | 14, in 6 offers | 0 |
| Three pairs full of Treasures, Moxen, Petals, Signets, Altars, 64 games each | 187,346 | 586,390 | 512, in 216 offers | 0 |
| The whole corpus | 4,731,979 | 8,829,335 | 14,780, in 11,459 offers | 0 |

In the first three rows an artifact or enchantment that makes mana was on the player's board in 236,066 offers; 218 of
them (1 in 1,083) showed an option that can't be finished: a Petal beside a Mox Opal short of metalcraft, an Altar beside
a Goblin Chieftain. In the corpus 49 scenarios change: 43 say that an option, or an X, must not be offered, and 6 play
otherwise because more is offered. In 23 the cause is a mana ability's own effect (the batteries, Farrelite Priest); in
8 or so, a name not placed on `Seen` yet. One name matters: until `exiled_with` was placed, Keen-Eyed Curator added some
3,000 options to the tournament pairs.

**It wasn't free** in the spike. On the benchmark's decks, us per decision in quiet rounds: 23.9 before, 25.1 with `Seen` and the
notes kept out of `GameState` (5% more), 26.5 with the first spike's (11%). Both work every static rule out afresh for its
note, where the layers' pass would keep it. As built it does.

### Seen, as built

A **`Note`** is a set of parts of the position: facets (a zone's members, a player's life, the rest of a player, the
stack, combat, pairs, the history, the rules) and, by object, aspects of its row (its place, what it is and whose, tapped,
counters, the rest). `seen::noting(question)` gives the answer and the note of what it read; an act will state what it
writes as a `Note` too, and `read.changed_by(&written)` says whether the one could change the other. A facet's doc says
which acts write it: `Facets::RULES` is which effects there are, which static abilities function and their timestamps.
Nothing of it is game state. With nobody noting, a read costs one look at a counter.

What the design did not foresee, and was settled in building it:

- **`obj()` and `player()` give small values, `SeenObj` and `SeenPlayer`.** A field can't note that it is read, so what an
  object is, whose and where are noted as it is asked for, its counters as they are, and anything else through `Deref` as
  the whole row. A name can be placed there as on `Seen`. Cards compile as they are.
- **The turn is a field, so it notes nothing.** `s.turn.active` is everywhere. `Facets::TURN`, with who is still in the
  game, is taken to be in every note: an act that writes it can change every answer, one that noted nothing included.
- **The layers keep a note with each thing they keep**, not one for the pass: a note of the whole pass would depend on
  what was asked of it before, and so would what is offered. Work kept while nobody was noting has no note and is done
  again for one who is.
- **`chars()` notes what power is worked out from too**, as its fields can't say which is read. `Query::types(id)` is the
  name for who asks only a type: it looks through layer 4. `cantrip-mechanics`' filters and counts use it.
- **A view's answers kept from before it was made note everything** (`AsSpell`'s characteristics, `WithWords`' words,
  `Given`, `BoardThen`), until the note is kept with them.
- **The conditions an offer asks go through `noted::holds`**, so one function counts them and checks them - but a play
  rule's, which may be asked of `payable::Watch`, whose `position()` says that the whole state was read.
- **One line of one card's file changes**: a unit test in `branching_timeline.rs` implements `Query` by hand, and its
  `state` is now `position`. No card's rules do.

What holds it: each placed name has a test (`seen_tests.rs`) that asks it before and after some 40 writes, one or more of
each part; a test over the source (`noted_tests.rs`) finds a method of the two traits, or of a view of them, that reads
past `Seen` and doesn't note it, and a card or shared mechanic that reads past it at all; and under `CANTRIP_VERIFY`
(`noted.rs`) characteristics and conditions are held to their notes: the same question, where every part it noted is as
it was, must have the same answer.

**Who still reads everything** is counted by `corpus -- --readers` and `cantrip-bench -- --readers`: the questions of each
kind that came to everything, and each place in the code that did it. `cantrip-bench -- --notes` notes every priority
offer, to time it.

**What it cost** (2026-12-14, `cantrip-bench --games 128`, "engine answering", alternating rounds on a shared machine, the
quietest three): main 26.9, 25.9, 26.5 us; with 3a 26.4, 26.9, 27.6 (about 2% more, within the noise of a round); with every
priority offer noted (`--notes`) about 20% more. The same build with the look at the counter taken out answered 25.8, 26.1,
26.6: what there is costs the looks, not the layers' notes. Over the benchmark's games every question, event and priority
option is the same as before, and so over the corpus.

### What each reader does with the answer

| Reader of the answer | What it does on Maybe |
| --- | --- |
| Priority: spells, abilities, special actions, the companion | offers it. A person opens an action that can't be finished and sees it taken back, as today beside an unstated yield; `AutoPass` stops for it |
| Inside a payment: the mana abilities with a cost | offered by the same `judge`; taken back, the window stays |
| A cost asked in a resolution (ward, "unless pays") | puts the question, as today to a player short of mana. "Pay" is in it only while the board as it stands pays, so it says what is owed and what declining does, never that it can be paid. Refused, it is put again without "Pay" until something changes. Declining is always there |
| A cast that must be made if able (`required.rs`) | tries it: its questions are asked, a dead end is taken back and not offered again, and nothing is cast only when every way is dead (CR 608.2g). Not begun where even the most mana there could be is too little (`x_bound`'s row) |
| Costs to attack or block (`attack_total_payable`) | its "can't be judged", as now: declared, taken back if refused. "If able" never makes a player pay (CR 508.1d) |
| The X advised (`most_affordable_x`) | the most that is Yes; today it is the cap. The host says when more is Maybe, and the page then says "at least", never "not enough mana". No X is refused for it |
| The X a required cast tries (`required_x`, `x_bound`) | as #4228 has it: up to the most the caster's own mana could be (others' only with assist), each X judged with its targets, a payment nothing could complete reversed at once. That count (`Untold::AtMost`) says no too, and works yields and conditions out on the board as it stands: from 3b its no is `judge`'s, with the same notes |
| How many to sacrifice or take (`variable_most`, `most_by_then`) | the cap is the count of permanents, as now; the prompt's "up to N" is what is there now (`sacrifices_for_reduction`) |
| Modes, ways, kickers, hybrid and Phyrexian symbols (`can_afford_as`) | marked affordable; only No is unmarked |
| The bots | try it: `Affordable` includes Maybe. `TakenBack`, `XCosts` and `cancel.rs` keep them from repeating it, so each costs `cantrip-ai` one line of search |

## Mana

- **One relation** (#3334): `fn pays(unit: &ManaGroup, symbol: Symbol, how: &Spending) -> bool`, where `Spending` is
  built once for a payment from its restrictions and the "as though" permissions. The search, the pool's options, the
  check and the payment take it. For plain mana the search keeps its count by color, built through the relation once a
  board.
- **An {X} the text defines** (#3802): `ManaCost::defined_x(n)` with a bit saying it is defined, not announced.
  `PayX::Is` and `PlayGrant::instead_x` go.
- **One list of mana sources** by zone - battlefield, hand, graveyard (#4207) - read by the search and by the window.

## One list of ways, and an asker that names its ability

```rust
/// Each way `player` could cast or play `card` now: the face, what permits it, its cost.
pub fn ways(cx: &Cx, card: ObjectId, player: PlayerId, when: When) -> Vec<Way>;
pub enum When<'a> { Priority, Resolution(&'a CastTerms) }
pub struct Way { pub face: CardId, pub by: Asker, pub cost: WayCost }
```

`Offer`, `cost_choices` and `cast` read that list; what differs between priority and a resolution (timing, what the
effect allows) is decided in it, after `castable_from_where_it_is`. This is stage 5.

`Asker::instance: Option<AbilityInstance>` becomes `asks: Asking`, with no default:

```rust
pub enum Asking { Spell, Ability(AbilityInstance) }     // activated, triggered or static; a static one by its place in the text
```

From stage 2 an `Asker` for a payment is made only by `Asker::spell(..)` and `Asker::ability(..)`, so a part always
knows its ability. About 31 of the roughly 70 unnamed literals in `actions.rs` are in functions stages 2 and 4 delete.
The other files (about 40) can be swept at any time after stage 2, each alone; the rest of `actions.rs` after stage 4;
then stage 7 removes the Option and an unnamed asker doesn't compile. The real work is in the hooks that have no place
in an ability list: they get one.

## Trying to break it

- **Convoke, improvise, waterbend, delve:** `for_mana`, asked in the window beside the mana abilities.
- **Emerge:** `less`, chosen before the total; judged again by `takes` as it is paid, so one sacrificed for mana
  meanwhile takes the cast back (CR 601.2h).
- **Assist:** the core's; a helper's mana ability that gives the caster something is a Maybe (#4193).
- **Ward, "unless pays", costs to attack and block:** the same executor and parts; receipts by attacker as now.
- **Taken back after a mana ability:** nothing here. Parts write only through journalled `Game` verbs, which settle
  through `settled`, and add no field to the state for `carry` to sort. What waits for the commit (`Later`) and what ends
  the taking back (`may_take_back`) are read from `does`.
- **The giver exiled by its own ability's cost:** `Takes::Giver`. The payment holds the ability's instance, not the
  giver's text, so it resolves with the giver gone.
- **A Phyrexian symbol:** mana, not a part; life for it is drawn with the parts' life (`Draws::Life`).
- **Two parts, one permanent:** claims. **A discard at random, a library's card:** `does.random`, paid last.
- **A part that changes another's cost** (Altar's Reap sacrificing the Familiar): the total is locked; nothing is asked
  again.

**Turned down.** Exploring boards exactly, which is today's: each new card adds a case, it stops at 40 boards, and
refuses what it misreads. A view on which a name not placed doesn't compile: 440 files, for what `Seen` gives with
none. A trait with an object per part: a `const` cost can't hold it. New parts beside the old fields for good: two
systems for one job.

## The stages

Each lands alone with every test passing. Behavior changes only by stage 3's offers, the issues settled below, and a
special action's parts being paid in the order the player chooses (stage 2). Every stage runs the corpus, the rules
crate's tests and the benchmark in alternating pairs. Sizes are estimates unless counted.

**Speed:** the owner accepts slightly slower execution if the new shape really makes payments easier to implement
(2026-12-14). That is read as about 5% more "engine answering" time for the whole redesign, against main just before
stage 1, not 5% a stage. Each stage reports its pairs and the running total; one that takes the total past 5% stops
and asks the owner. A cost that is cheap to avoid is still avoided.

**What it has to buy:** a new cost goes in its card's file, or in one shared part, with no change to the executor, the
offer or another card. After stage 4 that is checked on the payment cards and bugs that cost the most before it, by the
files and lines each needs, and reported beside the speed.

**0. First:** #4173 and #4128 (with #4214 and #4215) and #4228 land; #4189, #4200 and #4220 have. The measurement above
is repeated with them in.

**1. Cut `actions.rs`: done**, its code moved and not changed. What this file says of `actions.rs`, and the counts of
its functions, are of the file before the cut; its code is now in `cantrip-rules/src`:

| Module | Holds |
| --- | --- |
| `pay/offer.rs` | whether a cost's parts could be paid, and what the mana abilities could feed them |
| `pay/parts.rs` (empties in stage 4) | each part: what may pay it, choosing it, paying it; life |
| `pay/executor.rs` | `pay_scheduled_costs`, the order, `Later` and the commit, the costs to attack and block |
| `pay/window.rs` | mana abilities: those offered, the window of CR 601.2g, activating one, its triggers |
| `pay/mana.rs` | what each unit may pay, and spending it |
| `pay/resolution.rs` | `may_pay` and its kin |
| `mana/yields.rs` | what a mana ability would make (`producible_types`, `effect_productions`) |
| `mana/available.rs`, `mana/search.rs` | all there is to pay with, and whether it covers a cost |
| `cast/cost.rs` | a spell's or an ability's total: the costs of a way, the cost changes |
| `cast/payable.rs` | whether some announcement could be paid for, and what covers a spell's total |
| `cast/as_cast.rs` | a card read as the spell it would be: its face, and the views (`AsSpell`, `AsFace`, `WithX`, ..) |
| `cast/ways.rs` | `Route`, `Offer`, `castable_ways`, the ways in a resolution, `cost_choices` |
| `cast/announce.rs` | modes, X, symbols, optional and additional costs |
| `cast/mod.rs`, `activate.rs`, `special.rs`, `lands.rs` | casting, activating, special actions, playing a land |
| `targets.rs`, `permissions.rs` | targets; what lets a card be played, and what forbids it |
| `advice.rs` | what a prompt's rows say: costs, words, the most X |
| `actions.rs` | the priority loop |

**2. The part and the one executor** (about 45 files, 1,500 lines). `pay.rs`, `Goal`, `SpellPayment::Part`; crew,
saddle, teamwork, evidence and Zemo, as in the prototype; special actions, the tail of `cast` and the resolution's list
join the executor; payments' askers are named; the host sends the parts' `words`.

**3. The offer**, before the families so they don't carry the exploration with them.
   - a. `Seen`, `position()`, and the `Query` methods `Cx` overrides, each starting as "everything". About 20 core files,
     no card's. It decides nothing, so nothing changes. Can be done beside 2. **Done** ("Seen, as built").
   - b. `judge`, the three acts with `arriving`, the function over `CardDef`, the effects as data: the holes above close.
     `later_boards.rs` goes (964 lines, more with #4173's). About 49 scenarios change. Its speed
     counts toward the total above.
   - c. Any time after: the reads the counter shows matter are placed, each alone.

**4. The families**, one after another, since each removes its arms of the executor and the offer; their rules and unit
tests can be written in parallel beforehand.
   - a. The source and the giver: {T}, {Q}, sacrifice, exile, return, discard this, its counters, loyalty, exert.
   - b. Chosen objects: sacrifice, tap, return, discard, exile, behold, forage, craft, blight, counters from among.
   - c. Numbers: life, energy, X and measured costs.
   - d. What pays for mana or lowers the total: convoke's family, delve, emerge's family.

**5. One list of ways** (`cast/ways.rs`, its readers). Any time after 1, beside 2-4: they meet
only in `cast/mod.rs`, where stage 2 moves the cast's tail.

**6. Mana** (`mana/`, `pay/mana.rs`): the relation, the defined {X}, the list of sources; three landings. Any time after
3, but not beside 4d.

**7. The end:** what is left of `Cost`'s fields, `VariableCost`, `components`, `CostPart`'s variants (a receipt names
the part's place) and `parts.rs` are deleted; `Asker::instance` too. `engine-design.md` is brought up to date and this
file folded into it.

Beside each other, in different slots: 2, then 3, then 4 in one; 5 in another; the sweep of askers outside `actions.rs`
in a third.

### The cards

Constructors keep their names (`cost("{1}{G}")`, `TAP`, `sacrifice(1, f)`, `.and(..)`), so the 3,456 card files that
write a cost read as they do, and almost none changes. Counted at cd6c7fe3e3:

- **By script:** literals `Cost { life: 2, ..X }`: 63 in 61 card files, 33 in 21 mechanics files, 137 in 39 test files.
  Each field has one constructor it becomes. The ones that set several fields or spread another cost (5 in cards, the
  rest in mechanics and tests) are done by hand.
- **By hand:** the 9 cards that read a `CostPart`, the 4 that ask whether a cost has {T} (`cost.taps()`), and the one-
  and two-card fields (about 20) whose rule moves into the card's file.
- A field is deleted in the landing that moves its family, so the compiler finds what the script missed. None is kept as
  an alias.

## The open issues

| Issue | Settled by |
| --- | --- |
| #4214, #4215 | Fixed on #4173's branch; stage 3 settles the kind: No only where it is proved |
| #4207 | Stage 6, the list of sources |
| #4193, #4229, #4230, #4231, Ghalta's total, Cosmogoyf's exile | Stage 3b: Maybe |
| #4228 | Fixed, in review. `required_x` stays; 3b gives its no the same proof |
| #4189, #4200, #4220 | Landed. Parts add nothing to a take-back |
| #3334, #3802 | Stage 6 |
| #3318 | Stage 3, by decision: an unstated yield is Maybe, and the X advised is the most that is Yes |
| #3848 | Stage 4b: what a cost taps is claimed in the search, as a mana ability's own taps are |
| #4210 | The askers: stage 2 for a cost paid "once each turn", the sweep for permissions |
| The causes of #4119, #4125, #4126, #4131 | Stage 5 |
| The causes of #4136, #4204 | Stage 2 for payments, the sweep and stage 7 for the rest |
| KI-108 | Stage 3: what it describes is Maybe, by decision. Life that several mana abilities share is counted by 4c |
| KI-116, KI-172 | `words`: the host from stage 2, each kind of cost with its family in 4 |
| KI-175 | Stage 4c: an X drawn from life says so |
| KI-183 | Stage 3: the marks ask the one offer |

## The prototype

Crew, saddle, teamwork and evidence as shared parts and Zemo's as a one-off, all through one generic arm of
`pay_scheduled_costs` and one `payable` in the offer; their four fields, `TapCreatures`, three `CostPart`s and their
choice functions deleted. It is not committed.

On cd6c7fe3e3 the corpus passes whole (32,368 of 32,370; 2 need cards the engine doesn't have), and so do the rules
crate's tests (3, whose question the prototype renamed by mistake, were corrected and run again). `cantrip-bench --games
128`, six alternating pairs, us per decision, before / with it: 24.5/25.2, 25.8/26.8, 27.5/28.5, 34.6/25.2, 32.1/28.7,
25.8/26.1.

**The speed is accepted within a limit** ("The stages"). The quiet pairs are 1 to 4% worse, with the parts added to a `Cost` that still has 43
fields (776 bytes; mana and four parts are under 300). Whether the smaller `Cost` wins it back isn't measured. Stage 2
may land at that, within the total the stages allow; 4b, where `takes` fills a list for each sacrifice offered, is measured first.

**Not proved:** the five tangled rules compile and aren't wired: `less`, `for_mana`, `announces` and `most` have no
caller yet. The offer's spike tells the known effects by their text, takes any replacement of a zone change to send
things to exile, and doesn't fill `arriving`, so it still refuses #4231. The function over `CardDef` and the journal's
check aren't written. It hasn't been measured with #4173's changes, nor its
speed with the announcement and the replacements counted.
