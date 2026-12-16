# Payments as parts

Status 2026-12-15: designed and proved by a prototype. Stages 1 and 2 are built, stage 3 is built as the owner's decision
below has it, and stage 5 is built for casting spells (what is left of it is under "5. One list of ways"); the rest isn't.

**The owner's decision, 2026-12-14, over everything below about the offer:** whether a cost can be paid is not the
engine's to decide before the player tries. Every spell or ability a player may begin (its timing, its permission, the
zone it is in) is offered whatever its cost; the player tries, and if it can't be paid they cancel and the game is taken
back, as Arena does. If the engine would have guessed wrong and it can be paid, it is paid. The engine does no search of
the orders mana abilities could be activated in to decide an offer. A cheap guess may be kept for the client to light up
what looks castable, and for the bots to prune with, and it gates nothing; what a guess is worth to the AI's search is
the AI's matter, never the engine's load. So "payable and not offered" is no longer a kind of bug, stage 3's `judge`,
`Seen` and the notes (3a, kept unlanded on `hold/payments-3a`) are not built, and `later_boards.rs` and the search of
orders go. The parts and the one executor (stage 2, stage 4) stand.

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

`cantrip-api/src/pay.rs`:

```rust
pub struct PayPart { pub rule: &'static PayRule, pub n: u32, pub x: bool }      // `Cost::parts`: up to four

pub struct PayRule {
    /// The act (nothing, tap, counters, remove), the zones it takes from and puts into, and whether it is random or moves a
    /// library's cards (paid last, CR 601.2h).
    pub does: Does,
    /// What may be taken for it now, and the rule a choice of that must meet.
    pub takes: fn(&dyn Query, &Payment) -> Take,
    /// What else must be so.
    pub able: fn(&dyn Query, &Payment) -> bool,
    /// Pays it with the objects chosen: what they are now, or None where not all of it could be done (CR 734.1).
    pub pay: fn(&mut dyn Game, &Payment, &[ObjectId]) -> Result<Option<Vec<ObjectId>>, Suspend>,
    pub reports: fn(&Payment, &[ObjectId]) -> Vec<Event>,
    pub words: fn(&dyn Query, &Payment) -> String,
}

pub struct Take { pub from: Vec<ObjectId>, pub rule: Selection }                // `Take::adding_up`: with total .. or more

pub struct Payment<'a> { pub asker: Asker, pub n: u32, linked: Option<Linked>, taken: &'a [ObjectId] }
```

- `PayRule::NOTHING` is the base, so a rule states only what it has.
- `Take::rule` is the `Selection` searches and targets use. It gained one thing: `goal: Option<Goal>`, "with total power N or
  more", with each candidate's worth. It can't be a `select::Part`: those are downward-closed by contract, and a total of at
  least N is the opposite.
- What the other parts took (CR 118.3) is in the payment, sorted and private: `permanents`, `graveyard` and, for anywhere else,
  `others`, which `takes` starts from, leave it out.
- A card of a library is taken by its place, so `takes` lists none and `pay` finds it; `does.from` says so, and the part waits
  for the commit.
- `takes` and `words` read the game through `Query`: the words of a text may be changed (CR 612), and what one part says may
  name what it finds.
- The kinds of question that existed for one cost (`TapForPower`'s, `CollectEvidence`, the craft one in 4b) are `ChooseCards`.
- A part whose question is not "which objects" asks it in `pay`, from the same function `takes` uses (counters, below).
- No state type holds a `Cost`, and this keeps it so. The journal, `goto`, hashing and saved positions hold what they do
  now: the answer, the receipt (origin, component, the part's place in the cost) and the events. A replay reads the part
  again from the card. Two parts are the same when they name the same static (`ptr::eq`); no function is ever written
  out.

**What a later stage adds**, each with the first part that needs it, so that nothing is there without a caller:

| What | Stage |
| --- | --- |
| What is taken without a question: the source, the permanent that gave the ability (`Payment::giver`) | 4a |
| `PayPart::filter`: "a creature", of one shared rule; `announces`, the answer as `Payment::announced` (a creature type) | 4b |
| `Does::draws`, life and energy several parts want; `most`, the most an X could be (CR 107.3a) | 4c |
| `less`, what the total comes down by, such a part being chosen before the total is determined (CR 601.2f); `for_mana`, the colors each object taken pays one symbol of | 4d |
| `Cost` with nothing but `mana` and `parts` | 7 |

### How they read

Crew's, saddle's and teamwork's are beside each other in `mechanics::tap_for_power`, collect evidence's in
`mechanics::collect_evidence`:

```rust
pub static CREW: PayRule = PayRule {                                                // part(&CREW, 3)
    takes: |q, p| creatures(q, p, Some(Keyword::CrewsAsThoughPowerTwoGreater)),     // Take::adding_up(.., "power", p.n, ..)
    reports: |p, tapped| tapped.iter().map(|&creature| Event::Crewed { creature, vehicle: p.asker.source }).collect(),
    ..TAPS                                                                          // `does`, `pay` and `words` of all three
};

pub static SACRIFICE: PayRule = PayRule {                                           // 4b: sacrifice(2, filters::creature)
    does: Does::new(Act::Remove, Zones::BATTLEFIELD, Zones::GRAVEYARD),
    takes: |q, p| as_many(p.permanents(q), Count::Exactly(p.n)),
    pay: |g, p, chosen| Ok((g.sacrifice(p.payer(), chosen).permanents().len() == chosen.len()).then(|| chosen.to_vec())),
    words: |_, p| format!("Sacrifice {}", p.n),
    ..PayRule::NOTHING
};
```

A one-off, whole, in `baron_helmut_zemo.rs`, used as `part(&BLACK_SYMBOLS, 15)`:

```rust
static BLACK_SYMBOLS: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::GRAVEYARD, Zones::EXILE),
    takes: |q, p| {
        let black = q.words(p.asker.source).color(Color::Black);
        let mut cards = p.graveyard(q);
        cards.retain(|&c| q.chars(c).colors.has(black));
        Take::adding_up(cards, SYMBOLS[black as usize], p.n, |c| q.mana_symbols(c, black) as i32)
    },
    pay: |g, p, chosen| Ok(Some(p.exile(g, chosen))),
    words: |q, p| format!("Exile cards with {} or more {}", p.n, SYMBOLS[q.words(p.asker.source).color(Color::Black) as usize]),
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
    takes: |q, p| as_many(p.permanents(q), Count::Exactly(1)),
    less: Some(|q, _, chosen| generic(chosen.iter().map(|&id| q.mana_value(id)).sum())),
    pay: |g, p, chosen| Ok((!g.sacrifice(p.payer(), chosen).permanents().is_empty()).then(|| chosen.to_vec())),
    words: |_, _| "Sacrifice a creature for emerge".into(),
    ..PayRule::NOTHING
};
```

None needs a line of its own in the core; craft (two zones, a `Selection`, an exile) needs one: its part exiles the source
with the materials in one move, so the executor leaves the cost's "exile this" to it (`PayPart::crafts`).

## Who asks and who pays

One executor, `pay/executor.rs`, for a spell, an ability, a mana ability, a special action, a cost paid in a resolution
and a cost to attack or block. What is paid for is a `PaymentScope`; what is owed, a `Bill`: the costs, the mana with what
else may pay it, and what was announced already. `pay_scheduled_costs` pays a bill's parts. `pay_bill` is the whole of a
payment that isn't a spell's or an activation's - the mana abilities' window, the parts, the commit - and those two, which do
more between, call the pieces. For each part, in the order the payer chooses:

1. `payable`: `able`, and `Take::rule` reachable from `Take::from`. If not, the action is taken back.
2. The question is `ChooseCards { cards: take.from, rule: take.rule }`. The answer is judged by `select::answers`, which the
   client's `Check` and the harness call too.
3. `pay`. None takes the action back. Then `reports`, and the receipt. A part that would show a hidden card, as `does.from`
   and the cards chosen say, waits for the commit with the others of its kind (`Later::Part`).

A special action's parts are paid in the order the player chooses, as any cost's. No rule gives a special action's cost an
order of its own: 702.37e and 702.168d say "pay that cost", 601.2h says in any order, and what came first before stage 2 was
the code's. No card the engine has gives a special action two parts besides mana, so a unit test shows it and no scenario can.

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

- *The type, for reads.* `Query::state()` and `LayerQuery::state()` return `&Seen`, a transparent wrapper over
  `GameState`. A name placed on `Seen` notes what it gives out; every other goes through `Deref`, which notes
  **everything**, so the answer is Maybe. The traits' implementors supply `position()` (about 14 places), and the 104
  other methods of `Query` start the same way: everything, until placed. A read nobody placed costs an offer too many,
  never a wrong No, and no card's code changes. A counter lists who reads everything. A stand-in that answers for a
  spell not yet cast answers through its own `obj`, or it would show the card where it is.
- *The compiler, for rules.* The last row is one function that takes `CardDef` apart by name, all 185 fields and no `..`,
  and matches `Duration`, `ReplacementKind` and `Layer` with no catch-all, as `ops::arrive` does for what enters: a new
  kind of rule doesn't compile until it is placed there.
- *A check, for what is stated.* Under `CANTRIP_VERIFY` a payment's journal may hold only what its acts state, what a
  replacement that applied made of it, and what the rules say again of the board, which `takeback.rs` already tells apart
  (`carry`, `settled`). Every No on the boards `later_boards_tests.rs` dealt was played out (those boards went with stage 3).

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

**It isn't free yet.** On the benchmark's decks, us per decision in quiet rounds: 23.9 before, 25.1 with `Seen` and the
notes kept out of `GameState` (5% more), 26.5 with the first spike's (11%). Both work every static rule out afresh for its
note, where the layers' pass would keep it.

| Reader of the answer | What it does on Maybe |
| --- | --- |
| Priority: spells, abilities, special actions, the companion | offers it. A person opens an action that can't be finished and sees it taken back, as today beside an unstated yield; `AutoPass` stops for it |
| Inside a payment: the mana abilities with a cost | offered by the same `judge`; taken back, the window stays |
| A cost asked in a resolution (ward, "unless pays") | puts the question, as today to a player short of mana. "Pay" is in it only while the board as it stands pays, so it says what is owed and what declining does, never that it can be paid. Refused, it is put again without "Pay" until something changes. Declining is always there |
| A cast that must be made if able (`required.rs`) | begun only where Word of Command's own search finds a way to make it (RX-13); then tried: its questions are asked, a dead end is taken back and not offered again, until it is made (CR 608.2g) |
| Costs to attack or block (`attack_total_payable`) | its "can't be judged", as now: declared, taken back if refused. "If able" never makes a player pay (CR 508.1d) |
| The X advised (`most_affordable_x`) | the most that is Yes; today it is the cap. The host says when more is Maybe, and the page then says "at least", never "not enough mana". No X is refused for it |
| The X a required cast tries (`x_bound`) | up to the most the caster's own mana could be (others' only with assist) on the board as it stands; no bound where a mana ability does something besides adding mana (`unsure::mana_abilities_act`) |
| How many to sacrifice or take (`variable_most`, `most_by_then`) | the cap is the count of permanents, as now; the prompt's "up to N" is what is there now (`sacrifices_for_reduction`) |
| Modes, ways, kickers, hybrid and Phyrexian symbols (`can_afford_as`) | marked affordable; only No is unmarked |
| The bots | try it: `Affordable` (the client's own look, `LooksPayable`) includes Maybe. `TakenBack`, `XCosts` and `cancel.rs` keep them from repeating it, so each costs `cantrip-ai` one line of search |

## Mana

- **One relation** (#3334): `fn pays(unit: &ManaGroup, symbol: Symbol, how: &Spending) -> bool`, where `Spending` is
  built once for a payment from its restrictions and the "as though" permissions. The search, the pool's options, the
  check and the payment take it. For plain mana the search keeps its count by color, built through the relation once a
  board.
- **An {X} the text defines** (#3802): `ManaCost::defined_x(n)` with a bit saying it is defined, not announced
  (`ManaCost::x_defined`). `PayX::Is` and `CastTerms::instead_x` go. Done in stage 6b.
- **One list of the mana abilities a player could activate now**, and it is the one priority and the payment window
  already present (`pay::window::mana_ability_options`). It walks every object in a zone where its abilities function
  (CR 113.6: an ability says where it works, so no zone is a special case - the hand's Elvish Spirit Guide is not one).
  What can be paid is judged from that list and nothing else: `mana/available.rs` lists no sources of its own, and
  neither does any other reader (the owner, 2026-12-14: "the game state changes and we enumerate what abilities are
  available for presentation already, why not just use that list?"). From the list the judgement adds up what each
  ability states it makes on the board as it is, and where an activation changes what another reads it is Maybe and the
  real payment, through the same list, decides (below). Done in stage 3b.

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

From stage 2 an `Asker` for a payment is made only by `Asker::spell(..)` and `Asker::ability(..)`, and its `PaymentScope`
carries it, so a part always knows its ability. Still unnamed (`Asker::new`), until stage 7 gives them a place in an ability
list: a cost to attack or block, a cost a static ability imposes on another's spell or ability (`CostOrigin::Imposed`), the
companion's {3}; and the functions of `pay/parts.rs`, which go with their families in 4. About 31 of the roughly 70 unnamed
literals in `actions.rs` were in functions stages 2 and 4 delete.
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
- **The giver exiled by its own ability's cost:** `Payment::giver` (4a). The payment holds the ability's instance, not the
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

**2. The part and the one executor: done.** `pay.rs`, `Goal`, `SpellPayment::Part`; crew, saddle, teamwork, evidence and
Zemo's are parts, and their fields, `CostPart`s, choice functions and questions are gone; special actions, the tail of `cast`
and the resolution's list are in the executor; payments' askers are named. What it did otherwise than this file had it:

- `takes` is one function, with no enum around it, and what had no caller yet was left out of `PayRule` (the table above).
- A spell's `exile_from_hand_for_less` (March of Otherworldly Light) is a step too, carried out at the commit: it was the last
  of `cast`'s tail.
- A cost to attack or block that is mana alone goes through the executor as well, and so does the life of its Phyrexian
  symbols, a step of its own there.
- Collect evidence 0 asks which cards, and is collecting evidence: CR 701.59a has "any number of cards from your graveyard
  with total mana value N or greater". It asked nothing and said nothing before.
- The offer's question for a part is asked on a copy of the board without what may be gone by then, as the old fields' are, so
  a part needs nothing of the offer (`payable_between`). It goes with the offer's payability (the owner's decision above), and
  `Payment::arriving` isn't built.
- A part's `words` go out where its objects are chosen (`Selection::pays`, the prompt's `Pays`) and in the question whether to pay
  it as something resolves (`UnlessPays::parts`), with whether the X there is a part's number (`x_of_part`, which replaced a flag
  for evidence alone).

**3. The offer: built, as the owner's decision of 2026-12-14 has it** (above), in place of the `judge` this section
first planned.
   - Every cast, activation, special action and companion a player may begin is offered whatever its cost: its timing,
     zone, permissions, bans, targets (CR 601.2c) and its own conditions still decide it; its mana, life, sacrifices,
     discards, taps, counters and X don't (`cast/ways.rs`, `cast/payable.rs::offer_costed`, `activate.rs`, `special.rs`, a
     mana ability with a mana cost in `pay/window.rs`). One that can't be paid is tried and cancelled, the game taken back
     (RX-9, CR 734.1).
   - Offers carry no judgment of whether they can be paid: the engine computes none on the offer path (owner, 2026-12-15).
     The guess is a separate function, off it: `advice::looks_payable(advice, player, option)` (exported by
     `cantrip-engine`), naive and per part, one step each - mana from the pool and the mana abilities on the board as it
     stands, in no order (`mana/available.rs`); a sacrifice, discard, tap, life, counters or exile whether there is
     something to pay it with now; the additional costs static abilities impose; X at its least. No search. It gates
     nothing. Whoever runs the engine in-process calls it: the AI's seat, the bench seat and the scenario harness.
   - A client works out its own (the owner's ruling of 2026-12-15: "the auto-pay options can come from the engine, but we
     don't need to account for cases that require multiple steps to achieve"). The host sends each option's cost as data
     (`OptionCostView`: its mana as it comes to now, {T}, and how many permanents, cards, energy or counters each other part
     takes), no verdict and no copy of the game for it; `Cantrip.Client.LooksPayable` judges it one step a part against the
     pool, one activation of each mana ability the prompt offers (none that costs mana), and the seat's view, and every
     client - the web page, its auto-pass, the auto, random, language-model and tactical seats - reads the `Affordable` it
     sets. What takes more than one step is not accounted for: it may come out unlit, and can still be tried. An offer's targets ask only that a legal
     announcement exists, looking no further than the `min`th candidate (`targets::has_candidates`).
   - Still asked, because a rule asks it: a cast that must be made if able (CR 608.2g: Word of Command, its exactness
     bounded by RX-13 in `rules-exceptions.md`: its own capped search on a hidden copy, `Game::cast_trial`, then `required.rs`),
     a cost a resolving effect asks "you may pay" of (CR 118.3), and a mana ability's own cost (CR 605.3a: a tapped land is
     not offered).
   - `later_boards.rs` (1,682 lines) and its tests (2,494) are gone, and with them every board made after a mana
     ability's activation; what they answered is answered from the board as it stands, `Unsure` (or "may be paid", where a
     rule asks) where a mana ability could change it (`unsure::may_change_by_then`, `unsure::may_free`,
     `unsure::mana_abilities_act`). Auto-mana is unchanged.
   - Left for later: `mana/available.rs` still finds sources of its own rather than reading the one list of mana
     abilities (`pay::window::mana_ability_options`); that is stage 6's.

**Before 4b (found in stage 2's review): done.** A part can't judge whether what it takes is allowed - `takes` gets a
`&dyn Query`, `can_sacrifice` is only on `Game`, and `Payment` doesn't say what the cost pays for, so `cost_banned` and
`may_cause` can't be asked; a sacrifice written as a rule let Village Rites sacrifice under Yasharn (CR 101.2). So no part
asks it: the core judges it from what the part `does`, in one place, `pay/bans.rs`, which knows what the cost is paid for
(`PaymentScope::paid_for`). Every reader of a part - the payment, the question and so the check of its answer, the order's
footprints and the offer - asks `bans::takes` and `bans::payable`, never `PayRule::takes` alone. A permanent a part takes
from the battlefield to a graveyard is sacrificed (`may_sacrifice_for`: the payer's, none that can't be, none a ban on costs
forbids to cast or activate, none a resolving spell can't cause them to sacrifice); a card it takes from a hand to a
graveyard is discarded (none a resolving spell can't cause them to discard, CR 118.12a). Life is `bans::may_pay_life`,
which every reader of a ban on life asks now, and which `Does::draws` will ask in 4c. Beam me up's ban (Marooned) is a
ban on a keyword's act, not on what it does: its part (4b) says so to `bans` beside `does`.

**4. The families**, one after another, since each removes its arms of the executor and the offer; their rules and unit
tests can be written in parallel beforehand.
   - a. The source and the giver: {T}, {Q}, sacrifice, exile, return, discard this, its counters, loyalty, exert.
     The giver's are built: `Does::what` says a part takes what it is given (`What::Source`, `What::Giver`) and nothing is
     asked for it (`Take::given`); `Payment::giver` is the permanent that gave the ability (the scope's granter in a payment,
     `AbilityAcquisition::granter` in the offer); `cantrip_api::pay::given` holds `SACRIFICE_GIVER`, `EXILE_GIVER` and
     `TAP_GIVER`, which `Cost`'s three fields, the executor's `TapGranter` and `MoveSelf::ExileGranter` and their readers
     gave way to. What a given part takes is no cost object kept with the ability (`Query::cost_objects`), and its receipt
     is its place (`CostPart::Part`). The source's moves are built too, each a static of `cantrip_api::pay::source` that
     `SACRIFICE_THIS`, `EXILE_THIS`, `RETURN_THIS`, `DISCARD_THIS`, `UNATTACH_THIS` and `put_self_into_library` now are, so no
     card writes them otherwise: `Cost`'s six fields, the executor's `SacrificeSelf`, `MoveSelf` and `UnattachSelf` and the
     receipts `SelfPermanent`, `ExileSelf`, `ReturnSelf`, `DiscardSelf`, `LibrarySelf` and `UnattachSelf` gave way to them;
     what read the fields asks `Cost::sacrifices_self` and its kin, which read the parts by what they do. "Exile it" takes
     every object a merged source is (`Payment::source_with`, CR 731.3c). Cycling's discard is its keyword's part
     (`cantrip_mechanics::cycling`), paid by `Game::cycle`, so the scope no longer says it. The source's counters, loyalty and
     exert are parts too: `REMOVE_COUNTERS`, `PUT_COUNTERS`, `REMOVE_A_COUNTER`, `LOYALTY_UP`, `LOYALTY_DOWN` and `EXERT` of
     `pay::source`, a part's counters of the kind it names (`PayPart::kind`, `Payment::kind`). `Does::loyalty` says a part is a
     loyalty cost, which is all the core asks to keep a loyalty ability to sorcery speed and once a turn (CR 606.3, the turn
     kept as the part is paid); a minus can't be paid with too few counters (the part's `able`), and counters put where they
     can't be are a ban the core judges from `does` (`Act::PutCounters`, `bans`: Solemnity). What read the fields asks
     `Cost::removes_counters`, `puts_counters`, `removes_any_counter`, `loyalty`, `is_loyalty` and `exerts_self`; counters put
     or removed are never one part twice in a join, as {T} and {T} are. {T} is a part as well, `pay::source::TAP`, which `TAP`
     and the parser's `{T}` give: the executor's `TapSelf` and the receipt `TapSelf` gave way to it, summoning sickness is a
     ban the core judges from `does` (`Does::taps_source`, `bans`: CR 302.6), and the moment the source is tapped is kept as
     the part is paid (`tapped_since`). Whether a cost has {T} is asked of every ability on the hot path, so the parts keep it
     as a bit as they are joined (`PayParts::taps_source`), and `Cost::taps` reads it as cheaply as the field it replaces;
     `Cost::is_at_most_tap` is "{T} or nothing" where the field was once set to ask it, `with_tap` and `without_tap` what
     was written to it. {Q} is in no card the engine has.
   - b. Chosen objects: sacrifice, tap, return, discard, exile, behold, forage, craft, blight, counters from among.
     The permanents are built: `cantrip_api::pay::chosen` holds `SACRIFICE`, `RETURN`, `RETURN_TAPPED`, `EXILE` and `TAP`,
     which `sacrifice`, `return_to_hand`, `return_tapped_to_hand`, `exile_permanents`, `tap_untapped` and
     `sacrifice_together` give, and beam me up's `BEAM_UP` (`cantrip_mechanics::beam_me_up`); `Cost::permanents`,
     `tap_permanents`, `PermanentCost`, the executor's `SpellPayment::Permanent` and the receipt `Permanents` gave way to
     them. A part's filter, its rule of the group and the one object it may not take are the part's (`PayPart::filter`,
     `together`, `except`: Scotty's "other than this"), read as the spell or ability whose cost it is, or as the permanent
     whose static ability applied it (Drought); `Does::counting` says it takes the number it has of permanents chosen
     (`Does::chooses_permanents`), so `Cost::times` multiplies it and a grouped cost to attack adds to it. A ban that is no
     act's (Marooned forbids beaming up) is the rule's own `banned_as`, which `bans` asks beside `does`. What another part
     of the cost taps is the payment's (`Payment::tapping`): a part that taps chosen permanents takes none of it, one that
     takes tapped ones may. An exile of a permanent spell's cost is linked to the spell (`Payment::exile_link`, CR
     607.2q). Several such parts of one cost are parts apart, each choosing its own (CR 118.3), and the permanents chosen
     before the payment began - emerge's (CR 702.119c), a mana ability's option's, a cost to attack's - are the step's
     (`SpellPayment::Part::objects`). A part's receipt is its place (`CostPart::Part`). The offer judges them together,
     each permanent paying one at most (`offer::permanent_costs_payable`), as before. The cards are built too: `DISCARD`,
     `DISCARD_AT_RANDOM` and `DISCARD_HAND` (`discard_cards`, `discard`, `discard_cards_at_random`, `DISCARD_HAND`), and
     `EXILE_FROM_HAND`, `EXILE_FROM_GRAVEYARD` and `EXILE_FROM_A_GRAVEYARD` (`exile_from_hand`, `exile_from_graveyard`,
     `exile_from_graveyard_of`, `exile_from_a_graveyard_of`: evoke's and a pitch spell's, escape's, Night Soil's one
     graveyard); `Cost::discard`, `discard_at_random`, `discard_hand`, `exile_from_hand`, `exile_from_graveyard`,
     `exile_from_graveyard_of` and `exile_from_a_graveyard`, the executor's `Discard` and `ZoneExile` steps and the receipts
     `Discard`, `DiscardHand` and `GraveyardExile` gave way to them. `What::Random` takes its number at random as the part is
     paid, `What::All` all it may (the hand); `Does::adds` says a join of two plain parts of one kind is one part of both
     numbers (`PayParts::try_and`: "discard a card" twice is "discard two cards"), where two filtered ones stay apart. A part
     that takes cards nobody else sees (a hand's) waits for the commit as the old steps did (RX-9). The offer judges the
     parts that take objects of one zone away together (`offer::parts_payable`, `alike`), matched to them where each names
     how many; a graveyard exile counts the cards the cost's discards put there. The executor lists the parts' steps where
     the old steps were (`Steps`: the permanents first, the cards after the counters), so the order it pays them in where
     their order can't matter is the one the scenarios answer. `Cost::sequence`, which kept the parts a whole held past four
     as components, is gone in stage 7: no card prints more than three. No join panics: what the core joins as it plays asks `Cost::try_and`, and a cast
     or an activation whose costs can't be held together is taken back (`add_extra_totals`); `Cost::and` past four gives a
     cost marked `overflowed`, which the payment refuses. The most an implemented cast joins is three (KI-129). Counters
     removed from among permanents are `chosen::REMOVE_COUNTERS_AMONG`: it takes all the permanents with counters it may take
     (`What::All`, a goal of N counters) and `pay` asks which counters (`Game::remove_counters_to_pay`); a part that leaves
     what it took where it is is recorded as `pay` answers. "Blight N" is `chosen::BLIGHT`, its question still blight's
     (`PayRule::told`); blight X is it with X as its number since 4c. Forage's two ways are
     `chosen::FORAGE_BY_EXILING` and `FORAGE_BY_SACRIFICING`, each reporting `Event::Foraged` as it is paid. Behold is
     `chosen::BEHOLD`, `BEHOLD_AND_EXILE` (linked to the spell, CR 607.2q) and `BEHOLD_OF_A_TYPE`, whose creature type is
     announced before anything is taken (`PayRule::announces`, asked as `ChooseSubtype`, read as `Payment::announced`, kept
     with the spell); what the card calls the objects is `PayPart::called`, and a hand's card shown waits for the commit
     (RX-9, from `does`) and stays revealed with the spell or ability (`add_revealed_to_item`). Craft is
     `cantrip_mechanics::craft`'s `EXACTLY` and `OR_MORE` (a goal of so many, each counting one), or a card's own that names
     its materials one by one (`one_by_one`: `Take::slots`, asked one at a time, each among those that leave the later ones
     an object of their own, `slots_filled`); `pay` exiles the source with them in one move, the cost's "exile this" left
     to it (`PayPart::crafts`), and its question is `ChooseCards` with `Purpose::Craft`, which the AI still observes as
     `AskKind::Craft` and the host still sends as the craft prompt. Their receipts are the parts' places. Left for 4b: #3848.
   - c. Numbers: life, energy, X and measured costs. **Life and energy built (2026-12-15):** "Pay N life" and "Pay N
     energy" are `drawn::LIFE` and `drawn::ENERGY`, parts of `Does::draws` (`Draws::Life`, `Draws::Energy`), which add into
     one as plain parts do and are paid over with their cost (`PayParts::times`); "Pay X life" is `drawn::LIFE` with X as its
     number (`pay_x_life`), announced with the spell's or the ability's X up to the life there is (CR 107.3a, 119.4) and
     paid at it. `Cost::life`, `life_at`, `pays_x_life` and `energy` read the parts; `Cost::pay_life`, `pay_energy` and
     `plus_life` (`try_plus_life` where the core adds life as it plays: a way's life, a cost change's, CR 118.8) build them.
     `bans::payable` judges a part that draws from what it draws (CR 118.3, 119.4: 0 life is payable, a life total that
     can't change can pay none but 0, Platinum Emperion, Teferi's Protection, Yasharn), and the offer's life and energy
     totals stay where they were, fed by the mana abilities that may gain life (`offer::payable_after_life`). The executor
     lists their steps after the permanents (`Steps::Life`, `Energy`), where the life and energy steps were; X life is now
     among them rather than last, an order nothing can tell: the engine picks the order only where every order pays the same
     (`order_matters`, life paid first tried against what the other steps may take, CR 601.2h), the payer picks it elsewhere, and
     no implemented cost has X life beside another part listed after it. A life part waits as the old step did where a replacement
     may change it (`Moves::replaced_life`, RX-9). Phyrexian life, a cost change's added life and the life a way of casting
     asks beside its cost stay `SpellPayment::Life` until mana (stage 6). The fields `Cost::life`, `energy` and
     `pay_x_life`, `Bill::x_life` and `SourceText::XLife` are gone. Life now takes a part's place in the cost, so a
     receipt read by place (`CostPart::Part`) counts it, and a cost's ways each hold a life part besides
     (`printed_costs_hold_their_parts`). The host says an X paid in life alone is life (KI-175, its rest open).
     **Blight X built (2026-12-15):** `chosen::BLIGHT` with X as its number (`blight::cost_x`), paid at the spell's X where
     the old step was (`Steps::Blight`), a creature chosen at X = 0 too (CR 701.68b); a spell whose additional cost has a part
     of X announces X (CR 601.2b), as the part's `PayRule::governs` words it, with no bound of the part's own. Soul
     Immolation's "X can't be greater than the greatest toughness among creatures you control" is its `x_rule` (`XRule::AtMost`),
     no longer the core's (`blight_x_most`). `VariableCost::BlightX`, `SpellPayment::Blight`, `CostPart::Blight`,
     `choose_blight`, `pay_blight` and `blight_candidates` are gone. **Measured costs built (2026-12-15):** a part whose X
     measures what it takes (`PayPart::measures_x`) is a rule with `most`, the most its X could be (CR 107.3a): "Sacrifice X
     Squirrels" and "Exile X artifact cards from your graveyard" are `chosen::SACRIFICE` and `chosen::EXILE_FROM_GRAVEYARD` with
     X as their number, a count (`PayRule::COUNTS`); "a creature with mana value X", "a card with mana value X" and "one or more
     artifacts with total mana value X" are `cantrip_mechanics::mana_value_x`'s `SACRIFICE`, `DISCARD` and `EXILE_TOTAL`, the
     mana value a selection part of the question (`select::mana_value_exactly`, `total_mana_value_at_most`), the total checked
     as it is paid. `measured(rule, filter)` gives them. An activation announces X up to `most` of what the rule may take less
     what the bans forbid (`parts::measured_most_now`), more by what the mana abilities could bring where the total may include
     mana (`parts::measured_most`: permanents by then, cards a count takes from the graveyard); the offer's guess calls one
     payable where some X is. The executor lists them last (`Steps::Measured`), where the measured step was, and pays and
     records them as any part (`CostPart::Part`); a discard waits for the commit as any discard does (RX-9). A part of X that
     takes one object counts one where a cost's discards are counted (`PayPart::cards`). `VariableCost::Measured`,
     `MeasuredCost`, `CostTake`, `CostMeasure`, `measured_candidates`, `choose_measured`, `measured_label` and their readers are
     gone. What the AI observes moved in their questions alone, compared over the five cards' scenarios: a total's question
     carries its tally (`Ask::total`, Fabrication Foundry), and a graveyard's shows the whole graveyard with the eligible
     cards among it, as every graveyard part's does (Winter, Cursed Rider); no event or receipt moved in the window.
     **Permanents counted or measured built (2026-12-15):** "Tap X untapped [permanents]" (`tap_x_untapped`), "Sacrifice X
     creatures" (Immoral Bargain, Sword of the Ages), "Sacrifice one or more artifacts" as an ability's X (Radiant Lotus) and
     "sacrifice any number of nonland permanents" (Rottenmouth Viper) are `chosen::TAP` and `chosen::SACRIFICE` measured
     (`PayRule::COUNTS`), "one or more" the rule's `PayRule::least` (`chosen::SACRIFICE_X_ONE_OR_MORE`, X announced from 1).
     Viper's "{1} less for each" is `Cost::less_each` on its measured part: the announcement is no X, the part paid at it
     (`PayParts::at_x`). Plumb the Forbidden's "you may sacrifice one or more creatures", which announces nothing, is
     `chosen::SACRIFICE_ONE_OR_MORE` (`sacrifice_one_or_more`): one question, as many as the payer chooses, none refused - where
     it was two (one, then any of the rest) - and the copies count its receipts (`spell_cost_objects`) rather than `paid`.
     Casualty X is `casualty::X`, measured by its own rule: the power a selection part of the question
     (`select::power_at_least`), every creature shown, and X announced as anything while a creature could pay (the power is read
     only at payment, after the mana abilities and the parts paid before it, CR 601.2g-h), as before. A spell's measured parts
     are read from its costs as they stand (`add_extra_totals` leaves the chosen permanents out), its X up to
     `parts::spell_measured_most`. A measured part at X = 0 is no step. `VariableCost::TapX`, `SacrificeX`,
     `SacrificeOneOrMore`, `SacrificeAnyNumber` and `SacrificeWithPowerX`, `Bill::sacrificed_any_number`, `tap_x_candidates`,
     `power_at_least`, `variable_most` and their readers are gone. **Cards of as many as the payer chooses built
     (2026-12-15):** Loamcrafter Faun's "discard one or more land cards" is `chosen::DISCARD_ONE_OR_MORE`
     (`discard_one_or_more`), a discard as any (RX-9, Tamiyo's ban, from `does`); Nethergoyf's escape exile "with four or more
     card types among them" is `escape`'s own rule (`way_by_types`), the types read as the cards are exiled, a choice short of
     them refused; Tetravus's "exile any number of tokens created with this creature" is a rule in its file. Each is one
     question as before. `Game::may_pay_counted` counts the payment's receipts (`resolution_cost_objects`), where it read
     `Paid::variable`. `VariableCost::ExileFromGraveyardWithTypes`, `DiscardOneOrMore` and `ExileAnyNumber`, `ExileSelection`,
     `SpellPayment::Variable`, `Later::Variable`, `CostPart::Variable`, `Paid::variable`, `variable_candidates`,
     `variable_payable`, `choose_variable_by` and `Discarding` are gone. **Counters removed as many as X built, and
     `VariableCost` gone (2026-12-15):** "remove any number of [kind] counters from this" is `source::REMOVE_X_COUNTERS`
     (`remove_any_number_of_counters`): `REMOVE_COUNTERS` with X as its number, measured by the counters there are, less those
     a removal of a fixed number takes first (`parts::source_counter_x_limit`, which reads the parts). An activation announces
     it with the measured parts (CR 602.2b), a mana ability with its own X (CR 605.3a); a resolving payment chooses it as it
     pays (Tetravus, CR 107.3f), shown as the counters X removes (`removes`), not as a part's words. It is a part as any other
     where it is paid, its receipt `CostPart::Part(place)`; `removes_counters` and `touches_source_counters` leave it out, as
     they left the variable cost out. The Astonishing Ant-Man, Tetravus, the storage lands and the mana batteries use it.
     `VariableCost`, `Cost::variable`, `SpellPayment::SourceCounters` and `CostPart::VariableSourceCounters` are gone.
   - d. What pays for mana or lowers the total: convoke's family, delve, emerge's family. **What pays for mana built
     (2026-12-15):** convoke, improvise, delve and a waterbend cost's taps are rules with `for_mana` (`ForMana`: what an
     object taken must be, whether it pays a symbol of its colors or generic mana alone, whether the part is held to its own
     number, and the `PAY_*` index it is offered by), `pay::for_mana::{CONVOKE, IMPROVISE, DELVE, WATERBEND}`; Heirloom Epic's
     "tap an untapped creature you control rather than pay {1}" is one too, in its file (`ActivatedDef::paid_for_mana_by`,
     which replaced `tap_creatures_for_mana`). They are not mana abilities (CR 605.1a) and are paid in the mana's window
     (CR 601.2g-h). A cast's are `for_mana::of(pay_with, waterbend)`, held beside the cost's parts (`Helpers::for_mana`), not
     among them: they are paid with the mana rather than as steps, and four always fit there. The mana step offers each
     object each part may take (`takes`, less the bans) that would pay a symbol still owed, by its part's index, so the host
     and the AI see the same options; it taps each as chosen, keeps delve's cards to exile in one move with the commit
     (`rule.pay`), and records each object's receipt as its part's place (`CostPart::Part`); convoke's `reports` give the
     `Convoked` it records. The advice reads the same parts (`TapFor::of`). `PayWith` stays the card's data that says which
     a spell has. `Helpers::with`, `waterbend` and `creatures`, `CostPart::Convoke`, `Delve`, `Improvise` and `Waterbend`,
     and the executor's arms for them are gone. An artifact creature is now offered for convoke beside improvise (it was
     offered for improvise alone, so it could not pay a colored symbol, CR 702.51a).

**5. One list of ways** (`cast/ways.rs`, its readers). Any time after 1, beside 2-4: they meet
only in `cast/mod.rs`, where stage 2 moves the cast's tail. **Built for casting spells (2026-12-15):**
   - A way to cast is one type, `Way`: what the cast names it by (`index`: a face, a way of the card's own, overload,
     bestow, fuse), the face a choice among faces names it by (`face_index`), the face cast, what lets it be cast (`By`: a
     permission's `Route`, or a way a permanent gives that is the cost as well) and the alternative cost another object
     gives that it is paid for (`paid_by`).
   - With priority the list is `each_way` (the `Offer`'s producers give it `Way`s, each judged as the spell it would be
     cast that way); the offer is its reader (`castable_ways`, `begun`). An action names its way back by what it names
     (`Way::named`, which replaced `through`), and what a cast is made by is the way's (`Way::made_by`, which replaced
     `cast_made_by`): the act, the menu rows' costs and the payability guess (`advice`), and the menu rows' words
     (`describe`, `life_for_cast`) all read it.
   - As an effect resolves the list is `resolution_ways`: the faces where the card is, and for a cast paying its own costs
     each cost of each face as a way (mana cost, a way of its own, overload, a way a permanent gives, an alternative
     cost another object gives). `cast_ways_as` gives its faces and the cast asks the face, then the cost, from
     it; a cost's words are the way's (`Way::cost_label`). `terms_ways`, `cost_choices` and `CostFrom` are gone. A face
     with no cost to be cast for is no way to cast the card (CR 118.6a), so an effect no longer asks "may you cast it" of a
     card that can't be cast (Chandra, Torch of Defiance and Lotus Bloom), as priority never offered it.
   - One producer makes the list (`Ways`): a face for its mana cost, a way of the card's own, overload, bestow, fuse,
     aftermath, a way a permanent gives, an alternative cost another object gives, each once. When the card would be cast
     (`When::Priority { instants }` or `When::Resolution { own, x }`) decides what differs: the speed (with priority each
     way on its own pass, the lazy `Speed::of_judged` kept; as an effect resolves none), which permissions there are (every
     route from where the card is, or the effect alone, `Route::effect`, which names the one cost where the cast is not for
     the card's own, CR 118.9a), which of the card's own ways are open (`way_open_during_resolution`), the ways permanents
     give (as an effect resolves, those to a card in its caster's hand), an X that can't be 0 with a cost that has none
     (`keeps_x`), and how the spell is judged: with priority by the offer (`judging_cast`, `SpellsAsCast`, `begun`), as an
     effect resolves after the list is made, each face once (`judged_as_it_resolves`: `cast_only_if_met`,
     `forbidden_as_cast`, the targets where the card is and as the spell, `targets_as_cast`; overload needs no target). The
     faces a choice among them names are the list's (`faces_of`), and a face's costs come in one order (`Way::order`).
     `cast_ways_where_it_is`, `costs_of_face`, `overload_and_bestow_ways`, `face_down_ways_during_resolution` and
     `given_ways_during_resolution` are gone. An aftermath half is cast from a graveyard by any permission to cast the card
     from there (CR 702.127a), as an effect resolves did already: with priority, Songcrafter Mage's harmonize or a
     permission to cast it from another player's graveyard no longer leave it out.
   - Not in the list: `cast` still takes the way's number, its terms and what it is made by, since a cast as an effect
     resolves is made on the effect's terms (life, a discard, a copy, X, "if able"), one for cards discarded is paid for no
     way, and a transformed or face-down cast by an effect is no way of the card's; so `cast_way_costs` still finds a way's
     cost by its number. Playing a land (`lands.rs`) is a special action with no cost but what a way a permanent gives
     asks, no speed of its own and permissions of its own (`lands`, the land plays left), so it is not a way in the list;
     nor is the companion's special action. The `Asking` of an asker is stage 7's.

**6. Mana** (`mana/`, `pay/mana.rs`): the relation and the defined {X}; two landings. (The one list of mana abilities is
stage 3b's.) Any time after
3, but not beside 4d. **6a, the relation: built (2026-12-15)**, `mana/spending.rs` (`engine-design.md`, "Which mana pays
which symbol"); the API's question to a `spend_any_mana` rule is `SpendingAsked`, the name `Spending` being the
relation's. Auto-pay's choices on the scenarios of every mana-restriction, "as though", any-color and defined-X card are
unchanged, event for event. **6b, the defined {X}: built (2026-12-15)**: `ManaCost::defined_x(n)` sets `x_defined`, an {X}
no one announces or chooses, paid as what it comes to (`ManaCost::comes_to`); the resolving payments where the text defines
X pay it with `may_pay` (`PayX` is the bound of a chosen X alone), a permission's (`PlayGrant::instead_for`, Hama's) is the
same shape, read by the cast as it begins and by the advice, and a cost to attack or block keeps it until it is paid.
`PayX::Is` and `CastTerms::instead_x` are gone. Auto-pay's choices, every event, every request and the AI's observations
and their encoded bytes on the 103 scenarios of the defined-X cards, Rosheen Meanderer's and the activations whose X the
text defines are byte-identical before and after.

**7. The end:** what is left of `Cost`'s fields, `components`, `CostPart`'s variants (a receipt names
the part's place) and `parts.rs` are deleted; `Asker::instance` too. `engine-design.md` is brought up to date and this
file folded into it. **Built (2026-12-15) but the askers and the fold:** `Cost` is `mana` and `parts`. A waterbend cost is
`pay::for_mana::WATERBEND` with its own generic mana as its number, one with X for each {X} (`Cost::waterbend`,
`Cost::bends`, `Cost::total_mana`), paid with the mana as before. "Choose [an object]" is `pay::chosen::CHOOSE`
(`Cost::choose`; `Does::chooses_only`: the question its card words, the object kept with the spell or ability in the
order its step is listed, after a spliced spell's prefix), so two of them are two parts. `CostPart` is the part's place.
`parts.rs` is gone, each function in the module whose job it is (`offer`, `bans`, `executor`, `window`,
`cast::announce`, `cast::cost`). Every request, event and AI observation of the 7601 scenarios is byte-identical before
and after each. **Still to do:** `Asker::instance` and `Asker::spell` become `asks: Asking`, with no default: about 150
`Asker::new` calls and 90 literals with no instance, most of them the static hooks of `static_rules.rs` (`StaticAsker`),
each a `CardDef` field with no place in an ability list yet - those places are the work. Then this file is folded into
`engine-design.md`.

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
| #4230, #4231, #4232, #4241 | Stage 3: offered, and paid as the player activates their mana abilities |
| #4193, #4229, Ghalta's total, Cosmogoyf's exile | Stage 3: offered whatever the guess says |
| #4228 | Superseded: Word of Command's search (RX-13) judges whether the cast can be made; `required_x` is gone |
| #4189, #4200, #4220 | Landed. Parts add nothing to a take-back |
| #3334, #3802 | Stage 6 |
| #3318 | Stage 3, by decision: an unstated yield is Maybe, and the X advised is the most that is Yes |
| #3848 | Stage 4b: what a cost taps is claimed in the search, as a mana ability's own taps are |
| #4210 | The askers: stage 2 for a cost paid "once each turn", the sweep for permissions |
| The causes of #4119, #4125, #4126, #4131 | Stage 5 |
| The causes of #4136, #4204 | Stage 2 for payments, the sweep and stage 7 for the rest |
| KI-108 | Stage 3: an over-offer is how every play is offered now, by decision; the guess says `Unsure` |
| KI-116, KI-172 | `words`: the host from stage 2, each kind of cost with its family in 4 |
| KI-175 | Stage 4c: an X paid in life alone says so (built); one paid in mana as well is the client's |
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
