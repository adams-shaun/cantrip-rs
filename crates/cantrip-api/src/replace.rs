//! Replacement effects (CR 614, 616): a permanent's static ability that changes what an event does as it happens,
//! rather than reacting afterwards. The core proposes the event ([`Proposal`]), finds the effects that apply, has the
//! affected player order them when several do (CR 616.1), and carries out what is left.
//!
//! An effect is a pair of pure functions over the proposal: `applies` reads the board and the proposal and says
//! whether it replaces this event, `apply` edits the proposal. Neither writes to the game; the core does that once
//! every effect has had its say. Each effect applies at most once to a given event (CR 614.5).

use cantrip_state::*;

use crate::card::{Asker, CounterTo};
use crate::event::Together;
use crate::game::{Game, Query};

/// An object about to change zones (CR 614.1a, 614.1c, 614.12), as the effects of other permanents see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZoneChange {
    pub object: ObjectId,
    pub from: Zone,
    /// Where it is going. Setting this is how "exile it instead" and "shuffle it into its library instead" work.
    pub to: Zone,
    pub reason: ZoneReason,
    /// For an object entering the battlefield, the player it enters under (CR 110.2a): the affected player, and the
    /// "you" of an effect about what enters under your control. The object's controller otherwise.
    pub controller: PlayerId,
    /// The player putting it onto the battlefield (CR 110.2a, 608.2c), independent of its entering controller. None
    /// outside a battlefield arrival or for actorless rules/setup. A replacement redirecting a move to the battlefield
    /// names its own instructed player, or the core supplies that replacement's controller (CR 609.1).
    pub put_by: Option<PlayerId>,
    /// It enters the battlefield tapped (CR 614.1c).
    pub tapped: bool,
    /// It is put onto the battlefield attacking (CR 614.1c, 508.4), as "instead it enters tapped and attacking" says. Such
    /// an effect names no defender, so its controller chooses what it attacks as it arrives
    /// (`ops::enter_attacking_by_choice`, CR 508.4), if it is a creature the rules let attack at all (CR 506.3b). Read only
    /// of an arrival on the battlefield, by the move that puts it there (`ops::move_together`) and by a token's creation: a
    /// move to any other zone ignores it.
    pub attacking: bool,
    /// The counters the effects applied so far give it as it arrives at `to`, whatever the zone (CR 122.6, 614.1c): the void
    /// counter a card exiled in place of a graveyard carries. An effect adds its own to them. They are that arrival's: one
    /// that changes `to` replaces it (CR 614.6), and the core leaves only those it adds itself. Not those a permanent enters
    /// with of its own (`Entering`).
    pub counters: [i32; CounterKind::COUNT],
    /// The player who puts `counters` on it (CR 122.6a): the player it arrives under, for a permanent entering with them
    /// unless the effect names another; the controller of the replacement effect that gives them to a card arriving in any
    /// other zone (CR 609.1), which the core sets as the effect applies.
    pub counters_by: PlayerId,
    /// It is revealed as it moves (CR 701.20a).
    pub reveal: bool,
    /// The library it arrives in is shuffled afterwards (CR 701.24a).
    pub shuffle: bool,
    /// It is a card, not a token or a copy of a spell (CR 108.2).
    pub is_card: bool,
    /// Its own madness (CR 702.35a) has exiled it in place of the graveyard it was discarded to: the core's replacement,
    /// ordered with the others (CR 616.1), whose linked "when this card is exiled this way" trigger follows the move.
    pub madness: bool,
    /// The card is discarded to pay a cost that specifies a characteristic of it ("unless you discard a creature card", "you
    /// may discard a land card instead", "Discard a creature card:"; CR 118.12): set by the discard, never by a replacement.
    /// A card put into a hidden zone unrevealed has its characteristics undefined and can't pay such a cost (CR 701.9c), so
    /// no replacement that would put it there is offered, and it goes where the others leave it.
    pub pays_characteristic: bool,
    /// The card is exiled by this ability (CR 607.2b, 406.6): a replacement effect of an object with an ability that refers
    /// to cards "exiled with" it has made the event exile the card (`cantrip_mechanics::replacements::exile_instead_linked_apply`),
    /// and the card in exile is linked to that object's text as it arrives (`Query::exiled_with`). Only the direct result of
    /// that replacement is linked: a later effect that sends the card elsewhere leaves it unlinked, which the core sees to.
    pub exiled_with: Option<Linked>,
    /// The object whose replacement effect last changed where it goes (CR 614.1a): the source of one printed on a permanent or
    /// made by a spell or ability, or the moving object itself for its own (flashback, madness, a commander's move);
    /// `ObjectId::NONE` where none has. Set by the core as the effect applies, never by a replacement, and recorded with the
    /// move (`Event::ZoneChange::sent_by`): the card Kalitas, Traitor of Ghet exiles in place of a death is one it exiled.
    pub sent_by: ObjectId,
    /// A spell leaving the stack that was cast with flashback, harmonize or aftermath (CR 702.34a, 702.180a, 702.127a): its
    /// own "exile this card instead of putting it anywhere else any time it would leave the stack", which the core orders
    /// with the other replacement effects that would change the move (CR 616.1). Set by the move, never by a replacement.
    pub flashback: bool,
    /// A spell leaving the stack whose cast carried "if that spell would be put into your graveyard, exile it instead" (CR
    /// 614.1a, `StackItem::exile_instead`): the core's replacement of its move to the graveyard, ordered with the others (CR
    /// 616.1), each of them its own (`ExileInsteads`). Set by the move, never by a replacement.
    pub exile_instead: ExileInsteads,
    /// The card goes to the bottom of the library it is put into, not its top (CR 401.4): the move to the library a replacement
    /// made of a spell's move to the graveyard (`ExileInstead::BottomOfLibrary`) says so. Set by that replacement.
    pub bottom: bool,
    /// A spell countered by an instruction that says where it goes instead: "if that spell is countered this way, put it
    /// [there] instead of into that player's graveyard" (Remand, Memory Lapse, Force of Negation; CR 701.6a, 614.1a). The
    /// counterspell's replacement of the move to the graveyard, ordered by the spell's controller with the spell's own and the
    /// others that would change it (CR 616.1). Set by the move, never by a replacement.
    pub countered_to: Option<CounterTo>,
    /// A spell cast as an Adventure, resolving (CR 716.3d): "instead of putting [it] into its owner's graveyard as it resolves,
    /// its controller exiles it", and may play the card from there. The core's replacement, ordered with the others (CR
    /// 616.1); `on_adventure` says it applied. Set by the move, never by a replacement.
    pub adventure: bool,
    /// Merged commander components individually replaced into the command zone under CR 903.9c. The permanent's
    /// `to` remains the destination of its top component; these identities split into the command zone separately.
    pub commander_components: [ObjectId; 8],
    /// An Omen spell resolving (CR 721.3d): its controller shuffles it into its owner's library instead of putting it into the
    /// graveyard. The core's replacement, ordered with the others (CR 616.1). Set by the move.
    pub omen: bool,
    /// A spell with rebound cast from its controller's hand, resolving (CR 702.88a): exiled instead of put into the graveyard,
    /// to be cast at its controller's next upkeep. The core's replacement, ordered with the others (CR 616.1); `rebounding`
    /// says it applied. Set by the move.
    pub rebound: bool,
    /// The Adventure's exile applied (`adventure`): the card exiled is on an Adventure for the spell's controller.
    pub on_adventure: bool,
    /// Rebound's exile applied (`rebound`): its delayed triggered ability is created with the move.
    pub rebounding: bool,
    /// Lilah, Undefeated Slickshot's exile applied (`ExileInstead::Plot`): "if you do, it becomes plotted" (CR 702.170a), so
    /// the card is plotted as it arrives in exile, and only if this exile is what put it there.
    pub plotted: bool,
    /// The move is a destruction (CR 701.8a) that a regeneration shield may replace (CR 701.19a, 614.8): by an effect that
    /// destroys, or by lethal damage (CR 704.5g-h), and not one that says it can't be regenerated (CR 701.19c). Set by the
    /// move. Continuous regeneration prohibitions are checked by the core when
    /// a shield or a static replacement would regenerate it.
    pub destroy: bool,
    /// Regeneration replaced the destruction (CR 701.19a-b): the permanent does
    /// not move, and is regenerated instead, by a shield or a static ability.
    pub regenerated: bool,
    /// The regeneration came from a shield (CR 701.19a), which must be consumed.
    /// A static ability's regeneration (701.19b) consumes no unrelated shield.
    /// Set by the core's shield replacement; card replacements leave it false.
    pub regeneration_shield: bool,
    /// A shield counter replaced destruction due to an effect (CR 122.1c): "if this permanent would be destroyed as the
    /// result of an effect, instead remove a shield counter from it". Not a regeneration (the rulings), and not for state-based destruction.
    pub shielded: bool,
    /// A replacement effect made this event impossible, so the object does not move and no further replacement applies (CR 614.6).
    /// Its `then` instructions still resolve as part of the effect that replaced it.
    pub replaced: bool,
}

impl ZoneChange {
    /// The move is a destruction (CR 701.8a), whether or not a regeneration shield may replace it: by an effect that destroys,
    /// one that says it can't be regenerated (CR 701.19c), or lethal damage (CR 704.5g-h). Read from `destroy` and `reason`,
    /// never stored apart. A later replacement that changes `to` away from the owner's graveyard has changed the destruction
    /// event (CR 614.6); a reader checks `to` for that.
    pub fn destruction(&self) -> bool {
        self.destroy || self.reason == ZoneReason::DestroyNoRegen
    }
}

/// Counters that would be put on a permanent (CR 122.6, 614.1a): by an effect, or as it enters with them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CounterPlacement {
    pub object: ObjectId,
    /// Its controller, or for a permanent entering, the player it enters under: whose choice CR 616.1 is, and the
    /// "you control" an effect reads.
    pub controller: PlayerId,
    /// The counters are those a permanent enters the battlefield with (CR 122.6): it is not on the battlefield yet and
    /// is judged as it would exist there (CR 614.12).
    pub entering: bool,
    /// How many of each kind would be put.
    pub counts: [i32; CounterKind::COUNT],
    /// The player who puts them (CR 122.6a), always one: the controller of the spell or ability whose effect puts them
    /// (CR 608.2), the player paying a cost or doing the action (CR 118.3, 715.3c), the controller of a source whose damage
    /// puts them (CR 120.3d), or for a permanent entering, its controller unless the effect names another (CR 122.6a).
    /// "If you would put one or more counters on a permanent or player" is keyed to this.
    pub putter: PlayerId,
    /// An effect puts them (CR 609.1): a resolving spell's or ability's, or the replacement effect a permanent enters with
    /// them by (CR 614.1c, 122.6). Not a cost's (CR 118.3: a loyalty ability's, CR 606.4) nor a turn-based action's (a Saga's
    /// lore counter, CR 715.3c). "If an effect would put one or more counters" (Doubling Season) is keyed to this.
    pub effect: bool,
}

/// Counters that would be put on a player (CR 122.1, 122.6): poison, energy, experience and rad counters, which a player
/// has rather than an object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerCounters {
    pub player: PlayerId,
    /// The player who puts them, always one, as for `CounterPlacement::putter`: the controller of a source whose damage
    /// gives poison counters (CR 120.3b, 702.90b), or of the spell or ability whose effect does.
    pub putter: PlayerId,
    pub poison: u32,
    pub energy: u32,
    pub experience: u32,
    /// Rad counters (CR 122.1i, 729).
    pub rad: u32,
}

/// An instruction to draw cards, before any of the individual draws (CR 121.2a).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawInstruction {
    pub player: PlayerId,
    pub count: u32,
}

/// An instruction to mill cards (CR 701.17a), before any card moves: "if an opponent would mill one or more cards, they
/// mill twice that many cards instead" (Bruvac the Grandiloquent) changes `count` (CR 614.1a). It is the instruction's
/// number, which the library may not hold all of (CR 701.17b: as many as possible are milled once the effects have
/// applied). Each player's mill of a "mill together" is its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MillInstruction {
    pub player: PlayerId,
    pub count: u32,
}

/// A permanent about to connive (CR 701.50): "if a creature you control would connive, instead you draw a card, then that
/// creature connives" (Leader, Super-Genius), what the effect does besides being its `ReplacementThen`. The creature is
/// its last known information if it has left the battlefield (CR 701.50b); `count` is the N of connive N.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Connive {
    pub creature: ObjectId,
    pub count: u32,
}

/// A permanent about to explore (CR 701.44): "if a creature you control would explore, instead you scry 1, then that
/// creature explores" (Twists and Turns), what the effect does besides being its `ReplacementThen`. The creature is its
/// last known information if it has left the battlefield (CR 701.44c).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Explore {
    pub creature: ObjectId,
}

/// A player about to proliferate (CR 701.34a), before anything is chosen: "if you would proliferate, proliferate twice
/// instead" (Tekuthal, Inquiry Dominus) replaces the whole action, choice and counters (CR 614.1a). `source` is the object
/// whose effect proliferates, about which the choice is asked. `replaced` is set by an effect that replaces the proliferate:
/// it does not happen then (CR 614.6), and what the effect does in its place (`ReplacementDef::proliferates`) is the modified
/// event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Proliferate {
    pub player: PlayerId,
    pub source: ObjectId,
    pub replaced: bool,
}

/// One card about to be drawn (CR 121.1, 121.6): replaceable even when the library has no cards to draw. `replaced`
/// is set by an effect that replaces the draw ("instead you win the game"): nothing is drawn then (CR 614.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CardDraw {
    pub player: PlayerId,
    pub replaced: bool,
}

/// Damage about to be dealt (CR 614.1a, 120.3): by a source to a player or a permanent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamageEvent {
    pub source: ObjectId,
    pub target: Target,
    pub amount: u32,
    pub combat: bool,
    /// The damage already marked on the target is healed as this is dealt: Wolverine's "all other damage already dealt
    /// to him is healed". Damage dealt at the same time as this stays.
    pub heal_marked: bool,
    /// A shield counter of this permanent has already applied to this damage event (CR 122.1c, 120.4): all the damage dealt to it
    /// by the simultaneous event is prevented and a single shield counter is removed. Set by the effect as it applies, and carried
    /// by the damage event from one assignment to the next (`ops::DamageBatch`).
    pub shielded: Option<ObjectId>,
}

/// Tokens about to be created (CR 111.1, 614.1a): `count` of one definition under one player, one group of the creation
/// event. Tokens an effect adds to the event are its `ReplacementDef::plus`, not a change to the group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TokenCreation {
    pub controller: PlayerId,
    pub token: CardId,
    pub count: u32,
    /// Copy values used by token-creation replacements (CR 707.2). An effect that replaces the token with a definition
    /// of its own sets them to that token under its source's words (`Query::token_copy`, CR 612.4).
    pub copy: Option<Copiable>,
}

/// Tokens a replacement effect adds to a token creation (CR 614.1a), created under the same player in the same event as
/// the group it applied to (`ReplacementDef::plus`): "those tokens plus a Clue token are created instead", "instead create
/// one of each". Each is a group of the event from then on: the effects that have not yet applied to the event meet it
/// (CR 616.1f), and the one that added it, having had its opportunity at the event, does not (CR 614.5). Its copy values
/// are the token under the effect's source's words (`Query::token_copy`): a text change on the source changes the token it
/// adds (CR 612.4, 612.2a).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plus {
    pub token: CardId,
    pub copy: Option<Copiable>,
    pub count: PlusCount,
}

/// How many tokens a replacement effect adds (`Plus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlusCount {
    /// "Those tokens plus a [token]" (Quina, Qu Gourmet; Case of the Pilfered Proof; Worldwalker Helm): one, for the whole
    /// event, however many of its groups the effect applied to - the event gains the ones the effect names for the first
    /// group it names any for, each of them once. It is made for none of the tokens asked for.
    OneForTheEvent,
    /// "That many" (Chatterfang, Squirrel General), the Food and Treasure of "instead create one of each" (Academy
    /// Manufactor, whose `apply` makes the group the Clues): this many for the
    /// group the effect applied to, made for its tokens in turn - so what the instruction says of a token asked for (the
    /// player it enters attacking, the host it enters attached to) it says of the tokens made for it.
    ForTheGroup(u32),
}

impl Plus {
    /// "Those tokens plus a [token]": one token for the event (`PlusCount::OneForTheEvent`).
    pub const fn one(token: CardId, copy: Option<Copiable>) -> Plus {
        Plus { token, copy, count: PlusCount::OneForTheEvent }
    }

    /// `count` tokens for the group (`PlusCount::ForTheGroup`).
    pub const fn that_many(token: CardId, copy: Option<Copiable>, count: u32) -> Plus {
        Plus { token, copy, count: PlusCount::ForTheGroup(count) }
    }
}

/// Life a player is about to gain or lose (CR 119.3, 614.1a): by an effect, as a cost (CR 119.4: paying life is losing
/// it), as the result of damage (CR 120.3a; the damage itself is a `DamageEvent`, already dealt), by lifelink
/// (CR 120.3f) or as a life total is set to a number (CR 119.5). `amount` is signed: more than zero is a gain, less a loss,
/// so "that player loses that much life instead" turns one into the other. An effect that leaves it at zero leaves no
/// event (CR 119.10). A player who can't gain life meets no replacement of a gain (CR 119.7).
///
/// A damage event's life results (CR 120.4c) are each their own `LifeChange` - the one loss the damage dealt to a player
/// causes, each lifelink gain, and the gain of a prevention effect that prevented some of that damage
/// (`GrantedPreventionDef::gain_prevented`) - and are replaced together: the affected player orders every effect that
/// would modify any of their results (CR 616.1), and each result shows the others (`alongside`), so "damage that would
/// reduce your life total to less than 1 reduces it to 1 instead" judges what the whole event would do to the life total
/// (the Worship and Awe Strike example of CR 120.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LifeChange {
    pub player: PlayerId,
    pub amount: i32,
    /// This is the life loss that damage dealt to `player` causes (CR 120.3a), however the effects applied so far have
    /// changed its amount: what "damage that would reduce your life total" is about. False for any other gain or loss -
    /// an effect's, a cost's, lifelink's (even one an effect has turned into a loss), a prevention effect's gain. Set by
    /// the core, never by a replacement.
    pub damage: bool,
    /// The net of `player`'s other life results in the same damage event (CR 120.4c), as the effects applied so far have
    /// left them: a gain above zero, a loss below. Zero for a change that is no damage event's result. Set by the core
    /// each time the effects are asked, never by a replacement.
    pub alongside: i64,
    /// This is life a player pays (CR 119.4, 118.3): a cost's life, in casting or activating, or one a resolving instruction
    /// asks a player to pay - the loss "if you would pay life" is about. False for any other loss. Set by the core, never by
    /// a replacement: an effect that turns it into another change leaves it a payment, as it was proposed.
    pub paid: bool,
}

impl LifeChange {
    /// A gain or loss of life that is no damage event's result and no payment: an effect's, a life total set to a number.
    pub const fn of(player: PlayerId, amount: i32) -> Self {
        LifeChange { player, amount, damage: false, alongside: 0, paid: false }
    }

    /// Life `player` pays (CR 119.4): `amount` is signed as any change of life is, below zero for what is paid.
    pub const fn paying(player: PlayerId, amount: i32) -> Self {
        LifeChange { paid: true, ..Self::of(player, amount) }
    }

    /// What the event would do to `player`'s life total in all: this change and the others of the same damage event.
    pub fn net(&self) -> i64 {
        i64::from(self.amount) + self.alongside
    }
}

/// A permanent tapped for mana producing it (CR 106.12, 106.12b): all the mana the mana ability produces as it resolves,
/// before any of it is added to a pool. "If [a permanent] is tapped for mana, it produces [mana] instead" changes `mana`,
/// its type and amount (CR 614.1a); each effect has one opportunity at it (CR 614.5), and the player who tapped it orders
/// several (CR 616.1). What a triggered mana ability adds (CR 605.1b: "add an additional {G}") is no part of it: those
/// trigger on the mana as the effects have left it (CR 106.12a). Only a mana ability with {T} in its cost taps a permanent
/// for mana (CR 106.12), so no other ability's mana is proposed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ManaProduction {
    /// The permanent tapped for mana, the source of the mana ability (CR 106.3). A cost may have sacrificed it ("{T},
    /// Sacrifice this artifact: Add one mana of any color"): `Query::chars` then reads it as it last existed on the
    /// battlefield (CR 608.2h, its last-known information).
    pub permanent: ObjectId,
    /// The player who tapped it, who activated the ability (CR 605.3b). "If you tap a permanent for mana" (Mana Reflection)
    /// is keyed to this.
    pub player: PlayerId,
    /// The player whose pool the mana goes to: the tapper's, or the one the ability names ("that player adds", Spectral
    /// Searchlight).
    pub to: PlayerId,
    /// The mana it produces, by type.
    pub mana: ManaPool,
    /// What restricts the mana or what it does as it is spent (CR 106.6): a rider of the ability, which stays on all the
    /// mana it produces, however much and of whatever type (Mana Reflection's ruling).
    pub restriction: Option<ManaRestriction>,
    /// How long the mana lasts (CR 106.4, 500.5a), as the ability says.
    pub lasts: ManaLasts,
}

impl ManaProduction {
    /// How much mana it produces, of every type.
    pub fn total(&self) -> u32 {
        self.mana.total()
    }
}

/// A permanent about to untap (CR 701.26b), alone or with others at once (CR 502.3: the untap step's untap). "If a
/// permanent with a stun counter on it would become untapped, instead remove a stun counter from it" (CR 122.1d) is the
/// core's effect, ordered with the others (CR 616.1): Freyalise's Winds' "if a permanent with a wind counter on it would
/// untap during its controller's untap step, remove all wind counters from it instead" is a card's. An effect that replaces
/// the untap clears `untaps` and names what is done instead in `remove`; the event is then no untap, and no other effect
/// applies to it (CR 614.6). The core carries out every untap of an event, and every removal in place of one, at once,
/// after each has met its effects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Untap {
    pub permanent: ObjectId,
    /// Its controller, whose choice CR 616.1 is.
    pub controller: PlayerId,
    /// The player whose untap step this untap is part of (CR 502.3), the active player; `None` for an untap by an effect or
    /// a cost (CR 701.26b). "During its controller's untap step" is `Some(controller)`; an untap "during each other player's
    /// untap step" (Seedborn Muse) is in another player's.
    pub untap_step: Option<PlayerId>,
    /// It untaps. Set by the core; an effect that replaces the untap clears it.
    pub untaps: bool,
    /// The counters taken off it in place of the untap, by kind (CR 122.1d, 614.1a).
    pub remove: [i32; CounterKind::COUNT],
}

/// An untapped permanent about to become tapped (CR 701.26a, 614.1): by a cost, an attack declaration, an effect. Illusionary
/// Mask's "if the creature ... would become tapped, instead it's turned face up and becomes tapped" is the one effect printed
/// for it, which leaves the tap as it is and turns the permanent up as it applies (`GrantedReplacementDef::then`). Only lasting
/// effects a spell or ability made are asked about it (`ops::tap_quietly`): no static ability replaces a tap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tap {
    pub permanent: ObjectId,
    /// Its controller, whose choice CR 616.1 is.
    pub controller: PlayerId,
}

/// An attacking or blocking creature about to assign its combat damage (CR 510.1, 614.1): one that would assign some, to
/// something there to be dealt it (CR 510.1a-d). Illusionary Mask's "if the creature ... would assign ... damage, instead it's
/// turned face up and assigns ... damage" is the one effect printed for it: the creature then assigns as it is face up, its
/// power and its trample read after the effect (`turn::combat_damage`). Only lasting effects a spell or ability made are asked
/// about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CombatDamageAssignment {
    pub creature: ObjectId,
    /// Its controller, whose choice CR 616.1 is.
    pub controller: PlayerId,
}

/// A proposed event a replacement effect may reshape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proposal {
    ZoneChange(ZoneChange),
    Counters(CounterPlacement),
    PlayerCounters(PlayerCounters),
    DrawInstruction(DrawInstruction),
    Draw(CardDraw),
    Connive(Connive),
    Explore(Explore),
    Proliferate(Proliferate),
    Mill(MillInstruction),
    Damage(DamageEvent),
    TokenCreation(TokenCreation),
    LifeChange(LifeChange),
    ManaProduction(ManaProduction),
    Untap(Untap),
    Tap(Tap),
    CombatDamageAssignment(CombatDamageAssignment),
}

/// The kinds of event a replacement effect watches for, so an effect is asked only about events it could replace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplacementKind {
    ZoneChange,
    Counters,
    DrawInstruction,
    Draw,
    /// A permanent conniving (CR 701.50): `Proposal::Connive`.
    Connive,
    /// A permanent exploring (CR 701.44): `Proposal::Explore`.
    Explore,
    /// A player proliferating (CR 701.34a): `Proposal::Proliferate`.
    Proliferate,
    /// An instruction to mill cards (CR 701.17a): `Proposal::Mill`.
    Mill,
    Damage,
    TokenCreation,
    LifeChange,
    /// A permanent tapped for mana producing it (CR 106.12b): `Proposal::ManaProduction`.
    ManaProduction,
    /// A permanent untapping (CR 701.26b): `Proposal::Untap`.
    Untap,
    /// A permanent becoming tapped (CR 701.26a): `Proposal::Tap`.
    Tap,
    /// A creature assigning combat damage (CR 510.1): `Proposal::CombatDamageAssignment`.
    CombatDamageAssignment,
}

/// When what an effect does besides reshaping an event (`then`) is done (CR 614.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoreDone {
    /// As the effect applies.
    AsItApplies,
    /// Once the whole event has happened and been announced.
    AfterTheEvent,
}

impl ReplacementKind {
    /// When what an effect replacing this kind of event does besides reshaping it is done, for every such effect: the kind
    /// alone decides it, so no card has to (and none can) say.
    ///
    /// Life gained or lost, damage dealt and objects changing zones can be one event with several parts, and what an effect
    /// makes of one part besides waits for the others. The rules say so of draws - "if there are any parts of the original
    /// event that haven't been replaced, those parts occur first, then the card draws happen one at a time" (CR 121.7) - and
    /// of a prevention: it "takes place at the time the original event would have happened; the rest of the effect takes place
    /// immediately afterward" (CR 615.5). What else an effect does instead (Kalitas's Zombie, Soul-Scar Mage's counters) is
    /// part of the one modified event (CR 614.6), so it must not be there while the event is worked out or be seen by what
    /// leaves in it; it is done with the rest. A draw is one at a time (CR 121.2), and all that replaced one is completed before the next (CR
    /// 614.11a); conniving, exploring and proliferating are each one action of one player, replaced whole.
    ///
    /// None for a kind no printed effect does anything besides reshaping: the verb that makes such an event waits for nothing
    /// once it has happened (`cantrip_rules::replace::event`), and has to before an effect can be given more to do.
    pub const fn more_done(self) -> Option<MoreDone> {
        match self {
            ReplacementKind::LifeChange | ReplacementKind::Damage | ReplacementKind::ZoneChange => Some(MoreDone::AfterTheEvent),
            ReplacementKind::Draw | ReplacementKind::Connive | ReplacementKind::Explore | ReplacementKind::Proliferate => Some(MoreDone::AsItApplies),
            ReplacementKind::Counters | ReplacementKind::DrawInstruction | ReplacementKind::Mill | ReplacementKind::TokenCreation
            | ReplacementKind::ManaProduction | ReplacementKind::Untap | ReplacementKind::Tap | ReplacementKind::CombatDamageAssignment => None,
        }
    }
}

impl Proposal {
    pub fn kind(&self) -> ReplacementKind {
        match self {
            Proposal::ZoneChange(_) => ReplacementKind::ZoneChange,
            Proposal::Counters(_) | Proposal::PlayerCounters(_) => ReplacementKind::Counters,
            Proposal::DrawInstruction(_) => ReplacementKind::DrawInstruction,
            Proposal::Draw(_) => ReplacementKind::Draw,
            Proposal::Connive(_) => ReplacementKind::Connive,
            Proposal::Explore(_) => ReplacementKind::Explore,
            Proposal::Proliferate(_) => ReplacementKind::Proliferate,
            Proposal::Mill(_) => ReplacementKind::Mill,
            Proposal::Damage(_) => ReplacementKind::Damage,
            Proposal::TokenCreation(_) => ReplacementKind::TokenCreation,
            Proposal::LifeChange(_) => ReplacementKind::LifeChange,
            Proposal::ManaProduction(_) => ReplacementKind::ManaProduction,
            Proposal::Untap(_) => ReplacementKind::Untap,
            Proposal::Tap(_) => ReplacementKind::Tap,
            Proposal::CombatDamageAssignment(_) => ReplacementKind::CombatDamageAssignment,
        }
    }
}

/// Whether an effect replaces this event, judged on the board as it is. The `Asker` names the effect's source and
/// the player "you" means: its controller, or for an effect about its own entry, the player it enters under.
pub type ReplacementApplies = fn(&dyn Query, &Asker, &Proposal) -> bool;

/// What an effect does to the event.
pub type ReplacementApply = fn(&dyn Query, &Asker, &mut Proposal);

/// One part of an event - one creature's death, one change of life, one source's damage to one recipient - that an effect
/// applied to: as it was proposed to the effect, and as the effect left it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Replaced {
    pub before: Proposal,
    pub after: Proposal,
}

/// What an effect does besides reshaping the event: the work of "instead you create a Treasure token" (CR 614.1a). It is card
/// code, run on the game: it draws, asks, makes a reflexive ability trigger, begins a lasting rule. It is run once for the
/// event, told every part of it the effect applied to, so "that many" and "for each of them" count them all (Kalitas: a
/// Zombie for each creature that would have died).
///
/// **What must happen at one time with what other effects do, it returns** ([`Together`]): all that the effects on an event do
/// is one event, the modified one (CR 614.6; CR 615.5 for what preventions do), and effects' code run one after another can't
/// make it one. So the tokens it creates, the counters, the life, the damage, the cards it mills are returned, never made by a
/// call of its own, and an ability that triggers on "one or more" of anything sees two effects' together (CR 603.2c): two
/// Kalitases' Zombies enter at once. Everything else - a draw is one at a time (CR 121.2), and "then" begins another action
/// (Land Equilibrium's sacrifice) - it just does, and returns nothing for.
///
/// What it does is the modified event (CR 614.6): a card it has drawn meets the replacement effects that have not yet had
/// their one opportunity at the event (CR 614.5), so a second Thought Reflection doubles each of the two cards the first one
/// draws, and the first doubles neither. The effect's controller does it (CR 609.1). A question it asks that has no answer yet
/// suspends the run, which is redone with the answer (`Game::ask`): it returns there, doing nothing more.
///
/// When it is run is the engine's to say, from the kind of event alone ([`ReplacementKind::more_done`]), never the card's:
/// - Of life gained or lost, damage dealt and objects changing zones, the event happens first, as the effects have left all of
///   it, and is announced; then this is run, before state-based actions are checked or anything triggered is put on the
///   stack (CR 117.5), and before the instruction that made the event goes on. Where several effects have more to do, each is
///   run in turn, those of the active player's effects first (CR 101.4, 121.2c), and then what they returned happens.
/// - Of a draw, a connive, an explore and a proliferate, this is run as the effect applies, to its one part: before the
///   action, where the effect leaves it to happen ("draw a card, then that creature connives").
pub type ReplacementThen = fn(&mut dyn Game, &Asker, &[Replaced]) -> Vec<Together>;

/// Additional damage components of the modified damage event (CR 120.4b-d, 614.6),
/// formed after `apply` and before damage has any results. Eye for an Eye adds
/// damage by a second source; Harm's Way and Captain's Maneuver split damage to
/// another recipient. These components inherit the effects already applied to
/// their parent (CR 614.5), and meet remaining replacement and prevention effects.
/// They are dealt simultaneously with every original component; damage an effect
/// deals in its `then` (`Together::Damage`) is a separate event after that one.
pub type ReplacementDamage = fn(&dyn Query, &Asker, &DamageEvent, &DamageEvent) -> Vec<DamageComponent>;

/// The tokens an effect adds to a token creation (CR 614.1a), asked of each group of the event it applies to, as the effect
/// has left that group (see [`Plus`]). Query-only, as `apply` is: what it returns is created with the event.
pub type ReplacementPlus = fn(&dyn Query, &Asker, &TokenCreation) -> Vec<Plus>;

/// A component introduced while replacing damage (CR 614.6, 614.9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DamageComponent {
    /// Damage by an additional source, such as Eye for an Eye. This is not damage
    /// dealt by the original assignment for `Game::damage`'s return value.
    Additional(DamageEvent),
    /// Part of the original damage redirected to another recipient. It retains
    /// the original source, combat status and return-value identity; the reshaped
    /// original proposal contains the amount remaining at its first recipient.
    Redirected { target: Target, amount: u32 },
}

/// The part of a mana replacement's condition independent of the amount and types produced.
/// Damping Sphere and Contamination ask whether the permanent is a land. Restricting this
/// predicate to the source makes the quantity contract executable authority, rather than
/// an assertion about an opaque callback that might inspect an undeclared amount.
pub type ManaReplacementSource = fn(&dyn Query, &Asker, ObjectId, PlayerId) -> bool;

/// Replace a qualifying tap's entire mana output by a fixed type and amount (CR 106.12b,
/// 614.1a). `minimum` is the printed total-quantity threshold. The actual replacement and
/// the CR 106.7 quantity-domain partition both use this same definition.
#[derive(Clone, Copy)]
pub struct FixedManaReplacement {
    pub minimum: u32,
    pub source: ManaReplacementSource,
    pub mana: Mana,
    pub amount: u32,
}

/// A replacement effect of a static ability (CR 614.1, 604).
///
/// Several of one such effect that only reshape the event, besides its `draws`, `proliferates` and `wins` (no `then`,
/// `optional`, `mana_types`, `damage` or `plus`), are stacked without asking the player which applies first when they are
/// told apart by nothing they read (RX-12, `cantrip_rules::replace::same_effect`): `applies` and `apply` may read anything of
/// the source the permanent's row and characteristics hold, but not its timestamp, whether it is a token, its copy row, when
/// it came under its controller's control or the mana spent to cast it, nor anything of it kept outside its row (whether it
/// is attacking or blocking, what is attached to it or exiled with it, the history of it) - an effect that needs one of
/// those must be told apart there first.
#[derive(Clone, Copy)]
pub struct ReplacementDef {
    /// What it does, in a few words: shown beside its source when a player orders several (CR 616.1), and what a
    /// scenario's `Replace(...)` can name it by.
    pub hint: &'static str,
    pub kind: ReplacementKind,
    /// It functions in every zone, on the move of its own card only: "if this card would be put into a graveyard from
    /// anywhere" (CR 113.6b). Otherwise it functions while its source is on the battlefield (CR 604.1). So does one that
    /// changes only how its own permanent enters, judged as it would exist (CR 614.12): it is asked of the spell or card about
    /// to become it, wherever that is - compleated's of the loyalty counters it enters with (`cantrip_mechanics::compleated`).
    pub own_everywhere: bool,
    pub applies: ReplacementApplies,
    pub apply: ReplacementApply,
    pub fixed_mana: Option<FixedManaReplacement>,
    /// One effect may offer a choice of output types while retaining the produced amount (CR 614.5, 106.12b).
    /// Return distinct types when the effect applies, or none when it does not. The callback cannot inspect quantity.
    pub mana_types: Option<fn(&dyn Query, &Asker, ObjectId, PlayerId) -> Vec<Mana>>,
    /// What the effect does besides reshaping the event (see [`ReplacementThen`], which says when): "instead exile that card
    /// and create a 2/2 black Zombie creature token" (Kalitas), "then sacrifices a land" (Land Equilibrium).
    pub then: Option<ReplacementThen>,
    /// "Draw two cards instead" (CR 121.6, 614.1a): how many cards the effect's controller draws in place of the draw it
    /// replaces, drawn by the engine as the effect applies, as a `then` would draw them - each meeting the effects that have
    /// not yet had their opportunity at the draw (CR 614.5), so two such effects make four. 0 for none. All such an effect
    /// does is said here, so the engine knows that a draw it alone would replace, from a library with no cards in it, can
    /// make nothing but more attempts to draw from it (CR 121.4; `cantrip_rules::replace::draws_only_repeat_an_attempt_from_an_empty_library`).
    /// Thought Reflection's, Alhammarret's Archive's.
    pub draws: u32,
    /// "Proliferate twice instead" (CR 701.34a, 614.1a): how many times the effect's controller proliferates in place of the
    /// proliferate it replaces, each a whole proliferate with its own choice, one after another, about the replaced one's
    /// source - made by the engine as the effect applies, as a `then` would make them, each meeting the effects that have
    /// not yet had their opportunity at the proliferate (CR 614.5), so two such effects make four. 0 for none. Said here
    /// rather than in a `then`, so the effect does nothing but what its definition says and identical ones are ordered
    /// unasked (RX-12, `cantrip_rules::replace::identical_sets`). Tekuthal, Inquiry Dominus's.
    pub proliferates: u32,
    /// "You win the game instead" (CR 104.2b, 614.1a): the effect's controller wins the game as the effect applies, as a
    /// `then` would have them win - unless a player can't win it or an opponent can't lose it (Platinum Angel), when the
    /// effect does nothing but replace the event. All such an effect does is said here, so the engine knows that a draw it
    /// replaces while the win can't happen changes nothing (`cantrip_rules::replace::draws_only_repeat_an_attempt_from_an_empty_library`).
    /// Laboratory Maniac's, Jace, Wielder of Mysteries'.
    pub wins: bool,
    /// Additional components of a damage event; see [`ReplacementDamage`].
    pub damage: Option<ReplacementDamage>,
    /// Tokens added to a token creation; see [`ReplacementPlus`].
    pub plus: Option<ReplacementPlus>,
    /// "You may ... instead" (CR 614.1a): the effect's "you", its source's controller (CR 109.5), is asked this as the effect would apply, and declining it
    /// leaves the event as it was, for the other effects (CR 616.1). Dredge's and Abundance's.
    pub optional: Option<&'static Question>,
    /// It functions only while its card is in a graveyard (CR 113.6, 702.52a: dredge), "you" being the card's owner, and
    /// only on that player's draws: the one kind of event such an ability replaces. Never while the card is on the
    /// battlefield.
    pub in_graveyard: bool,
    /// Its `hint` is in its keyword's own words, not its card's (`ReplacementDef::by_rule`): a text-changing effect on the
    /// card never changes it (compleated's "Phyrexian mana symbol"). Every card's own hint is in its card's printed words
    /// and is shown read through the words of its text (CR 612.1).
    pub by_rule: bool,
}

/// Whether a replacement effect a spell or ability made (`EffectKind::Replacement`) replaces this event, judged on the board
/// as it is. The `Asker` names the effect's source and its controller; the object is the one it is about.
pub type GrantedApplies = fn(&dyn Query, &Asker, ObjectId, &Proposal) -> bool;

/// What a replacement effect a spell or ability made does to the event.
pub type GrantedApply = fn(&dyn Query, &Asker, ObjectId, &mut Proposal);

/// What a replacement effect a spell or ability made does besides reshaping the event: a [`ReplacementThen`], run when one
/// is, also told the object the effect is about.
pub type GrantedThen = fn(&mut dyn Game, &Asker, ObjectId, &[Replaced]) -> Vec<Together>;

/// [`ReplacementDamage`] for an effect made about an object.
pub type GrantedDamage = fn(&dyn Query, &Asker, ObjectId, &DamageEvent, &DamageEvent) -> Vec<DamageComponent>;

/// A replacement effect (CR 614) that a resolving spell or ability makes for a duration (CR 611.2), as opposed to a static
/// ability's (`ReplacementDef`): it is not a card's standing ability, but a continuous effect that lasts, and it is
/// about the object it was made for.
#[derive(Clone, Copy)]
pub struct GrantedReplacementDef {
    /// What it does, in a few words: shown beside its source when a player orders several (CR 616.1).
    pub hint: &'static str,
    /// Whether the hint names the number its effect fixed (`GrantedReplacementDef::show_captured_value`): public numbers only.
    pub show_captured_value: bool,
    pub kind: ReplacementKind,
    pub applies: GrantedApplies,
    pub apply: GrantedApply,
    /// What the effect does besides reshaping the event (see [`GrantedThen`]).
    pub then: Option<GrantedThen>,
    /// "Instead it's turned face up and ..." (CR 708.8, 614.1a): the object the effect is about is turned face up as the
    /// effect applies, by the effect's controller (CR 609.1), and the event goes on with it so - the damage is dealt by the
    /// creature it is face up, the creature that becomes tapped is that one. Turning up that nothing allows does nothing (CR
    /// 101.2). It is what the event happens to, not something done besides it (`then`). Illusionary Mask's.
    pub turns_face_up: bool,
    /// Additional components of a damage event; see [`ReplacementDamage`].
    pub damage: Option<GrantedDamage>,
    /// The effect controller may decline this replacement (CR 614.1a).
    pub optional: Option<&'static Question>,
    /// "The next time [an event] would happen this turn, ... instead" (CR 614.1a): the effect is used up by the one event it
    /// replaces, and ends as it applies; a second such effect waits for the next event.
    pub once: bool,
    /// Made about a permanent spell, it applies to the permanent the spell becomes as it resolves (CR 608.3): Illusionary
    /// Mask's "if the creature that spell becomes as it resolves ... would ...". The core carries it from the spell onto that
    /// permanent as it enters (`ops::carry_effects`); an effect about a spell otherwise ends as the spell leaves the stack
    /// (CR 400.7).
    pub becomes: bool,
    /// The effect's words, as its card's Oracle text prints them (the sentence that makes it, and what it does besides): what
    /// tells whether it refers to its own source while it waits to apply (CR 609.7a, `CardTable::names_its_source`), as Torch
    /// the Tower's "If a permanent dealt damage by Torch the Tower would die this turn, exile it instead" does. A shared
    /// definition leaves it empty and each card using it gives its own (`.text(..)`); `crates/cantrip-cards/tests/
    /// waiting_texts_match_oracle.rs` holds every card's to its Oracle text.
    pub text: &'static str,
}

/// Whether a prevention effect applies to this damage (CR 615.1), judged on the board as it is and on the damage as the
/// effects applied so far have left it (CR 616.1f). The `Asker` names the effect's source and its controller.
pub type PreventionApplies = fn(&dyn Query, &Asker, &DamageEvent) -> bool;

/// How much of the damage a prevention effect prevents (CR 615.1), judged on the damage as the effects applied so far have
/// left it (CR 616.1f): "prevent half that damage, rounded up". More than the damage is all of it.
pub type PreventionAmountFn = fn(&dyn Query, &Asker, &DamageEvent) -> u32;

/// What the printed prevention quantity means (CR 615.1, 615.10), not just its evaluated number.
#[derive(Clone, Copy)]
pub enum PreventionAmount {
    /// Prevent all applicable damage.
    All,
    /// A specific allowance per source/recipient damage event (615.10), computed when it first applies and then
    /// consumed without refill. It may depend on game state, but not on the changing damage quantity: Urza's Armor's 1,
    /// for example. A fresh native damage event computes a fresh capacity.
    Specific(PreventionAmountFn),
    /// A quantity relative to the event as modified so far (616.1f): Gisela's half, rounded up.
    /// Its opportunity follows the applicable damage lineage; it is not a fixed allowance.
    Relative(PreventionAmountFn),
    /// "For each 1 damage that would be dealt to this creature, if it has a +1/+1 counter on it, remove a +1/+1 counter from
    /// it and prevent that 1 damage" (Rock Hydra): as much as the source has counters of this kind, each good for 1 damage.
    /// The prevention takes place with the event and the counters are removed immediately afterward (CR 615.5), so the engine
    /// keeps count of those the event's other damage has spoken for: several sources dealing it damage at once share them. It
    /// applies only while one is left. Of damage that can't be prevented it prevents none, and the counters are removed all
    /// the same (CR 615.12).
    CounterForEach(CounterKind),
}

/// A prevention effect of a static ability (CR 615, 604): "Prevent all damage that would be dealt to Black Panther". It
/// functions while its source is on the battlefield, and prevents all of the damage it applies to, or as much as `amount`
/// says. The core orders it with the replacement effects that would change the same damage (CR 616.1), prevents nothing
/// where the damage can't be prevented (CR 615.12: one that only prevents is skipped there, one with more to do, `then`,
/// applies for that) and records what it prevents (`Event::DamagePrevented`).
#[derive(Clone, Copy)]
pub struct PreventionDef {
    /// What it does, in a few words: shown beside its source when a player orders several (CR 616.1).
    pub hint: &'static str,
    pub applies: PreventionApplies,
    /// The printed quantity contract: all damage, a specific source-event allowance, or an event-relative portion.
    /// Gisela's existing partial-amount callback is `Relative`, never reinterpreted as a specific allowance.
    pub amount: PreventionAmount,
    /// What the effect does besides preventing the damage (CR 615.5): Anti-Venom's "and put that many +1/+1 counters on him".
    /// "The prevention takes place at the time the original event would have happened; the rest of the effect takes place
    /// immediately afterward": once the whole damage event has been dealt, as a replacement effect's `then` is done
    /// ([`ReplacementThen`]). Run once for the event, as the effect is applied once to all the damage dealt at one time (CR
    /// 615.13; Phantom Nomad's ruling: damage from several sources at once takes one counter), told each part of the damage it
    /// applied to. Where the damage can't be prevented the effect still applies, prevents none of it, and this still takes
    /// place (CR 615.12). None for an effect that only prevents.
    pub then: Option<ReplacementThen>,
}

/// Whether a prevention effect a spell or ability made applies to this damage (CR 615.1), judged as `PreventionApplies` is,
/// with the object the effect was made about (`ContinuousEffect::affected`): the resolving spell itself for one about no
/// object ("prevent all combat damage that would be dealt this turn"), else the object it names ("that creature").
pub type GrantedPreventionApplies = fn(&dyn Query, &Asker, ObjectId, &DamageEvent) -> bool;

/// A prevention effect a resolving spell or ability makes (CR 615, 611.2): "prevent the next 3 damage that would be dealt
/// to any target this turn", "prevent all combat damage that would be dealt this turn". The effect itself
/// (`EffectKind::Prevention`) holds whom the damage must be dealt to and how much is left to prevent (`Shield`); this says
/// what else the damage must be, if anything (combat damage, from a source, to or by the object it is about).
#[derive(Clone, Copy)]
pub struct GrantedPreventionDef {
    /// What it does, in a few words: shown beside its source when a player orders several (CR 616.1).
    pub hint: &'static str,
    /// The damage it prevents, as its text names it ("damage", "combat damage"): what is shielded is shown with "Prevent
    /// the next 3 damage that would be dealt to it this turn".
    pub damage: &'static str,
    /// For an effect about an object that prevents damage named by more than whom it is dealt to, how its text names that
    /// damage in relation to the object ("to and dealt by it": Maze of Ith's "that creature"): the effect is shown on the
    /// object so. None for one about whom the damage is dealt to, or about no object.
    pub of_it: Option<&'static str>,
    pub applies: GrantedPreventionApplies,
    /// How much of the damage it applies to it prevents, where that is not all of it (CR 615.1: "completely or partially
    /// prevent"): "prevent half that damage, rounded down" (Dark Sphere). None for all of it.
    pub portion: Option<PreventionPortion>,
    /// What the effect does besides preventing the damage (CR 615.5; see [`PreventionThen`]): "If damage is prevented this
    /// way, Deflecting Palm deals that much damage to that source's controller." None for an effect that only prevents.
    pub then: Option<PreventionThen>,
    /// "You gain life equal to the damage prevented this way" (Reverse Damage, Awe Strike, Hallow): the effect's controller
    /// gains the damage it prevented of the event as one more life result of that same damage event (CR 120.4, its Worship
    /// and Awe Strike example: [5 damage is dealt to the defending player, the defending player gains 5 life]), replaced
    /// with the event's other results (CR 120.4c, 616.1), not after it as the rest of an effect is (CR 615.5, `then`). One
    /// gain for the event, however many of its parts the effect prevented; none where it prevented nothing.
    pub gain_prevented: bool,
    /// The effect's words, as its card's Oracle text prints them - the sentence that makes it and, for one with more to do,
    /// the rest (CR 615.5): what tells whether it refers to its own source while it waits to apply (CR 609.7a: an object a
    /// waiting prevention effect refers to; `CardTable::names_its_source`) - Deflecting Palm's "Deflecting Palm deals that
    /// much damage" does, Fog's "Prevent all combat damage that would be dealt this turn" does not. A shared definition leaves
    /// it empty and each card using it gives its own (`.text(..)`), held to its Oracle text by
    /// `crates/cantrip-cards/tests/waiting_texts_match_oracle.rs`.
    pub text: &'static str,
}

/// The part of the damage a prevention effect a spell or ability made prevents, where it prevents only part of it (CR 615.1):
/// `amount`, judged on the damage as the effects applied so far have left it (CR 616.1f) - so two such effects apply one
/// after the other, the second to what the first left (Dark Sphere's ruling) - and never more than the effect's `Shield`
/// allows. An effect that prevents none of a damage event this way is not used up by it (CR 609.7b). `words` say how much,
/// before what the effect is shown to prevent: "half, rounded down, of".
#[derive(Clone, Copy)]
pub struct PreventionPortion {
    pub amount: PreventionAmountFn,
    pub words: &'static str,
}

/// Damage a prevention effect prevented of one part of a damage event (CR 615.5): from `source` to `target`, `amount` of it
/// (more than 0), combat damage or not. "That much damage" is what was prevented, not what was proposed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prevented {
    pub source: ObjectId,
    pub target: Target,
    pub amount: u32,
    pub combat: bool,
}

/// The rest of a prevention effect a spell or ability made (CR 615.5): "the prevention takes place at the time the original
/// event would have happened; the rest of the effect takes place immediately afterward" - once the damage event it prevented
/// damage of has been dealt and announced, before state-based actions are checked and before the spell or ability dealing
/// that damage goes on resolving. Run once for that event, told what the effect prevented of each of its parts (every
/// source and recipient the effect prevented damage of, in the order it did) and the object the effect is about
/// (`ContinuousEffect::affected`: a chosen source). Never run where the effect prevented nothing, as of damage that can't be
/// prevented (CR 615.12): every printed such effect says "if damage is prevented this way" or counts "the damage prevented
/// this way". What it does and what it returns is as a [`ReplacementThen`]'s: the damage, the tokens, the counters are returned.
/// The effect's source - the spell, as it last existed (CR 608.2h) - deals the damage it deals.
pub type PreventionThen = fn(&mut dyn Game, &Asker, ObjectId, &[Prevented]) -> Vec<Together>;

impl Prevented {
    /// How much the effect prevented in all, of these parts: "that much damage".
    pub fn total(parts: &[Prevented]) -> u32 {
        parts.iter().map(|p| p.amount).sum::<u32>()
    }
}

fn never(_: &dyn Query, _: &Asker, _: &Proposal) -> bool {
    false
}

fn nothing(_: &dyn Query, _: &Asker, _: &mut Proposal) {}

impl ReplacementDef {
    pub const BLANK: ReplacementDef =
        ReplacementDef {
        hint: "",
        kind: ReplacementKind::ZoneChange,
        own_everywhere: false,
        applies: never,
        apply: nothing,
        fixed_mana: None,
        mana_types: None,
        then: None,
        draws: 0,
        proliferates: 0,
        wins: false,
        damage: None,
        plus: None,
        optional: None,
        in_graveyard: false,
        by_rule: false,
    };

    pub fn applies_to(&self, q: &dyn Query, asker: &Asker, proposal: &Proposal) -> bool {
        if let Some(rule) = self.fixed_mana {
            matches!(proposal, Proposal::ManaProduction(m) if m.total() >= rule.minimum
                && (rule.source)(q, asker, m.permanent, m.player))
        } else if let Some(types) = self.mana_types {
            matches!(proposal, Proposal::ManaProduction(m) if !types(q, asker, m.permanent, m.player).is_empty())
        } else {
            (self.applies)(q, asker, proposal)
        }
    }

    pub fn reshape(&self, q: &dyn Query, asker: &Asker, proposal: &mut Proposal) {
        if let Some(rule) = self.fixed_mana {
            if let Proposal::ManaProduction(m) = proposal {
                m.mana = ManaPool::default();
                m.mana.0[rule.mana as usize] = rule.amount;
            }
        } else {
            (self.apply)(q, asker, proposal);
        }
    }
}
