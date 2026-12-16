//! What happened, as the rules record it: the events triggers listen for and the game log is made of.

use cantrip_state::*;

use crate::history::Cast;
use crate::card::{CardDef, PlayerCounter};

/// What a coin flip came to (CR 705.2): a flip its player called is won or lost; one that cares only whether it comes up
/// heads (Ral Zarek, Guest Lecturer's "the number of coins that came up heads") is heads or tails, and no one wins or
/// loses it. An effect may fix a flip's result and that its player wins it (CR 705.3): such a flip came up heads and was
/// won (`WonHeads`), whether or not it was called - one that cared only about heads is won too (Edgar, King of Figaro's
/// ruling).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CoinFlip {
    Won,
    Lost,
    Heads,
    Tails,
    WonHeads,
}

impl CoinFlip {
    /// Its player won it (CR 705.2, 705.3): what "whenever you win a coin flip" sees.
    pub fn won(self) -> bool {
        matches!(self, CoinFlip::Won | CoinFlip::WonHeads)
    }

    /// It came up heads: what an effect that cares only about heads counts (CR 705.2).
    pub fn heads(self) -> bool {
        matches!(self, CoinFlip::Heads | CoinFlip::WonHeads)
    }
}

/// The damage's combat designation, its source's five colors as it dealt damage (CR 120.3, 609.7), and whether its recipient
/// was a creature as it was dealt the damage (CR 120.3d-e).
/// Kept in one byte so adding excess information does not enlarge every event in the history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamageKind(u8);

impl DamageKind {
    pub const fn new(combat: bool, colors: ColorSet) -> Self {
        Self(colors.0 | ((combat as u8) << 5))
    }

    /// The same, dealt to a permanent that was a creature as it was dealt the damage (`creature`), whatever it is since: "deals
    /// damage to a creature" asks what the recipient was then (Runesword's "if the creature deals damage to a creature this
    /// turn"). Damage to a player, or to a permanent that was no creature then (a planeswalker, a battle), is not.
    pub const fn to_creature(self, creature: bool) -> Self {
        Self(self.0 | ((creature as u8) << 6))
    }

    pub const fn is_combat(self) -> bool {
        self.0 & (1 << 5) != 0
    }

    /// Whether the recipient was a creature as it was dealt the damage (`to_creature`, CR 120.3d-e).
    pub const fn dealt_to_creature(self) -> bool {
        self.0 & (1 << 6) != 0
    }

    /// The source's own colors as it dealt the damage, which the rules keep whatever makes it colorless as a source of
    /// damage for a while (Ghostly Flame's ruling: "the color was not removed from the damage"). What "a red source" asks
    /// of past damage is `Query::damage_colors` over these.
    pub const fn own_colors(self) -> ColorSet {
        ColorSet(self.0 & 0b1_1111)
    }
}

/// A single source's damage after replacement and prevention (CR 120.3, 120.10).
/// `target` is the actual recipient, including redirection; `excess` is damage actually dealt above lethal damage,
/// or the recipient's loyalty or defense before the damage. Players have no excess damage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamageResult {
    pub target: Target,
    pub amount: u32,
    pub excess: u32,
}

pub use cantrip_state::{CostOrigin, CostPart};

/// A player's mill (CR 701.17) as it was carried out: `cards` are the new objects `Game::mill` returns, and `count` is the
/// number the instruction became once the effects that change it applied (CR 614.1a, 614.6: The Water Crystal's "that
/// many cards plus four instead"), which the library may not have held all of (CR 701.17b). "When you do" reads both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MillResult {
    pub cards: Vec<ObjectId>,
    pub count: u32,
}

/// One thing that happens at one time with others, as a part of one event: what several players do at once as an instruction
/// says (CR 101.4, `Game::together`), and what the effects that replaced or prevented parts of an event do besides (CR 614.6,
/// 615.5, [`ReplacementThen`](crate::ReplacementThen)). It holds the actions another's of the same kind has to be merged
/// with, or be seen at once with; anything else a card does is its own code.
///
/// Each part is settled before it is named, as the rules have it chosen (CR 101.4, 608.2h). It is done by the player whose
/// instruction or effect it is (CR 609.1) - who creates the tokens and puts the counters - in the words of its text (CR 612),
/// and a part of nothing (an amount of 0) is none.
#[derive(Clone, Copy)]
pub enum Together {
    /// `player` sacrifices `permanent` (CR 701.21a), judged as `Game::sacrifice_each` judges it.
    Sacrifice { player: PlayerId, permanent: ObjectId },
    /// `card` is discarded by its owner (CR 701.9), judged as `Game::discard_together` judges it.
    Discard { card: ObjectId },
    /// `player`'s life changes by `amount`, signed (CR 119.3). Each is its own occurrence, never added to another: a player who
    /// loses 4 life "the appropriate number of times" (Rottenmouth Viper) is named once for each, the two halves of an exchange
    /// of life totals (CR 701.12c) are a gain and a loss, and an effect that gains 2 life "for each of them" names one gain of
    /// it all (Angel of Vitality's ruling).
    Life { player: PlayerId, amount: i32 },
    /// `source` deals `amount` damage to `to` (CR 120.2): all of it one damage event.
    Damage { source: ObjectId, to: Target, amount: u32 },
    /// `player` creates `count` tokens (CR 701.7a): all of them, whoever's effects they are, in one creation.
    CreateTokens { token: &'static CardDef, player: PlayerId, count: u32 },
    /// `count` counters are put on `on` (CR 122.6): one placement of all that player puts on it in the event, whichever sources and
    /// effects they are for (Vizier of Remedies' ruling on several sources with wither).
    PutCounters { on: ObjectId, kind: CounterKind, count: u32 },
    /// `count` counters are removed from `from`, or as many as it has (CR 122.1).
    RemoveCounters { from: ObjectId, kind: CounterKind, count: u32 },
    /// The top `count` cards of `player`'s library are exiled (CR 406.2), or all of them when there are fewer: by number, so
    /// that two effects that each exile some exile different ones.
    ExileFromTop { player: PlayerId, count: u32 },
    /// `player` mills `count` cards (CR 701.17a): one mill of all they mill in the event.
    Mill { player: PlayerId, count: u32 },
}

/// What a verb that takes permanents off the battlefield did - `Game::sacrifice` (CR 701.21a), `Game::destroy_all` (CR
/// 701.8a). A merged permanent is one permanent (CR 731.2) that becomes one new object for each of its cards and tokens as
/// it leaves (CR 731.3c), so the two are kept apart: `permanents` are the permanents that left, by their ids on the
/// battlefield, a merged one once; `objects` are every new object they became. "For each creature sacrificed this way",
/// "that many", "a card for each permanent destroyed this way" count `count()`; what is then done to the cards ("exile
/// them") is done to `objects()`. There is no `len`: the number of objects is not the number of permanents.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LeftBattlefield {
    permanents: Vec<ObjectId>,
    objects: Vec<ObjectId>,
}

impl LeftBattlefield {
    /// The permanents that left (by their old ids, each once) and the new objects the verb returned.
    pub fn new(permanents: Vec<ObjectId>, objects: Vec<ObjectId>) -> Self {
        LeftBattlefield { permanents, objects }
    }
    /// Whether nothing left: "if you do", "if you sacrificed it" asks this.
    pub fn is_empty(&self) -> bool {
        self.permanents.is_empty()
    }
    /// How many permanents left: a merged permanent counts once (CR 731.2).
    pub fn count(&self) -> u32 {
        self.permanents.len() as u32
    }
    /// The permanents that left, by their ids on the battlefield (their last-known information, CR 608.2h), in the order
    /// their moves were made. `Query::obj(old).became` is the new object its own move made.
    pub fn permanents(&self) -> &[ObjectId] {
        &self.permanents
    }
    /// Every new object the permanents became, in order: each card of a merged permanent (CR 731.3c).
    pub fn objects(&self) -> &[ObjectId] {
        &self.objects
    }
    /// The new objects, as `objects`.
    pub fn into_objects(self) -> Vec<ObjectId> {
        self.objects
    }
}

/// One thing that happened. Each names what it is about by id; a zone change names both the old object and the new
/// one it became (CR 400.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// An object paid a part of one of a spell's costs (its receipt); its identity is the one before any zone change.
    CostObjectPaid { spell: ObjectId, object: ObjectId, receipt: u32 },
    /// An old permanent paid a part of a stack activation's cost (its receipt).
    AbilityCostObjectPaid { serial: u32, object: ObjectId, receipt: u32 },
    /// A distinct payment requested by a resolving spell or ability; its identity is its journal position.
    ResolutionPaymentBegan { payment: u32, source: ObjectId, payer: PlayerId, resolving: Option<u32> },
    /// An object paid a part of that resolution payment, identified before any zone change.
    ResolutionCostObjectPaid { payment: u32, source: ObjectId, payer: PlayerId, object: ObjectId, receipt: u32 },
    /// A token made by an ability, with the exact linked text and acquisition (CR 607.2c, 607.5).
    TokenCreatedByAbility { token: ObjectId, by: Linked, ability: AbilityRef },
    /// One locked total payment for a declaration of attackers (CR 508.1h-j).
    CombatPaymentBegan { payment: u32, payer: PlayerId },
    /// An object paid a part of the cost `source` imposes for `attacker`'s attack.
    CombatCostObjectPaid { payment: u32, source: ObjectId, attacker: ObjectId, payer: PlayerId, object: ObjectId, receipt: u32 },
    /// An ability copy's serial and the serial it copied, including copies of copies.
    AbilityCopied { copy: u32, original: u32 },
    /// An actual permanent sacrificed by an entering object's own replacement (CR 614.1c, 701.21a).
    /// `entering` is its pre-entry identity; `text` is that replacement's linked card. The old sacrificed
    /// object retains its last-known characteristics, and the entrant's `became` identifies its one new incarnation.
    EntrySacrifice { entering: ObjectId, text: CardId, sacrificed: ObjectId },
    /// An entry replacement stopped this attempt without a zone change. A later attempt of the same object is distinct.
    EntryAttemptFailed { entering: ObjectId },
    /// A spell became cast (CR 601.2i), with how many spells its caster has cast this turn, this one included. `options` has a
    /// bit for each optional cost its abilities offer as it becomes cast (`TriggeredDef::cast_option`), in the order it has them,
    /// set where that cost was paid: the "when you cast this spell, if its cost was paid" of each instance reads its own (CR
    /// 702.153b). An object has at most `MAX_ABILITIES` (32) abilities, so each has its bit.
    SpellCast { spell: ObjectId, player: PlayerId, nth: u32, options: u32 },
    /// An object or player became the target of a spell or ability (CR 115.10). `by` is the spell, or the source of the ability;
    /// `ability` says which it was, since an ability's source can itself be a spell on the stack ("when you cast this spell").
    /// `serial` is that spell's or ability's own stack item (`StackItem::serial`), what `Target::Ability` names an ability by:
    /// "that spell or ability" (ward, CR 702.21a) is that very item, whatever else of the same source is on the stack and
    /// wherever it is - one whose target was changed (CR 115.7) is often not the top one.
    BecameTarget { target: Target, by: ObjectId, controller: PlayerId, ability: bool, serial: u32 },
    /// An object moved between zones. A token's creation comes from no zone (`Zone::GONE`).
    ///
    /// `part`: `new` is one of the merged permanent `old`'s components other than its topmost, put into `to` as `old` left the
    /// battlefield (CR 731.3) - one permanent left, recorded by its own move, and each other card or token came along with it.
    /// Its `from` is `Zone::GONE`, so what asks what left the battlefield sees the permanent once (the release notes: "one
    /// creature died, three cards were put into the graveyard"); what asks where a card was put from asks
    /// `Event::moved_from`, which says the battlefield.
    ZoneChange { old: ObjectId, new: ObjectId, from: Zone, to: Zone, reason: ZoneReason, part: bool,
        /// For an arrival on the battlefield, the player instructed to put it there (CR 110.2a, 608.2c), independently of
        /// its owner or entering controller. None for other moves or an actorless rules/setup action. Thelon's Chant and
        /// Tourach's Chant name this player; entry replacements changing only control do not change who put it there.
        put_by: Option<PlayerId>,
        /// The old permanent this Aura enchanted when it left the battlefield (CR 400.7f): it left in this same move
        /// batch, or the Aura followed it to its owner's graveyard by the unattached-Aura state-based action (704.5m).
        /// Rules-derived from the actual moves after replacement, never inferred from a later unrelated move.
        enchanted_left: Option<ObjectId>,
        /// Continuous hand visibility on each side of this move. These are actual-time observations, not a later
        /// query of a revealing source that may have left. The old and new sides can differ in a simultaneous batch.
        from_revealed_hand: bool,
        to_revealed_hand: bool,
        /// For a move into a library: the move shuffled it in (CR 701.24a: a replacement's "shuffle it into its owner's
        /// library instead"), rather than putting it on an end of the library. The library is shuffled once the move is
        /// done (`Event::Shuffled`, whose `with_move` names the move), and keeps on their ends the cards the same move put
        /// there (CR 701.24g). False for a card an instruction puts in a library and then shuffles in, as its own act.
        shuffled_in: bool,
        /// For a move into a library: it is one of two or more cards the move put on the same end of it together, which
        /// their owner arranges there in an order they don't reveal (CR 401.4, 731.3a) - before the move is recorded
        /// (cards a replacement sent there, a merged permanent's) or by the instruction that asked for the move, after it
        /// (`put_into_library`: on top, on the bottom, or at a depth; at random, `Event::Randomized` follows).
        arranged: bool,
        /// The first of the move's `arranged` records, in the history's order: the arranged records from it up to the next
        /// one so marked are one move's. A reader that may not see the order tells the cards one move arranged apart from
        /// those of another move put on the same library right after it, which are told in the order they happened.
        arranged_first: bool,
        /// The object whose replacement effect last changed where it went (CR 614.1a; `ZoneChange::sent_by`), or
        /// `ObjectId::NONE`: a card Kalitas, Traitor of Ghet exiles in place of a death was exiled by Kalitas, not by
        /// whatever destroyed the creature (the record's `cause`).
        sent_by: ObjectId },
    /// Damage was dealt. `controller` and `kind.own_colors()` are the source's as it dealt it (CR 120.3, 609.7): "damage red
    /// sources you controlled dealt this turn" counts a source that has since changed controller or color, or left (Temple of
    /// Power's ruling), and a spell's or an ability's source by what it was on the stack or the battlefield then - its colors
    /// as a source of damage read through `Query::damage_colors`.
    Damage {
        source: ObjectId, target: Target, amount: u32, kind: DamageKind, controller: PlayerId,
        /// Total excess damage this recipient was dealt by ALL sources in this simultaneous damage event (CR 120.10).
        /// Repeated on each source's record for that recipient: never sum it across those records or attribute it to
        /// that source alone. A trigger about the recipient uses the batch's other records for its source restrictions.
        recipient_excess: u32,
        /// The last-known row that keeps the source as it was when it dealt the damage (`history::DamageDealt::chars`):
        /// "a creature that, at the time it dealt that damage, was an Assassin creature" (freerunning, CR 702.173a) asks
        /// what it was then, whatever it has become or wherever it has gone since.
        known: u32,
    },
    /// Damage that would have been dealt was prevented (CR 615.6, 615.13): `amount` of what `source` would have dealt to
    /// `target`, by the prevention effect of `by` - the permanent whose static ability it is, the source of a resolved
    /// prevention effect, the protected permanent or the source of a player's protection (CR 702.16e). One event each time
    /// a prevention effect is applied to a damage event and prevents some or all of it, before what is left is dealt;
    /// what "if damage is prevented this way" (CR 615.5) would ask. `combat` says whether it would have been combat damage.
    DamagePrevented { source: ObjectId, target: Target, amount: u32, combat: bool, by: ObjectId },
    LifeChange { player: PlayerId, delta: i32 },
    Drew { player: PlayerId, card: ObjectId },
    /// A card was discarded (CR 701.9a): `card` is the object it became where it went. `undefined` when a replacement put it
    /// into a hidden zone instead of its owner's graveyard without its being revealed (Library of Leng): every value of its
    /// characteristics is undefined (CR 701.9c), its abilities among them (CR 109.3), for its own triggers and for anything
    /// that asks what was discarded (`cantrip_mechanics::hand::discarded_card`) - though the card itself, in that zone, is
    /// what it is to a later search or draw.
    Discarded { player: PlayerId, card: ObjectId, undefined: bool },
    /// Cards were revealed to every player (CR 701.20a).
    Revealed { player: PlayerId, card: ObjectId },
    /// An effect keeps a revealed object visible while its instruction is in progress (CR 701.20a).
    /// Bookkeeping only: the actual reveal is the separate `Revealed` event.
    EffectRevealScope { card: ObjectId, open: bool },
    Countered { spell: ObjectId },
    /// An ability was activated (CR 602.2, 605.3): `ability` of `source`, by `player`; `by` names the other object whose effect
    /// gave the source that ability (CR 113.2c, 613.1f: Chromatic Lantern's mana ability on a land, an Equipment's ability on
    /// the creature), with the ability, or is `Grant::NONE` for one of the source's own (`Grant::some` reads it).
    /// Which instance of the ability it was (CR 113.2c) is the record after it where that is not the source's own text
    /// (`ByInstance`, `History::instance_of`): rare, and kept out of every record's size.
    AbilityActivated { source: ObjectId, ability: AbilityRef, player: PlayerId, by: Grant },
    /// Which instance of an ability (CR 113.2c) the record just before this one names, where it is not the source's own text
    /// (`AbilityAcquisition::OWN`): the ability activated (`AbilityActivated`, captured before its costs were paid), the one
    /// that resolved (`Resolved`), whose modes were chosen (`ModesChosen`), that let its controller do something (`Done`),
    /// that let a land be played or a card cast (`LandPlayed`, `Cast`), or whose cost was paid (`PaidAlternative`). It tells
    /// independent identical acquisitions apart (CR 602.5b-c): a permanent that became a copy of another has that one's
    /// abilities, none of them used. `History::instance_of` reads it. It is no event of its own - nothing triggers on it and
    /// no kind files it - and, rare, kept out of every record's size. Recorded with the one it is about, before anything that
    /// one triggers (`Cx::emit_by`).
    ByInstance { instance: AbilityAcquisition },
    /// A creature was declared as an attacker (CR 508.1). `known` is the last-known row (`GameState::last_known`) that keeps
    /// its characteristics as it was declared, which "you attacked with a Rogue" asks of it once it has changed, left or
    /// changed controllers (`history::Attacked::chars`). `defending` is its defending player as it attacked (CR 508.5,
    /// `Attacker::defending`), which stays its defending player though what it attacks change controller or leave combat.
    Attacks { attacker: ObjectId, defender: Target, known: u32, defending: PlayerId },
    /// An optional cost to attack (CR 508.1g) was paid as `attacker` was declared an attacker (CR 508.1j): the cost of the
    /// `instance`th of the attacker's abilities that are `ability` (counted from 0 in the order it has them; two of one card's
    /// enlist are two instances, CR 702.154d), which is `option`. `tapped` is the creature the cost tapped - for enlist the
    /// creature enlisted (CR 702.154c: `attacker` enlists it) - or `ObjectId::NONE`. Emitted with the declaration's `Attacks`;
    /// the linked "when you do" ability (CR 607.2h, `TriggeredDef::attack_option`) of that instance triggers on it, the core
    /// owning that trigger, and "whenever this creature enlists a creature" reads it.
    PaidToAttack { attacker: ObjectId, option: AttackOption, ability: AbilityRef, instance: u8, tapped: ObjectId },
    /// A Class became a level (CR 717.2a).
    ClassLevel { object: ObjectId, level: u8 },
    /// `player` cycled `card` (CR 702.29c): discarded it to pay the cost of a cycling or typecycling ability (CR 702.29f,
    /// `ActivatedDef::cycling`), and no other "Discard this card" cost (channel). In the discard's batch, after its
    /// `Discarded`, and naming the same object: the card where the discard put it (CR 400.7).
    Cycled { card: ObjectId, player: PlayerId },
    /// A player looked at a card (a look at one card of a hand, at a card exiled face down): kept for the history, and
    /// seen by that player alone.
    Looked { player: PlayerId, card: ObjectId },
    /// A library was searched (CR 701.23).
    /// `player` searched the library of `library` (CR 701.23, 701.23f): their own, or another player's.
    Searched { player: PlayerId, library: PlayerId },
    /// `player` tapped an untapped permanent (CR 701.26a): the player whose instruction, cost or turn-based action did it - the
    /// controller of the spell or ability whose effect says "tap" (or the player it tells to tap their own), the player paying a
    /// cost that taps it (CR 601.2h, 602.2b), the active player for the creatures an attack declaration taps (CR 508.1f) or an
    /// enlist cost. Never recorded for a permanent that was already tapped. "Whenever you tap an untapped creature an opponent
    /// controls" (Hylda of the Icy Crown) reads it: a spell or ability that tells an opponent to tap their own creature is
    /// that opponent's doing, not yours.
    Tapped { permanent: ObjectId, player: PlayerId },
    /// A tapped permanent became untapped (CR 701.26b). Never emitted for a prohibited untap, an already untapped
    /// permanent, or an untap replaced by removing a stun counter (CR 122.1d). Wake Thrasher and Mesmeric Orb listen
    /// for this event; a simultaneous untap announces all its events in one batch (CR 603.2c).
    Untapped { permanent: ObjectId },
    /// A player exerted a permanent (CR 701.43a-c), independently of tapping or paying an attack cost.
    /// Each exertion is recorded even when the permanent was already untapped or exerted.
    Exerted { permanent: ObjectId, player: PlayerId },
    /// A permanent was tapped for mana (CR 106.12, 605.1b): a mana ability with {T} in its cost was activated by `player` and
    /// resolved. `produced` is the mana that ability added (CR 106.12a), of any restriction - not what the triggered mana
    /// abilities it triggers add: "one mana of any type that land produced" reads it. Either kind of observer triggers only
    /// when it produced some mana (CR 106.12a): ordinary observers use the stack; triggered mana abilities it triggers
    /// (`TriggeredDef::mana_ability`) resolve at once, where the tap happens.
    TappedForMana { permanent: ObjectId, player: PlayerId, produced: ManaTally },
    /// `player` spent `mana` that `source` produced (CR 106.3; `ObjectId::NONE` for a player's own mana ability, CR 605.1a)
    /// to pay a cost of `on` (CR 601.2h, 602.2b, 118.3a): to cast it, a spell on the stack, if `cast`; otherwise an ability
    /// of it, or a payment as something resolves. One record for each source a payment took mana from, recorded as the
    /// payment is made, so a spell's come before its `Cast`: "using mana produced by [this]", "mana from a Treasure was spent
    /// to cast it" (`History::mana_spent_to_cast`). Only recorded.
    /// `rider` is the "when that mana is spent" delayed ability the mana carried (`ManaFrom::rider`), 0 for none. `kinds` is
    /// what the source was as it produced the mana - snow (CR 107.4h), a Treasure, a creature (`ManaFrom::kinds`) - which the
    /// source itself no longer says: it may have changed or gone since. One event for each source, rider and `kinds`, so all
    /// of `mana` is of that or none of it: "mana from a Treasure" is asked of it (`History::mana_from_spent_to_cast`).
    ManaSpent { player: PlayerId, source: ObjectId, on: ObjectId, cast: bool, mana: ManaTally, kinds: SourceKinds, rider: u32 },
    /// Of the mana `player` spent to pay a cost of `on` (as `ManaSpent` says), `n` of the type `mana` paid its X, where only
    /// some mana may be spent on X ("Spend only black and/or red mana on X", CR 107.3, 601.2h): which mana pays which part
    /// of a cost is the payer's choice as it is paid, and the mana's own type, not one it was spent as though it were (CR
    /// 609.4b). One record for each type, after the payment's `ManaSpent`: "the amount of {B} spent on X" (Soul Burn).
    /// Only recorded.
    SpentOnX { player: PlayerId, on: ObjectId, cast: bool, mana: Mana, n: u32 },
    /// `creature` convoked `spell` (CR 702.51c): it was tapped to pay for mana in the spell's total cost (CR 702.51a,
    /// 601.2h) as the spell was cast. Recorded as it is tapped, right after its `Tapped`, so a spell's come before its
    /// `Cast`; a tap for mana or for improvise is no convoke. It names the creature and copies nothing out of it: what it
    /// is now, or was as it last existed, is its row (CR 608.2h). Only recorded: "creatures that convoked it" asks
    /// `History::convoked`.
    Convoked { creature: ObjectId, spell: ObjectId },
    /// `creature` became tapped to pay `spell`'s teamwork cost (CR 702.194a, 601.2h): the additional cost "tap any number of
    /// creatures you control with total power N or more" it was cast with. Emitted for each creature tapped, right after its
    /// `Tapped`, as the spell is cast, so "whenever [this] becomes tapped to pay a teamwork cost" triggers once the cast is
    /// complete. A tap for mana, for convoke or for any other cost is none.
    TappedForTeamwork { creature: ObjectId, spell: ObjectId },
    /// `creature` crewed `vehicle` (CR 702.122b-c): it was tapped to pay the cost of the Vehicle's crew ability (not saddle's, nor
    /// any other cost that taps creatures). Emitted for each creature tapped, after the cost's taps (announced together), as the
    /// ability is activated, so "whenever [this creature] crews a Vehicle" triggers once the activation is complete (Canyon
    /// Vaulter). It names the creature and copies nothing out of it: what it is now, or was as it last existed, is its row
    /// (CR 608.2h). "Creatures that crewed it this turn" asks `History::crewed`.
    Crewed { creature: ObjectId, vehicle: ObjectId },
    /// `creature` saddled `mount` (CR 702.171c): it was tapped to pay the cost of the permanent's saddle ability, the saddle
    /// counterpart of `Crewed`, emitted the same way (Canyon Vaulter). "Creatures that saddled it this turn" asks `History::saddled` (Giant Beaver).
    Saddled { creature: ObjectId, mount: ObjectId },
    /// `card`, now in exile, became plotted (CR 702.170a): it was exiled to pay a plot special action, or an effect said it becomes
    /// plotted (Aven Interrupter). It names the card where it is in exile - a new object (CR 400.7) - and its owner, who may cast it
    /// for free as a sorcery on a later turn (CR 702.170d). "When this card becomes plotted" (Aloe Alchemist) is the card's own ability,
    /// functioning in exile.
    Plotted { card: ObjectId, player: PlayerId },
    /// A permanent became saddled (CR 702.171a-b): the resolution of a saddle ability, as the permanent is given the designation. A
    /// permanent that was already saddled this turn becomes saddled again when another saddle ability resolves (it is "saddle N"
    /// that makes it so, whatever it was), which is why "becomes saddled for the first time each turn" is a limit (Stubborn
    /// Burrowfiend). Not emitted for a permanent that has left the battlefield by then. The creatures that were tapped to pay for
    /// it are `Saddled`, at activation.
    BecameSaddled { permanent: ObjectId },
    /// A player became the monarch (CR 726.1, 726.4): it was not theirs before.
    BecameMonarch { player: PlayerId },
    /// A player took the initiative (CR 727.1), even one who had it (CR 727.5): what makes them venture into Undercity
    /// (CR 727.2).
    TookInitiative { player: PlayerId },
    /// Creatures were declared as attackers (CR 508.1): "whenever you attack" (CR 508.1m). Not for creatures put onto
    /// the battlefield attacking (CR 508.4).
    AttackersDeclared { player: PlayerId, count: u32 },
    /// A creature the active player could have declared as an attacker, recorded as attackers are about to be declared (CR
    /// 508.1), before anything is chosen: one of some legal declaration that pays no cost to attack (CR 508.1c-d, 508.1h;
    /// `AttackRules::free_attackers`, the owner's ruling of 2026-11-29) - an attack that costs something, whether or not it
    /// could have been paid, counts for nothing. Recorded whatever is then declared, attackers or none, and not at all for a
    /// combat with no declaration (a skipped combat, no creature able). The object as it was (CR 400.7): what Season of the
    /// Witch's "creatures that couldn't attack" reads (`History::could_attack_this_turn`). Recorded only, for the history.
    CouldAttack { creature: ObjectId },
    /// A creature blocks an attacker (CR 509.1, 509.1g): one event for each blocker and each attacker it blocks, so an
    /// attacker blocked by two sees both, and a creature blocking several attackers (CR 509.1a) has one for each. `declared`
    /// marks one event of each new blocker: the first attacker it was declared or caused to block. The other members of that attacker's
    /// band, which it blocks too (CR 702.22h), and the other attackers a creature that can block several was declared to
    /// block come as `declared: false`. "Whenever this creature blocks" (CR 509.3a) reads the declared one alone, triggering
    /// once however many it blocks; "whenever it blocks a creature" (CR 509.3b) and "becomes blocked by a creature" (CR 509.3d)
    /// read each. An effect changing the attacker of an already-blocking creature emits `declared: false`.
    Blocks { blocker: ObjectId, attacker: ObjectId, declared: bool },
    /// An unblocked attacking creature became blocked (CR 509.3c): once for the creature, however many blockers
    /// were declared, or when an effect makes it blocked. Further blockers do not repeat the transition.
    BecameBlocked { attacker: ObjectId },
    /// This creature had first strike or double strike as the first combat damage step began (CR 510.4).
    /// Historical information, not damage dealt: a creature assigning no damage still has it. Reassignment and removal
    /// of its last attacker must not discard the fact. A later combat phase has its own records.
    CombatFirstStrike { creature: ObjectId },
    /// An attacking creature was not blocked (CR 509.1h): decided as the declare blockers step's blocks are made.
    Unblocked { attacker: ObjectId, defender: Target },
    /// A permanent became monstrous (CR 701.37a).
    Monstrous { permanent: ObjectId },
    /// A Case became solved (CR 720.3a-b): it was not solved before.
    Solved { permanent: ObjectId },
    /// A permanent became suspected (CR 701.60a): it was not suspected before (CR 701.60d).
    Suspected { permanent: ObjectId },
    /// A player chose a creature as their Ring-bearer (CR 701.54a) as the Ring tempted them: "whenever you choose a creature
    /// as your Ring-bearer" (Call of the Ring), the creature that was their Ring-bearer already included.
    RingBearerChosen { player: PlayerId, creature: ObjectId },
    /// The Ring tempted a player (CR 701.54d): they completed 701.54a's actions, even with no creature to choose (`bearer`
    /// `None`), the creature chosen otherwise. "Whenever the Ring tempts you" triggers on it, "if you chose a creature other
    /// than [this] as your Ring-bearer" reads `bearer`, and the number of times the Ring has tempted a player - how many
    /// abilities their Ring has (CR 701.54c), "the Ring has tempted you two or more times this game" - is how many of these
    /// the history holds for them (`History::times_ring_tempted`).
    RingTempted { player: PlayerId, bearer: Option<ObjectId> },
    /// A permanent entered the battlefield face down (CR 708.3: turned face down before it entered; manifest, CR 701.40a,
    /// and manifest dread, CR 701.62a), under `controller`'s control. Recorded with its `ZoneChange`, so "a permanent
    /// entered the battlefield face down under your control this turn" is asked of the history after it has been turned
    /// face up (which ends its face-down status, CR 708.8) or has left, or its control has changed.
    EnteredFaceDown { permanent: ObjectId, controller: PlayerId },
    /// A permanent entered the battlefield (CR 603.6a), recorded with its `ZoneChange` and after every permanent that entered
    /// with it is there: `controller` and `types` are what it was as it entered, with the replacement effects and the
    /// continuous effects of the battlefield applied (CR 614.12, 613). "An artifact entered the battlefield under your
    /// control this turn" asks that of the history (`History::entered`), however the permanent has changed, left or changed
    /// controllers since (a Mycosynth Lattice that came and went, a Darksteel Mutation). `known` is the last-known row
    /// (`GameState::last_known`) that keeps all its characteristics as it entered, as `Attacks::known` does for an attacker:
    /// "a Hero entered the battlefield under your control this turn" asks it (`history::Entered::chars`) of a creature
    /// that has become a Hero, or stopped being one, since. `types` is that row's card types, kept beside it for the many
    /// questions that ask only those (some whenever the layers apply). Only recorded; nothing triggers on it.
    Entered { permanent: ObjectId, controller: PlayerId, types: TypeSet, known: u32 },
    /// A face-down permanent was turned face up (CR 708.7, 708.8) by `player`: the player who took the special action
    /// (CR 116.2b, 701.40b, 701.58b), or the controller of the spell or ability whose effect turned it up. The same
    /// object, now with its normal characteristics.
    TurnedFaceUp { permanent: ObjectId, player: PlayerId },
    /// A permanent phased out (CR 702.26b), directly or `indirect`ly with what it is attached to (CR 702.26g), under
    /// `controller`'s control. No zone change (CR 702.26d): the same object, which nothing sees until it phases in.
    PhasedOut { permanent: ObjectId, controller: PlayerId, indirect: bool },
    /// A phased-out permanent phased in (CR 702.26c): the same object, which no "enters" ability sees enter (CR 702.26d).
    PhasedIn { permanent: ObjectId },
    StepBegan { step: Step },
    /// `amount` counters of `kind` were put on a permanent (CR 122.6), as many as the replacement effects left (CR 614.1a),
    /// or it entered with them. `total` is how many of that kind it has once they are on it, so "when the fourth plan
    /// counter is put on this" (the counters numbered `total - amount + 1` to `total`) and a Saga's chapters (CR 715.2b)
    /// read the event, never the permanent as it is later. `by` is the player who put them (CR 122.6a), always one: the
    /// controller of the spell or ability whose effect did it, the player whose action or cost it was, the controller of
    /// the source whose damage did it (CR 120.3d), or the controller of a permanent that enters with them.
    /// `types` are its card types as it had them as they were put (CR 205.2) on the battlefield, or as it entered it: "if you
    /// put a counter on a creature this turn" asks what it was then, whatever it has become since (Song of the Dryads makes it
    /// a land, CR 613.1d) and wherever it has gone. A card that is not a permanent (a counter put on it in exile, CR 122.6 and
    /// 109.2) has no types here: the set is empty.
    CountersPut { object: ObjectId, kind: CounterKind, amount: i32, total: i32, by: PlayerId, types: TypeSet },
    /// `amount` counters of `kind` came off an object (CR 122.1), as many as it had of them at most: removed by a cost (CR
    /// 118.3) or an effect, moved off it (CR 122.5), or cancelled by the state-based action of CR 704.5q. What removed them
    /// is the record's `Cause`, as `CountersPut`'s is: the source of the ability resolving, gone or not (`Cause::Ability`) -
    /// "a land that a mire counter has not been removed from with this artifact" (Cyclopean Tomb) asks it. `total` is how
    /// many of that kind it has once they are off, so "when the last time counter is removed from this card" (suspend, CR
    /// 702.62a) and "when the last defense counter is removed from this permanent" (a Siege, CR 310.12b) read the event as
    /// the counters come off (CR 603.2): `total` 0, however many came off at once. `by` is the player who removed them, as
    /// `CountersPut`'s `by` is the player who put them: the player whose action or cost it was (CR 601.2h, 602.2b), or the
    /// controller of the spell, ability or replacement effect whose effect removed them (CR 608.2c); none when the rules did it
    /// (the state-based action of CR 704.5q). "When you remove the last intervention counter from this enchantment" (Divine
    /// Intervention) asks it: its ruling has it trigger only when its controller removes that counter, however that happens.
    /// Filed with the counters put (`EventMask::COUNTERS`), which is what an ability listening for either is asked of.
    CountersRemoved { object: ObjectId, kind: CounterKind, amount: i32, total: i32, by: Option<PlayerId> },
    /// `amount` counters of `kind` were put on `player` (CR 122.1): the player "gets" them - poison counters
    /// (CR 122.1f), energy (CR 107.14), experience, rad (CR 122.1i) - as many as the replacement effects left (CR 614.1a: Melira, the Living
    /// Cure's "one instead" is what is recorded), never none. `CountersPut`'s sibling for a player, recorded the same way:
    /// one for each kind of each placement, with the other results of the instruction or damage that put them (CR 603.2c),
    /// so proliferating several players and permanents is one batch, a record for each. `total` is how many of that kind
    /// the player has once they are on, and `by` the player who gave them, as `CountersPut`'s: the controller of the spell or
    /// ability whose effect did it (CR 608.2c), the player who proliferated (CR 701.34a), or the controller of the infect or
    /// toxic source whose damage did it (CR 120.3b, 120.3g). Paying energy
    /// (CR 107.14) or losing counters is not getting them, and is not recorded here. "Whenever you get one or more {E}"
    /// triggers on it (`EventMask::PLAYER_COUNTERS`); "how many {E} you got this turn" asks the history.
    PlayerCountersPut { player: PlayerId, kind: PlayerCounter, amount: u32, total: u32, by: PlayerId },
    /// A permanent transformed (CR 701.27a): its other face is up now.
    Transformed { object: ObjectId },
    /// `player` gave a gift (CR 702.174c) to `to`: an instant or sorcery spell they control whose gift cost was paid
    /// resolved, or the gift triggered ability of a permanent they control resolved.
    GaveGift { player: PlayerId, to: PlayerId, gift: Gift },
    /// An Aura or Equipment stopped being attached to `from` (CR 701.3d): moved, unattached, or either one left.
    Unattached { attachment: ObjectId, from: ObjectId },
    /// An Aura, Equipment or Fortification became attached to `to` (CR 701.3a, 301.5, 303.4): an object, or a player an
    /// Aura enchants. Raised wherever it really does - attached by an effect or an equip, reconfigure or bestow ability, moved
    /// onto it from something else (after that move's `Unattached`, CR 701.3d), or entering the battlefield attached to it
    /// (an Aura spell resolving, CR 303.4f and 608.3b; an Aura or Equipment put onto the battlefield or created attached,
    /// CR 303.4f, 301.5e; a bestowed Aura, CR 702.103b), then after its `ZoneChange` and with the new object as
    /// `attachment`. Never for an attach to what it is already attached to, which does nothing (CR 701.3b), nor for
    /// phasing in attached (CR 702.26j). The state is as the attachment left it: "whenever this Equipment becomes attached
    /// to a creature" reads `to` as it is now.
    Attached { attachment: ObjectId, to: Target },
    /// A spell's characteristics as it became cast (CR 601.2i), recorded just before its `SpellCast`: what "the second
    /// creature spell you cast this turn" reads.
    Cast(Cast),
    /// The alternative cost another object gives that a spell was cast for rather than its mana cost (CR 118.9, 601.2b):
    /// `by` the static ability that gave it (Omniscience's "you may cast spells from your hand without paying their mana
    /// costs", Jodah, Archmage Eternal's {W}{U}{B}{R}{G}), recorded with the spell's `Cast`, just before it, and only where
    /// such a cost paid for it. What let the card be cast from where it was is the `Cast`'s own `by`: a spell cast from
    /// the top of a library may have both (One with the Multiverse). "Once during each of your turns, you may cast ...
    /// without paying its mana cost" asks it (Zaffai and the Tempests; Vision, Spectral Synthezoid). Kept out of `Cast`,
    /// which holds what every cast has, so that the history's records stay small (`an_event_stays_small`).
    PaidAlternative { spell: ObjectId, by: Grant },
    /// How many times a spell's optional cost that may be paid any number of times was paid as it was cast (CR 702.56a:
    /// replicate another object gives it), for one instance of the ability that offers it: `place` is that instance's bit
    /// of the `SpellCast`'s `options`, recorded with the cast, just before it, and only where it was paid. Each instance is
    /// paid separately and triggers on its own payments (CR 702.56b), so two instances paid twice and once are two records.
    PaidRepeatedly { spell: ObjectId, place: u8, times: u32 },
    /// How many of the Phyrexian mana symbols in a spell's total cost its caster chose to pay 2 life for, rather than mana,
    /// as it was cast (CR 107.4f, 601.2b): every symbol of its total cost announced as paid with life, and only those - life
    /// paid for anything else while casting it (an additional cost of life, a mana ability) is not counted (compleated's
    /// rulings, CR 702.150a). Recorded with the cast, just before its `Cast`, and only where it is 1 or more; a copy of a
    /// spell is not cast (CR 707.10) and has none, nor has a permanent put onto the battlefield without being cast. Kept out
    /// of `Cast`, as `PaidAlternative` is, so the history's records stay small. Compleated asks it
    /// (`cantrip_mechanics::compleated`).
    PaidPhyrexianLife { spell: ObjectId, symbols: u32 },
    /// A land was played (CR 305.1, a special action, CR 116.2a): `land` is the permanent it became, `player` who played it,
    /// `way` the face it was played as (0 the card itself, `WAY_BACK_FACE` a modal double-faced card's back face, CR
    /// 712.9), and `granted_by` what let it be played from where it was, if anything beyond the rules did
    /// (`ActionOption::granted_by`: Serra Paragon's "once during each of your turns, you may play a land from your
    /// graveyard", Crucible of Worlds' rule; `Grant::NONE` for nothing, and for a land a resolving effect plays, CR 608.2g;
    /// `Grant::some` reads it). The event "whenever you play a land" triggers on (CR 603.2,
    /// `cantrip_mechanics::triggers::land_played_by`), emitted just after the land's zone change, which is an event of its own:
    /// `land` may be elsewhere than the battlefield where a replacement sent it (CR 614.1: Containment Priest's exile), or
    /// under another player's control (Gather Specimens), still a land `player` played; its zone change says where it came
    /// from.
    LandPlayed { land: ObjectId, player: PlayerId, way: u8, granted_by: Grant },
    /// A door of a Room was unlocked (CR 709.5f, 709.5h): the permanent was given the unlocked designation of that half
    /// (`DOOR_LEFT` or `DOOR_RIGHT`) by `player`, whether as it entered because the half was cast (CR 709.5d), by the
    /// special action (CR 709.5e) or by an instruction to unlock.
    DoorUnlocked { permanent: ObjectId, door: u8, player: PlayerId },
    /// A spell was copied (CR 707.10): `copy` is the new spell on the stack, controlled by `player`, who made it. It is
    /// not cast (CR 707.10), so it is no `SpellCast`: magecraft's "or copy".
    Copied { copy: ObjectId, original: ObjectId, player: PlayerId },
    /// A player flipped a coin (CR 705.1): won or lost the flip, or, for a flip that cares only whether it comes up heads,
    /// heads or tails, which no player wins or loses (CR 705.2). A flip is a two-sided die, but no die roll.
    CoinFlipped { player: PlayerId, result: CoinFlip },
    /// A player rolled a die with `sides` sides (CR 706.2): the `natural` result, and the `result` once whatever modifies
    /// the roll has been applied (CR 706.4). Both are what the rolled number is, each for the questions that ask for it.
    DieRolled { player: PlayerId, sides: u8, natural: u8, result: i32 },
    /// One of `count` things was chosen at random: the one at `index`. A scenario fixes it like a die of `count`
    /// sides (face `index + 1`).
    ChosenAtRandom { count: u32, index: u32 },
    /// An activated or triggered ability of this object finished resolving (CR 608.2m), or, with `AbilityRef::spell`, this
    /// spell did (CR 608.2, 608.3): a copy too, and a permanent spell once it is on the battlefield; a spell that was countered
    /// or had no legal target did not resolve (CR 608.2b). Paradigm's "the first time a spell you control with this spell's
    /// name has resolved this game" reads it. `serial` is the item that resolved (`StackItem::serial`): which of an ability's
    /// instances on the stack it was, since one may leave the stack without resolving and with no record (a countered
    /// ability ceases to exist, CR 701.6a). Information noted as an activated ability resolves, about that activation (CR
    /// 607.2e: Ice Cauldron's "note the type and amount of mana spent to pay this activation cost"), is the activation of
    /// this serial (`History::ability_cost_objects`).
    ///
    /// Abilities trigger on it (`EventMask::RESOLVED`: "whenever the final chapter ability of a Saga you control resolves"),
    /// looked for once the spell or ability has left the stack (CR 608.2n, 608.3). A mana ability that resolves has no such
    /// record: it never was on the stack (CR 605.3b, 605.4a).
    Resolved { source: ObjectId, ability: AbilityRef, serial: u32 },
    /// A triggered ability of this object triggered and was put on the stack: what "triggers only N times each turn" counts.
    /// Which instance of the ability it was (CR 113.2c), where it is not of the object's own printed text, is the record after
    /// it (`TriggeredAs`, `History::triggerings`).
    Triggered { source: ObjectId, ability: AbilityRef },
    /// The instance of the ability that triggered just before (`Triggered`), where it is not of the object's own printed text
    /// (`PendingTrigger::instance`): the copy effect that gave the object the text it has (`AcquiredBy::Copy`), or the
    /// effect that granted it the ability (`AcquiredBy::Grant`) - a static ability, by what gave it its source, or the resolved
    /// effect's timestamp - and the lending, for one lent from another object (`Acquired`). So two grants of one printed
    /// ability, a grant by a granter that has left and a new one (Nadu, Winged Wisdom's and Dionus, Elvish Archdruid's
    /// rulings), and an ability an object has by one copy effect and the next (Lazav, the Multifarious's and Likeness Looter's
    /// rulings) are each an ability with a limit of its own (CR 113.2c, 400.7). It is no event of its own - nothing triggers on
    /// it and no kind files it - and, rare, kept out of every record's size.
    TriggeredAs { acquired: Acquired },
    /// A triggered ability of this object that triggered was put on the stack (CR 603.3b): the stack object it is (`serial`,
    /// none where it was removed as it was put there, with no legal choice to make for it, CR 603.3c-d: it triggered all the
    /// same), and the kind of event that triggered it (none for an ability no event triggered, CR 603.8, 603.12). What "whenever
    /// a creature you control attacking causes a triggered ability of that creature to trigger" (Firebender Ascension) listens
    /// for, the ability being on the stack as it does (CR 603.2, 707.10).
    TriggerOnStack { source: ObjectId, ability: AbilityRef, serial: Option<u32>, cause: Option<TriggerCause> },
    /// `player` chose the modes of a modal spell or ability of this object (CR 601.2b, 602.2b, 603.3c, 700.2), as a
    /// `ModalDef` mask, none for a "choose up to" spell or ability that chose none: what "choose one that hasn't been
    /// chosen" asks of the history, and what "whenever you face a dilemma" triggers on (CR 700.17,
    /// `cantrip_mechanics::history::faced_a_dilemma`).
    ModesChosen { player: PlayerId, source: ObjectId, ability: AbilityRef, modes: u32 },
    /// The player did what an ability says they may do only once each turn (CR 603.2h: "do this only once each turn").
    Done { source: ObjectId, ability: AbilityRef, player: PlayerId },
    /// An effect ended the turn (CR 725.1) of `player`, the player whose turn it was: recorded as the stack is exiled.
    TurnEnded { player: PlayerId },
    /// `player`'s turn began (CR 500.1, 502): recorded only, as its untap step starts. A turn skipped (CR 614.10) never
    /// begins and has none. `extra` is whether it is an extra turn (CR 500.7), as "haven't begun an extra turn this game"
    /// asks.
    ///
    /// It is taken at the turn's first moment: once what ends as the turn begins has ended (the control of a player for the
    /// turn before, CR 724.1; "until your next turn"), and before the untap step's first action, its phasing (CR 502.1) and
    /// then its untapping (CR 502.3), even when the untap step is skipped (CR 500.11). `untapped_lands` is how many untapped
    /// lands `player` controlled then, judged by their characteristics then (CR 613; a phased-out permanent is treated as
    /// though it does not exist, CR 702.26b): "the number of untapped lands they controlled at the beginning of this turn"
    /// (Power Surge; `History::untapped_lands_as_turn_began`). A count, and the active player's alone: every printed
    /// card that asks about the beginning of the turn asks about the player whose turn it is, and this one only how many.
    TurnBegan { player: PlayerId, extra: bool, untapped_lands: u32 },
    /// `player` completed a dungeon (CR 309.7): its card was removed from the game with their venture marker on its bottommost
    /// room, by the state-based action (CR 704.5t) or by venturing on from it (CR 701.49c). What triggers "whenever you complete a
    /// dungeon" (Varis, Silverymoon Ranger).
    DungeonCompleted { player: PlayerId },
    /// `player` committed a crime (CR 700.13): as they cast a spell, activated an ability or put a triggered ability on
    /// the stack, it targeted at least one opponent; at least one permanent, spell or ability an opponent controls; and/or
    /// at least one card in an opponent's graveyard. One event for the spell or ability however many of its targets are
    /// crimes, so "whenever you commit a crime" triggers once for it. `by` is the spell, or the source of the ability. A
    /// copy is neither cast nor activated (CR 707.10) and a new target chosen for a spell or ability already on the stack
    /// (CR 115.7) is not choosing it as it is cast, activated or put on the stack: neither commits one.
    CrimeCommitted { player: PlayerId, by: ObjectId },
    /// `player` scried `count` (CR 701.22a), recorded once the process is complete, even if some or all of it was
    /// impossible (CR 701.22d): `looked` is how many cards they looked at, fewer than `count` from a short library. Never
    /// for "scry 0", which is no scry (CR 701.22b).
    Scried { player: PlayerId, count: u32, looked: u32 },
    /// `player` surveilled `count` (CR 701.25a), recorded once the process is complete, even if some or all of it was
    /// impossible (CR 701.25d); `looked` as for `Scried`. Never for "surveil 0" (CR 701.25c).
    Surveilled { player: PlayerId, count: u32, looked: u32 },
    /// `player` manifested dread (CR 701.62a, 701.62b), recorded once the process is complete, even if some or all of it was
    /// impossible (an empty library, or a library of one card, which is manifested with none put into the graveyard):
    /// `graveyard` is the cards the process put into their graveyard, as the objects they became there - none, one, or both
    /// when the manifested one could not enter (CR 701.40f).
    ManifestedDread { player: PlayerId, graveyard: [Option<ObjectId>; 2] },
    /// `permanent` explored (CR 701.44a, 701.44b), recorded once the process is complete, even if some or all of it was
    /// impossible, by `player`, who controlled it (CR 701.44c: as it last was, if it has left the battlefield). `revealed`
    /// is what the reveal showed, judged as the card was revealed whatever became of it after (Nicanzil, Current
    /// Conductor's ruling): a land card, a nonland card, or nothing for an empty library.
    Explored { permanent: ObjectId, player: PlayerId, revealed: ExploreReveal },
    /// `player` discovered `n` (CR 701.57a), recorded once the process is complete (CR 701.57a-b): the card cast or put into the hand,
    /// or none when the library ran out first (CR 701.57b: it has still been discovered). `n` is the discover value (Curator of Sun's
    /// Creation's "for the same value").
    Discovered { player: PlayerId, n: u32 },
    /// `player` proliferated (CR 701.34a), recorded once each proliferate is complete - one in which nothing was chosen, or
    /// nothing had a counter to choose, included ("whenever you proliferate" triggers then too, the ruling). A proliferate a
    /// replacement effect replaced did not happen (CR 614.6) and is not recorded; each proliferate it made in its place is.
    Proliferated { player: PlayerId },
    /// `player` bent (CR 701.67c, 701.65b, 701.66b, 702.189b): paid a waterbend cost, however it was paid; exiled one or more
    /// objects as an airbend; earthbent, once the earthbend's actions are done even if some were impossible; or had a
    /// firebending ability resolve. Recorded as each is done, for "whenever you waterbend, earthbend, firebend, or airbend" and
    /// for "if you've done all four this turn", which reads the turn's history.
    Bent { player: PlayerId, bending: Bending },
    /// `player` foraged (CR 701.61a): paid a part that is a way to forage (`pay::chosen::FORAGE_BY_EXILING`,
    /// `FORAGE_BY_SACRIFICING`), as a cost of a spell or an ability or as a resolving one asks (CR 118.12), by `by`, the spell
    /// or ability's source. Recorded as that part is paid, for "whenever you forage".
    Foraged { player: PlayerId, by: ObjectId },
    /// `player` collected evidence (CR 701.59a): paid a cost that exiles cards from their graveyard with total mana value N or
    /// greater (`cantrip_mechanics::collect_evidence`), as a cost of a spell or an ability or as a resolving one asks (CR 118.12), by `by`, the
    /// spell or ability's source. Recorded as that part of the cost is paid, for "whenever you collect evidence".
    CollectedEvidence { player: PlayerId, by: ObjectId },
    /// `player`'s speed became `speed` (CR 702.179): set to 1 by the state-based action (CR 704.5aa), or increased
    /// (CR 702.179c-d). Never for an increase that changed nothing.
    SpeedChanged { player: PlayerId, speed: u8 },
    /// `player` lost the game (CR 104.3), and why: recorded as they leave it (CR 800.4a). `had` is what they had just before
    /// they did, which an effect that asks about them reads from then on (CR 800.4i; `Query::permanents_of`, `hand_of`,
    /// `graveyard_of`): none where the game ended with the loss, so that nothing of theirs went anywhere.
    GameLost { player: PlayerId, reason: LossReason, had: Option<Had> },
    /// The game ended in a draw (CR 104.4), and why.
    GameDrawn { reason: DrawReason },
    /// A hidden card was named by a question `player` was asked (the cards looked at by a scry or surveil, a library
    /// searched, an opponent's hand chosen from): from then on `player` knows what it is. Recorded only, as the answer
    /// is replayed, so the history says who has seen which hidden card.
    Shown { player: PlayerId, card: ObjectId },
    /// `player`'s library was shuffled (CR 701.24): whatever anyone knew of where its cards were is gone. Recorded only.
    /// `with_move` is a shuffle that happened at the same time as a move (CR 701.24g: a replacement shuffling a card in):
    /// how many records before this one the move's records begin - relative, never a place in the history, so the same
    /// action records the same event wherever it is recorded. The cards that move put on an end of the library
    /// (`ZoneChange` into it, not `shuffled_in`) keep their place through it, and whatever was known of where they are.
    Shuffled { player: PlayerId, with_move: Option<u32> },
    /// `card` was put on the bottom of `player`'s library in a random order (CR 401.4): nobody knows where among the
    /// others it went. Recorded only.
    Randomized { player: PlayerId, card: ObjectId },
    /// The player who controls `player` changed (CR 724.1): `controller` makes their choices and sees what they see from
    /// now on (724.4, 724.5), or `player` themselves again when `controller` is `player` - the control ended as the next
    /// turn began (724.1) or its controller left the game (CR 800.4a). Recorded only, so the history says who saw which
    /// hidden card when (`GameState::player_controller` is who controls them now).
    PlayerControlled { player: PlayerId, controller: PlayerId },
    /// A permanent came under `controller`'s control from `from`'s without entering the battlefield (CR 108.4, 613.1b): a
    /// control-changing effect began to apply, or ended and control went back. The same object (CR 110.2). The one record of
    /// when an object came under a player's control besides its zone change onto the battlefield, which echo asks (CR
    /// 702.30a: "came under your control since the beginning of your last upkeep"), and what "when you lose control of
    /// [it]" triggers on (Stolen Uniform, Seraph). Its triggers are looked for once layer 2 is settled for every permanent
    /// (`ops::settle_control`).
    ControlChanged { permanent: ObjectId, from: PlayerId, controller: PlayerId },
    /// A mutating creature spell merged with the creature it targeted as it resolved (CR 702.140c-d, 731.2): `spell` was the
    /// spell, `permanent` the merged permanent - the same object it was (CR 731.2c) - and `on_top` whether the spell was put
    /// on top. What "whenever this creature mutates" triggers on (CR 702.140d), and "the number of times it has mutated"
    /// counts.
    Mutated { permanent: ObjectId, spell: ObjectId, on_top: bool },
    /// A meld card's counterpart melded with it (CR 701.42a, 713.6): `card` left its zone as the two entered as the one
    /// permanent `permanent`, recorded after the permanent's zone change, which is the pair's one entering (CR 713.8's
    /// "one permanent"). `card` is no object any more, but part of the permanent (CR 400.7), as a mutating spell is.
    Melded { permanent: ObjectId, card: ObjectId },
    /// A creature's combat target was assigned without declaring an attacker (CR 508.4, 508.5): it entered attacking,
    /// or an effect reselected what it attacks. Recorded only, never an attack trigger. Retains its defender after
    /// removal from combat, without making "whenever this creature attacks" see an undeclared attack.
    AttackAssigned { attacker: ObjectId, defender: Target, defending: PlayerId },
    /// `player` made a choice as one of several players a spell or ability of `source` asks in turn before what they chose is
    /// done together (CR 101.4: "each player sacrifices a creature" is each one's creature chosen in turn, then all of them
    /// sacrificed together), recorded the moment they made it: every player knows it from then on, as the players choosing
    /// after them do (CR 101.4b). Only inside `Game::choosing_in_turn`: one player's choice as their own spell or ability
    /// resolves is announced by nothing but what it does, and a choice made in secret is never asked inside it. One record for
    /// each object, player, option or number chosen (`ChoiceMade`), one for a choice that chose nothing, one for a "you may"
    /// answered, and one for each payment asked, made or declined (CR 118.12). A card in a hidden zone is named as the object
    /// it is, which the players who may not look at it are told only as a face-down card (CR 101.4a): which one, not what it
    /// is. The core records it as each answer is taken (`Game::ask`, the payment), never card code; a choice the rules made
    /// for a player (one permanent of the kind) asks nothing and is no record. Recorded only: nothing triggers on a choice,
    /// and it changes nothing (CR 101.4b is what players know, not a rule of the game's state).
    Chose { player: PlayerId, source: ObjectId, choice: ChoiceMade, to: ChosenTo },
}

/// What a player chose as a spell or ability resolved (`Event::Chose`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoiceMade {
    /// An object: a permanent, a card in any zone, a spell.
    Object(ObjectId),
    /// A player.
    Player(PlayerId),
    /// The `u8`th of a card's labels, one of the answers its text offers ("Sacrifice a nonland permanent", "Lose 4 life"), in
    /// the words of the text offering it as the player was asked (`Label::WordedCard`, CR 612.1), kept as they were then:
    /// `WordsKey::PRINTED` for printed words. Shown as `Label::Card(card, index).with_words(words.words())`.
    Option(CardId, u8, WordsKey),
    /// A number (CR 107.1).
    Number(u32),
    /// A cost the resolution asked the player to pay (CR 118.12): paid, or declined.
    Paid(bool),
    /// A "you may" answered yes, or no.
    May(bool),
    /// Nothing, of a choice that allowed none ("you may put a card from your hand onto the battlefield"; "up to one").
    Nothing,
}

/// What a chosen object is chosen for, as a choice's record keeps it (`Event::Chose`): the question's `Purpose`, in a byte,
/// told apart only as far as a player reads a choice by it ("chooses [Memnite] to sacrifice"); anything else is `Choose`,
/// and a choice that is no object's is `Choose` too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChosenTo {
    Choose,
    Sacrifice,
    Discard,
    Keep,
    Exile,
    Destroy,
    ReturnToHand,
    PutIntoHand,
    PutOntoBattlefield,
    PutOnTop,
    PutOnBottom,
    PutIntoGraveyard,
    Tap,
    Untap,
    Reveal,
    Vote,
}

impl ChosenTo {
    pub fn of(purpose: Purpose) -> ChosenTo {
        match purpose {
            Purpose::Sacrifice | Purpose::SacrificeCost => ChosenTo::Sacrifice,
            Purpose::Discard | Purpose::TakeFromHand => ChosenTo::Discard,
            Purpose::Keep | Purpose::KeepLegend => ChosenTo::Keep,
            Purpose::Exile | Purpose::ExileToPay => ChosenTo::Exile,
            Purpose::Destroy => ChosenTo::Destroy,
            Purpose::ReturnToHand => ChosenTo::ReturnToHand,
            Purpose::PutIntoHand => ChosenTo::PutIntoHand,
            Purpose::PutOntoBattlefield => ChosenTo::PutOntoBattlefield,
            Purpose::PutOnTop | Purpose::PutOnLibrary => ChosenTo::PutOnTop,
            Purpose::PutOnBottom => ChosenTo::PutOnBottom,
            Purpose::PutIntoGraveyard => ChosenTo::PutIntoGraveyard,
            Purpose::Tap | Purpose::TapToPay => ChosenTo::Tap,
            Purpose::Untap => ChosenTo::Untap,
            Purpose::Reveal => ChosenTo::Reveal,
            Purpose::Vote => ChosenTo::Vote,
            _ => ChosenTo::Choose,
        }
    }
}

/// The four kinds of bending (CR 701.65-701.67, 702.189), each a way a player may bend: what a `Bent` event records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bending {
    Water,
    Earth,
    Fire,
    Air,
}

/// What an explore revealed (CR 701.44a): the top card of the library as it was revealed, a land card or a nonland card, or no
/// card at all when the library was empty (the exploring permanent still explores, CR 701.44b).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExploreReveal {
    Land,
    Nonland,
    Nothing,
}

/// Why a player loses the game (CR 104.3): what a "can't lose the game" or "don't lose the game for ..." effect is asked
/// about (Platinum Angel, Phyrexian Unlife), and what the history records of a loss.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LossReason {
    /// 0 or less life (CR 104.3b, 704.5a).
    Life,
    /// Attempted to draw from an empty library (CR 104.3c, 704.5b).
    EmptyLibrary,
    /// Ten or more poison counters (CR 104.3d, 704.5c).
    Poison,
    /// At least 21 combat damage from one commander (CR 903.10a).
    CommanderDamage,
    /// An effect states that the player loses the game (CR 104.3e), or an opponent wins it (CR 104.2b).
    Effect,
    /// The player conceded (CR 104.3a).
    Conceded,
}

/// Why a game is a draw (CR 104.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DrawReason {
    /// Every player still in the game lost at once (CR 104.4a).
    AllLost,
    /// A loop every player only passed priority in came round to the same position `LOOP_ROUNDS` times (CR 104.4b, 733.4-5;
    /// `docs/rules-exceptions.md`, RX-4).
    MandatoryLoop,
    /// The game reached the most events the engine records (`MAX_GAME_EVENTS`; `docs/rules-exceptions.md`, RX-1).
    EventLimit,
    /// An effect stated that the game is a draw (CR 104.4c): Divine Intervention's.
    Effect,
}

impl Event {
    /// Where the card or token a zone change put into its zone came from: its `from`, or the battlefield for a merged
    /// permanent's component that came along with the permanent's move (`ZoneChange::part`, CR 731.3). What "a card is put
    /// into a graveyard from the battlefield" asks of each card; "dies" asks the permanent's own move's `from`. None for any
    /// other event.
    pub fn moved_from(&self) -> Option<Zone> {
        match *self {
            Event::ZoneChange { part: true, .. } => Some(Zone::BATTLEFIELD),
            Event::ZoneChange { from, .. } => Some(from),
            _ => None,
        }
    }

    /// The player an event is about, where it is about one.
    pub fn player(&self) -> Option<PlayerId> {
        match *self {
            Event::SpellCast { player, .. }
            | Event::LifeChange { player, .. }
            | Event::Drew { player, .. }
            | Event::Discarded { player, .. }
            | Event::Revealed { player, .. }
            | Event::Looked { player, .. }
            | Event::AbilityActivated { player, .. }
            | Event::Cycled { player, .. }
            | Event::Plotted { player, .. }
            | Event::Searched { player, .. }
            | Event::AttackersDeclared { player, .. }
            | Event::Tapped { player, .. }
            | Event::Exerted { player, .. }
            | Event::TappedForMana { player, .. }
            | Event::ManaSpent { player, .. }
            | Event::SpentOnX { player, .. }
            | Event::BecameMonarch { player }
            | Event::TookInitiative { player }
            | Event::GaveGift { player, .. }
            | Event::Copied { player, .. }
            | Event::DoorUnlocked { player, .. }
            | Event::TurnedFaceUp { player, .. }
            | Event::CoinFlipped { player, .. }
            | Event::DieRolled { player, .. }
            | Event::Done { player, .. }
            | Event::TurnEnded { player }
            | Event::TurnBegan { player, .. }
            | Event::DungeonCompleted { player }
            | Event::Scried { player, .. }
            | Event::Surveilled { player, .. }
            | Event::ManifestedDread { player, .. }
            | Event::Explored { player, .. }
            | Event::Discovered { player, .. }
            | Event::Proliferated { player }
            | Event::Bent { player, .. }
            | Event::Foraged { player, .. }
            | Event::CollectedEvidence { player, .. }
            | Event::SpeedChanged { player, .. }
            | Event::CrimeCommitted { player, .. }
            | Event::GameLost { player, .. }
            | Event::Shown { player, .. }
            | Event::Shuffled { player, .. }
            | Event::Randomized { player, .. }
            | Event::PlayerControlled { player, .. }
            | Event::RingBearerChosen { player, .. }
            | Event::RingTempted { player, .. }
            | Event::ModesChosen { player, .. }
            | Event::Chose { player, .. }
            | Event::PlayerCountersPut { player, .. } => Some(player),
            Event::ControlChanged { controller, .. } => Some(controller),
            Event::Cast(c) => Some(c.player),
            Event::LandPlayed { player, .. } => Some(player),
            Event::BecameTarget { controller, .. } | Event::EnteredFaceDown { controller, .. } | Event::Entered { controller, .. } => Some(controller),
            Event::Damage { target: Target::Player(p), .. } | Event::DamagePrevented { target: Target::Player(p), .. } => Some(p),
            _ => None,
        }
    }

    /// Whether the event is about `object`: its subject, a zone change's old or new object, a damage event's source or
    /// target.
    pub fn is_about(&self, object: ObjectId) -> bool {
        match *self {
            Event::SpellCast { spell, .. } | Event::Countered { spell } => spell == object,
            Event::Cast(c) => c.spell == object,
            Event::CostObjectPaid { spell, object: paid, .. } => spell == object || paid == object,
            Event::AbilityCostObjectPaid { object: paid, .. } => paid == object,
            Event::ResolutionPaymentBegan { source, .. } => source == object,
            Event::ResolutionCostObjectPaid { source, object: paid, .. } => source == object || paid == object,
            Event::CombatFirstStrike { creature } | Event::CouldAttack { creature } => creature == object,
            Event::RingBearerChosen { creature, .. } => creature == object,
            Event::RingTempted { bearer, .. } => bearer == Some(object),
            Event::EffectRevealScope { .. } | Event::TokenCreatedByAbility { .. } | Event::AbilityCopied { .. } | Event::ByInstance { .. } | Event::TriggeredAs { .. } => false,
            Event::CombatPaymentBegan { .. } => false,
            Event::CombatCostObjectPaid { source, attacker, object: paid, .. } => source == object || attacker == object || paid == object,
            Event::PaidAlternative { spell, .. } | Event::PaidRepeatedly { spell, .. } | Event::PaidPhyrexianLife { spell, .. } => spell == object,
            Event::LandPlayed { land, .. } => land == object,
            Event::Copied { copy, original, .. } => copy == object || original == object,
            Event::BecameTarget { target, by, .. } => by == object || target == Target::Object(object),
            Event::ZoneChange { old, new, .. } => old == object || new == object,
            Event::EntrySacrifice { entering, sacrificed, .. } => entering == object || sacrificed == object,
            Event::EntryAttemptFailed { entering } => entering == object,
            Event::Damage { source, target, .. } => source == object || target == Target::Object(object),
            Event::DamagePrevented { source, target, by, .. } => source == object || by == object || target == Target::Object(object),
            Event::Drew { card, .. } | Event::Discarded { card, .. } | Event::Revealed { card, .. } | Event::Looked { card, .. } | Event::Cycled { card, .. } | Event::Plotted { card, .. } | Event::Shown { card, .. } | Event::Randomized { card, .. } => {
                card == object
            }
            Event::AbilityActivated { source, .. }
            | Event::Resolved { source, .. }
            | Event::Triggered { source, .. }
            | Event::TriggerOnStack { source, .. }
            | Event::ModesChosen { source, .. }
            | Event::Done { source, .. } => source == object,
            Event::CrimeCommitted { by, .. } => by == object,
            Event::Chose { source, choice, .. } => source == object || choice == ChoiceMade::Object(object),
            Event::ManifestedDread { graveyard, .. } => graveyard.contains(&Some(object)),
            Event::Explored { permanent, .. } => permanent == object,
            Event::Attacks { attacker, .. } | Event::AttackAssigned { attacker, .. }
            | Event::Unblocked { attacker, .. } | Event::BecameBlocked { attacker } => attacker == object,
            Event::PaidToAttack { attacker, tapped, .. } => attacker == object || tapped == object,
            Event::Blocks { blocker, attacker, .. } => blocker == object || attacker == object,
            Event::ClassLevel { object: o, .. }
            | Event::CountersPut { object: o, .. }
            | Event::CountersRemoved { object: o, .. }
            | Event::Transformed { object: o } => o == object,
            Event::Tapped { permanent, .. }
            | Event::Untapped { permanent }
            | Event::Exerted { permanent, .. }
            | Event::TappedForMana { permanent, .. }
            | Event::Monstrous { permanent }
            | Event::Solved { permanent }
            | Event::Suspected { permanent }
            | Event::EnteredFaceDown { permanent, .. }
            | Event::Entered { permanent, .. }
            | Event::TurnedFaceUp { permanent, .. }
            | Event::PhasedOut { permanent, .. }
            | Event::PhasedIn { permanent }
            | Event::ControlChanged { permanent, .. }
            | Event::DoorUnlocked { permanent, .. }
            | Event::BecameSaddled { permanent } => permanent == object,
            Event::Mutated { permanent, spell, .. } => permanent == object || spell == object,
            Event::Melded { permanent, card } => permanent == object || card == object,
            Event::Unattached { attachment, from } => attachment == object || from == object,
            Event::Attached { attachment, to } => attachment == object || to == Target::Object(object),
            Event::ManaSpent { source, on, .. } => source == object || on == object,
            Event::SpentOnX { on, .. } => on == object,
            Event::Convoked { creature, spell } | Event::TappedForTeamwork { creature, spell } => creature == object || spell == object,
            Event::Crewed { creature, vehicle } => creature == object || vehicle == object,
            Event::Saddled { creature, mount } => creature == object || mount == object,
            Event::LifeChange { .. } | Event::Searched { .. } | Event::AttackersDeclared { .. } | Event::StepBegan { .. } | Event::BecameMonarch { .. } | Event::TookInitiative { .. } | Event::GaveGift { .. } | Event::ChosenAtRandom { .. } | Event::CoinFlipped { .. } | Event::DieRolled { .. } | Event::TurnEnded { .. } | Event::TurnBegan { .. } | Event::DungeonCompleted { .. } | Event::Scried { .. } | Event::Surveilled { .. } | Event::Discovered { .. } | Event::Proliferated { .. } | Event::Bent { .. } | Event::Foraged { .. } | Event::CollectedEvidence { .. } | Event::SpeedChanged { .. } | Event::GameLost { .. } | Event::GameDrawn { .. } | Event::Shuffled { .. } | Event::PlayerControlled { .. } | Event::PlayerCountersPut { .. } => false,
        }
    }
}

/// The kinds of event, as a bitset, so a triggered ability names what it listens for and an event is checked only
/// against the abilities that could match it. Every kind has its own bit, including history-only kinds;
/// a predicate need not repair collisions between different rules events.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct EventMask(pub u128);

impl EventMask {
    pub const SPELL_CAST: EventMask = EventMask(1 << 0);
    pub const BECAME_TARGET: EventMask = EventMask(1 << 1);
    pub const ZONE_CHANGE: EventMask = EventMask(1 << 2);
    pub const DAMAGE: EventMask = EventMask(1 << 3);
    pub const STEP_BEGAN: EventMask = EventMask(1 << 4);
    pub const DISCARDED: EventMask = EventMask(1 << 5);
    pub const CYCLED: EventMask = EventMask(1 << 6);
    pub const ATTACKS: EventMask = EventMask(1 << 7);
    pub const CLASS_LEVEL: EventMask = EventMask(1 << 8);
    pub const SEARCHED: EventMask = EventMask(1 << 9);
    pub const DREW: EventMask = EventMask(1 << 10);
    pub const ATTACKERS_DECLARED: EventMask = EventMask(1 << 11);
    pub const UNBLOCKED: EventMask = EventMask(1 << 12);
    pub const MONSTROUS: EventMask = EventMask(1 << 13);
    pub const COUNTERS: EventMask = EventMask(1 << 14);
    pub const TRANSFORMED: EventMask = EventMask(1 << 15);
    pub const UNATTACHED: EventMask = EventMask(1 << 30);
    pub const TAPPED: EventMask = EventMask(1 << 29);
    /// An activated mana ability with {T} resolved (CR 106.12). Ordinary
    /// observers such as Manabarbs/Burning Earth use the stack; triggered mana
    /// abilities still resolve immediately through their dedicated procedure.
    pub const TAPPED_FOR_MANA: EventMask = EventMask(1 << 65);
    /// Becoming untapped is distinct from tapping, including for mask-only history queries.
    pub const UNTAPPED: EventMask = EventMask(1 << 64);
    pub const LIFE_CHANGE: EventMask = EventMask(1 << 16);
    pub const REVEALED: EventMask = EventMask(1 << 17);
    pub const COUNTERED: EventMask = EventMask(1 << 18);
    pub const ABILITY_ACTIVATED: EventMask = EventMask(1 << 19);
    /// A cast's records: its `Cast`, the `PaidAlternative` it was paid with, if any, its `PaidPhyrexianLife`, if any, and
    /// its `PaidRepeatedly`s.
    pub const CAST: EventMask = EventMask(1 << 20);
    pub const RESOLVED: EventMask = EventMask(1 << 21);
    pub const TRIGGERED: EventMask = EventMask(1 << 22);
    pub const DONE: EventMask = EventMask(1 << 23);
    pub const BLOCKS: EventMask = EventMask(1 << 24);
    /// A transition to blocked (CR 509.3c). Shares the blocks bit: matchers distinguish the event variants.
    pub const BECAME_BLOCKED: EventMask = EventMask::BLOCKS;
    pub const COPIED: EventMask = EventMask(1 << 25);
    pub const BECAME_MONARCH: EventMask = EventMask(1 << 26);
    pub const COIN_FLIPPED: EventMask = EventMask(1 << 27);
    pub const DIE_ROLLED: EventMask = EventMask(1 << 28);
    pub const CHOSEN_AT_RANDOM: EventMask = EventMask(1 << 31);
    pub const LOOKED: EventMask = EventMask(1 << 32);
    pub const MODES_CHOSEN: EventMask = EventMask(1 << 33);
    pub const DOOR_UNLOCKED: EventMask = EventMask(1 << 34);
    pub const GAVE_GIFT: EventMask = EventMask(1 << 35);
    pub const TURN_ENDED: EventMask = EventMask(1 << 36);
    pub const CRIME: EventMask = EventMask(1 << 37);
    pub const SCRIED: EventMask = EventMask(1 << 38);
    pub const SURVEILLED: EventMask = EventMask(1 << 39);
    pub const SOLVED: EventMask = EventMask(1 << 40);
    pub const SUSPECTED: EventMask = EventMask(1 << 41);
    pub const ENTERED_FACE_DOWN: EventMask = EventMask(1 << 42);
    pub const TURNED_FACE_UP: EventMask = EventMask(1 << 43);
    /// Damage was prevented (CR 615.13).
    pub const DAMAGE_PREVENTED: EventMask = EventMask(1 << 44);
    pub const SPEED_CHANGED: EventMask = EventMask(1 << 45);
    pub const MANA_SPENT: EventMask = EventMask(1 << 46);
    /// A player lost the game (CR 104.3), which an ability may trigger on (CR 603.10f), or the game was drawn, which is
    /// recorded only, for the history and the host.
    pub const GAME_OVER: EventMask = EventMask(1 << 47);
    /// An Aura, Equipment or Fortification became attached to something (CR 701.3a).
    pub const ATTACHED: EventMask = EventMask(1 << 48);
    /// A land was played (CR 305.1).
    pub const LAND_PLAYED: EventMask = EventMask(1 << 49);
    pub const TOOK_INITIATIVE: EventMask = EventMask(1 << 50);
    /// A turn began (CR 502): recorded only, for the history.
    pub const TURN_BEGAN: EventMask = EventMask(1 << 51);
    /// A dungeon was completed (CR 309.7).
    pub const DUNGEON_COMPLETED: EventMask = EventMask(1 << 52);
    /// What a seat was shown, a library shuffled, a card put on the bottom at random: recorded only, for what each
    /// player knows of the hidden zones.
    pub const SHOWN: EventMask = EventMask(1 << 53);
    pub const SHUFFLED: EventMask = EventMask(1 << 54);
    pub const RANDOMIZED: EventMask = EventMask(1 << 55);
    /// A permanent phased out (CR 702.26): recorded in the history; no ability triggers on it yet.
    pub const PHASED_OUT: EventMask = EventMask(1 << 56);
    /// An optional cost to attack was paid (CR 508.1g, 508.1j).
    pub const PAID_TO_ATTACK: EventMask = EventMask(1 << 57);
    /// A permanent was exerted (CR 701.43a-b), a distinct event from becoming tapped.
    pub const EXERTED: EventMask = EventMask(1 << 69);
    /// A creature convoked a spell (CR 702.51c): recorded only, for the history.
    pub const CONVOKED: EventMask = EventMask(1 << 58);
    /// The player controlling a player changed (CR 724.1): recorded only, for what each player saw.
    pub const PLAYER_CONTROLLED: EventMask = EventMask(1 << 59);
    /// A creature became tapped to pay a spell's teamwork cost (CR 702.194a).
    pub const TAPPED_FOR_TEAMWORK: EventMask = EventMask(1 << 60);
    /// A permanent came under a player's control without entering (CR 613.1b): what "when you lose control of [it]" triggers
    /// on, and what echo asks of the history.
    pub const CONTROL_CHANGED: EventMask = EventMask(1 << 61);
    /// A permanent entered the battlefield as it was (CR 603.6a): recorded only, for the history.
    pub const ENTERED: EventMask = EventMask(1 << 62);
    /// A creature crewed a Vehicle (CR 702.122b).
    pub const CREWED: EventMask = EventMask(1 << 63);
    /// A creature saddled a Mount (CR 702.171c).
    pub const SADDLED: EventMask = EventMask(1 << 66);
    /// A player foraged (CR 701.61a).
    pub const FORAGED: EventMask = EventMask(1 << 68);
    /// A permanent became saddled (CR 702.171a).
    pub const BECAME_SADDLED: EventMask = EventMask(1 << 73);
    /// A spell merged with a permanent (CR 702.140d), a distinct event from transforming.
    pub const MUTATED: EventMask = EventMask(1 << 70);
    /// A player manifested dread (CR 701.62b).
    pub const MANIFESTED_DREAD: EventMask = EventMask(1 << 67);
    /// A permanent explored (CR 701.44b).
    pub const EXPLORED: EventMask = EventMask(1 << 74);
    /// A player discovered (CR 701.57a).
    pub const DISCOVERED: EventMask = EventMask(1 << 75);
    /// A player waterbent, earthbent, firebent or airbent (CR 701.65b, 701.66b, 701.67c, 702.189b).
    pub const BENT: EventMask = EventMask(1 << 76);
    /// A triggered ability was put on the stack (CR 603.3b).
    pub const TRIGGER_ON_STACK: EventMask = EventMask(1 << 77);
    /// A player collected evidence (CR 701.59a).
    pub const COLLECTED_EVIDENCE: EventMask = EventMask(1 << 71);
    /// A card became plotted (CR 702.170a).
    pub const PLOTTED: EventMask = EventMask(1 << 72);
    /// A creature could have been declared as an attacker (CR 508.1, `Event::CouldAttack`): recorded only, for the history.
    pub const COULD_ATTACK: EventMask = EventMask(1 << 78);
    /// A player proliferated (CR 701.34a).
    pub const PROLIFERATED: EventMask = EventMask(1 << 79);
    /// The Ring tempted a player (CR 701.54d).
    pub const RING_TEMPTED: EventMask = EventMask(1 << 80);
    /// A player chose a creature as their Ring-bearer (CR 701.54a).
    pub const RING_BEARER_CHOSEN: EventMask = EventMask(1 << 81);
    /// Counters were put on a player (CR 122.6, `Event::PlayerCountersPut`): a bit of its own, apart from the counters put
    /// on and taken off objects, so the abilities listening for those are not asked about a player's.
    pub const PLAYER_COUNTERS: EventMask = EventMask(1 << 82);
    /// A choice made as a spell or ability resolved (CR 101.4b, `Event::Chose`): recorded only, for what the players know.
    pub const CHOSE: EventMask = EventMask(1 << 83);
    /// A meld card's counterpart melded with it (CR 701.42a): recorded only, sharing transforming's bit.
    pub const MELDED: EventMask = EventMask::TRANSFORMED;

    /// An event's kind as the history files it: every event has one. `of` is what triggers listen for, which leaves
    /// out the records no ability triggers on.
    pub fn of_history(event: &Event) -> EventMask {
        match event {
            Event::LifeChange { .. } => EventMask::LIFE_CHANGE,
            Event::Revealed { .. } => EventMask::REVEALED,
            Event::Looked { .. } => EventMask::LOOKED,
            Event::Countered { .. } => EventMask::COUNTERED,
            Event::AbilityActivated { .. } => EventMask::ABILITY_ACTIVATED,
            Event::EffectRevealScope { .. } | Event::TokenCreatedByAbility { .. } | Event::ByInstance { .. } | Event::TriggeredAs { .. } => EventMask(0),
            // The alternative cost a cast was paid with, and the Phyrexian symbols paid with life, are part of the cast's record.
            Event::Cast(_) | Event::PaidAlternative { .. } | Event::PaidRepeatedly { .. } | Event::PaidPhyrexianLife { .. } => EventMask::CAST,
            Event::Triggered { .. } => EventMask::TRIGGERED,
            Event::TriggerOnStack { .. } => EventMask::TRIGGER_ON_STACK,
            Event::ModesChosen { .. } => EventMask::MODES_CHOSEN,
            Event::Done { .. } => EventMask::DONE,
            Event::TurnEnded { .. } => EventMask::TURN_ENDED,
            Event::TurnBegan { .. } => EventMask::TURN_BEGAN,
            Event::GameLost { .. } | Event::GameDrawn { .. } => EventMask::GAME_OVER,
            Event::ManaSpent { .. } | Event::SpentOnX { .. } => EventMask::MANA_SPENT,
            Event::Convoked { .. } => EventMask::CONVOKED,
            Event::Entered { .. } => EventMask::ENTERED,
            Event::Shown { .. } => EventMask::SHOWN,
            Event::Shuffled { .. } => EventMask::SHUFFLED,
            Event::Randomized { .. } => EventMask::RANDOMIZED,
            Event::PhasedOut { .. } => EventMask::PHASED_OUT,
            Event::PlayerControlled { .. } => EventMask::PLAYER_CONTROLLED,
            Event::CouldAttack { .. } => EventMask::COULD_ATTACK,
            Event::Chose { .. } => EventMask::CHOSE,
            other => EventMask::of(other),
        }
    }

    /// The events a triggered ability can look back on (CR 603.10, `CardTable::looks_back`): every kind `looks_back` says
    /// yes to, so an ability listening for one is among the permanents taken as they were before (`settle::Then`). Phasing
    /// out is filed in the history only (`of_history`); no ability triggers on it yet.
    pub const LOOKS_BACK: EventMask = EventMask(
        EventMask::ZONE_CHANGE.0
            | EventMask::CONTROL_CHANGED.0
            | EventMask::UNATTACHED.0
            | EventMask::COUNTERED.0
            | EventMask::PHASED_OUT.0
            | EventMask::GAME_OVER.0,
    );

    /// The number of this kind's bit: a kind by itself, in a byte.
    pub const fn bit(self) -> u8 {
        self.0.trailing_zeros() as u8
    }

    pub fn of(event: &Event) -> EventMask {
        match event {
            Event::SpellCast { .. } => EventMask::SPELL_CAST,
            Event::LandPlayed { .. } => EventMask::LAND_PLAYED,
            Event::BecameTarget { .. } => EventMask::BECAME_TARGET,
            Event::ZoneChange { .. } => EventMask::ZONE_CHANGE,
            Event::ControlChanged { .. } => EventMask::CONTROL_CHANGED,
            Event::Damage { .. } => EventMask::DAMAGE,
            Event::StepBegan { .. } => EventMask::STEP_BEGAN,
            Event::Discarded { .. } => EventMask::DISCARDED,
            Event::Cycled { .. } => EventMask::CYCLED,
            Event::Attacks { .. } => EventMask::ATTACKS,
            Event::TriggerOnStack { .. } => EventMask::TRIGGER_ON_STACK,
            // "Whenever the final chapter ability of a Saga you control resolves": looked for once the spell or ability has
            // left the stack (CR 608.2n; Tom Bombadil's ruling).
            Event::Resolved { .. } => EventMask::RESOLVED,
            Event::PaidToAttack { .. } => EventMask::PAID_TO_ATTACK,
            Event::Exerted { .. } => EventMask::EXERTED,
            Event::ClassLevel { .. } => EventMask::CLASS_LEVEL,
            Event::Searched { .. } => EventMask::SEARCHED,
            Event::Drew { .. } => EventMask::DREW,
            Event::AttackersDeclared { .. } => EventMask::ATTACKERS_DECLARED,
            Event::Unblocked { .. } => EventMask::UNBLOCKED,
            Event::Blocks { .. } => EventMask::BLOCKS,
            Event::BecameBlocked { .. } => EventMask::BECAME_BLOCKED,
            Event::Monstrous { .. } => EventMask::MONSTROUS,
            Event::Solved { .. } => EventMask::SOLVED,
            Event::Suspected { .. } => EventMask::SUSPECTED,
            Event::RingTempted { .. } => EventMask::RING_TEMPTED,
            Event::RingBearerChosen { .. } => EventMask::RING_BEARER_CHOSEN,
            Event::EnteredFaceDown { .. } => EventMask::ENTERED_FACE_DOWN,
            Event::TurnedFaceUp { .. } => EventMask::TURNED_FACE_UP,
            // Counters put on and taken off share a kind: an ability listening for either tells them apart by the event.
            Event::CountersPut { .. } | Event::CountersRemoved { .. } => EventMask::COUNTERS,
            Event::PlayerCountersPut { .. } => EventMask::PLAYER_COUNTERS,
            Event::Transformed { .. } => EventMask::TRANSFORMED,
            Event::Mutated { .. } => EventMask::MUTATED,
            Event::Melded { .. } => EventMask::MELDED,
            Event::Unattached { .. } => EventMask::UNATTACHED,
            Event::Attached { .. } => EventMask::ATTACHED,
            Event::Tapped { .. } => EventMask::TAPPED,
            Event::TappedForMana { .. } => EventMask::TAPPED_FOR_MANA,
            Event::Untapped { .. } => EventMask::UNTAPPED,
            Event::TappedForTeamwork { .. } => EventMask::TAPPED_FOR_TEAMWORK,
            Event::Crewed { .. } => EventMask::CREWED,
            Event::Saddled { .. } => EventMask::SADDLED,
            Event::Plotted { .. } => EventMask::PLOTTED,
            Event::BecameSaddled { .. } => EventMask::BECAME_SADDLED,
            Event::BecameMonarch { .. } => EventMask::BECAME_MONARCH,
            Event::TookInitiative { .. } => EventMask::TOOK_INITIATIVE,
            Event::DungeonCompleted { .. } => EventMask::DUNGEON_COMPLETED,
            Event::CoinFlipped { .. } => EventMask::COIN_FLIPPED,
            Event::DieRolled { .. } => EventMask::DIE_ROLLED,
            Event::ChosenAtRandom { .. } => EventMask::CHOSEN_AT_RANDOM,
            Event::LifeChange { .. } => EventMask::LIFE_CHANGE,
            Event::Countered { .. } => EventMask::COUNTERED,
            Event::Copied { .. } => EventMask::COPIED,
            // "Whenever you activate a loyalty ability", "whenever a player activates an ability that isn't a mana ability"
            // (CR 602.2, 603.2): an activation, once the ability is on the stack and its costs are paid, is an event abilities
            // trigger on, so they go on the stack above it and resolve first. A mana ability's activation (CR 605.3) is emitted
            // too, for "whenever you activate an ability of a creature" (Elrond, Moon-Reader): its trigger waits for the next
            // time a player would receive priority (CR 603.3), and the cards that mean only abilities that use the stack ask
            // `ActivatedDef::is_mana_ability` of it themselves. The marker kept for the history (an extra loyalty activation
            // allowed) is only recorded, and a special action (CR 116.2) or a copy of an ability (CR 707.10) is
            // no activation.
            Event::AbilityActivated { .. } => EventMask::ABILITY_ACTIVATED,
            Event::DoorUnlocked { .. } => EventMask::DOOR_UNLOCKED,
            Event::GaveGift { .. } => EventMask::GAVE_GIFT,
            // "Whenever you face a dilemma": the modes of a spell or ability were chosen (CR 700.17).
            Event::ModesChosen { .. } => EventMask::MODES_CHOSEN,
            Event::CrimeCommitted { .. } => EventMask::CRIME,
            Event::Scried { .. } => EventMask::SCRIED,
            Event::Surveilled { .. } => EventMask::SURVEILLED,
            Event::ManifestedDread { .. } => EventMask::MANIFESTED_DREAD,
            Event::Explored { .. } => EventMask::EXPLORED,
            Event::Discovered { .. } => EventMask::DISCOVERED,
            Event::Proliferated { .. } => EventMask::PROLIFERATED,
            Event::Bent { .. } => EventMask::BENT,
            Event::Foraged { .. } => EventMask::FORAGED,
            Event::CollectedEvidence { .. } => EventMask::COLLECTED_EVIDENCE,
            Event::DamagePrevented { .. } => EventMask::DAMAGE_PREVENTED,
            Event::SpeedChanged { .. } => EventMask::SPEED_CHANGED,
            // "When [a player] loses the game" (CR 603.10f): Shinryu, Transcendent Rival's Burning Chains. A drawn game
            // ends it, and nothing is left to trigger.
            Event::GameLost { .. } => EventMask::GAME_OVER,
            _ => EventMask(0),
        }
    }

    pub fn intersects(self, other: EventMask) -> bool {
        self.0 & other.0 != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damage_kind_preserves_every_color_set_and_combat_designation() {
        for bits in 0..32 {
            for combat in [false, true] {
                let kind = DamageKind::new(combat, ColorSet(bits));
                assert_eq!(kind.is_combat(), combat);
                assert_eq!(kind.own_colors(), ColorSet(bits));
            }
        }
        assert_eq!(std::mem::size_of::<DamageKind>(), 1);
    }

    /// History retains every event; independently acquired activations retain their grant and donor.
    /// Damage and mana spending use the published u32 domain. The largest is the mana one payment spent from one source
    /// (`ManaSpent`): a 32-bit count of each of the six kinds (`ManaTally`, CR 106.3), what the source was a byte beside them.
    #[test]
    fn an_event_stays_small() {
        assert!(std::mem::size_of::<Event>() <= 40, "Event is {} bytes", std::mem::size_of::<Event>());
    }

    /// Every event kind has its own bit: two kinds sharing one would make a history query for one count the other's
    /// records and a trigger listening for one be asked about the other. The constants are read from this file, so a kind
    /// added later is checked too; a constant named after another (`BECAME_BLOCKED`, `MELDED`) is a deliberate alias.
    #[test]
    fn every_event_kind_has_its_own_bit() {
        let source = include_str!("event.rs");
        let mut seen: Vec<(u32, &str)> = Vec::new();
        for line in source.lines() {
            let line = line.trim();
            let Some(rest) = line.strip_prefix("pub const ") else { continue };
            let Some((name, value)) = rest.split_once(": EventMask = EventMask(1 << ") else { continue };
            let bit: u32 = value.trim_end_matches(");").parse().unwrap_or_else(|_| panic!("{name} is not one bit: {line}"));
            assert!(bit < 128, "{name} is bit {bit}, past the mask");
            if let Some((_, other)) = seen.iter().find(|(b, _)| *b == bit) {
                panic!("{name} and {other} share bit {bit}");
            }
            seen.push((bit, name));
        }
        assert!(seen.len() > 60, "only {} event kinds found", seen.len());
        assert!(seen.iter().any(|&(b, n)| n == "EXERTED" && EventMask::EXERTED.0 == 1u128 << b));
    }
}
