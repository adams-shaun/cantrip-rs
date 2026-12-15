//! Cantrip's wire vocabulary, mirrored: what `src/Cantrip.Protocol` defines in C#, type for type and
//! field for field, so the host emits exactly what the server already sends its clients and the C#
//! side translates nothing.
//!
//! Serialisation is JSON: PascalCase fields as the C# properties are named, enums as their member
//! names, `ViewHandle` as a bare integer, and every union tagged with `$type` naming the C# class.
//! `Cantrip.Server` (C#, `NativeRulesHost`) deserialises these into the real `Cantrip.Protocol` types.
//!
//! Keep this file in step with the C# by hand; a drift test on the C# side compares the two.

use serde::{Deserialize, Serialize};

// --- Handles ---

/// How one viewer refers to one object. Allocated per viewer by `handles::HandleSpace`, never the
/// engine's object id: an id is stable for an object's life and would let a client follow a card
/// through a shuffle. Zero is "none".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ViewHandle(pub u32);

impl ViewHandle {
    pub const NONE: ViewHandle = ViewHandle(0);

    pub fn is_none(self) -> bool {
        self.0 == 0
    }
}

// --- Vocabulary (Vocabulary.cs) ---

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TurnStepView {
    Untap,
    Upkeep,
    Draw,
    PrecombatMain,
    BeginCombat,
    DeclareAttackers,
    DeclareBlockers,
    CombatDamage,
    EndOfCombat,
    PostcombatMain,
    End,
    Cleanup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PhaseView {
    Beginning,
    PrecombatMain,
    Combat,
    PostcombatMain,
    Ending,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ZoneKindView {
    Library,
    Hand,
    Battlefield,
    Graveyard,
    Stack,
    Exile,
    Command,
    Sideboard,
    /// An object that has become another by changing zones (CR 400.7), shown as it last existed where a question names it
    /// ("a source of your choice", CR 609.7a): in no zone, so no board or pile holds it.
    Gone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CardTypeView {
    Artifact,
    Battle,
    Creature,
    Enchantment,
    Instant,
    Kindred,
    Land,
    Planeswalker,
    Sorcery,
    Dungeon,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SupertypeView {
    Basic,
    Legendary,
    Ongoing,
    Snow,
    World,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ColorView {
    White,
    Blue,
    Black,
    Red,
    Green,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ManaTypeView {
    White,
    Blue,
    Black,
    Red,
    Green,
    Colorless,
}

impl ManaTypeView {
    /// Index into `PlayerSummaryView::mana`, in the order the C# enum numbers them.
    pub fn index(self) -> usize {
        self as usize
    }

    pub const ALL: [ManaTypeView; 6] = [
        ManaTypeView::White,
        ManaTypeView::Blue,
        ManaTypeView::Black,
        ManaTypeView::Red,
        ManaTypeView::Green,
        ManaTypeView::Colorless,
    ];

    pub fn symbol(self) -> &'static str {
        match self {
            ManaTypeView::White => "{W}",
            ManaTypeView::Blue => "{U}",
            ManaTypeView::Black => "{B}",
            ManaTypeView::Red => "{R}",
            ManaTypeView::Green => "{G}",
            ManaTypeView::Colorless => "{C}",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlayerStatusView {
    #[default]
    Active,
    Lost,
    Conceded,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DayNightView {
    #[default]
    Neither,
    Day,
    Night,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GameOutcomeView {
    #[default]
    InProgress,
    TeamWon,
    Draw,
}

/// Why a game is a draw (CR 104.4): `None` for a game that was won, or a draw the engine gave no reason for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DrawReasonView {
    #[default]
    None,
    /// Every player left lost at once (CR 104.4a).
    AllLost,
    /// A loop every player only passed in (CR 104.4b; `docs/rules-exceptions.md`, RX-4).
    MandatoryLoop,
    /// The game reached the most events the engine records (`docs/rules-exceptions.md`, RX-1).
    EventLimit,
    /// An effect stated that the game is a draw (CR 104.4c): Divine Intervention's.
    Effect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LossReasonView {
    Life,
    EmptyLibrary,
    Poison,
    Conceded,
    Effect,
    CommanderDamage,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ObjectKindView {
    #[default]
    Card,
    Token,
    SpellCopy,
    AbilityOnStack,
    Emblem,
    CardCopy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ActionKindView {
    PlayLand,
    CastSpell,
    ActivateAbility,
    UndoManaAbility,
    CancelCasting,
    PayCost,
    DeclineCost,
    AssignMana,
    IncreaseX,
    DecreaseX,
    ConfirmCasting,
    TapToPay,
    TurnFaceUp,
    ExileToPay,
    PayLifeForSymbol,
    TakeCompanion,
    Plot,
    Suspend,
    Foretell,
    /// Unlocks a locked door of the named Room by paying that door's mana cost (CR 709.5e). A special action, at sorcery
    /// timing. `ability_index` says which door: the option's `description` names it and its cost.
    UnlockDoor,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CardChoicePurposeView {
    #[default]
    Discard,
    PutOnTop,
    KeepLegend,
    Sacrifice,
    Exile,
    ReturnToHand,
    Untap,
    PutOntoBattlefield,
    ExileToPay,
    Keep,
    PutIntoHand,
    Cast,
    TapToPay,
    OrderSimultaneous,
    Destroy,
    Vote,
    PutIntoGraveyard,
    Play,
    Splice,
    PutOnBottom,
    Attach,
    Encode,
    /// What a cost beholds (CR 701.4a): a permanent chosen or a card revealed, nothing lost.
    Behold,
    /// The creature a cost puts -1/-1 counters on (CR 701.68a).
    Blight,
    CastFree,
    CastCopyFree,
    /// Up to one untapped creature tapped as a cost, its power coming off the generic mana of the total cost (harmonize, CR 702.180).
    TapToReduce,
    /// The permanent that gets counters, chosen without targeting: `Counter` and `CounterCount` say which and how many
    /// (empower Jace's loyalty counters, amass's +1/+1 counters).
    PutCounters,
    /// Craft's materials (CR 702.167a): permanents you control and cards in your graveyard, of the quality `Kind` names,
    /// exiled with the crafting permanent to pay the cost; `Minimum` to `Count` of them.
    Craft,
    /// A card chosen to be revealed from among cards looked at; what becomes of it is the effect's to say (Break Out).
    Reveal,
    /// Whose damage a prevention shield prevents first, of two or more sources that would deal damage at the same time to
    /// the shielded permanent or player (CR 615.7): one of the sources. `Source` is what made the shield and
    /// `PreventLeft` how much it has left to prevent.
    PreventDamageFrom,
    /// Permanents an effect taps as it resolves (CR 701.26a), not to pay a cost (Thousand Moons Smithy).
    Tap,
    /// The other attacking creatures that attack in a band with `Source`, a creature with banding (CR 702.22c, 508.1e): any
    /// number with banding and at most one of `WithoutBanding`. None chosen forms no band.
    Band,
    /// Cards in the chooser's hand drawn this turn, for each of which they then pay `Life` life or put it on top of their
    /// library (Sylvan Library): the cards the payments are about, not those that go back.
    PayLifeOrPutOnTop,
    /// A card an effect exiles that becomes plotted (CR 702.170a, 702.170d): its owner may cast it as a sorcery on a later turn
    /// without paying its mana cost (Jace Reawakened). Something gained, not given up.
    Plot,
    /// The creature `Source`'s enlist ability taps as `Source` attacks (CR 702.154a, 508.1g): up to one untapped creature its
    /// controller controls that isn't attacking. Choosing none pays nothing; choosing one, `Source` gets +X/+0 until end of turn,
    /// X that creature's power.
    Enlist,
    /// A permanent chosen as `Source` enters, which its text then refers to as "the chosen [`Kind`]" (CR 614.12a, 607.2d):
    /// Dauntless Bodyguard's "another creature you control". Chosen, not targeted; nothing happens to it now.
    ChooseAsEnters,
    /// Objects chosen as an effect resolves, not targeted, that nothing happens to yet (CR 608.2d): Spry and Mighty's two
    /// creatures.
    Choose,
    /// A copy cast without paying its mana cost, the casts together limited to a total mana value left to spend
    /// (`MaximumManaValue`, possibly 0): Uldaros Theorix. `CastCopyFree` is a copy cast for free with no such budget
    /// (Baron Helmut Zemo limits the casts by count).
    CastCopyFreeWithin,
    /// The creature `Source`, a creature with soulbond, is paired with as its soulbond ability resolves (CR 702.95a): up to
    /// one unpaired creature its controller controls - just the one that entered, when another creature entering triggered
    /// it. Chosen, not targeted; choosing none pairs nothing. Paired, the two remain so for as long as both are creatures on
    /// the battlefield under their controller's control (CR 702.95e), each one's `PairedWith` the other.
    Pair,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SearchDestinationView {
    #[default]
    Hand,
    TopOfLibrary,
    Graveyard,
    Battlefield,
    Exile,
    ExileFaceDown,
    Cast,
    BattlefieldTapped,
    CastFree,
    Found,
    LandTappedElseHand,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CardDestinationKindView {
    #[default]
    LibraryTop,
    LibraryBottom,
    Graveyard,
    Hand,
    Exile,
    BattlefieldFaceDown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ManaSpendFilterView {
    #[default]
    None,
    CreatureSpells,
    InstantOrSorcerySpells,
    ActivatedAbilities,
    ArtifactSpells,
    LegendarySpells,
    NotNonartifactSpells,
    PlaneswalkerSpells,
    /// Abilities of land sources.
    LandAbilities,
    /// Abilities of artifact sources.
    ArtifactAbilities,
    /// Spells with one of the subtypes named beside it (`spend_subtypes`): "Dragon spells", "a Dragon spell or an Omen
    /// spell".
    SubtypeSpells,
    /// Creature spells with one of the subtypes named beside it: "a creature spell of the chosen type".
    SubtypeCreatureSpells,
    /// Spells that are not creature spells: "a noncreature spell".
    NoncreatureSpells,
    /// Spells with the mana value named beside it (`spend_mana_value`) or greater: "spells with mana value 4 or greater".
    ManaValueSpells,
    /// Spells with the mana value named beside it or greater, or with {X} in their mana costs: "spells with mana value 5
    /// or greater or spells with {X} in their mana costs".
    ManaValueOrXSpells,
    /// Spells cast from exile: "spend this mana only to cast spells from exile".
    SpellsFromExile,
    /// Anything but spells cast from the hand: "this mana can't be spent to cast spells from your hand".
    NotSpellsFromHand,
    /// Abilities of creature sources.
    CreatureAbilities,
    /// Spells with one of the subtypes named beside it, or abilities of sources with one: "Elemental spells or abilities of
    /// Elemental sources".
    SubtypeSpellsOrAbilities,
    /// Creature spells with one of the subtypes named beside it, or abilities of creature sources with one: "a creature
    /// spell of the chosen type or an ability of a creature source of the chosen type".
    SubtypeCreatureSpellsOrAbilities,
    /// Abilities of artifacts: artifact permanents only (CR 109.2), never an artifact card in a hand or graveyard.
    AbilitiesOfArtifacts,
    /// Creature spells, or abilities of creatures: creature permanents only (CR 109.2).
    CreatureSpellsOrAbilitiesOfCreatures,
    /// Creature spells, or abilities of creature sources in any zone (CR 109.2c).
    CreatureSpellsOrAbilities,
    /// Artifact spells, or abilities of artifacts: artifact permanents only (CR 109.2).
    ArtifactSpellsOrAbilitiesOfArtifacts,
    /// Spells with one of the subtypes named beside it, or abilities of permanents with one (CR 109.2): "Elemental spells
    /// or abilities of Elementals".
    SubtypeSpellsOrAbilitiesOfPermanents,
    /// Artifact spells, or abilities of any source: "an artifact spell or ... an ability" (`ManaRestriction::AnyOf`).
    ArtifactSpellsOrAnyAbility,
    /// Artifact spells, or abilities of artifact sources in any zone.
    ArtifactSpellsOrAbilities,
    /// Spells with one of the subtypes named beside it, or equip abilities: "Equipment spells or ... equip abilities".
    SubtypeSpellsOrEquipAbilities,
    /// Only to cast the payer's own commander (CR 903.3d): "spend this mana only to cast your commander".
    YourCommander,
    /// Only to cast one card, named beside it (`spend_card`): Ice Cauldron's "spend this mana only to cast the last card
    /// exiled with this artifact" (CR 106.6) - the card where it is, or the spell it became as it is cast. With no card
    /// beside it, one gone anywhere else or none ever exiled, it pays for nothing.
    Card,
    /// Only to pay cumulative upkeep costs (CR 702.24a).
    CumulativeUpkeep,
    /// Spells with one of the subtypes named beside it, or the special action of unlocking a door: "Room spells and unlock
    /// doors" (CR 709.5e).
    SubtypeSpellsOrUnlockingDoors,
    /// Enchantment spells.
    EnchantmentSpells,
    /// Only to unlock a door (CR 709.5e), a special action (CR 116.2).
    UnlockingDoors,
    /// Only to turn a permanent face up (CR 116.2b, 702.37e, 708), a special action: a morph, disguise or mana cost.
    TurningFaceUp,
    /// Only to turn a creature face up: the permanent is a creature as it is turned up (CR 708.2).
    TurningCreaturesFaceUp,
    /// Enchantment spells, unlocking doors, or turning a permanent face up: "an enchantment spell, unlock a door, or turn a
    /// permanent face up" (`ManaRestriction::AnyOf`).
    EnchantmentSpellsOrUnlockingDoorsOrTurningFaceUp,
    /// Only to cast a face-down spell (CR 708.4): a morph or disguise card cast face down.
    FaceDownSpells,
    /// Face-down spells, or turning a creature face up: "cast a face-down spell or turn a creature face up".
    FaceDownSpellsOrTurningCreaturesFaceUp,
    /// Creature spells with the mana value named beside it or greater, or with {X} in their mana costs: "creature spells with
    /// mana value 4 or greater or creature spells with {X} in their mana costs" (Helga, Skittish Seer).
    CreatureManaValueOrXSpells,
    /// Colorless spells with one of the subtypes named beside it, or abilities of colorless permanents with one (CR 105.2c,
    /// 109.2): "colorless Eldrazi spells or ... abilities of colorless Eldrazi" (Eldrazi Temple).
    ColorlessSubtypeSpellsOrAbilitiesOfPermanents,
    /// Only to cast colorless spells (CR 105.2c): "spend this mana only to cast colorless spells" (Shrine of the Forsaken
    /// Gods).
    ColorlessSpells,
    /// Only on costs that contain {X} (CR 107.3): a spell's total cost, an activation cost, a special action's or a cost paid
    /// as a spell or ability resolves, any part of it (Rosheen Meanderer).
    XCosts,
    /// Only to cast spells, any spell (CR 106.6, 601.2g-h): "spend this mana only to cast spells" (Klauth, Unrivaled
    /// Ancient, Leyline Immersion, Piracy) - never an ability, a special action or a cost paid as something resolves.
    Spells,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ManaSpendEffectView {
    #[default]
    None,
    /// A creature spell it pays for gains haste until end of turn - with no filter and subtypes beside it, only a creature
    /// spell with one of them (`spend_subtypes`).
    GainsHaste,
    CantBeCountered,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AttackTargetKindView {
    #[default]
    Player,
    Planeswalker,
    Battle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ZoneChangeReasonView {
    Draw,
    Play,
    Cast,
    Resolve,
    Discard,
    Destroyed,
    Sacrificed,
    Exiled,
    Returned,
    Milled,
    StateBasedAction,
    Countered,
    Searched,
    PutOnLibrary,
    Created,
    Surveilled,
    ShuffledIn,
    Manifested,
    PutIntoHand,
}

// --- The view (PlayerView.cs) ---

/// Everything one player is entitled to see, and nothing else. Seats are numbered from one.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PlayerView {
    pub viewer: i32,
    pub turn: i32,
    pub step: Option<TurnStepView>,
    pub active_player: i32,
    /// Who holds priority, or zero while nobody does.
    pub priority_player: i32,
    pub players: Vec<PlayerSummaryView>,
    /// Objects this viewer can observe, in handle order.
    pub objects: Vec<ObjectView>,
    pub zones: Vec<ZoneView>,
    pub combat: CombatView,
    pub outcome: GameOutcomeView,
    pub winning_team: i32,
    pub day_night: DayNightView,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PlayerSummaryView {
    pub seat: i32,
    pub name: String,
    pub team: i32,
    pub life: i32,
    pub status: PlayerStatusView,
    pub poison_counters: i32,
    pub hand_count: i32,
    pub library_count: i32,
    pub lands_played_this_turn: i32,
    /// Unspent unrestricted mana, indexed by `ManaTypeView`.
    pub mana: [i32; 6],
    pub restricted_mana: Vec<RestrictedManaView>,
    pub is_monarch: bool,
    pub has_initiative: bool,
    pub dungeon: String,
    pub dungeon_room: String,
    pub dungeons_completed: i32,
    pub energy: i32,
    pub has_citys_blessing: bool,
    /// Counters on the player by name (CR 122.1), poison and energy apart.
    pub counters: Vec<CounterView>,
    /// Effects waiting on this player that no object carries, one line each: "The next spell you cast this turn can't be
    /// countered" (CR 611.2c). Public, like the permanent effects on the table.
    pub pending_effects: Vec<String>,
    /// An enduring story (CR 702.195b): public, as the city's blessing is.
    pub has_enduring_story: bool,
    /// The player's speed (CR 702.179), 1 to 4; none while they have no speed (CR 702.179b). Public.
    pub speed: Option<i32>,
    /// The seat making this player's choices and decisions now (CR 724.5), while another player controls them; 0 while
    /// they make their own. Public, as the effect is.
    pub controlled_by: i32,
    /// The companion this player revealed before the game (CR 103.2b), while it is still outside the game, revealed: an
    /// object of every seat's view, in its owner's sideboard. None once it has been put into the game, or with none revealed.
    pub companion: ViewHandle,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct RestrictedManaView {
    pub r#type: Option<ManaTypeView>,
    pub amount: i32,
    pub filter: ManaSpendFilterView,
    pub effect: ManaSpendEffectView,
    /// For `SubtypeSpells` and `SubtypeCreatureSpells`: the subtypes, any one of which the spell must have; empty for a
    /// chosen type never chosen, which no spell has. With no filter and `GainsHaste`: the subtypes a creature spell must
    /// have one of to gain haste ("a Dragon creature spell"); empty for any creature spell.
    pub spend_subtypes: Vec<String>,
    /// For `ManaValueSpells`, `ManaValueOrXSpells` and `CreatureManaValueOrXSpells`: the least mana value the spell may have; 0 otherwise.
    pub spend_mana_value: i32,
    /// For `Card`: the card it may be spent to cast, as the viewer's handle for it or for the spell it became as it is cast
    /// (`view::restriction_card`); none otherwise.
    #[serde(default)]
    pub spend_card: ViewHandle,
    /// What produced it, for mana a rule tells apart by whose it is (CR 106.3: "mana produced by Barracks of the Thousand"),
    /// restricted mana too, which `AssignMana` options name as their `Source`, and for the mana a "when that mana is spent"
    /// ability rides (Path of Ancestry's, CR 603.7a), which is told apart from the rest of its source's; none otherwise, and
    /// for mana told apart by `source_was` alone ("mana from a Cave"), which may be several sources'.
    pub source: ViewHandle,
    /// What its source was as it produced this mana, of the kinds the rules that tell it apart ask about: "Cave", "creature",
    /// "artifact, Treasure"; empty for none of them. The source may be something else by now, and may have made mana as both:
    /// each is shown apart, and `AssignMana` options name it as their `SourceWas`.
    #[serde(default)]
    pub source_was: String,
    /// Captured snow-source quality (CR 107.4h), independent of type and restriction.
    #[serde(default)]
    pub snow: bool,
    /// The "when that mana is spent" delayed ability this mana carries (CR 603.7a), a number the game gives each; 0 for
    /// none. Mana of each rider is shown apart, from its source's other mana and other riders, and `AssignMana` options name
    /// it as their `Rider`.
    #[serde(default)]
    pub rider: u32,
}

/// One object the viewer can see. Characteristics are computed, never printed.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ObjectView {
    pub handle: ViewHandle,
    pub zone: Option<ZoneKindView>,
    /// Seat owning the zone, or zero for a shared zone.
    pub zone_owner: i32,
    pub kind: ObjectKindView,
    pub owner: i32,
    pub controller: i32,
    /// False when the viewer can see that something is there but not what it is.
    pub known: bool,
    /// Content id, for art and oracle text lookup. Empty when not known to the viewer.
    pub card_id: String,
    pub name: String,
    /// `{1}{R}`; `{0}` for a cost of zero; empty for no mana cost at all (CR 202.1b).
    pub mana_cost: String,
    pub mana_value: i32,
    /// Rules text as it currently reads (CR 109.3).
    pub oracle_text: String,
    pub supertypes: Vec<SupertypeView>,
    pub card_types: Vec<CardTypeView>,
    pub subtypes: Vec<String>,
    pub colors: Vec<ColorView>,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub tapped: bool,
    pub face_down: bool,
    pub damage_marked: i32,
    pub counters: Vec<CounterView>,
    pub summoning_sick: bool,
    /// The other seats that know this card although it is in a zone they cannot look into.
    pub known_by: Vec<i32>,
    /// What this spell or ability on the stack is aimed at, in printed order.
    pub targets: Vec<SpellTargetView>,
    /// For a card in exile linked to a permanent still on the battlefield (CR 607.2a), as Portable Hole's victim or a creature
    /// card The Darkness Crystal exiled: that permanent, so a client can show the card tucked under it. None for anything
    /// else. A preparation card's copy (CR 723.3c) names its permanent here too.
    pub exiled_with: ViewHandle,
    /// Whether the card in exile under `exiled_with` returns once that permanent leaves the battlefield (an "until" exile,
    /// CR 610.3): Portable Hole's, not The Darkness Crystal's. False for anything else.
    #[serde(default)]
    pub exiled_until_leaves: bool,
    pub produces_mana: bool,
    pub face_down_name: String,
    pub monstrous: bool,
    pub attached_to: ViewHandle,
    pub choices: Vec<ChoiceView>,
    pub exerted: bool,
    pub saddled: bool,
    pub goaded: bool,
    /// The attacking band it is in (CR 702.22c), numbered from 1; 0 for none.
    pub band: i32,
    pub other_face: Option<Box<ObjectView>>,
    pub harnessed: bool,
    pub attached_to_player: i32,
    pub granted_abilities: Vec<AbilityTextView>,
    pub spent_lines: Vec<i32>,
    pub fingerprint: i64,
    pub is_copy: bool,
    pub copying_card: Option<Box<ObjectView>>,
    pub prepare_spell: Option<Box<ObjectView>>,
    pub chosen_modes: Vec<String>,
    pub class_level: i32,
    pub protector: i32,
    pub halves: Vec<ObjectView>,
    /// For a Room on the battlefield (CR 709.5): whether its left and right doors are unlocked, in that order. Empty for
    /// anything else. A locked door is unlocked by an activation offered on the Room (CR 709.5e).
    pub unlocked_doors: Vec<bool>,
    pub starting_counter: Option<i32>,
    /// It is every creature type (Changeling, CR 702.73a): `subtypes` then holds all of them, for a client that asks "is it a
    /// Goblin?", and `type_line_subtypes` what its type line prints.
    pub every_creature_type: bool,
    pub type_line_subtypes: Vec<String>,
    /// Permissions to play this card from where it is (CR 601.3, 305.1): an impulse draw's "this turn", a flashback.
    pub play_permissions: Vec<PlayPermissionView>,
    /// A spell that can't be countered because of what was done as it was cast (CR 101.2, 701.6a).
    pub cant_be_countered: bool,
    /// The abilities it printed and has lost (CR 613.1f), as they read; `granted_abilities` holds those it was given.
    pub lost_abilities: Vec<String>,
    /// For an adventurer or omen card, the Adventure or Omen printed in its inset frame (CR 716.2, 721.2), as printed: the
    /// spell it may be cast as. None on the stack for the spell cast as that face, which is the face itself.
    pub inset_spell: Option<Box<ObjectView>>,
    /// For a prototype card, its inset frame's keyword line as printed, "Prototype {2}{R} — 3/2" (CR 719.1): part of the
    /// card in every zone, though it has those values only while prototyped (CR 719.4). Empty for any other card.
    #[serde(default)]
    pub prototype: String,
    /// A prototyped spell or permanent, or a copy of one (CR 719.3b-d): its mana cost, power, toughness and colors are the
    /// prototype's (`mana_cost`, `power`, `toughness`, `colors` say them), everything else the card's.
    #[serde(default)]
    pub prototyped: bool,
    /// A permanent with the solved designation (CR 720.3b): a Case whose "To solve" ability has made it solved.
    pub solved: bool,
    /// A suspected permanent (CR 701.60b): it has menace and "This creature can't block" while it is.
    pub suspected: bool,
    /// A Ring-bearer (CR 701.54b): its controller's, the creature the Ring last tempted them to choose. Their Ring's
    /// abilities (CR 701.54c) are about it.
    #[serde(default)]
    pub ring_bearer: bool,
    /// The creature a creature on the battlefield is paired with (CR 702.95b), by soulbond: that creature's `paired_with`
    /// is this one. None for an unpaired creature and anything else.
    #[serde(default)]
    pub paired_with: ViewHandle,
    /// A phased-out permanent (CR 702.26b): still a permanent, known to the players, but treated as though it does not exist
    /// until it phases in.
    pub phased_out: bool,
    /// The power and toughness box a station card prints in its striation (CR 722.2b), "2/2": what it will be once it has
    /// enough charge counters, drawn there in any zone. Presentation, not a characteristic (CR 722.2c); empty for any other card.
    pub station_pt: String,
    /// The power and toughness box the card prints, for a noncreature permanent whose card prints one (a Vehicle until it is
    /// crewed): drawn on its face as printed. Presentation, not a characteristic: a noncreature permanent has no power or
    /// toughness (CR 208.3), so `power` and `toughness` are empty. Empty for anything else.
    pub printed_power: Option<i32>,
    pub printed_toughness: Option<i32>,
    /// A merged permanent's components other than its topmost (CR 731.2, 702.140e), topmost first, each as printed: the
    /// permanent has their abilities as well as its own text's. A face-down one the viewer may not look at is unknown. Empty
    /// for anything else.
    #[serde(default)]
    pub merged_with: Vec<ObjectView>,
    /// This physical card is a designated commander, wherever it is.
    #[serde(default)]
    pub commander: bool,
    /// Number of times this commander was cast from the command zone (CR 903.8).
    #[serde(default)]
    pub commander_cast_count: i32,
    /// Combat damage this commander has dealt to each player, for the Commander loss rule (CR 903.10a).
    #[serde(default)]
    pub commander_damage: Vec<CommanderDamageView>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CommanderDamageView {
    pub player: i32,
    pub damage: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PlayPermissionView {
    /// The seat that may play the card.
    pub seat: i32,
    /// What it may do and until when, as it reads: "Playable this turn".
    pub text: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AbilityTextView {
    pub text: String,
    pub spent: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SpellTargetView {
    /// Set when the target is a player; zero otherwise.
    pub player: i32,
    pub object: ViewHandle,
    pub text: String,
    pub still_legal: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ChoiceView {
    pub key: String,
    pub value: String,
    /// The permanent chosen, for a choice of one (`creature`, `permanent`): what the client points at. None otherwise.
    pub object: ViewHandle,
}

/// A kind of counter and how many of it. The name is the card's, lower case: `+1/+1`, `stun`, `lore`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CounterView {
    pub name: String,
    pub count: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ZoneView {
    pub kind: Option<ZoneKindView>,
    pub owner: i32,
    pub count: i32,
    /// Contents in zone order for zones the viewer can look into, empty otherwise.
    pub contents: Vec<ViewHandle>,
    pub contents_visible: bool,
    pub known: Vec<KnownCardView>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct KnownCardView {
    /// Cards above it in a library, zero for the top; -1 in a zone with no order.
    pub from_top: i32,
    pub card: ObjectView,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CombatView {
    pub attackers: Vec<AttackerView>,
    pub blocks: Vec<BlockView>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AttackerView {
    pub attacker: ViewHandle,
    pub target_kind: AttackTargetKindView,
    pub target_player: i32,
    pub target_permanent: ViewHandle,
    pub was_blocked: bool,
    /// The attacking band it is in (CR 702.22c), numbered from 1; 0 for none. Its band is blocked as one (CR 702.22h).
    pub band: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct BlockView {
    pub attacker: ViewHandle,
    /// Blockers in damage assignment order (CR 509.2).
    pub blockers: Vec<ViewHandle>,
}

// --- Prompts (Messages.cs) ---

/// Something a spell may target: a player, or an object by handle.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct TargetMessage {
    pub player: i32,
    pub object: ViewHandle,
}

impl TargetMessage {
    pub fn player(seat: i32) -> Self {
        TargetMessage { player: seat, object: ViewHandle::NONE }
    }

    pub fn object(handle: ViewHandle) -> Self {
        TargetMessage { player: 0, object: handle }
    }

    pub fn is_player(&self) -> bool {
        self.player != 0
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct HybridSymbolView {
    pub colors: Vec<ColorView>,
    /// The life that pays this symbol instead of mana (CR 107.4f), or zero for plain hybrid.
    pub life_cost: i32,
}

/// One thing a player may do at a priority, pay-costs or unless-pays prompt: a prototype the client
/// fills in, never a flat enumeration of concrete actions.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ActionOptionMessage {
    pub kind: ActionKindView,
    pub source: ViewHandle,
    /// For an activation, which of the source's abilities. For a cast, 0 for the mana cost and n for
    /// the card's nth alternative cost (CR 118.9).
    pub ability_index: i32,
    /// Which option of its question this is, from 1: the answer that takes it echoes it (`TakeActionAnswer::option_id`), so
    /// two options alike in kind, source and ability index - a card two permanents' permissions would each let be cast -
    /// are told apart. Opaque: it means nothing outside its question, and says nothing of what makes the option possible.
    #[serde(default)]
    pub option_id: i32,
    /// How many targets the action needs. A mana ability has none (CR 605.1a): on one, these are the permanents its cost
    /// taps or sacrifices when it takes more than one of the player's choosing (Supportive Parents' two creatures).
    pub targets_required: i32,
    pub target_candidates: Vec<TargetMessage>,
    /// For a mana ability: the mana it would add.
    pub produces: Vec<ManaTypeView>,
    /// Whether the action looks payable on the board as it stands (`looks_payable`, a naive guess): advice, which gates nothing.
    /// Every action the rules let the player begin is offered whatever it costs (the owner's decision of 2026-12-14); one
    /// that can't be paid is cancelled as it is paid and taken back (CR 601.2h, 734.1), the seat asked the same priority
    /// again (`docs/host-protocol.md`). Each part of the cost is judged once against what there is now, no order of mana
    /// abilities searched. Never a guarantee either way: a client lights up what has it, and a seat that announces actions by
    /// itself tries only those, and not again once one is taken back (`Cantrip.Client.TakenBack`). True on every option of
    /// every other prompt.
    pub affordable: bool,
    pub produces_of_any_one_color: i32,
    pub has_x: bool,
    pub max_x: i32,
    /// For an activation: how the ability reads, cost and all. For showing; never parsed by a client.
    pub description: String,
    /// For a cast or an activation: the life it pays whatever is announced, as the engine reckons it
    /// (`cantrip_rules::option_costs`): its cost's own and what the cost changes in play add (CR 118.8, 601.2f).
    pub life_cost: i32,
    pub damage_to_controller: i32,
    pub color_choices: Vec<ColorView>,
    pub cost_text: String,
    pub targets_optional: bool,
    pub filter: ManaSpendFilterView,
    pub effect: ManaSpendEffectView,
    /// The subtypes `filter` names, as `RestrictedManaView::spend_subtypes`.
    pub spend_subtypes: Vec<String>,
    /// The mana value `filter` names, as `RestrictedManaView::spend_mana_value`.
    pub spend_mana_value: i32,
    /// The card `filter` names, as `RestrictedManaView::spend_card`.
    #[serde(default)]
    pub spend_card: ViewHandle,
    pub spell_name: String,
    pub produces_of_any_color_each: i32,
    pub sacrifice_candidates: Vec<ViewHandle>,
    pub tap: Option<ViewHandle>,
    pub pays_up_to: i32,
    pub alternative: i32,
    pub life_gained: i32,
    pub granted_by: String,
    /// For a mana ability offered while a cost is paid: its mana is restricted so that none of it may pay this cost
    /// (CR 106.6).
    pub pays_nothing: bool,
    /// For a cast: a way or an alternative cost a permanent gives that casts the spell without paying its mana cost (CR 118.9,
    /// Omniscience, Dracogenesis).
    /// `cost_text` is what it comes to with the cost changes in play, before any target ({0}, or {1} under Thalia).
    pub without_paying_mana_cost: bool,
    /// For a cast or an activation: its cost returns tapped permanents, chosen once the mana is paid (CR 601.2g-h, 602.2b:
    /// web-slinging's "return a tapped creature you control", Urban Retreat's), so one tapped for mana while paying may be
    /// one of them, and a payment that leaves too few tapped is taken back.
    pub tapped_after_mana: bool,
    /// For a cast: it casts the card face down, by morph or disguise (CR 702.37c, 702.168b), as a 2/2 face-down creature
    /// spell for {3} (`cost_text`); `description` is the keyword line ("Morph {4}{W}"). Its controller alone sees what it is
    /// on the stack (CR 708.5).
    #[serde(default)]
    pub cast_face_down: bool,
    /// For a cast: it casts the card prototyped (CR 702.160a, 719.3), as its prototype's mana cost (`cost_text`), power and
    /// toughness; `description` is the keyword line ("Prototype {2}{R} — 3/2").
    #[serde(default)]
    pub cast_prototyped: bool,
    #[serde(default)]
    pub snow: bool,
    #[serde(default)]
    pub pay_snow: bool,
    /// For `AssignMana`: the "when that mana is spent" delayed ability its mana carries (CR 603.7a), as the pool names it
    /// (`RestrictedManaView::rider`); 0 for none. Two riders of one source are two kinds of mana its payer chooses between.
    #[serde(default)]
    pub rider: u32,
    /// For `AssignMana`: what the source of its mana was as it produced it, as the pool names it
    /// (`RestrictedManaView::source_was`); empty for mana not told apart by that.
    #[serde(default)]
    pub source_was: String,
    /// Mutually exclusive full bundles from one mana activation, chosen as it resolves.
    #[serde(default)]
    pub produces_alternatives: Vec<Vec<ManaTypeView>>,
    /// For a cast, an activation (a mana ability's included), a special action or a companion taken: what it costs, as data
    /// (`OptionCostView`). Facts the engine already has for the row, no verdict: whether it looks payable is the client's to
    /// work out (`Cantrip.Client.LooksPayable`). Empty for anything else.
    #[serde(default)]
    pub cost: OptionCostView,
}

/// What an option costs, for a client's own naive look at whether it can pay it (`Cantrip.Client.LooksPayable`): the mana of
/// the total it comes to now - with the cost changes in play (CR 601.2f), the least of its target candidates' where one
/// decides it, any {X} as none (CR 107.3) - and how much each other part of its cost takes, one number each. Its life is the
/// option's `life_cost`. Every action the rules let be begun is offered whatever it costs (the owner's decision of
/// 2026-12-14): this gates nothing.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct OptionCostView {
    /// Generic mana; a {2/W} symbol is counted as its color, the least it may be paid with (CR 107.4e).
    pub generic: i32,
    /// Colored symbols, one entry per symbol.
    pub colored: Vec<ColorView>,
    /// Hybrid and Phyrexian symbols, each payable with one of its colors (or life, a Phyrexian one).
    pub hybrid: Vec<HybridSymbolView>,
    /// {C} symbols (CR 107.4c), which only colorless mana pays.
    pub colorless: i32,
    /// {S} symbols (CR 107.4h), each paid with mana from a snow source.
    pub snow: i32,
    /// {T} (CR 107.5): its source taps, so it is untapped, and a creature without summoning sickness (CR 302.6).
    pub tap: bool,
    /// Permanents its payer chooses to sacrifice, return or exile (CR 118.3): how many.
    pub permanents: i32,
    /// Untapped permanents its payer chooses to tap ("Tap an untapped creature you control"): how many.
    pub tap_permanents: i32,
    /// Cards discarded from its payer's hand, chosen or at random: how many.
    pub discards: i32,
    /// Other cards exiled from a graveyard (escape, delve's like): how many.
    pub exile_from_graveyard: i32,
    /// Other cards exiled from its payer's hand: how many.
    pub exile_from_hand: i32,
    /// Energy paid (CR 107.14).
    pub energy: i32,
    /// Counters removed from its source (CR 118.3), a loyalty cost's included (CR 606.4): their kind, as a view names it.
    pub counter: String,
    /// How many of `counter`.
    pub counters: i32,
}

impl ActionOptionMessage {
    pub fn new(kind: ActionKindView, source: ViewHandle) -> Self {
        ActionOptionMessage {
            kind,
            source,
            ability_index: 0,
            option_id: 0,
            targets_required: 0,
            target_candidates: Vec::new(),
            produces: Vec::new(),
            affordable: true,
            produces_of_any_one_color: 0,
            has_x: false,
            max_x: -1,
            description: String::new(),
            life_cost: 0,
            damage_to_controller: 0,
            color_choices: Vec::new(),
            cost_text: String::new(),
            targets_optional: false,
            filter: ManaSpendFilterView::None,
            effect: ManaSpendEffectView::None,
            spend_subtypes: Vec::new(),
            spend_mana_value: 0,
            spend_card: ViewHandle::NONE,
            spell_name: String::new(),
            produces_of_any_color_each: 0,
            sacrifice_candidates: Vec::new(),
            tap: None,
            pays_up_to: 0,
            alternative: 0,
            life_gained: 0,
            granted_by: String::new(),
            without_paying_mana_cost: false,
            tapped_after_mana: false,
            pays_nothing: false,
            cast_face_down: false,
            cast_prototyped: false,
            snow: false,
            pay_snow: false,
            rider: 0,
            source_was: String::new(),
            produces_alternatives: Vec::new(),
            cost: OptionCostView::default(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CardDestinationMessage {
    pub kind: CardDestinationKindView,
    pub owner: i32,
    pub min: i32,
    /// The most that may be put here, or `i32::MAX` for "and the rest".
    pub max: i32,
    pub eligible: Vec<ViewHandle>,
    pub ordered: bool,
    pub randomized: bool,
    pub groups: Vec<Vec<ViewHandle>>,
    pub group_names: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct TargetShareMessage {
    pub target: TargetMessage,
    pub amount: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AttackMessage {
    pub attacker: ViewHandle,
    /// The seat attacked, when `target_permanent` is none.
    pub target_player: i32,
    pub target_permanent: ViewHandle,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct BlockMessage {
    pub blocker: ViewHandle,
    pub attacker: ViewHandle,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AttackRequirementMessage {
    pub attacker: ViewHandle,
    /// The seat it must attack, or 0: with `target_permanent` none as well, it must attack, whatever it attacks.
    pub target_player: i32,
    /// The planeswalker or battle it must attack, or none.
    pub target_permanent: ViewHandle,
    /// A seat it must attack a player other than (a goad's, CR 701.15b), or 0.
    pub other_than: i32,
}

/// What the rules make of a declaration of attackers (CR 508.1a-d): whether it may be declared as it is, why not, what it
/// costs, and the attacks some legal declaration extending it has (docs/host-protocol.md, "Checking a declaration of
/// attackers").
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AttackVerdictView {
    pub complete: bool,
    pub addable: Vec<AttackMessage>,
    pub issue: Option<AttackIssueView>,
    /// What declaring it costs (CR 508.1h), in mana symbols; empty when nothing.
    #[serde(default)]
    pub cost: String,
    /// What declaring it costs besides mana, in words, "sacrifice 2 lands"; empty when nothing.
    #[serde(default)]
    pub nonmana: String,
    /// Nothing is required: any declaration of `addable` attacks, each creature attacking once, is legal, and need not be
    /// asked. False wherever a target caps how many may attack it, as two such attacks need not both be legal, and wherever
    /// an attack costs permanents, which the attacks share.
    #[serde(default)]
    pub free: bool,
    /// Whether the mana there is could pay its mana total (CR 508.1h-j: `Game::attack_payment`, the engine's own question
    /// of the cost, read with its attackers that attacking taps tapped, CR 508.1f): true where it costs no mana.
    #[serde(default)]
    pub payable: bool,
    /// The most mana there is for its total where that has no {X}, and where it has (`DeclareAttackersPrompt`'s
    /// `can_pay_costs` and `can_pay_x_costs`, read for this declaration as `payable` is); -1 where not known, 0 where it
    /// costs no mana and nothing was read.
    #[serde(default)]
    pub can_pay_costs: i32,
    #[serde(default)]
    pub can_pay_x_costs: i32,
    /// Whether its mana total could be paid could not be judged (some mana ability's yield is not known, or the search of
    /// the choices ran out of steps): `payable` is then false, and claims nothing.
    #[serde(default)]
    pub unjudged: bool,
}

/// Why a declaration of attackers may not be made as it is, to caption as `Creature`, `Words`, then the seat
/// (`OtherPlayer`) or permanent (`OtherPermanent`) where there is one ("Ursine Monstrosity" "must attack" seat 2), with the
/// rule's number ("508.1d").
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AttackIssueView {
    pub creature: ViewHandle,
    pub words: String,
    pub other_player: i32,
    pub other_permanent: ViewHandle,
    pub rule: String,
}

/// What one attack costs to declare (CR 508.1d, 508.1h): `attacker` attacking the seat `target_player`, or
/// `target_permanent` when that is not none. Attacks that cost nothing have none.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AttackCostMessage {
    pub attacker: ViewHandle,
    pub target_player: i32,
    pub target_permanent: ViewHandle,
    /// The mana it costs, in mana symbols, "{2}"; empty when it costs no mana.
    pub cost: String,
    /// Its mana value, for adding costs up.
    pub mana_value: i32,
    /// Its generic part.
    pub generic: i32,
    /// What it costs besides mana, in words, "sacrifice a land" (Flooded Woodlands, CR 508.1h); empty when nothing.
    #[serde(default)]
    pub nonmana: String,
    /// Its mana contains {X} (CR 107.3c: Sphere of Safety's), which `cost` does not show - it is written as what X comes to -
    /// so does the total of a declaration with it (CR 508.1h).
    #[serde(default)]
    pub contains_x: bool,
}

/// One creature's combat damage and where it may go (CR 510.1).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DamageDivisionMessage {
    pub source: ViewHandle,
    pub damage: i32,
    pub creatures: Vec<ViewHandle>,
    pub lethal: Vec<i32>,
    pub may_assign_to_defender: bool,
    pub defender: i32,
    pub suggested: Vec<i32>,
    pub suggested_to_defender: i32,
    pub defender_permanent: ViewHandle,
    /// The creature is not the asked player's (CR 702.22j-k): banding gives them the division of its damage among their own
    /// creatures it is blocked by or is blocking.
    #[serde(default)]
    pub banding: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DamageShareMessage {
    pub source: ViewHandle,
    /// The creature this share goes to, or none for the player the source is attacking.
    pub creature: ViewHandle,
    pub amount: i32,
}

/// What the server asks a player, one of 21 kinds, each the C# class of the same name.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "$type")]
pub enum PromptPayload {
    ChooseCostPaymentPromptMessage(ChooseCostPaymentPrompt),
    PriorityPromptMessage(PriorityPrompt),
    DiscardPromptMessage(DiscardPrompt),
    DeclareAttackersPromptMessage(DeclareAttackersPrompt),
    DeclareBlockersPromptMessage(DeclareBlockersPrompt),
    AssignCombatDamagePromptMessage(AssignCombatDamagePrompt),
    SearchLibraryPromptMessage(SearchLibraryPrompt),
    PayCostsPromptMessage(PayCostsPrompt),
    ChooseCardsPromptMessage(ChooseCardsPrompt),
    UnlessPaysPromptMessage(UnlessPaysPrompt),
    DistributeCardsPromptMessage(DistributeCardsPrompt),
    ChooseTargetPromptMessage(ChooseTargetPrompt),
    MayPromptMessage(MayPrompt),
    ChooseModesPromptMessage(ChooseModesPrompt),
    ChooseReplacementPromptMessage(ChooseReplacementPrompt),
    OrderTriggersPromptMessage(OrderTriggersPrompt),
    NameCardPromptMessage(NameCardPrompt),
    ChoosePlayerPromptMessage(ChoosePlayerPrompt),
    ChooseColorsPromptMessage(ChooseColorsPrompt),
    ChooseDividedTargetsPromptMessage(ChooseDividedTargetsPrompt),
    RemoveCountersPromptMessage(RemoveCountersPrompt),
    ChooseStartingPlayerPromptMessage(ChooseStartingPlayerPrompt),
    MulliganPromptMessage(MulliganPrompt),
    ChooseNumberPromptMessage(ChooseNumberPrompt),
    ActivateManaAbilityPromptMessage(ActivateManaAbilityPrompt),
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PriorityPrompt {
    pub player: i32,
    pub options: Vec<ActionOptionMessage>,
}

/// A mana ability a resolving spell or ability has the player activate (CR 117.2e, 605.3a): "target player activates a mana
/// ability of each land they control" (Drain Power). `Source` is what instructs it and `Options` the mana abilities it
/// allows that can be activated now, each taken with a `TakeActionAnswer` as a priority's mana ability is. There is no
/// declining it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ActivateManaAbilityPrompt {
    pub player: i32,
    pub source: ViewHandle,
    pub options: Vec<ActionOptionMessage>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DiscardPrompt {
    pub player: i32,
    pub count: i32,
    pub maximum_hand_size: i32,
    pub hand: Vec<ViewHandle>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DeclareAttackersPrompt {
    pub player: i32,
    pub eligible: Vec<ViewHandle>,
    pub attackable_players: Vec<i32>,
    pub attackable_planeswalkers: Vec<ViewHandle>,
    pub attackable_battles: Vec<ViewHandle>,
    pub requirements: Vec<AttackRequirementMessage>,
    pub forbidden: Vec<AttackMessage>,
    /// What each attack that costs something costs (CR 508.1h); the declaration's total is paid once it is declared.
    pub costs: Vec<AttackCostMessage>,
    /// While `costs` has any, the most unrestricted mana the player could pay (advice; -1 when it is not known).
    pub can_pay: i32,
    /// While `costs` has any, the most mana the player could pay a declaration's total with where no cost in it contains
    /// {X}, restricted mana that may pay it counted (advice; -1 when it is not known).
    #[serde(default)]
    pub can_pay_costs: i32,
    /// The same where some cost in the declaration contains {X} (`AttackCostMessage::contains_x`): mana for "costs that
    /// contain {X}" counted too (CR 106.6).
    #[serde(default)]
    pub can_pay_x_costs: i32,
    /// The requirements' most a declaration must obey (CR 508.1d), for showing the player; the host judges (`verdict`).
    #[serde(default)]
    pub most_requirements: i32,
    /// A declaration that obeys that many, the engine's own; empty where nothing is required.
    #[serde(default)]
    pub suggested: Vec<AttackMessage>,
    /// The rules' verdict on declaring no attackers: whether that may be declared, why not, and the attacks that may be
    /// declared first. Every other declaration is asked of the host (`CheckAttacks`).
    #[serde(default)]
    pub verdict: AttackVerdictView,
    /// The declaration made before this one in the same step was taken back, its costs not all paid (CR 508.1j, 734.1).
    #[serde(default)]
    pub taken_back: bool,
}

impl DeclareAttackersPrompt {
    pub fn is_forbidden(&self, attack: &AttackMessage) -> bool {
        self.forbidden.iter().any(|refused| {
            refused.attacker == attack.attacker
                && refused.target_permanent == attack.target_permanent
                && (!refused.target_permanent.is_none() || refused.target_player == attack.target_player)
        })
    }

    /// Every attack `attacker` may be declared making, seats first.
    pub fn attacks_for(&self, attacker: ViewHandle) -> Vec<AttackMessage> {
        self.attackable_players
            .iter()
            .map(|&seat| AttackMessage { attacker, target_player: seat, target_permanent: ViewHandle::NONE })
            .chain(self.attackable_planeswalkers.iter().chain(self.attackable_battles.iter()).map(|&p| AttackMessage {
                attacker,
                target_player: 0,
                target_permanent: p,
            }))
            .filter(|attack| !self.is_forbidden(attack))
            .collect()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DeclareBlockersPrompt {
    pub player: i32,
    pub eligible: Vec<ViewHandle>,
    pub attackers: Vec<ViewHandle>,
    pub allowed: Vec<BlockMessage>,
    /// The fewest creatures that may block each of `attackers`, index for index.
    pub minimum_blockers: Vec<i32>,
    /// The most creatures that may block each of `attackers`, index for index (CR 509.1b): 1 for "can't be blocked by more
    /// than one creature", 0 for any number.
    #[serde(default)]
    pub maximum_blockers: Vec<i32>,
    /// The requirements effects put on the declaration (CR 509.1c), one each, for showing the player: a creature that must
    /// block an attacker if able (Lure's "all creatures able to block enchanted creature do so"); with no attacker
    /// (`ViewHandle::NONE`) a creature that must block if able, whichever attacker it blocks ("target creature blocks this turn
    /// if able"); with no blocker an attacker that must be blocked if able, by any creature. The host judges them (`verdict`).
    #[serde(default)]
    pub requirements: Vec<BlockMessage>,
    /// How many of `requirements` the declaration must obey: the most any declaration that obeys every restriction does.
    #[serde(default)]
    pub most_requirements: i32,
    /// A declaration that obeys that many, the engine's own; empty where nothing is required.
    #[serde(default)]
    pub suggested: Vec<BlockMessage>,
    /// The attacking band each of `attackers` is in, index for index, 0 for none (CR 702.22h): a creature blocking one member
    /// of a band blocks every member, so it obeys a requirement to block any of them.
    #[serde(default)]
    pub bands: Vec<i32>,
    /// How many attackers each of `eligible` can block, index for index (CR 509.1a): 1 for most creatures, more for one that
    /// "can block an additional creature", 0 for one that can block any number. A creature declared to block several
    /// attackers is one block of each.
    #[serde(default)]
    pub block_capacities: Vec<i32>,
    /// The rules' verdict on declaring no blockers: whether that may be declared, why not, and the blocks that may be declared
    /// first. Every other declaration is asked of the host (`CheckBlocks`).
    #[serde(default)]
    pub verdict: BlockVerdictView,
    /// The declaration made before this one in the same step was taken back, its cost to block not paid (CR 509.1f, 734.1).
    #[serde(default)]
    pub taken_back: bool,
}

/// What the rules make of a declaration of blockers (CR 509.1a-c): whether it may be declared as it is, why not, and the
/// blocks some legal declaration extending it has (docs/host-protocol.md, "Checking a declaration of blockers").
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct BlockVerdictView {
    pub complete: bool,
    pub addable: Vec<BlockMessage>,
    pub issue: Option<BlockIssueView>,
    /// What declaring it costs (CR 509.1d), in mana symbols ("{2}"); empty for a declaration that costs nothing. It is paid
    /// once declared, through the payment prompt attack costs use (CR 509.1d-f, 508.1h-j).
    #[serde(default)]
    pub cost: String,
}

/// Why a declaration of blockers may not be made as it is, to caption as `Creature`, `Words`, then `Other` where there is
/// one ("Grizzly Bears" "must block" "Ox"), with the rule's number ("509.1c").
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct BlockIssueView {
    pub creature: ViewHandle,
    pub words: String,
    pub other: ViewHandle,
    pub rule: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AssignCombatDamagePrompt {
    pub player: i32,
    pub divisions: Vec<DamageDivisionMessage>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SearchLibraryPrompt {
    pub player: i32,
    /// How many the search takes, for its caption, as `count_kind` counts it.
    pub count: i32,
    pub library: Vec<ViewHandle>,
    pub destination: SearchDestinationView,
    pub owner: i32,
    pub count_kind: CountKindView,
    /// The noun the search's rule calls the cards ("basic land"), empty for "card".
    pub kind: String,
    /// What the rule's parts ask, each in the words a caption puts after the noun ("with different names").
    pub words: Vec<String>,
    /// The rule's verdict on finding nothing yet: whether that is an answer, and which cards may be picked first. Every pick
    /// after is asked of the host (`Check`).
    pub verdict: SelectionVerdictView,
    /// The kinds of `owner`'s zones searched, in the order `library` lists their cards (CR 701.23a): `Library` alone for most
    /// searches; the graveyard and hand before it for "search [their] graveyard, hand, and library"; without it when the
    /// library search can't be made. A zone searched is named even when it holds no card.
    pub zones: Vec<ZoneKindView>,
}

/// How a choice of cards counts them (`Count`): exactly `Count`, up to it, any number, or `Count` unless fewer can be found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CountKindView {
    #[default]
    Exactly,
    UpTo,
    AnyNumber,
    AsManyAsCan,
}

/// What a question's rule says of a selection of its cards: whether it is an answer, and which further cards may be added.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SelectionVerdictView {
    pub complete: bool,
    pub addable: Vec<ViewHandle>,
    /// In a prompt's first verdict, for a question that takes one card at most: the `addable` cards that are, picked alone, an
    /// answer. A client may send such a pick at once, without asking the host (`Check`); empty otherwise.
    pub complete_alone: Vec<ViewHandle>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PayCostsPrompt {
    pub player: i32,
    pub spell: ViewHandle,
    pub total: String,
    pub remaining: String,
    pub remaining_generic: i32,
    pub remaining_colored: Vec<ColorView>,
    pub options: Vec<ActionOptionMessage>,
    pub has_x: bool,
    pub x: i32,
    pub committed: Vec<RestrictedManaView>,
    pub remaining_hybrid: Vec<HybridSymbolView>,
    pub kicker: String,
    pub multikicker: bool,
    pub buyback: bool,
    /// Whether that optional additional cost is squad (CR 702.157a) rather than kicker: `kicker` carries its whole cost in
    /// words (mana and the rest), and a client says "pay squad", not "kick", and does not speak of mana for a cost that has
    /// none.
    pub squad: bool,
    pub announces_x_or_kicks: bool,
    pub most_affordable: i32,
    pub x_paid_in_life: bool,
    pub remaining_colorless: i32,
    pub kicker_paid: bool,
    pub variable_kicker: bool,
    pub spends_no_mana: bool,
    /// The attacking creatures whose cost to attack this pays (CR 508.1h-j); `spell` is then the permanent that makes
    /// attacking cost something. Empty for any other payment.
    pub attackers: Vec<ViewHandle>,
    /// Announcing the X of a "−X" loyalty cost (CR 606.4, 107.3): X loyalty counters come off `spell`, the permanent, and
    /// no mana is paid; `most_affordable` is its loyalty.
    pub x_removes_loyalty: bool,
    /// The life the total cost asks besides its mana (CR 119.4, 601.2h: "an additional 3 life", "pay X life"), paid with it
    /// once the mana is. Zero while X is announced.
    pub life: i32,
    /// Announcing how many permanents the spell's additional cost sacrifices, each taking this much generic mana off its
    /// total ("you may sacrifice any number of nonland permanents. This spell costs {1} less to cast for each permanent
    /// sacrificed this way", CR 601.2b, 601.2f); `x` is the number so far and `most_affordable` how many could be. Zero
    /// for any other announcement.
    pub sacrifice_reduces: i32,
    /// While announcing: the largest value an `AnnounceAnswer` may announce (CR 601.2b) - the rules' limit, as many as the
    /// legal targets an "X target" spell has, once for a kicker paid at most once; how much could be paid for is
    /// `most_affordable`. Zero while paying.
    pub most_announced: i32,
    /// While announcing: the smallest value an `AnnounceAnswer` may announce: 1 for an X that can't be 0 (CR 107.3a, 601.2b),
    /// else 0. The announcement starts at `x`: this, or the X a reduction already announced pays for (the cards a March
    /// exiles from the hand, CR 601.2f). Zero while paying.
    pub least_announced: i32,
    /// While announcing an X that is not paid in mana: what X governs, in words ("the least power of the creature you
    /// sacrifice", casualty X, CR 702.153a), for a caption where "mana for X" would be false. Empty for any other.
    pub x_governs: String,
    /// Paying for a spell with assist (CR 702.132a), the step this question is: "HelperActivates" (the player the caster
    /// chose activates mana abilities; `ConfirmCasting` is "done"), "CasterActivates" (the same, for the caster), "HelperAnnounces"
    /// (the chosen player announces how much of the generic mana they pay, `most_announced` at most), "HelperPays" (they pay
    /// it from their pool), "CasterPays" (the caster pays the rest, no mana ability offered). Empty for any other payment.
    #[serde(default)]
    pub assist_step: String,
    /// Confirming closes the mana ability window without paying the cost (CR 601.2g).
    #[serde(default)]
    pub mana_abilities: bool,
    /// The mana other players have paid towards this spell's cost as it is cast: the assisting player's (CR 702.132a).
    #[serde(default)]
    pub assisted: i32,
    /// What mana may be spent on X ("Spend only black mana on X", CR 107.3, 601.2h): the types that may, or empty where any
    /// may. Set for the announcement and for the payment alike.
    #[serde(default)]
    pub x_mana: Vec<ManaTypeView>,
    /// "No more than one mana of each color may be spent this way" (Emblazoned Golem): one of each of `x_mana` at most.
    #[serde(default)]
    pub x_mana_one_each: bool,
    /// How much of `remaining_generic` is X's, which only `x_mana` pays (`ManaCost::x_part`); the rest any mana pays.
    #[serde(default)]
    pub remaining_x: i32,
    #[serde(default)]
    pub remaining_snow: u32,
    /// The blocking creatures whose cost to block this pays (CR 509.1d-f); `spell` is then the permanent that makes blocking
    /// cost something. Giving it up takes the declaration of blockers back, to be made again. Empty for any other payment.
    #[serde(default)]
    pub blockers: Vec<ViewHandle>,
    /// What this pays for - its cost, or the X its cost announces: `PAYS_FOR_CAST` a spell being cast (CR 601.2),
    /// `PAYS_FOR_ACTIVATION` an activated ability being activated (CR 602.2), `PAYS_FOR_TURN_FACE_UP` a face-down permanent
    /// being turned face up (CR 116.2b), `PAYS_FOR_SPECIAL_ACTION` another special action (CR 116.2); empty for anything
    /// else (a cost to attack or block says so by its `attackers` and `blockers`). `spell` is the ability's source, or the
    /// permanent or card the action is taken with. A client words the payment by it: "cast with X = 2", "activated with
    /// X = 2", "turned face up with X = 1", and what giving it up takes back.
    #[serde(default)]
    pub pays_for: String,
}

/// `PayCostsPrompt::pays_for`: a spell being cast (CR 601.2).
pub const PAYS_FOR_CAST: &str = "Cast";
/// `PayCostsPrompt::pays_for`: an activated ability being activated (CR 602.2).
pub const PAYS_FOR_ACTIVATION: &str = "Activation";
/// `PayCostsPrompt::pays_for`: a face-down permanent being turned face up, a special action (CR 116.2b).
pub const PAYS_FOR_TURN_FACE_UP: &str = "TurnFaceUp";
/// `PayCostsPrompt::pays_for`: another special action (CR 116.2): unlocking a door, plotting, taking a companion.
pub const PAYS_FOR_SPECIAL_ACTION: &str = "SpecialAction";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ChooseCardsPrompt {
    pub player: i32,
    pub owner: i32,
    pub source: ViewHandle,
    pub purpose: CardChoicePurposeView,
    pub cards: Vec<ViewHandle>,
    /// How many the choice takes, for its caption, as `count_kind` counts it.
    pub count: i32,
    pub count_kind: CountKindView,
    /// What the rule's parts ask, each in the words a caption puts after the noun ("with total mana value 6 or less").
    pub words: Vec<String>,
    /// What the choice pays, where it is a part of a cost: what the player does, in the part's own words ("Collect evidence 4").
    /// Empty for any other choice.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pays: String,
    /// The rule's verdict on choosing nothing yet: whether that is an answer, and which cards may be picked first. Every pick
    /// after is asked of the host (`Check`).
    pub verdict: SelectionVerdictView,
    pub kind: String,
    pub minimum_power: i32,
    pub powers: Vec<i32>,
    /// For `TapToReduce` (harmonize, CR 702.180a): each of `powers` is the most tapping that creature could take off the
    /// generic mana of the total cost, which X, a kicker or the targets announced after it may still change (CR 601.2b-f);
    /// false when it is exactly what it takes off.
    pub powers_up_to: bool,
    /// The total the chosen cards must add up to (collect evidence, CR 701.59a): mana value, or, when `kind` is set, the mana
    /// symbols of a color it names ("black mana symbols", CR 700.5: Baron Helmut Zemo). `mana_values` are each card's count.
    pub minimum_mana_value: i32,
    pub mana_values: Vec<i32>,
    pub maximum_mana_value: i32,
    /// For `PutCounters`, the kind of counter as Oracle text names it ("loyalty", "+1/+1"); empty otherwise.
    pub counter: String,
    /// For `PutCounters`, how many counters the chosen permanent gets.
    pub counter_count: i32,
    /// The fewest that may be chosen when `CountKind` is `UpTo`: craft's "one or more" (CR 702.167a), for the caption. Zero
    /// when any number up to `Count` will do.
    pub minimum: i32,
    /// "With total mana value N or less" (CR 202.3): the most the chosen cards' `mana_values` add up to, for the client's running
    /// total (`Tally::ManaValueAtMost`); none when the rule keeps no such count. The rule's verdicts judge the cards.
    pub maximum_total_mana_value: Option<i32>,
    /// For `PreventDamageFrom`, how much damage the shield has left to prevent (CR 615.7).
    pub prevent_left: i32,
    /// For `Band`, the eligible creatures without banding, of which a band may have at most one (CR 702.22c).
    pub without_banding: Vec<ViewHandle>,
    /// For `PayLifeOrPutOnTop`, the life each chosen card costs to keep.
    pub life: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct UnlessPaysPrompt {
    #[serde(default)]
    pub remaining_snow: u32,
    pub player: i32,
    pub source: ViewHandle,
    pub subject: ViewHandle,
    pub total: String,
    pub remaining: String,
    pub remaining_generic: i32,
    pub remaining_colored: Vec<ColorView>,
    pub options: Vec<ActionOptionMessage>,
    pub remaining_hybrid: Vec<HybridSymbolView>,
    /// What paying does, in card vocabulary (`Question::verb`): "Countered" for "unless pays", "CopySpell", "ReturnToHand".
    pub verb: String,
    /// The life the cost takes besides its mana (CR 119.4): "{W}{B} and 2 life" is `Total` {W}{B} and 2.
    pub life: i32,
    /// The life total no longer covers the life (a mana ability made for the payment cost it): only declining is left.
    pub life_short: bool,
    /// An amount the verb carries (`Question::amount`): the greatest mana value a card returned may have.
    pub amount: i32,
    /// The card's words for the payment, after the source's name, `{cost}` and `{subject}` where the cost and the subject's
    /// name go; `Detail` says more, and `Yes` and `No` name the buttons.
    pub question: String,
    pub detail: String,
    pub yes: String,
    pub no: String,
    /// "You may pay {X}" with X left to the payer (CR 107.3f): X is chosen as it is paid, `X` so far, `Total` the cost at
    /// that X, and `IncreaseX` and `DecreaseX` among the options change it.
    pub choosing_x: bool,
    pub x: i32,
    /// While `ChoosingX`, the most X may be where the text bounds it ("X can't be greater than the amount of life you gained
    /// this turn", CR 107.3f): `IncreaseX` is not among the options once `X` is there. Absent where nothing bounds X but what
    /// the payer can pay. An X the text defines (CR 107.3c) is not chosen at all: `ChoosingX` is false and `Total` is the
    /// cost at it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most_x: Option<i32>,
    /// "You may pay {G} up to three times", "any number of times" (CR 603.12a): the number of times is chosen as it is paid,
    /// `X` the number so far (from 1), `Total` the cost that many times over, and `IncreaseX` and `DecreaseX` among the
    /// options change it within 1 to `MostTimes` - 0 for any number of times.
    pub choosing_times: bool,
    pub most_times: i32,
    /// For an X that is "remove any number of [kind] counters from" the source (CR 118.3), the kind ("+1/+1"): paying
    /// removes `X` of them, and `Total` has no part of it. Empty for an X of mana, and for any other cost.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub x_counter: String,
    /// What the payment asks beside its mana and life, each part of it in its own words, with the X so far put in ("Collect
    /// evidence 4"). `Total` has no part of it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<String>,
    /// The X is the number of one of `parts` (CR 107.3f), as "collect evidence X", and no mana.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub x_of_part: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DistributeCardsPrompt {
    pub player: i32,
    pub source: ViewHandle,
    /// The cards looked at, top card of the library first.
    pub cards: Vec<ViewHandle>,
    pub destinations: Vec<CardDestinationMessage>,
    pub may_shuffle: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ChooseTargetPrompt {
    pub player: i32,
    pub ability: ViewHandle,
    pub source: ViewHandle,
    pub text: String,
    pub candidates: Vec<TargetMessage>,
    pub optional: bool,
    pub count: i32,
    pub targeted: bool,
    pub minimum: i32,
    pub any_number: bool,
    pub for_player: i32,
    /// "Any number of target creature cards with total mana value X or less" (CR 601.2c, 202.3): the most the chosen
    /// targets' `mana_values` may add up to, a running total the rule keeps for the player (`Tally`, display alone); none
    /// when the slot asks nothing of them.
    pub maximum_total_mana_value: Option<i32>,
    /// Each candidate's mana value, index for index, when `maximum_total_mana_value` is set; empty otherwise.
    pub mana_values: Vec<i32>,
    /// What the rule of the slot's targets together asks, each in the words a caption puts after the noun ("with different
    /// mana values", "with mana value 3 or less"); empty when it asks nothing.
    pub words: Vec<String>,
    /// For a slot whose targets together are judged (`TargetSpec::together`), the rule's verdict on none chosen: whether that
    /// is an answer, and which object candidates may be picked first. Every pick after is asked of the host (`Check`), as a
    /// choice of cards is. None for a slot that asks nothing of its targets together.
    pub verdict: Option<SelectionVerdictView>,
    /// An empty answer keeps the named original target (CR 115.7d).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_original: bool,
    /// What the targets' copy copies, when new targets are chosen for a copy as it is made (CR 707.10c): a spell (Twincast),
    /// an activated or a triggered ability (Rings of Brighthearth, Strionic Resonator). `Source` is then what it copies - the
    /// spell, or the ability's source - and the copy is neither it nor on the stack yet. `None` otherwise.
    #[serde(default)]
    pub copy_of: CopyOfView,
}

/// What a copy whose new targets are being chosen as it is made copies (CR 707.10c), or `None` for no copy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CopyOfView {
    #[default]
    None,
    Spell,
    ActivatedAbility,
    TriggeredAbility,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MayPrompt {
    pub player: i32,
    pub source: ViewHandle,
    pub verb: String,
    pub amount: i32,
    /// The card's own words for a worded "you may" (`Purpose::Ask`), each empty for one that is not.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub question: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub yes: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub no: String,
    /// Neither answer is the default a player passing through prompts takes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_default: bool,
    /// What an optional replacement of damage would replace (`Purpose::AskDamage`, CR 614.1a), in words as
    /// `ChooseReplacementPrompt::event` has them ("3 damage from Pyroclasm to your opponent's Ornithopter"); empty for any
    /// other "you may". For an optional replacement of a move (`Purpose::AskMove`), the name of the card it would move, where
    /// the seat may look at it ("Lightning Bolt", as Library of Leng asks about each card discarded).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub event: String,
    /// The object that damage would be dealt to, or the object a move would move, or no handle (a player, or neither).
    #[serde(default, skip_serializing_if = "no_handle")]
    pub subject: ViewHandle,
}

fn no_handle(handle: &ViewHandle) -> bool {
    handle.is_none()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ChooseModesPrompt {
    pub player: i32,
    pub source: ViewHandle,
    pub modes: Vec<String>,
    pub eligible: Vec<i32>,
    pub count: i32,
    pub may_repeat: bool,
    pub additional_cost: bool,
    pub heading: String,
    pub at_most: i32,
    pub affordable: Vec<i32>,
    /// For an optional additional cost that is a keyword action: "Behold" or "Blight"; empty otherwise.
    pub cost_kind: String,
    pub detail: String,
    pub extra_modes_cost: bool,
    pub texts: Vec<String>,
    /// Each mode's pawprints, index for index, where the choice is counted in them (CR 700.2i, 107.18): then `at_most` is the
    /// most pawprints the modes chosen may add up to, any number of modes may be chosen, none among them, and the same mode
    /// more than once. Empty for every other choice of modes.
    pub pawprints: Vec<i32>,
}

/// A bounded scalar choice, used when enumerating every number would exceed the small modes presentation.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ChooseNumberPrompt {
    pub player: i32,
    pub source: ViewHandle,
    pub least: u32,
    pub most: u32,
    pub heading: String,
}

/// One selectable operation of a total cost. The decimal key is an opaque, lossless native ordinal.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CostPaymentChoiceView {
    pub key: String,
    pub label: String,
    pub objects: Vec<ViewHandle>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ChooseCostPaymentPrompt {
    pub player: i32,
    pub source: ViewHandle,
    pub choices: Vec<CostPaymentChoiceView>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ChooseReplacementPrompt {
    pub player: i32,
    pub subject: ViewHandle,
    pub event: String,
    pub sources: Vec<ViewHandle>,
    pub hints: Vec<String>,
    /// Each source's name, in step with `sources`: a source that has left (Ral Zarek's skip, CR 704.5i) may have no handle
    /// in a seat's view, and is named by this. Empty for one in a zone the seat may not look into.
    pub source_names: Vec<String>,
    #[serde(default)]
    pub occurrence_order: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct OrderTriggersPrompt {
    pub player: i32,
    pub sources: Vec<ViewHandle>,
    pub texts: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct NameCardPrompt {
    pub player: i32,
    pub source: ViewHandle,
    pub owner: i32,
    pub hand: Vec<ViewHandle>,
    pub names: Vec<String>,
    pub suggestion: String,
    /// What the name must be the name of, in the card's words (CR 201.4a): "a card name", "a nonland card name", "a card
    /// name other than a basic land card name".
    pub kind: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ChoosePlayerPrompt {
    pub player: i32,
    pub source: ViewHandle,
    pub candidates: Vec<i32>,
    pub verb: String,
    pub amount: i32,
    /// The object the choice is for, of several the effect treats one at a time (Dack Fayden, Helping Hand's permanents);
    /// no handle otherwise.
    pub subject: ViewHandle,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ChooseColorsPrompt {
    pub player: i32,
    pub source: ViewHandle,
    pub choices: Vec<ColorView>,
    pub count: i32,
    pub may_repeat: bool,
    pub verb: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ChooseDividedTargetsPrompt {
    pub player: i32,
    pub ability: ViewHandle,
    pub source: ViewHandle,
    pub text: String,
    pub candidates: Vec<TargetMessage>,
    pub total: i32,
    pub max_targets: i32,
    pub optional: bool,
}

/// Remove `Total` counters, of any kinds, from among permanents (CR 122.1): as part of a cost (CR 118.3), "remove three
/// counters from among creatures you control", or as an effect resolves. Each of `Pools` is the counters of one kind on one
/// permanent, with how many there are; the answer takes some from any of them, adding up to `Total` - or, with `UpTo`, an
/// effect's "remove up to three counters from target creature" (CR 608.2d), to any number from none to `Total`. `Source` is
/// the spell or ability.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct RemoveCountersPrompt {
    pub player: i32,
    pub source: ViewHandle,
    pub total: i32,
    pub pools: Vec<CounterPoolMessage>,
    pub up_to: bool,
    /// The permanent the chosen counters are moved onto (CR 122.5: Resourceful Defense's "move any number of counters from
    /// target permanent you control onto a second target permanent you control"); no handle when they are removed.
    #[serde(default, skip_serializing_if = "no_handle")]
    pub onto: ViewHandle,
}

/// Counters of one kind on one permanent: `Counter` names the kind as `CounterView` does (`+1/+1`, `stun`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CounterPoolMessage {
    pub object: ViewHandle,
    pub counter: String,
    pub count: i32,
}

impl RemoveCountersPrompt {
    /// As many as there are from each pool in turn, the first offered first, until the total is reached.
    pub fn default_removals(&self) -> Vec<CounterPoolMessage> {
        let mut left = self.total.max(0);
        let mut out = Vec::new();
        for p in &self.pools {
            let n = p.count.min(left);
            if n > 0 {
                out.push(CounterPoolMessage { object: p.object, counter: p.counter.clone(), count: n });
                left -= n;
            }
        }
        out
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ChooseStartingPlayerPrompt {
    pub player: i32,
    pub candidates: Vec<i32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MulliganPrompt {
    pub player: i32,
    pub mulligans: i32,
    pub keeps: i32,
}

// --- Answers ---

/// What a player answers, one of 19 kinds, each the C# class of the same name.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "$type")]
pub enum AnswerPayload {
    CostPaymentChosenAnswer(CostPaymentChosenAnswer),
    PassAnswer(PassAnswer),
    CardsChosenAnswer(CardsChosenAnswer),
    TakeActionAnswer(TakeActionAnswer),
    AttackersDeclaredAnswer(AttackersDeclaredAnswer),
    BlockersDeclaredAnswer(BlockersDeclaredAnswer),
    CombatDamageAssignedAnswer(CombatDamageAssignedAnswer),
    CardsDistributedAnswer(CardsDistributedAnswer),
    TargetsChosenAnswer(TargetsChosenAnswer),
    MayChosenAnswer(MayChosenAnswer),
    ModesChosenAnswer(ModesChosenAnswer),
    ReplacementChosenAnswer(ReplacementChosenAnswer),
    TriggersOrderedAnswer(TriggersOrderedAnswer),
    CancelAnnouncementAnswer(CancelAnnouncementAnswer),
    CardNamedAnswer(CardNamedAnswer),
    PlayerChosenAnswer(PlayerChosenAnswer),
    ColorsChosenAnswer(ColorsChosenAnswer),
    TargetsDividedAnswer(TargetsDividedAnswer),
    CountersRemovedAnswer(CountersRemovedAnswer),
    AnnounceAnswer(AnnounceAnswer),
    NumberChosenAnswer(NumberChosenAnswer),
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PassAnswer {}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CancelAnnouncementAnswer {}

/// The value of X, or how many times the spell is kicked, announced at once (CR 601.2b): an answer to a pay-costs prompt
/// that `announces_x_or_kicks`, from its `least_announced` to its `most_announced`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AnnounceAnswer {
    pub value: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct NumberChosenAnswer {
    pub value: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CardsChosenAnswer {
    pub cards: Vec<ViewHandle>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct TakeActionAnswer {
    pub kind: ActionKindView,
    pub source: ViewHandle,
    pub ability_index: i32,
    /// The option taken (`ActionOptionMessage::option_id`), or 0 to name it by kind, source and ability index alone, which
    /// is refused where two options of the question share them.
    #[serde(default)]
    pub option_id: i32,
    pub targets: Vec<TargetMessage>,
    pub color: Option<ColorView>,
    pub colors: Vec<ColorView>,
    pub sacrifice: Option<ViewHandle>,
    pub tap: Option<ViewHandle>,
    pub mana: Option<ManaTypeView>,
    pub filter: ManaSpendFilterView,
    pub effect: ManaSpendEffectView,
    /// The subtypes `filter` names, as `RestrictedManaView::spend_subtypes`.
    pub spend_subtypes: Vec<String>,
    /// The mana value `filter` names, as `RestrictedManaView::spend_mana_value`.
    pub spend_mana_value: i32,
    /// The card `filter` names, as `RestrictedManaView::spend_card`.
    #[serde(default)]
    pub spend_card: ViewHandle,
    #[serde(default)]
    pub snow: bool,
    #[serde(default)]
    pub pay_snow: bool,
    /// For an action taken with priority: whether the seat has no auto-mana from now on (`Action::manual_mana`, #3838):
    /// asked a window for mana abilities whose cost its pool covers. Null leaves it as it was; read on no other answer.
    #[serde(default)]
    pub manual_mana: Option<bool>,
}

impl TakeActionAnswer {
    pub fn new(kind: ActionKindView, source: ViewHandle) -> Self {
        TakeActionAnswer {
            kind,
            source,
            ability_index: 0,
            option_id: 0,
            targets: Vec::new(),
            color: None,
            colors: Vec::new(),
            sacrifice: None,
            tap: None,
            mana: None,
            filter: ManaSpendFilterView::None,
            effect: ManaSpendEffectView::None,
            spend_subtypes: Vec::new(),
            spend_mana_value: 0,
            spend_card: ViewHandle::NONE,
            snow: false,
            pay_snow: false,
            manual_mana: None,
        }
    }

    /// The answer that takes `option` as offered, targets and the rest still to fill in.
    pub fn take(option: &ActionOptionMessage) -> Self {
        let mut answer = Self::new(option.kind, option.source);
        answer.ability_index = option.ability_index;
        answer.option_id = option.option_id;
        answer.tap = option.tap;
        answer.filter = option.filter;
        answer.effect = option.effect;
        answer.spend_subtypes = option.spend_subtypes.clone();
        answer.spend_mana_value = option.spend_mana_value;
        answer.spend_card = option.spend_card;
        answer.snow = option.snow;
        answer.pay_snow = option.pay_snow;
        if option.kind == ActionKindView::AssignMana { answer.mana = option.produces.first().copied(); }
        answer
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AttackersDeclaredAnswer {
    pub attacks: Vec<AttackMessage>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct BlockersDeclaredAnswer {
    pub blocks: Vec<BlockMessage>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CombatDamageAssignedAnswer {
    pub shares: Vec<DamageShareMessage>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CardsDistributedAnswer {
    pub placements: Vec<Vec<ViewHandle>>,
    pub shuffle: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct TargetsChosenAnswer {
    pub targets: Vec<TargetMessage>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MayChosenAnswer {
    pub accept: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ModesChosenAnswer {
    pub modes: Vec<i32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CostPaymentChosenAnswer {
    pub key: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ReplacementChosenAnswer {
    pub index: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct TriggersOrderedAnswer {
    pub order: Vec<i32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CardNamedAnswer {
    pub name: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PlayerChosenAnswer {
    pub player: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ColorsChosenAnswer {
    pub colors: Vec<ColorView>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct TargetsDividedAnswer {
    pub shares: Vec<TargetShareMessage>,
}

/// The counters taken for a `RemoveCountersPromptMessage`: how many of each kind from each permanent.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CountersRemovedAnswer {
    pub removals: Vec<CounterPoolMessage>,
}

/// The first of `eligible`, in order, whose `mana_values` (index for index) fit together within `most`, at most `count` of
/// them: a default answer to a choice "with total mana value N or less" (CR 202.3) always accepted.
fn first_fitting<T: Clone>(eligible: &[T], mana_values: &[i32], count: i32, most: i32) -> Vec<T> {
    let mut left = most;
    let mut taken = Vec::new();
    for (i, item) in eligible.iter().enumerate() {
        let value = mana_values.get(i).copied().unwrap_or(0);
        if taken.len() < count.max(0) as usize && value <= left {
            left -= value;
            taken.push(item.clone());
        }
    }
    taken
}

impl PromptPayload {
    /// The seat being asked.
    pub fn player(&self) -> i32 {
        match self {
            PromptPayload::ChooseCostPaymentPromptMessage(p) => p.player,
            PromptPayload::PriorityPromptMessage(p) => p.player,
            PromptPayload::DiscardPromptMessage(p) => p.player,
            PromptPayload::DeclareAttackersPromptMessage(p) => p.player,
            PromptPayload::DeclareBlockersPromptMessage(p) => p.player,
            PromptPayload::AssignCombatDamagePromptMessage(p) => p.player,
            PromptPayload::SearchLibraryPromptMessage(p) => p.player,
            PromptPayload::PayCostsPromptMessage(p) => p.player,
            PromptPayload::ChooseCardsPromptMessage(p) => p.player,
            PromptPayload::UnlessPaysPromptMessage(p) => p.player,
            PromptPayload::DistributeCardsPromptMessage(p) => p.player,
            PromptPayload::ChooseTargetPromptMessage(p) => p.player,
            PromptPayload::MayPromptMessage(p) => p.player,
            PromptPayload::ChooseModesPromptMessage(p) => p.player,
            PromptPayload::ChooseNumberPromptMessage(p) => p.player,
            PromptPayload::ChooseReplacementPromptMessage(p) => p.player,
            PromptPayload::OrderTriggersPromptMessage(p) => p.player,
            PromptPayload::NameCardPromptMessage(p) => p.player,
            PromptPayload::ChoosePlayerPromptMessage(p) => p.player,
            PromptPayload::ChooseColorsPromptMessage(p) => p.player,
            PromptPayload::ChooseDividedTargetsPromptMessage(p) => p.player,
            PromptPayload::RemoveCountersPromptMessage(p) => p.player,
            PromptPayload::ChooseStartingPlayerPromptMessage(p) => p.player,
            PromptPayload::MulliganPromptMessage(p) => p.player,
            PromptPayload::ActivateManaAbilityPromptMessage(p) => p.player,
        }
    }

    /// The C# class name, which is also the `$type` tag.
    pub fn kind_name(&self) -> &'static str {
        match self {
            PromptPayload::ChooseCostPaymentPromptMessage(_) => "ChooseCostPaymentPromptMessage",
            PromptPayload::PriorityPromptMessage(_) => "PriorityPromptMessage",
            PromptPayload::DiscardPromptMessage(_) => "DiscardPromptMessage",
            PromptPayload::DeclareAttackersPromptMessage(_) => "DeclareAttackersPromptMessage",
            PromptPayload::DeclareBlockersPromptMessage(_) => "DeclareBlockersPromptMessage",
            PromptPayload::AssignCombatDamagePromptMessage(_) => "AssignCombatDamagePromptMessage",
            PromptPayload::SearchLibraryPromptMessage(_) => "SearchLibraryPromptMessage",
            PromptPayload::PayCostsPromptMessage(_) => "PayCostsPromptMessage",
            PromptPayload::ChooseCardsPromptMessage(_) => "ChooseCardsPromptMessage",
            PromptPayload::UnlessPaysPromptMessage(_) => "UnlessPaysPromptMessage",
            PromptPayload::DistributeCardsPromptMessage(_) => "DistributeCardsPromptMessage",
            PromptPayload::ChooseTargetPromptMessage(_) => "ChooseTargetPromptMessage",
            PromptPayload::MayPromptMessage(_) => "MayPromptMessage",
            PromptPayload::ChooseModesPromptMessage(_) => "ChooseModesPromptMessage",
            PromptPayload::ChooseNumberPromptMessage(_) => "ChooseNumberPromptMessage",
            PromptPayload::ChooseReplacementPromptMessage(_) => "ChooseReplacementPromptMessage",
            PromptPayload::OrderTriggersPromptMessage(_) => "OrderTriggersPromptMessage",
            PromptPayload::NameCardPromptMessage(_) => "NameCardPromptMessage",
            PromptPayload::ChoosePlayerPromptMessage(_) => "ChoosePlayerPromptMessage",
            PromptPayload::ChooseColorsPromptMessage(_) => "ChooseColorsPromptMessage",
            PromptPayload::ChooseDividedTargetsPromptMessage(_) => "ChooseDividedTargetsPromptMessage",
            PromptPayload::RemoveCountersPromptMessage(_) => "RemoveCountersPromptMessage",
            PromptPayload::ChooseStartingPlayerPromptMessage(_) => "ChooseStartingPlayerPromptMessage",
            PromptPayload::MulliganPromptMessage(_) => "MulliganPromptMessage",
            PromptPayload::ActivateManaAbilityPromptMessage(_) => "ActivateManaAbilityPromptMessage",
        }
    }

    /// The simplest legal answer, composed only out of what the prompt itself carries: the mirror of
    /// each C# prompt's `Default()`. What every automatic answerer falls back to.
    pub fn default_answer(&self) -> AnswerPayload {
        match self {
            PromptPayload::PriorityPromptMessage(_) => AnswerPayload::PassAnswer(PassAnswer {}),
            PromptPayload::DiscardPromptMessage(p) => AnswerPayload::CardsChosenAnswer(CardsChosenAnswer {
                cards: p.hand.iter().take(p.count.max(0) as usize).copied().collect(),
            }),
            // No attack, or the engine's own declaration where an effect requires attacks (CR 508.1d).
            PromptPayload::DeclareAttackersPromptMessage(p) => {
                AnswerPayload::AttackersDeclaredAnswer(AttackersDeclaredAnswer { attacks: p.suggested.clone() })
            }
            // No blocks, or the engine's own declaration where an effect requires blocks (CR 509.1c).
            PromptPayload::DeclareBlockersPromptMessage(p) => {
                AnswerPayload::BlockersDeclaredAnswer(BlockersDeclaredAnswer { blocks: p.suggested.clone() })
            }
            PromptPayload::AssignCombatDamagePromptMessage(p) => {
                let mut shares = Vec::new();
                for division in &p.divisions {
                    for (i, creature) in division.creatures.iter().enumerate() {
                        let amount = division.suggested.get(i).copied().unwrap_or(0);
                        if amount > 0 {
                            shares.push(DamageShareMessage { source: division.source, creature: *creature, amount });
                        }
                    }
                    if division.suggested_to_defender > 0 {
                        shares.push(DamageShareMessage {
                            source: division.source,
                            creature: ViewHandle::NONE,
                            amount: division.suggested_to_defender,
                        });
                    }
                }
                AnswerPayload::CombatDamageAssignedAnswer(CombatDamageAssignedAnswer { shares })
            }
            // Nothing found where that is an answer (CR 701.23b); otherwise the first cards that may be found, as many as it takes.
            PromptPayload::SearchLibraryPromptMessage(p) => AnswerPayload::CardsChosenAnswer(CardsChosenAnswer {
                cards: if p.verdict.complete { Vec::new() } else { p.verdict.addable.iter().take(p.count.max(0) as usize).copied().collect() },
            }),
            // Giving up on the spell. A question that offers no giving up - the player assisting with another's spell
            // (CR 702.132a), whose spell it is not - closes their window, announces nothing more, or pays with the first
            // pool mana offered: what they announced they must pay.
            PromptPayload::PayCostsPromptMessage(p) => {
                let offered = |kind: ActionKindView| p.options.iter().find(|o| o.kind == kind);
                if offered(ActionKindView::CancelCasting).is_none() {
                    if let Some(o) = offered(ActionKindView::ConfirmCasting) {
                        return AnswerPayload::TakeActionAnswer(TakeActionAnswer::take(o));
                    }
                    if let Some(o) = offered(ActionKindView::AssignMana) {
                        let mut answer = TakeActionAnswer::take(o);
                        answer.mana = o.produces.first().copied();
                        return AnswerPayload::TakeActionAnswer(answer);
                    }
                }
                AnswerPayload::TakeActionAnswer(TakeActionAnswer::new(ActionKindView::CancelCasting, ViewHandle::NONE))
            }
            PromptPayload::ChooseCardsPromptMessage(p) => AnswerPayload::CardsChosenAnswer(CardsChosenAnswer {
                cards: if p.minimum_power > 0 {
                    // "Total power N or more" (crew, saddle): every creature with positive power, enough whenever anything is;
                    // a negative power would take from the total (CR 107.1b).
                    p.cards.iter().enumerate().filter(|&(i, _)| p.powers.get(i).is_none_or(|&power| power > 0)).map(|(_, &c)| c).collect()
                } else if let Some(most) = p.maximum_total_mana_value {
                    // "With total mana value N or less": the first cards that may be picked and fit together, in order (each
                    // one's mana value is at its place among `cards`).
                    let values: Vec<i32> = p.verdict.addable.iter().map(|a| p.cards.iter().position(|c| c == a).and_then(|i| p.mana_values.get(i).copied()).unwrap_or(0)).collect();
                    first_fitting(&p.verdict.addable, &values, p.count, most)
                } else {
                    // The first cards that may be picked, as many as it takes: an answer for a rule of a count alone; one asking
                    // more of the cards together is settled by asking the host as the cards are picked (`Check`).
                    p.verdict.addable.iter().take(p.count.max(0) as usize).copied().collect()
                },
            }),
            PromptPayload::UnlessPaysPromptMessage(_) => {
                AnswerPayload::TakeActionAnswer(TakeActionAnswer::new(ActionKindView::DeclineCost, ViewHandle::NONE))
            }
            // The mana ability must be activated (CR 117.2e): the first offered, of the first color it may add, with the
            // first permanents its cost may take.
            PromptPayload::ActivateManaAbilityPromptMessage(p) => match p.options.first() {
                Some(o) => {
                    let mut answer = TakeActionAnswer::take(o);
                    answer.color = o.color_choices.first().copied();
                    if !o.targets_optional {
                        answer.targets = o.target_candidates.iter().take(o.targets_required.max(0) as usize).cloned().collect();
                    }
                    answer.sacrifice = o.sacrifice_candidates.first().copied();
                    AnswerPayload::TakeActionAnswer(answer)
                }
                None => AnswerPayload::PassAnswer(PassAnswer {}),
            },
            PromptPayload::DistributeCardsPromptMessage(p) => AnswerPayload::CardsDistributedAnswer(CardsDistributedAnswer {
                placements: greedy_distribution(p),
                shuffle: false,
            }),
            PromptPayload::ChooseTargetPromptMessage(p) => AnswerPayload::TargetsChosenAnswer(TargetsChosenAnswer {
                targets: if p.optional {
                    Vec::new()
                } else if let Some(most) = p.maximum_total_mana_value {
                    // "With total mana value X or less": the first candidates that fit together, in order.
                    first_fitting(&p.candidates, &p.mana_values, p.count, most)
                } else if let Some(verdict) = &p.verdict {
                    // A rule of the targets together: the first that may be picked, as many as it takes; one asking more of
                    // them together is settled by asking the host as they are picked (`Check`).
                    p.candidates.iter().filter(|c| c.player != 0 || verdict.addable.contains(&c.object)).take(p.count.max(0) as usize).cloned().collect()
                } else {
                    p.candidates.iter().take(p.count.max(0) as usize).cloned().collect()
                },
            }),
            PromptPayload::MayPromptMessage(_) => AnswerPayload::MayChosenAnswer(MayChosenAnswer { accept: false }),
            PromptPayload::ChooseNumberPromptMessage(p) => AnswerPayload::NumberChosenAnswer(NumberChosenAnswer { value: p.least }),
            PromptPayload::ChooseModesPromptMessage(p) => {
                let count = p.count.max(0) as usize;
                let modes = if p.may_repeat {
                    (0..count).map(|i| p.eligible[i.min(p.eligible.len().saturating_sub(1))]).collect()
                } else {
                    // Affordable ones first, then the rest, each group in printed order.
                    let mut preferred: Vec<i32> = p.eligible.iter().copied().filter(|m| p.affordable.is_empty() || p.affordable.contains(m)).collect();
                    preferred.extend(p.eligible.iter().copied().filter(|m| !p.affordable.is_empty() && !p.affordable.contains(m)));
                    preferred.into_iter().take(count).collect()
                };
                AnswerPayload::ModesChosenAnswer(ModesChosenAnswer { modes })
            }
            PromptPayload::ChooseCostPaymentPromptMessage(p) => AnswerPayload::CostPaymentChosenAnswer(CostPaymentChosenAnswer { key: p.choices.first().map_or_else(String::new, |c| c.key.clone()) }),
            PromptPayload::ChooseReplacementPromptMessage(p) => if p.occurrence_order {
                AnswerPayload::CostPaymentChosenAnswer(CostPaymentChosenAnswer { key: "0".into() })
            } else { AnswerPayload::ReplacementChosenAnswer(ReplacementChosenAnswer { index: 0 }) },
            PromptPayload::OrderTriggersPromptMessage(p) => AnswerPayload::TriggersOrderedAnswer(TriggersOrderedAnswer {
                order: (0..p.sources.len() as i32).collect(),
            }),
            PromptPayload::NameCardPromptMessage(p) => AnswerPayload::CardNamedAnswer(CardNamedAnswer { name: p.suggestion.clone() }),
            PromptPayload::ChoosePlayerPromptMessage(p) => {
                AnswerPayload::PlayerChosenAnswer(PlayerChosenAnswer { player: p.candidates.first().copied().unwrap_or(0) })
            }
            PromptPayload::ChooseColorsPromptMessage(p) => AnswerPayload::ColorsChosenAnswer(ColorsChosenAnswer {
                colors: if p.may_repeat {
                    vec![p.choices.first().copied().unwrap_or(ColorView::White); p.count.max(0) as usize]
                } else {
                    p.choices.iter().take(p.count.max(0) as usize).copied().collect()
                },
            }),
            PromptPayload::ChooseDividedTargetsPromptMessage(p) => AnswerPayload::TargetsDividedAnswer(TargetsDividedAnswer {
                shares: match p.candidates.first() {
                    Some(first) if p.total > 0 => vec![TargetShareMessage { target: first.clone(), amount: p.total }],
                    _ => Vec::new(),
                },
            }),
            PromptPayload::RemoveCountersPromptMessage(p) => AnswerPayload::CountersRemovedAnswer(CountersRemovedAnswer { removals: p.default_removals() }),
            PromptPayload::ChooseStartingPlayerPromptMessage(p) => AnswerPayload::PlayerChosenAnswer(PlayerChosenAnswer { player: p.player }),
            PromptPayload::MulliganPromptMessage(_) => AnswerPayload::MayChosenAnswer(MayChosenAnswer { accept: false }),
        }
    }
}

/// Requirements met in order, then everything left over into the first destination that will take
/// it: the placement the engine would fall back to (`CardDistribution.Greedy` in C#).
fn greedy_distribution(prompt: &DistributeCardsPrompt) -> Vec<Vec<ViewHandle>> {
    let mut placements: Vec<Vec<ViewHandle>> = vec![Vec::new(); prompt.destinations.len()];
    let mut left: Vec<ViewHandle> = prompt.cards.clone();
    for (i, destination) in prompt.destinations.iter().enumerate() {
        while (placements[i].len() as i32) < destination.min {
            let Some(pos) = left.iter().position(|c| destination.eligible.is_empty() || destination.eligible.contains(c)) else { break };
            placements[i].push(left.remove(pos));
        }
    }
    for card in left {
        if let Some(i) = prompt.destinations.iter().enumerate().position(|(i, d)| {
            (placements[i].len() as i32) < d.max && (d.eligible.is_empty() || d.eligible.contains(&card))
        }) {
            placements[i].push(card);
        } else if let Some(first) = placements.first_mut() {
            first.push(card);
        }
    }
    placements
}

// --- Events (Messages.cs, GameEventView) ---

/// Something that happened, as a viewer may be told it: one of 33 kinds, each the C# class of the
/// same name.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "$type")]
pub enum GameEventView {
    ObjectMovedEvent(ObjectMovedEvent),
    LifeChangedEvent(LifeChangedEvent),
    DamageMarkedEvent(DamageMarkedEvent),
    TapChangedEvent(TapChangedEvent),
    StepBeganEvent(StepBeganEvent),
    SpellCastEvent(SpellCastEvent),
    SpellFizzledEvent(SpellFizzledEvent),
    LibraryShuffledEvent(LibraryShuffledEvent),
    CardsRevealedEvent(CardsRevealedEvent),
    EventsRetractedEvent(EventsRetractedEvent),
    LibraryArrangedEvent(LibraryArrangedEvent),
    AbilityActivatedEvent(AbilityActivatedEvent),
    TokenCreatedEvent(TokenCreatedEvent),
    CountersPutEvent(CountersPutEvent),
    ExtraTurnAddedEvent(ExtraTurnAddedEvent),
    PlayerLostEvent(PlayerLostEvent),
    GameEndedEvent(GameEndedEvent),
    TransformedEvent(TransformedEvent),
    DieRolledEvent(DieRolledEvent),
    ExtraPhaseAddedEvent(ExtraPhaseAddedEvent),
    DayNightBecameEvent(DayNightBecameEvent),
    MonarchBecameEvent(MonarchBecameEvent),
    RandomPlayerChosenEvent(RandomPlayerChosenEvent),
    StartingPlayerChosenEvent(StartingPlayerChosenEvent),
    MulliganTakenEvent(MulliganTakenEvent),
    HandKeptEvent(HandKeptEvent),
    AbilityResolvedEvent(AbilityResolvedEvent),
    CoinFlippedEvent(CoinFlippedEvent),
    TurnEndedEvent(TurnEndedEvent),
    CardsLookedAtEvent(CardsLookedAtEvent),
    ScriedEvent(ScriedEvent),
    SurveilledEvent(SurveilledEvent),
    ChoiceMadeEvent(ChoiceMadeEvent),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ObjectMovedEvent {
    /// None when the viewer is not entitled to know which card moved.
    pub object: ViewHandle,
    pub from: ZoneKindView,
    pub from_owner: i32,
    pub to: ZoneKindView,
    pub to_owner: i32,
    pub reason: ZoneChangeReasonView,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct LifeChangedEvent {
    pub player: i32,
    pub delta: i32,
    pub new_total: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DamageMarkedEvent {
    pub object: ViewHandle,
    pub amount: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct TapChangedEvent {
    pub object: ViewHandle,
    pub tapped: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct StepBeganEvent {
    pub turn: i32,
    pub step: TurnStepView,
    pub active_player: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SpellCastEvent {
    pub spell: ViewHandle,
    pub controller: i32,
    pub targets: Vec<TargetMessage>,
    pub x: Option<i32>,
    pub modes: Vec<String>,
    pub kicked: i32,
    pub buyback: bool,
    pub gift_promised_to: Option<i32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SpellFizzledEvent {
    pub spell: ViewHandle,
    pub controller: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct LibraryShuffledEvent {
    pub player: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CardsRevealedEvent {
    pub player: i32,
    pub cards: Vec<ViewHandle>,
}

/// A player looked at hidden cards (a library's top card, a card of a hand): the cards are known to that player alone.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CardsLookedAtEvent {
    pub player: i32,
    pub cards: Vec<ViewHandle>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct EventsRetractedEvent {
    pub sequences: Vec<i64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct LibraryArrangedEvent {
    pub player: i32,
    pub on_top: i32,
    pub on_bottom: i32,
    pub shuffled: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AbilityActivatedEvent {
    pub ability: ViewHandle,
    pub source: ViewHandle,
    pub controller: i32,
    pub text: String,
    pub targets: Vec<TargetMessage>,
    pub triggered: bool,
    pub modes: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AbilityResolvedEvent {
    pub ability: ViewHandle,
    pub source: ViewHandle,
    pub controller: i32,
    pub first: i64,
    pub targets: Vec<TargetMessage>,
    pub power_toughness: Vec<PowerToughnessChangeView>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PowerToughnessChangeView {
    pub object: ViewHandle,
    pub power: i32,
    pub toughness: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct TokenCreatedEvent {
    pub object: ViewHandle,
    pub controller: i32,
    pub name: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CountersPutEvent {
    pub object: ViewHandle,
    pub name: String,
    pub count: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ExtraTurnAddedEvent {
    pub player: i32,
    pub count: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PlayerLostEvent {
    pub player: i32,
    pub reason: LossReasonView,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct GameEndedEvent {
    pub outcome: GameOutcomeView,
    pub winning_team: i32,
    pub draw_reason: DrawReasonView,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct TransformedEvent {
    pub object: ViewHandle,
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DieRolledEvent {
    pub player: i32,
    pub sides: i32,
    pub result: i32,
}

/// An effect ended the turn of `player` (CR 725.1): the stack is exiled and the turn goes straight to its cleanup step.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct TurnEndedEvent {
    pub player: i32,
}

/// `player` scried `count` (CR 701.22): told to every seat, the cards and where they went to nobody but the scrier.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ScriedEvent {
    pub player: i32,
    pub count: i32,
}

/// `player` surveilled `count` (CR 701.25): the cards put into the graveyard arrive as moves.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SurveilledEvent {
    pub player: i32,
    pub count: i32,
}

/// A choice `player` made as one of several players `source`'s spell or ability asks in turn before acting on what they chose
/// together (CR 101.4), told to every seat as it is made: a player choosing after them knows it as they choose (CR 101.4b).
/// One player's own choice as their spell or ability resolves is not told, nor a choice made in secret. One question's
/// answer: the `objects` chosen, each none to a seat that may not see which card it is (a card in a hand: it was chosen face
/// down, CR 101.4a), for `purpose`; the `players` chosen; the `options` chosen of the card's own answers, by their text; the
/// `number` chosen; with `paid`, whether a payment the resolution asked of the player was made or declined (CR 118.12); with
/// `may`, whether a "you may" was answered yes. All of them empty is a choice that chose nothing ("you may put a card from
/// your hand onto the battlefield").
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ChoiceMadeEvent {
    pub player: i32,
    pub source: ViewHandle,
    pub objects: Vec<ViewHandle>,
    pub players: Vec<i32>,
    pub options: Vec<String>,
    pub number: Option<i32>,
    pub paid: Option<bool>,
    pub purpose: CardChoicePurposeView,
    pub may: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ExtraPhaseAddedEvent {
    pub phase: PhaseView,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DayNightBecameEvent {
    pub designation: DayNightView,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MonarchBecameEvent {
    pub player: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct RandomPlayerChosenEvent {
    pub controller: i32,
    pub selected_player: i32,
    pub source: ViewHandle,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct StartingPlayerChosenEvent {
    pub chooser: i32,
    pub player: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MulliganTakenEvent {
    pub player: i32,
    pub count: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CoinFlippedEvent {
    pub player: i32,
    /// Whether the player won the flip (CR 705.2, 705.3): a flip they called and won, or one an effect made come up heads and
    /// won (`called` and `heads` both true then, even for a flip that cared only about heads); false for any other flip no one
    /// calls.
    pub won: bool,
    /// Whether the flip was called, to be won or lost; one that cares only whether it comes up heads is not (CR 705.2), unless
    /// an effect made it come up heads and won (CR 705.3).
    pub called: bool,
    /// Whether it came up heads: a flip no one calls that did, or one an effect made come up heads and won (CR 705.3); false
    /// for any other called flip.
    pub heads: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct HandKeptEvent {
    pub player: i32,
    pub cards: i32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damage_and_life_quantities_roundtrip_bounded_values() {
        for json in [
            r#"{"$type":"LifeChangedEvent","Player":2,"Delta":-3,"NewTotal":17}"#,
            r#"{"$type":"DamageMarkedEvent","Object":5,"Amount":2}"#,
            r#"{"$type":"LifeChangedEvent","Player":2,"Delta":-2147483648,"NewTotal":-2147483648}"#,
            r#"{"$type":"DamageMarkedEvent","Object":5,"Amount":65535}"#,
        ] {
            let event: GameEventView = serde_json::from_str(json).unwrap();
            assert_eq!(serde_json::to_string(&event).unwrap(), json);
        }
    }

    #[test]
    fn prompts_are_tagged_with_the_csharp_class_name() {
        let prompt = PromptPayload::MayPromptMessage(MayPrompt { player: 1, source: ViewHandle(7), verb: "SearchLibrary".into(), amount: 0, ..MayPrompt::default() });
        let json = serde_json::to_string(&prompt).unwrap();
        assert_eq!(json, r#"{"$type":"MayPromptMessage","Player":1,"Source":7,"Verb":"SearchLibrary","Amount":0}"#);
        let back: PromptPayload = serde_json::from_str(&json).unwrap();
        assert_eq!(back.player(), 1);
    }

    #[test]
    fn answers_round_trip() {
        let answer = AnswerPayload::TakeActionAnswer(TakeActionAnswer::new(ActionKindView::PlayLand, ViewHandle(3)));
        let json = serde_json::to_string(&answer).unwrap();
        assert!(json.starts_with(r#"{"$type":"TakeActionAnswer","Kind":"PlayLand","Source":3"#), "{json}");
        let _: AnswerPayload = serde_json::from_str(&json).unwrap();
    }

    #[test]
    fn default_answers_never_name_what_was_not_offered() {
        let prompt = PromptPayload::ChooseTargetPromptMessage(ChooseTargetPrompt {
            player: 1,
            candidates: vec![TargetMessage::player(2)],
            optional: false,
            count: 1,
            ..Default::default()
        });
        match prompt.default_answer() {
            AnswerPayload::TargetsChosenAnswer(t) => assert_eq!(t.targets, vec![TargetMessage::player(2)]),
            other => panic!("{other:?}"),
        }
    }

    /// A payment that can be given up defaults to giving it up; the assisting player's (CR 702.132a), which can't, to closing
    /// their window or announcing nothing more, and to paying with the pool mana offered - never to an option not offered.
    #[test]
    fn a_payment_with_no_cancel_defaults_to_what_it_offers() {
        let pay = |options: Vec<ActionOptionMessage>| {
            let prompt = PromptPayload::PayCostsPromptMessage(PayCostsPrompt { player: 1, options, ..Default::default() });
            match prompt.default_answer() {
                AnswerPayload::TakeActionAnswer(a) => (a.kind, a.mana),
                other => panic!("{other:?}"),
            }
        };
        let cancel = ActionOptionMessage::new(ActionKindView::CancelCasting, ViewHandle::NONE);
        let confirm = ActionOptionMessage::new(ActionKindView::ConfirmCasting, ViewHandle::NONE);
        let mut green = ActionOptionMessage::new(ActionKindView::AssignMana, ViewHandle::NONE);
        green.produces = vec![ManaTypeView::Green];
        assert_eq!(pay(vec![confirm.clone(), cancel.clone()]), (ActionKindView::CancelCasting, None));
        assert_eq!(pay(vec![green.clone(), cancel]), (ActionKindView::CancelCasting, None));
        assert_eq!(pay(vec![confirm]), (ActionKindView::ConfirmCasting, None));
        assert_eq!(pay(vec![green]), (ActionKindView::AssignMana, Some(ManaTypeView::Green)));
    }

    /// Crew 1 with a -4/1 and a 2/1 (CR 107.1b: a negative power takes from the total): the default answer takes only the
    /// creature with positive power, whose total meets the minimum, as the C# `Default()` does.
    #[test]
    fn the_default_total_mana_value_answer_fits_together() {
        // Lively Dirge: up to two, total mana value 4 or less, a 3 and a 2 offered (and a 1 after them).
        let prompt = PromptPayload::ChooseCardsPromptMessage(ChooseCardsPrompt {
            player: 1,
            cards: vec![ViewHandle(3), ViewHandle(4), ViewHandle(5)],
            count: 2,
            count_kind: CountKindView::UpTo,
            verdict: SelectionVerdictView { complete: true, addable: vec![ViewHandle(3), ViewHandle(4), ViewHandle(5)], complete_alone: vec![] },
            mana_values: vec![3, 2, 1],
            maximum_total_mana_value: Some(4),
            ..Default::default()
        });
        let AnswerPayload::CardsChosenAnswer(answer) = prompt.default_answer() else { panic!("cards") };
        assert_eq!(answer.cards, vec![ViewHandle(3), ViewHandle(5)], "the 3 and the 1 fit in 4; the 2 does not follow the 3");
    }

    #[test]
    fn the_default_crew_answer_leaves_out_a_negative_power() {
        let prompt = PromptPayload::ChooseCardsPromptMessage(ChooseCardsPrompt {
            player: 1,
            cards: vec![ViewHandle(3), ViewHandle(4)],
            count: 2,
            count_kind: CountKindView::UpTo,
            minimum_power: 1,
            powers: vec![-4, 2],
            ..Default::default()
        });
        let AnswerPayload::CardsChosenAnswer(chosen) = prompt.default_answer() else { panic!("cards") };
        assert_eq!(chosen.cards, vec![ViewHandle(4)]);
        let total: i32 = chosen.cards.iter().map(|c| [-4, 2][if *c == ViewHandle(3) { 0 } else { 1 }]).sum();
        assert!(total >= 1);
    }
}

/// A card with companion in a deck's sideboard, and whether the deck fulfils its condition (CR 702.139a, 103.2b): the host's
/// answer to `Companions`, which the deck editor shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct CompanionCheckView {
    pub card: String,
    pub fulfilled: bool,
}
