//! What a card is: its characteristics, and its behavior as code, reached by function pointer. Nothing about a card is
//! read from data at runtime, and nothing is parsed.

use cantrip_state::*;

use crate::chars::Chars;
use crate::event::{Event, EventMask};
use crate::footprint::{Becoming, Footprint};
use crate::history::History;
use crate::game::{CastTerms, CastWay, Game, Query, Suspend};
use crate::replace::{GrantedPreventionDef, GrantedReplacementDef, PreventionDef, ReplacementDef, ReplacementKind};

/// A spell or ability's effect as it resolves (CR 608.2).
pub type Effect = fn(&mut dyn Game, &StackItem) -> Result<(), Suspend>;

/// Whether a target is legal for a target slot (CR 115).
pub type TargetFilter = fn(&dyn Query, &Asker, Target) -> bool;

/// Whether an event triggers an ability of `source` (CR 603.2), and what the ability should carry of it.
pub type TriggerMatch = fn(&dyn Query, ObjectId, &Event) -> Option<Fired>;

/// Whether an event triggers an ability (CR 603.2), asked with the ability's source and its controller: a trigger event
/// that says "you" reads `controller`. For an ability of a permanent that is the permanent's controller; for a delayed
/// triggered ability it is the player who controlled the spell or ability that created it (CR 603.7d-e), whoever controls
/// its source now and wherever the source has gone. Any matcher a delayed ability can use that says "you" is written so.
pub type AskedMatch = fn(&dyn Query, &Asker, &Event) -> Option<Fired>;

/// Which damage an "is dealt damage" trigger condition is about (`when_dealt_damage`): asked of every damage of more than 0
/// (CR 120.2, 120.8), the recipient `DamageDealt::target`, with the ability's source and controller. It says which recipient
/// the text names ("this creature", "you", "enchanted creature", "an opponent") and anything else it says of the damage
/// ("noncombat", "by an attacking creature"); the engine makes the recipient the subject and adds up the damage dealt to it
/// at once.
pub type DealtDamageFilter = fn(&dyn Query, &Asker, &crate::history::DamageDealt) -> bool;

/// The objects a trigger carries to its resolution (`Query::event_objects`), found as it triggers from the trigger event's
/// subject (`Fired::subject`): "those creatures" of a cast trigger, fixed at the cast (CR 603.2, 608.2h).
pub type TriggerMembers = fn(&dyn Query, Target) -> Vec<ObjectId>;

/// What a triggered ability carries of the event that triggered it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Fired {
    /// The player or object the event was about: "that player", "that card". Not a target.
    pub subject: Target,
    pub data: [u32; 2],
}

impl Fired {
    pub const PLAIN: Option<Fired> = Some(Fired { subject: Target::None, data: [0; 2] });

    pub fn about(subject: Target) -> Option<Fired> {
        Some(Fired { subject, data: [0; 2] })
    }
}

/// An intervening "if" (CR 603.4): checked as the ability triggers and again as it resolves.
pub type TriggerCondition = fn(&dyn Query, &Asker) -> bool;

/// "As [this] enters" and "[this] enters with" (CR 614.1c-d, 614.12): applied to the object about to enter, which
/// is not on the battlefield yet.
pub type Enters = fn(&mut dyn Game, &mut Entering) -> Result<(), Suspend>;

/// "As this [permanent] transforms (into [this face]), ..." (CR 701.27i): "If a double-faced permanent would have an 'As [this
/// permanent] transforms . . .' ability after it transforms or converts, that ability is applied while that permanent is
/// transforming or converting, not afterward." A static ability of the face the permanent turns over to, read as it
/// would be once turned over - so it is that face's (`CardDef::as_transforms` of the back face for "transforms into" the
/// back), and a permanent that would have lost all its abilities there has none (CR 613.1f) - and applied by the core as
/// part of the transformation itself, whatever spell, ability or rule made it transform (`Game::transform`,
/// `transform_by`, day and night). Before the `Event::Transformed` it is part of, so "whenever this transforms" sees what
/// it did. A permanent put onto the battlefield transformed did not transform (CR 712.11a; Sephiroth's ruling): it is
/// not applied then.
///
/// `asker` is the permanent and its controller, the ability's "you". The ability may ask (`Game::ask`): the effect that
/// made it transform runs again from its start once answered, as every question does. Sephiroth, One-Winged Angel's "you
/// get an emblem", Shinryu, Transcendent Rival's "choose an opponent", Curse of Leeches' "attach it to a player", and
/// Olag, Ludevic's Hubris's "it becomes a copy of a creature card exiled with it" print it.
pub type AsTransforms = fn(&mut dyn Game, &Asker) -> Result<(), Suspend>;

/// "As this [permanent] is turned face up, ..." (CR 708.11): "If a face-down permanent would have an 'As [this permanent] is turned
/// face up . . .' ability after it's turned face up, that ability is applied while that permanent is being turned face up, not
/// afterward." A static ability of the card it is once face up (`CardDef::as_turned_face_up`), read as the permanent would have it
/// then - so a permanent that would have lost all its abilities has none (CR 613.1f) - and applied by the core as part of turning
/// it up, whatever rule, spell or ability turns it up (`Game::turn_face_up`, the special actions of morph and disguise), before
/// the `Event::TurnedFaceUp` it is part of, so "whenever this is turned face up" sees what it did. `asker` is the permanent and its
/// controller, the ability's "you". It asks nothing. Bubble Smuggler (four +1/+1 counters) and Hooded Hydra (five) print it, as
/// megamorph (CR 702.37b) does for one.
pub type AsTurnedFaceUp = fn(&mut dyn Game, &Asker);

/// A permanent about to enter the battlefield, and how.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entering {
    pub object: ObjectId,
    pub controller: PlayerId,
    pub tapped: bool,
    pub counters: [i32; CounterKind::COUNT],
    pub copy: Option<Copiable>,
    /// Those of `counters` that its copy replacement gives it (`CardDef::enters_as_copy`: Spark Double's "except it enters with an
    /// additional loyalty counter on it"), noted by the engine as it applies that. They are in addition to the loyalty, defense
    /// or lore counters the copy enters with, so they don't count in judging whether it has those
    /// (`ops::apply_intrinsic_past_copy`). A card never reads or sets it.
    pub copy_counters: [i32; CounterKind::COUNT],
    /// The last copy effect applied to it as it enters, and what that effect does besides giving it its copiable values
    /// (`Entering::enter_as_copy_of`). None where none was applied: its own characteristics, or those its maker gave it (a token
    /// copy's, a prototyped spell's). A card never reads or sets it: whether its own effect made a copy is what
    /// `cantrip_mechanics::copy::enter_as_copy_and` answers.
    pub copied: Option<CopyMade>,
    /// It enters prepared (CR 723.3a).
    pub prepared: bool,
    /// The color or type chosen as it enters (CR 614.12), kept on the permanent.
    pub chosen_color: Option<Color>,
    pub chosen_subtype: Option<Subtype>,
    /// Two ordered subtypes chosen as it enters (CR 614.12a, 607.2d).
    pub chosen_subtype_pair: Option<[Subtype; 2]>,
    /// The player chosen as it enters (CR 614.12a): True-Name Nemesis.
    pub chosen_player: Option<PlayerId>,
    /// The card name chosen as it enters (CR 614.12a).
    pub chosen_card: Option<CardId>,
    /// One of the words its text offers to choose between, chosen as it enters (CR 614.12a, 607.2f): Gollum, Riddle
    /// Master's odd or even, a Siege's "Khans or Dragons" (`cantrip_mechanics::choose::option_as_enters`), or a card type
    /// (CR 607.2d, `cantrip_mechanics::choose::chosen_card_type`).
    pub chosen_option: Option<ChosenOption>,
    /// The number chosen as this permanent enters (CR 614.12a, 607.2d).
    pub chosen_number: Option<u32>,
    /// The object chosen as it enters (CR 614.12a, 607.2d): Dauntless Bodyguard's "another creature you control"
    /// (`cantrip_mechanics::choose::object_as_enters`).
    pub chosen_object: Option<ObjectId>,
    /// "As this permanent enters, you get an emblem with ..." (CR 614.12, 114.2): the emblem its controller gets as it arrives
    /// (`cantrip_mechanics::tokens::emblem_as_enters`), under the player it enters under, naming the permanent as the new
    /// object it is by then (CR 400.7; `Query::made_by`). Made by the engine as it arrives, so an entry sent elsewhere makes
    /// none (`instead`, CR 614.1a), and `object`, what it is still leaving from, is never the name kept. Tibalt, Cosmic Impostor.
    pub emblem: Option<CardId>,
    /// It enters attached to this permanent (CR 303.4f): an Aura entering from the stack, or choosing its host as it
    /// is put onto the battlefield (CR 303.4g).
    pub attach: Option<ObjectId>,
    /// It enters enchanting this player (CR 303.4f): an Aura with "enchant player" entering from the stack.
    pub attach_player: Option<PlayerId>,
    /// The X the spell it was cast as announced (CR 107.3m), which "enters with X counters" reads.
    pub x: u32,
    /// It enters with its back face up (CR 712.11a): its entering replacements and loyalty are the back face's.
    pub transformed: bool,
    /// The player chosen to protect a battle as it enters (CR 310.9a, 310.12a), by `prepare_entry`.
    pub protector: Option<PlayerId>,
    /// The number a Saga with read ahead chose as it enters (CR 702.155b, 715.3b), by `prepare_entry`: it enters with that
    /// many lore counters, in place of the one a Saga without read ahead enters with (CR 715.3a).
    pub read_ahead: Option<u8>,
    /// It gains haste as it enters, by an instance of riot whose controller chose haste or whose +1/+1 counter can't be put
    /// on it (CR 702.136a), as that instance applied among its entry replacements (`apply_riot`): an effect from then on for as long as it is that object, which the riot
    /// ability later lost or the permanent that granted it gone does not end (Rhythm of the Wild's ruling).
    pub riot_haste: bool,
    /// It does not enter: it goes to this zone instead (CR 614.12, 614.1a), as Mox Diamond's replacement sends it to the graveyard
    /// when its controller does not discard a land.
    pub instead: Option<Zone>,
    /// What the effect putting it onto the battlefield says it is as it enters (CR 614.12, 613.1): `Game::put_onto_battlefield_as`.
    pub becomes: Option<Becomes>,
    /// Its own "enters tapped / enters with / as it enters" replacements still to apply (`CardDef::enters` of the text it
    /// enters with: its face's, or that of what it enters as a copy of, CR 707.9a - one text, never both), set by the engine
    /// as it prepares the entry and applied by it among the other replacement effects that modify how it enters, in the
    /// order its controller chooses (CR 614.12, 616.1). Emptied as it applies; a card never reads or sets it.
    pub own: Option<CardId>,
    /// It is melding with this card, its counterpart (CR 701.42a, 713.6): the two enter as one permanent, with only the
    /// characteristics of their combined back face (CR 713.5c), which it enters as (`copy`). Set by the meld verb alone.
    pub melded: Option<ObjectId>,
    /// The "it enters with ... counters on it if it's a ..." of the effect putting it onto the battlefield
    /// (`Game::put_onto_battlefield_with_counters_if`), a replacement effect (CR 614.1c) the engine applies among the others
    /// that modify how it enters, in the order its controller chooses (CR 616.1), judged on it as it would exist then
    /// (CR 614.12). Emptied as it applies; a card never reads or sets it.
    pub counters_if: Option<CountersIf>,
}

impl Entering {
    /// `object` about to enter under `controller` with nothing more said of it. What the effect putting it there says of how it
    /// enters is set over this, so the fields are written out once.
    pub fn new(object: ObjectId, controller: PlayerId) -> Entering {
        Entering {
            object,
            controller,
            tapped: false,
            counters: [0; CounterKind::COUNT],
            copy: None,
            copy_counters: [0; CounterKind::COUNT],
            copied: None,
            prepared: false,
            chosen_color: None,
            chosen_subtype: None,
            chosen_subtype_pair: None,
            chosen_player: None,
            chosen_card: None,
            chosen_option: None,
            chosen_number: None,
            chosen_object: None,
            emblem: None,
            attach: None,
            attach_player: None,
            x: 0,
            transformed: false,
            protector: None,
            read_ahead: None,
            riot_haste: false,
            instead: None,
            becomes: None,
            own: None,
            melded: None,
            counters_if: None,
        }
    }

    /// Has it enter as a copy of `original` (CR 707.5), with the copiable `values` the copy effect gives it - the original's, as its
    /// exceptions change them (CR 707.9a-d) - and with what that effect does besides (`also`). Every copy replacement applies
    /// its copy through this (`cantrip_mechanics::copy::enter_as_copy_and` does): a later one takes the place of what an earlier
    /// one gave, its additional effect included (CR 707.9e, 707.9g).
    pub fn enter_as_copy_of(&mut self, original: ObjectId, values: Copiable, also: CopyAlso) {
        self.copy = Some(values);
        self.copied = Some(CopyMade { original, also });
    }
}

/// A copy effect applied to a permanent as it enters (`Entering::copied`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CopyMade {
    /// What it enters as a copy of: "that card" of `CopyAlso::when_you_do`.
    pub original: ObjectId,
    pub also: CopyAlso,
}

/// What a copy replacement does besides giving the permanent copiable values. If another copy effect is applied to the permanent
/// after it, none of this happens (CR 707.9e, 707.9g), so the card only says what it is and the engine does it once the last copy
/// effect has been applied: the counters then (`ops::prepare_entry`), the trigger as the permanent arrives. A sentence of
/// its own that is neither an exception nor a triggered ability ("If you do, it enters with ...": Dominion Saboteur) is part of
/// how the effect has it enter, which no later copy effect undoes, and is not given here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CopyAlso {
    /// "Except it enters with an additional [kind] counter on it if it's a [quality]" (CR 707.9e): judged on the permanent as it
    /// would exist as that copy (CR 707.9f, 614.12). Spark Double prints it.
    pub counters: Option<CountersIf>,
    /// "When you do, ..." (CR 603.11, 603.12, 707.9g): the linked ability, which triggers as the permanent enters, about what it
    /// copied (`StackItem::subject`). Superior Spider-Man prints it.
    pub when_you_do: Option<AbilityRef>,
}

impl CopyAlso {
    /// The copy effect gives copiable values and nothing more.
    pub const NONE: CopyAlso = CopyAlso { counters: None, when_you_do: None };
}

/// What an entering permanent is asked to be by `CountersIf`: "if it's a creature", "if it's a Spacecraft".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnteringIs {
    Type(CardType),
    Subtype(Subtype),
}

impl EnteringIs {
    /// Whether a permanent with these characteristics is it.
    pub fn of(self, chars: &Chars) -> bool {
        match self {
            EnteringIs::Type(t) => chars.is(t),
            EnteringIs::Subtype(s) => chars.has_subtype(s),
        }
    }
}

/// "It enters with `amount` additional [kind] counters on it if it's a [quality] and `amount` additional [kind] counters on it
/// if it's a [quality]" (CR 614.1c, 122.6): the replacement effect an effect that puts a permanent onto the battlefield makes
/// about it (`Game::put_onto_battlefield_with_counters_if`). Each part whose quality the permanent has gives it `amount`
/// counters of its kind. Chief Montgomery Scott ("X additional +1/+1 counters on it if it's a creature and X additional
/// charge counters on it if it's a Spacecraft"), What Must Be Done ("two additional +1/+1 counters on it if it's a
/// creature") and Semester's End ("an additional +1/+1 counter on it if it's a creature and an additional loyalty counter on
/// it if it's a planeswalker") print it. A copy effect's exception is one too (`CopyAlso::counters`: Spark Double).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CountersIf {
    pub amount: i32,
    pub parts: &'static [(CounterKind, EnteringIs)],
}

impl CountersIf {
    /// The counters it gives a permanent with these characteristics (CR 122.6): none where `amount` is not positive.
    pub fn counters(&self, chars: &Chars) -> [i32; CounterKind::COUNT] {
        let mut counters = [0; CounterKind::COUNT];
        if self.amount > 0 {
            for &(kind, is) in self.parts {
                if is.of(chars) {
                    counters[kind as usize] += self.amount;
                }
            }
        }
        counters
    }
}

/// What an effect that puts a card onto the battlefield says it is (CR 614.12: it enters as that, never as what it was;
/// CR 613.1d, 613.1f): "return it to the battlefield. It's an enchantment. (It's not a creature.)" (the Enduring cycle),
/// "It's an Aura enchantment with enchant Forest you control and '...'" (Old-Growth Troll; Harold and Bob, First Numens),
/// "It's an Aura enchantment with enchant creature you control and '...', and it loses all other abilities" (Bronzehide
/// Lion). Each part is a continuous effect on the permanent from the moment it enters, for as long as it is that object
/// (CR 611.2a, 400.7), applied in its layer at the effect's timestamp, in this order: types and subtypes (layer 4), then the abilities
/// it loses and gains (layer 6). Given by `Game::put_onto_battlefield_as`, which reads the lists below on the card of the
/// ability doing it (`StackItem::ability`), so a copy's ability gives what the card it copies prints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntersAs {
    /// "It's an [types]": exactly these card types (CR 205.1a), keeping the subtypes of those it still has
    /// (`EffectKind::SetTypes`). Not read with `aura`.
    pub types: Option<TypeSet>,
    /// "It's a [creature type] artifact creature": these card types gained, keeping every card type it has (CR 205.1b), after
    /// `types` (`EffectKind::AddTypes`). Brilliance Unleashed's Robot artifact creature is still the land or enchantment it was.
    pub adds_types: TypeSet,
    /// "(It loses all other types and subtypes.)" (CR 205.1a): every subtype of each of these card types it still has after
    /// `types`, gone (`EffectKind::LoseSubtypesOf`). Supper for Spiders' Food artifacts are artifacts with no other artifact type.
    pub loses_subtypes_of: &'static [CardType],
    /// "It's a [subtype] [types]": the subtypes it gains, after the ones it loses (`EffectKind::AddSubtype`). Not read with
    /// `aura`, whose one subtype is Aura.
    pub subtypes: &'static [Subtype],
    /// "It's an Aura enchantment ... with enchant [quality]": an enchantment alone whose one enchantment type is Aura (CR
    /// 205.1a, 303.4), with the enchant ability its effect's card describes (`CardDef::becomes_aura_enchant`,
    /// `EffectKind::Enchant`). Not cast, it chooses what it enchants as it enters, without targeting (CR 303.4f); with
    /// nothing it could enchant, it stays where it is (CR 303.4g).
    pub aura: bool,
    /// "and it loses all other abilities" (CR 613.1f): every ability it had, before it gains the ones below.
    pub loses_other_abilities: bool,
    /// The abilities it gains (CR 613.1f): indexes in its effect's card's `delayed` list (`EffectKind::AddAbility`). An index
    /// past that list names no ability and gives none.
    pub abilities: &'static [u8],
    /// "It's a 3/3 ... creature": its power and toughness (CR 613.4b, `EffectKind::SetPt`), set from the moment it enters.
    pub power_toughness: Option<(i32, i32)>,
    /// "It's a ... creature with flying": the keyword abilities it gains (CR 613.1f, `EffectKind::AddKeywords`).
    pub keywords: Keywords,
}

impl EntersAs {
    /// It enters as itself: nothing changed.
    pub const NONE: EntersAs = EntersAs {
        types: None,
        adds_types: TypeSet::of(&[]),
        loses_subtypes_of: &[],
        subtypes: &[],
        aura: false,
        loses_other_abilities: false,
        abilities: &[],
        power_toughness: None,
        keywords: Keywords::of(&[]),
    };
}

/// An `EntersAs` an effect gives a permanent as it enters (`Entering::becomes`): what it is, and the card whose ability says
/// so, whose `delayed` abilities and `becomes_aura_enchant` it gains.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Becomes {
    pub what: &'static EntersAs,
    pub card: CardId,
    /// The text of the ability putting it onto the battlefield, as it has it now (CR 612.1): a subtype it gives is read through it,
    /// so "a 1/1 Spirit" is an Elf once Spirit was changed to Elf.
    pub words: Words,
}

/// Where a spell countered by `Game::counter_to` goes instead of its owner's graveyard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CounterTo {
    Hand,
    LibraryTop,
    LibraryBottom,
    Exile,
}

/// Where cards put into their owners' libraries go (CR 401.4), for `Game::put_into_library`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryPlace {
    /// On top, the first of the cards given topmost.
    Top,
    /// On the bottom, the cards given in order, the last of them lowest.
    Bottom,
    /// On the bottom in a random order, drawn from the game's own random source (CR 401.4).
    BottomInRandomOrder,
    /// Into the library, which is then shuffled. The referenced owners' libraries are shuffled even when a referenced
    /// object has left its expected zone or a replacement prevents it from arriving (CR 701.24c).
    ShuffledIn,
    /// This many cards down from the top (0 is the top): "second from the top" is `FromTop(1)`. The cards given go in
    /// order, the first highest.
    FromTop(usize),
}

/// The layers and sublayers a static ability's effect applies in (CR 613.1, 613.4), in order. Copy effects (layer 1)
/// are the object's copiable values; control (2) is the object's controller itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    /// Layer 2: control-changing effects (CR 613.1b). A static ability of this layer (`control_changing`) gives its
    /// source's controller control of what it affects; it changes no characteristic, so the layers that work out
    /// characteristics pass it by, and the core settles each permanent's controller from it and the resolved
    /// control-changing effects in timestamp order (CR 613.7).
    Control,
    /// Layer 3: text-changing effects (CR 612), on the type line here; card code reads its rules text's words through
    /// `Query::words`.
    Text,
    /// Layer 4: card types, subtypes, supertypes.
    Type,
    /// Layer 5: colors.
    Color,
    /// Layer 6: abilities, keywords, protection, attack requirements.
    Ability,
    /// Layer 7a: characteristic-defining abilities that define power and toughness (CR 604.3).
    PtDefine,
    /// Layer 7b: power and toughness set to a value.
    PtSet,
    /// Layer 7c: power and toughness modified, counters included.
    PtModify,
    /// Layer 7d: power and toughness switched (CR 613.4d), after everything that sets or modifies them.
    PtSwitch,
    /// Past every layer: the finished characteristics.
    End,
}

/// What a static ability's functions may read while the layers are being applied: the state, the event history, and
/// other objects' characteristics as the layers before the one being applied leave them. Reading only earlier layers keeps
/// one function finite; the order effects apply in, dependencies included (CR 613.8), is the layer pass's
/// (`cantrip_rules::layers`), not the function's.
pub trait LayerQuery {
    fn state(&self) -> &GameState;
    fn cards(&self) -> &CardTable;
    /// Every event since the game began (`crate::history`): what a static ability's condition about the past asks, "as
    /// long as you've lost life this turn" (CR 611.3a: its effect is not locked in, so the layers ask it again whenever
    /// characteristics are computed, and the answer follows each event as it is recorded and each turn as it begins).
    fn history(&self) -> History<'_>;
    /// An ability `source` has from the text it has now, as linked abilities know it (CR 607.1; `Query::linked_to`): what
    /// a static ability of that text asks `exiled_with` for.
    fn linked_to(&self, source: ObjectId) -> Linked {
        self.cards().linked_to(self.state(), source)
    }
    /// The definition the static ability being asked of `source` is printed on (CR 607.1): the one `source` has now
    /// (`CardTable::current`), or - for an ability of one of a merged permanent's other components (CR 702.140e) - that
    /// component's card. What "the card's delayed ability" a static ability gives is named by.
    fn text_of(&self, source: ObjectId) -> CardId {
        self.cards().current(self.state().obj(source))
    }
    /// The ability that made the emblem `emblem` (`Query::made_by`).
    fn made_by(&self, emblem: ObjectId) -> Option<Linked> {
        self.state().made_by(emblem)
    }
    /// The cards in exile exiled by `by` (CR 607.2a; `Query::exiled_with`), in exile order.
    fn exiled_with(&self, by: Linked) -> Vec<ObjectId> {
        let s = self.state();
        s.seats().flat_map(|p| s.zone(Zone::exile(p)).iter().copied()).filter(|&id| s.obj(id).exiled.is_some_and(|l| l.is_by_in(s, by))).collect()
    }
    /// Another object's characteristics, through the layers before the one being applied.
    fn chars(&self, id: ObjectId) -> Chars;
    /// Another object's characteristics with its own characteristic-defining abilities of power and toughness applied too
    /// (layer 7a): what a characteristic-defining ability that reads the power of other objects needs, since those abilities
    /// apply first (CR 613.8a dependency). Mastercraft Raptor and Wretched Bonemass read the cards used to craft them, a
    /// Tarmogoyf among them counting as it is in exile (their rulings). Only for an object that is not the one being
    /// computed and whose own abilities do not read it back.
    fn chars_with_defined_pt(&self, id: ObjectId) -> Chars;
    /// An object's mana value (CR 202.3) from `so_far`, its characteristics as the layers have them now: its mana cost is
    /// settled with its copiable values (CR 613.2c), so this is what `Query::mana_value` gives, without asking for the
    /// characteristics still being worked out. What "its mana value" reads in a static ability's effect (Opalescence).
    fn mana_value(&self, id: ObjectId, so_far: &Chars) -> u32 {
        crate::mana_value_of(&|card| self.cards().get(card), self.state(), id, so_far)
    }
    /// The words an object's text has now (CR 612): what a static ability names, read through its source's words.
    fn words(&self, id: ObjectId) -> Words {
        crate::words(self.cards(), self.state(), id)
    }
    /// Who controls an object as the layers stand (CR 613.1b): in layer 2, as the control-changing effects applied so far
    /// leave it - what a control-changing ability whose reach depends on control reads ("each creature an opponent
    /// controls") - and after it, the controller the state holds, which layer 2 settled.
    fn controller(&self, id: ObjectId) -> PlayerId {
        self.state().obj(id).controller
    }
    /// The creature `id` is paired with (CR 702.95b), if any (`Query::paired_with`): what "as long as this creature is
    /// paired with another creature" asks.
    fn paired_with(&self, id: ObjectId) -> Option<ObjectId> {
        self.state().paired_with(id)
    }
}

/// Whether a static ability applies to `affected`, given what the earlier layers made it (`so_far`).
pub type StaticAffects = fn(&dyn LayerQuery, ObjectId, ObjectId, &Chars) -> bool;

/// A static ability's effect on one affected object's characteristics.
///
/// The contract of every `apply` and `apply_each`: the `Chars` it is given is only written, and read only to guard (a land's
/// subtypes set only if it is a land, `Chars::set_land_subtypes`; an ability given only if not there yet). A value the
/// effect works out from its own object - "+X/+0, where X is its power", "its mana value" - is read through the view
/// (`LayerQuery::chars`, `LayerQuery::mana_value`), as the layer stands. The dependency system judges what an effect
/// does on the object as it is (CR 613.8a, 613.9), and only a read through the view shows it what changed it; a value
/// taken from `Chars` would hide the dependency. `CANTRIP_VERIFY` checks the contract (`layers::takes_from_its_object`).
pub type StaticApply = fn(&dyn LayerQuery, ObjectId, &mut Chars);

/// A static ability's effect on one affected object's characteristics that reads that object (`StaticDef::apply_each`):
/// the view, the source, the affected object, and its characteristics so far. The contract of `StaticApply` holds.
pub type StaticApplyEach = fn(&dyn LayerQuery, ObjectId, ObjectId, &mut Chars);

/// A static ability (CR 604) that generates a continuous effect on characteristics (CR 611.3, 613): "lands are
/// Swamps", "all cards are blue", "other Elves get +1/+1". It applies while its source is on the battlefield, to
/// every object `affects` accepts: permanents, or objects anywhere with `everywhere` (CR 611.3a). A
/// characteristic-defining ability (`own`, CR 604.3) applies only to its own object, and in every zone.
#[derive(Clone, Copy)]
pub struct StaticDef {
    pub text: &'static str,
    pub layer: Layer,
    pub affects: StaticAffects,
    pub apply: StaticApply,
    /// In place of `apply`, an effect that differs from object to object by what each is ("has base power and base
    /// toughness each equal to its mana value": Opalescence, March of the Machines): it is told the affected object
    /// (`static_ability_for_each`).
    pub apply_each: Option<StaticApplyEach>,
    pub everywhere: bool,
    pub own: bool,
    /// The zone its source functions from (CR 113.6b): the battlefield, the graveyard for Anger's kind, or exile for
    /// cipher's (CR 702.99a).
    pub from: ZoneKind,
    /// For a characteristic-defining ability of power and toughness printed as stars: what the stars are worth once the
    /// ability is lost (CR 208.2a, 208.5, 613.1f), as `*/1+*` is 0/1. The card's printed power and toughness stay unset.
    pub lost_pt: Option<(i32, i32)>,
    /// It makes what it affects lose all abilities (CR 613.1f, layer 6): `loses_all_abilities`. The layers read it to
    /// know which objects have lost their printed abilities to a static ability, so that every rule judged by the
    /// abilities a card prints (static abilities of layer 6 on, cost changes, replacement effects, play rules, trigger
    /// rules) agrees with what layer 6 did (`Query::lost_all_abilities`).
    pub loses_all: bool,
    /// It is a later part of the same effect as the static ability before it in the card's list (CR 613.6): one
    /// ability that applies in several layers ("each other non-Aura enchantment is a creature ... and has base power and
    /// base toughness each equal to its mana value", layers 4 and 7b) is written as one `StaticDef` per layer, the first
    /// part as itself and each later one marked `continues()`. A later part applies to the same set of objects the first
    /// part applied to as the object's characteristics were worked out, whatever its own `affects` would say by then, and
    /// it goes on applying though its source loses its abilities in a layer between them (`layers.rs`).
    pub continues: bool,
    /// The effect, including its later `continues` parts, lasts through cleanup after this source leaves.
    /// Its affected set remains dynamic (CR 611.3a); this does not retain unrelated abilities of the source.
    pub lingers_until_end_of_turn: bool,
    /// It sets the land subtypes of what it affects (CR 305.7, layer 4): `sets_land_subtypes`. The layers read it to know
    /// which lands have lost the abilities of their rules text, from layer 4 on, so that their static abilities from layer
    /// 4 on (CR 613.8a: they depend on it), replacement effects, cost changes and other printed rules agree with it.
    pub sets_land_subtypes: bool,
    /// It can give what it affects the World supertype (CR 205.4f, layer 4): `makes_world()`. Only while a World is on the
    /// battlefield, or a permanent with such an ability is, does the engine keep the World intervals (`world::sync`, CR
    /// 704.5k); the layers refuse, in debug builds, a static ability that makes something a World without saying so, and
    /// the card table one that functions elsewhere than on the battlefield.
    pub makes_world: bool,
}

fn affects_nothing(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, _: &Chars) -> bool {
    false
}

fn apply_nothing(_: &dyn LayerQuery, _: ObjectId, _: &mut Chars) {}

impl StaticDef {
    pub const BLANK: StaticDef =
        StaticDef {
            text: "",
            layer: Layer::Ability,
            affects: affects_nothing,
            apply: apply_nothing,
            apply_each: None,
            everywhere: false,
            own: false,
            from: ZoneKind::Battlefield,
            lost_pt: None,
            loses_all: false,
            continues: false,
            lingers_until_end_of_turn: false,
            sets_land_subtypes: false,
            makes_world: false,
        };
}

/// What a cost is being worked out for (CR 601.2f): a spell about to be cast, or an ability about to be activated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Costed {
    /// The card that is being cast.
    Spell(ObjectId),
    /// The permanent (or card) whose ability is being activated, which of its abilities, and that ability as linked abilities
    /// know it where an effect gave it the object (`Asker::by`, CR 607.5). A mana ability too (CR 605.3, 602.2b).
    Ability(ObjectId, AbilityRef, Option<Linked>),
    /// An ability granted to a player, with its granting effect as it was when activation began.
    PlayerAbility(PlayerId, AbilityRef, ContinuousEffect),
    /// The object a special action with a cost is taken for (CR 116.2), and the ability-shaped entry that is the action:
    /// plotting a card (CR 116.2k, 702.170a: "plotting cards from your hand costs {2} less"), suspending, foretelling,
    /// turning a face-down permanent face up, unlocking a door. A special action is not an activated ability (CR 116.1), so
    /// what changes the cost of activating abilities does not apply to it; only a change that names it does.
    SpecialAction(ObjectId, AbilityRef),
}

/// What a cost change does to a cost (CR 601.2f, 118.7, 118.8): mana it adds, an amount of mana it takes off, and life it
/// adds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CostDelta {
    /// The mana added (CR 601.2f): "costs {1} more" is generic mana, "black spells you cast cost {B} more" (Derelor, Andradite
    /// Leech) a colored symbol. An increase is not X's (`ManaCost::add_generic`), and `x` is not read.
    pub more: ManaCost,
    /// Life added as an additional cost (CR 118.8, 601.2f): "spells your opponents cast that target this creature cost an
    /// additional 3 life to cast" (Terror of the Peaks). Part of the total cost once the targets are announced, paid with
    /// the rest of it (CR 601.2h), and payable only by a player whose life total is at least the whole of the life the total
    /// cost asks (CR 119.4, 118.3): a cast that cannot pay it is taken back.
    pub life: u8,
    /// The amount of mana the cost is reduced by (CR 118.7). Its generic part reduces only the generic part of the cost
    /// (118.7a); each colored or colorless symbol reduces mana of its own type, and whatever of it the cost does not have
    /// reduces generic mana instead (118.7b-d); a Phyrexian symbol reduces mana of its color (118.7f). `x` is not read
    /// (X is 0 in any mana cost not on the stack, CR 107.3). A hybrid symbol is split by the payer as the reduction is
    /// applied (118.7e: `Label::ReduceAs`), after any hybrid symbol of the cost it could meet is announced (601.2b:
    /// `Label::PayHybridAs`).
    pub less: ManaCost,
    /// Colored mana taken off that "reduces only the amount of colored mana you pay" (Morophon, the Boundless; Bard Class,
    /// Edgewalker, Ragemonger; "reduces only the amount of blue mana you pay", the Defiler cycle), by color, W U B R G: up to
    /// that many of each color's mana of the total cost, and never generic mana - the wording sets aside CR 118.7b-c, so
    /// what the cost has too little of that color for is not taken off anything (Bard Class's ruling: {2}{G} costs {2}).
    /// A symbol of the cost the player announces as that color (CR 601.2b: a hybrid {W/U} as {W}, a {2/W} as {W}, a {W/P}
    /// paid with mana) is that color's mana in the total cost and is taken off (Morophon's ruling: {2}{W/U}{W/U} announced as
    /// {2}{W}{U} costs {2}). Applied with the other reductions, after every increase (CR 601.2f), and before the reductions
    /// that may take generic mana instead, the order of reductions that leaves the player the least to pay.
    pub less_colored: [u32; 5],
    /// The least mana the total cost comes to (CR 601.2f: "once the total cost is determined, any effects that directly
    /// affect the total cost are applied"): "each spell that would cost less than three mana to cast costs three mana to
    /// cast" (Trinisphere). Applied after every increase and every reduction, by generic mana making up the difference, the
    /// greatest of them where several apply; 0 for none. It changes no mana cost, so no mana value (CR 202.3).
    pub at_least: u8,
    /// Generic mana taken off "but never to less than one mana" (CR 601.2f, 118.7): "activated abilities of artifacts you
    /// control cost {1} less to activate. This effect can't reduce the mana in that cost to less than one mana" (Forensic
    /// Gadgeteer, Zirda, the Dawnwaker). Applied to the cost every other increase and reduction has left, together, and
    /// leaving at least one mana where there was any; 0 for none.
    pub less_to_one: u32,
}

impl CostDelta {
    /// No change.
    pub const NONE: CostDelta = CostDelta { more: ManaCost::ZERO, less: ManaCost::ZERO, less_colored: [0; 5], life: 0, at_least: 0, less_to_one: 0 };

    /// "Costs {n} more": `n` generic mana added.
    pub const fn more(n: u32) -> CostDelta {
        CostDelta { more: ManaCost { generic: n, ..ManaCost::ZERO }, ..CostDelta::NONE }
    }

    /// "Costs {B} more": an amount of mana added that may be colored (CR 601.2f).
    pub const fn more_mana(mana: ManaCost) -> CostDelta {
        CostDelta { more: mana, ..CostDelta::NONE }
    }

    /// "Costs an additional n life" (CR 118.8, 601.2f).
    pub const fn life(n: u8) -> CostDelta {
        CostDelta { life: n, ..CostDelta::NONE }
    }

    /// "Costs {n} less": `n` generic mana off (CR 118.7a).
    pub const fn less(n: u32) -> CostDelta {
        CostDelta { less: ManaCost { generic: n, ..ManaCost::ZERO }, ..CostDelta::NONE }
    }

    /// "Costs {W}{W} less", or "reduced by its mana cost": an amount of mana that may be colored (CR 118.7b-d, f).
    pub const fn less_mana(mana: ManaCost) -> CostDelta {
        CostDelta { less: mana, ..CostDelta::NONE }
    }

    /// "Costs {W}{U}{B}{R}{G} less to cast. This effect reduces only the amount of colored mana you pay" (`less_colored`):
    /// the colored symbols of `mana`, W U B R G; anything else in it is not read.
    pub const fn less_colored_only(mana: ManaCost) -> CostDelta {
        let s = mana.symbols;
        CostDelta { less_colored: [s[0], s[1], s[2], s[3], s[4]], ..CostDelta::NONE }
    }

    /// "Costs {n} less ... can't reduce the mana in that cost to less than one mana" (`less_to_one`).
    pub const fn less_to_one(n: u32) -> CostDelta {
        CostDelta { less_to_one: n, ..CostDelta::NONE }
    }

    /// "Costs [n] mana to cast" where it would cost less: the total cost's least mana (CR 601.2f, `at_least`).
    pub const fn at_least(n: u8) -> CostDelta {
        CostDelta { at_least: n, ..CostDelta::NONE }
    }
}

/// A static ability that changes what something costs (CR 601.2f, 118.7): what it does to the cost of `costed` when
/// `player` pays, by the permanent `source` that has it (`CostDelta::NONE` when it does not apply). Every increase is
/// applied first, then every reduction, and no part of the cost goes below zero (CR 601.2f); then what sets the least the
/// total may come to (`CostDelta::at_least`).
///
/// `targets` are the targets announced for it, in slot order: the total cost is determined after the targets are
/// chosen (CR 601.2c, 601.2f, 602.2b), so "equip abilities you activate that target this creature cost {2} less" and
/// "costs {1} less for each color of the creature it targets" read them. Once determined the cost is locked in, so what
/// happens to a target afterwards changes nothing. When a cost is judged before anything is announced (whether an action
/// is worth offering), they are the candidate target the action would be announced with, or empty when its targets are
/// chosen later; a change that depends on them then does not apply.
pub type CostChange = fn(&dyn Query, ObjectId, PlayerId, Costed, &[Target]) -> CostDelta;

/// An activated ability's own cost change (`ActivatedDef::cost_change`), asked as that ability: `asker` is its object and the
/// player activating it, as the ability it is (`Asker::by`, CR 607.5); otherwise as `CostChange`.
pub type AbilityCostChange = fn(&dyn Query, &Asker, Costed, &[Target]) -> CostDelta;

/// The value of the X in an activated ability's activation cost where the ability's text defines it (CR 107.3c, by way of
/// 602.2b): "X is the number of cards in an opponent's hand" (Bargaining Table), "X is twice the mana value of that spell"
/// (Reflecting Mirror), "X is the mana value of the exiled card" (Soul Foundry). Its controller announces no X (CR 107.3a
/// is for an X the text leaves undefined): X is read from the game as the total cost is determined, once the targets are
/// announced (CR 601.2f), asked as the ability (`asker` names its source and the player activating it) with `targets` the
/// ones announced. That value is what its cost is paid with, kept as the ability's `StackItem::x`; an effect that reads X
/// reads the definition again as it resolves, since the value may change while the ability is on the stack (CR 107.3c).
pub type DefinedX = fn(&dyn Query, &Asker, &[Target]) -> u32;

/// A static ability that applies an additional cost of permanents to a spell or ability (CR 118.8, 601.2f): "spells cost an
/// additional 'Sacrifice a Swamp' to cast for each black mana symbol in their mana costs" (Drought), "activated abilities of
/// nontoken Rebels cost an additional 'Sacrifice a land' to activate" (Brutal Suppression). What it adds to the total cost
/// of `costed` when `player` pays, by the permanent `source` that has it (`None` when it adds nothing): determined with the
/// rest of the total cost once the targets are announced, and paid with it (CR 601.2f-h), separately from every other part
/// of the cost - its permanents are chosen as it is paid, by its own filter. The filter is asked as `source`'s (its `Asker`
/// names `source` and the payer), so it reads the words of `source`'s text (CR 612). The mana and life a static ability
/// adds are `CostDelta`'s.
pub type CostAddition = fn(&dyn Query, ObjectId, PlayerId, Costed) -> Option<PermanentCost>;

/// A cost change a resolving spell or ability makes for a duration (CR 611.2a/c, 601.2f): "artifact spells you cast this
/// turn cost {1} less to cast" (Armor Wars), "artifact, instant, and sorcery spells you cast this turn cost {2} less"
/// (Urza, Planeswalker), "spells they cast this turn cost {2} more" (Academy Loremaster). The effect
/// (`EffectKind::SpellCostChange`) names the player whose spells it changes, and lasts whether or not its source is still on
/// the battlefield; `cantrip_mechanics::costs::spells_this_turn` makes one. A card lists these in its `lasting_cost_changes`.
#[derive(Clone, Copy)]
pub struct LastingCostChange {
    /// What it does, in its own words about the player it changes the spells of ("Artifact spells you cast this turn cost
    /// {1} less to cast."): shown beside that player's life total while it lasts.
    pub text: &'static str,
    /// What it does to the total cost of `costed`, a spell of the effect's player (the core asks it of no one else's, and of
    /// no ability): a `CostChange` whose `source` is the effect's source, which may have left the battlefield, so it is
    /// never asked who controls it.
    pub change: CostChange,
    /// "The next [kind of] spell you cast this turn ..." (CR 611.2a, 601.2f): the effect works on, and is used up by, the first
    /// spell of the effect's player this answers true for - asked of the spell, read as it would be on the stack - and on no
    /// other (Don & Raph, Hard Science's "the next noncreature spell you cast this turn has affinity for artifacts"). A spell
    /// it answers false for neither changes nor uses it up. `None` is every spell of the turn (Armor Wars).
    pub next: Option<fn(&dyn Query, ObjectId) -> bool>,
}

/// A static ability that gives spells a way of paying their total cost besides mana (CR 601.2f-h): "noncreature spells you
/// cast have improvise" (Ironheart, Clever Champion; Inspiring Statuary's nonartifact spells), "artifact spells you cast have
/// convoke" (Chief Engineer; Dazzling Theater, Eirdu and Caetus's creature or noncreature spells), "spells you cast have
/// delve" (Teval, Arbiter of Virtue). What it gives the spell `spell` that `caster` is casting, by the permanent `source`
/// that has it (`PayWith::NONE` when it gives nothing). The spell has the keyword while it is cast (CR 702.51a, 702.66a,
/// 702.126a), read with its characteristics as a spell; judged before it is cast, `spell` is the card about to be, with
/// those of the face it would be cast as.
pub type PayWithGrant = fn(&dyn Query, ObjectId, PlayerId, ObjectId) -> PayWith;

/// A static ability that lets a player pay a cost of mana rather than an activated ability's activation cost (CR 118.9,
/// 602.2b: the activation cost is an ability's analog of a spell's mana cost), by the permanent `source` that has it: the
/// cost they may pay instead for `activator` activating the ability `def` of `permanent`, or none. It is paid rather than
/// the whole activation cost, its parts other than mana and any choice among ways of paying it (`ActivatedDef::cost_choice`)
/// included: "You may pay {0} rather than pay the equip cost of the first equip ability you activate during each of your
/// turns" (Forge Anew) leaves Dissection Tools' "Equip—Sacrifice a creature" unpaid. Each one that applies is an
/// activation of its own (`ActionOption::paid_by`).
pub type AbilityAlternative = fn(&dyn Query, &Asker, PlayerId, ObjectId, &ActivatedDef) -> Option<ManaCost>;

/// A mana ability's effect: it resolves at once, never on the stack (CR 605.3). The color is the one chosen for an
/// ability that adds mana of any one color.
pub type ManaEffect = fn(&mut dyn Game, &Asker, Option<Color>) -> Result<(), Suspend>;


/// Whether an ability may be activated or a way of casting taken at all, beyond its cost and timing.
pub type Condition = fn(&dyn Query, &Asker) -> bool;

/// Whether a permanent may be sacrificed to pay a cost.
pub type ObjectFilter = fn(&dyn Query, &Asker, ObjectId) -> bool;

/// One discard instruction of a cost (CR 701.9): this many cards from the hand, only cards that pass the filter - a cost
/// that specifies a characteristic of them ("discard a land card", CR 701.9c) - or any cards without one ("discard a card").
pub type DiscardPart = (u32, Option<ObjectFilter>);

/// The discards a cost asks (CR 701.9), each instruction with its own filter: retrace's "discard a land card" (CR 702.81a)
/// and escalate's "discard a card" (CR 702.120a) paid together are a land card and any other card, not two land cards. The
/// instructions that take any card add up into one; each that names a characteristic is kept apart. A cast merges at most six
/// sources of cost (its own additional cost, a permission's, an additional cost chosen, an optional cost, escalate's and
/// the one its targets define), and no printed cost has two discard instructions, so six parts hold every cost play can
/// make; one more is beyond practical scale (docs/known-issues.md), and leaves the cost unpayable rather than wrong.
#[derive(Clone, Copy, Debug)]
pub struct Discards {
    parts: [Option<DiscardPart>; Discards::PARTS],
}

/// A card no discard can take: what a cost with more discard instructions than `Discards` holds asks for.
fn no_card(_: &dyn Query, _: &Asker, _: ObjectId) -> bool {
    false
}

impl Discards {
    pub const PARTS: usize = 6;
    pub const NONE: Discards = Discards { parts: [None; Discards::PARTS] };

    /// One instruction: "discard `n` cards" (no filter) or "discard `n` [kind] cards".
    pub const fn one(n: u32, filter: Option<ObjectFilter>) -> Discards {
        let mut d = Discards::NONE;
        d.parts[0] = Some((n, filter));
        d
    }

    pub const fn is_none(&self) -> bool {
        let mut i = 0;
        while i < Discards::PARTS {
            if self.parts[i].is_some() {
                return false;
            }
            i += 1;
        }
        true
    }

    /// Every instruction, those that name a characteristic first and the one of any cards last: what a payer chooses in
    /// turn, each from the cards the ones before left.
    pub fn parts(&self) -> impl Iterator<Item = DiscardPart> + '_ {
        let named = self.parts.iter().flatten().filter(|p| p.1.is_some());
        named.chain(self.parts.iter().flatten().filter(|p| p.1.is_none())).copied()
    }

    /// How many cards in all.
    pub fn count(&self) -> u32 {
        self.parts.iter().flatten().map(|p| p.0).sum()
    }

    /// Both together (`Cost::and`): the instructions of any cards add up, the others are kept apart.
    pub const fn and(self, other: Discards) -> Discards {
        let mut d = self;
        let mut i = 0;
        while i < Discards::PARTS {
            if let Some(part) = other.parts[i] {
                d = d.with(part);
            }
            i += 1;
        }
        d
    }

    const fn with(mut self, part: DiscardPart) -> Discards {
        let mut i = 0;
        while i < Discards::PARTS {
            match self.parts[i] {
                Some((n, None)) if part.1.is_none() => {
                    self.parts[i] = Some((n + part.0, None));
                    return self;
                }
                None => {
                    self.parts[i] = Some(part);
                    return self;
                }
                _ => {}
            }
            i += 1;
        }
        // More instructions than a cost holds (beyond practical scale, above): a discard no hand can pay.
        self.parts[Discards::PARTS - 1] = Some((u8::MAX as u32, Some(no_card)));
        self
    }

    /// Each instruction `n` times over (`Cost::times`); none for 0.
    pub fn times(self, n: u32) -> Discards {
        if n == 0 {
            return Discards::NONE;
        }
        let mut d = self;
        for part in d.parts.iter_mut().flatten() {
            part.0 *= n;
        }
        d
    }
}

/// Who is doing something with what: the source and the player controlling it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asker {
    pub source: ObjectId,
    pub controller: PlayerId,
    /// The exact ability being asked, and which instance of it (CR 113.2c): the selected activated ability for its condition or
    /// mana callback; the triggered ability whose trigger event, intervening "if" or state is asked - the same ability its
    /// stack item carries (`StackItem::asked`), whichever card of a merged permanent or copy effect prints it (CR 702.140e,
    /// 707.2), which is no card the object's characteristics name; or the static ability that lets cards be cast or played, or
    /// gives a cost to cast them for, as an action by it names it (`Grant::ability`) - a play rule under a `PlayRule::While`
    /// for that condition. What "once each turn" asks the history of. None when asking as a spell, another static rule or a
    /// card's other hook.
    pub instance: Option<AbilityInstance>,
    /// The ability whose function is asked, as linked abilities know it (CR 607.1, 607.5), where an effect gave `source`
    /// that ability: what `Query::linked_to` of this asker answers, so the function reads only that ability's links (the
    /// choices it made, the cards it exiled). None for one of the text `source` has - its own or a copy effect's, every
    /// card's own hook (a cost change, a replacement effect, a play rule) - which `Query::text_linked` answers. Set by the
    /// engine as it asks a triggered or activated ability's functions, from how the object acquired the ability.
    pub by: Option<Linked>,
    /// The one doing it is a spell (CR 112.1) - `source` itself, being cast or on the stack - and not an ability of `source`
    /// (CR 113.1): what "can't be the target of [quality] spells" reads (CR 115.4, `TargetingRuleKind::Forbid`), and what
    /// tells a card cast from a hand or graveyard, judged as the spell it becomes (CR 601.2a), from an ability that
    /// functions there (channel, scavenge), and a spell from its own "when you cast" ability.
    pub spell: bool,
}

impl Asker {
    /// `source` and `controller` asking with the text `source` has (`by` none).
    pub const fn new(source: ObjectId, controller: PlayerId) -> Asker {
        Asker { instance: None, source, controller, by: None, spell: false }
    }

    /// The spell `source`, controlled by `controller`, asking (`spell`): being cast, or on the stack. This and `ability` are the
    /// only ways a payment's asker is made (`pay::Payment`), so that a part of a cost always knows whose it is.
    pub const fn spell(source: ObjectId, controller: PlayerId) -> Asker {
        Asker { instance: None, source, controller, by: None, spell: true }
    }

    /// The ability `instance` of `source`, controlled by `controller`, asking; `by` as linked abilities know it, where that
    /// differs from the text `source` has.
    pub const fn ability(source: ObjectId, controller: PlayerId, instance: AbilityInstance, by: Option<Linked>) -> Asker {
        Asker { instance: Some(instance), source, controller, by, spell: false }
    }

    /// Which spell or ability this is, as it targets (`TargetingForbid`, `Targeter`): a spell, the face of its card it is
    /// on the stack as (`CardTable::cast_as`: the half or Adventure cast, a bestowed Aura, the card a copy of a spell copies, CR 707.10,
    /// 709.3, 716.3) as `AbilityRef::spell`; an ability, the ability itself (`instance`), whatever object has it or had it.
    /// The engine names it on every asker it judges targets with; `None` for an ability asked without it (a card's own
    /// question of what its source could target).
    pub fn targeting(&self, cards: &CardTable, state: &GameState) -> Option<AbilityRef> {
        if self.spell {
            return Some(AbilityRef::spell(cards.cast_as(state.obj(self.source))));
        }
        self.instance.map(|i| i.ability)
    }
}

/// One target slot (CR 115.1).
#[derive(Clone, Copy)]
pub struct TargetSpec {
    pub min: u32,
    pub max: u32,
    pub filter: TargetFilter,
    /// What the slot is for, said to the player choosing it: "Spell or permanent to return to its owner's hand". Empty when the card's one slot says
    /// it all. "{player}" stands for the opponent whose slot it is (`EACH_OPPONENT`).
    pub label: &'static str,
    /// "If this spell was kicked, instead choose ..." (CR 702.33a, 601.2b-c) or "If this spell was bargained, ..." (CR
    /// 702.166a): the slot's smallest and largest number of targets when the spell was kicked or bargained (its optional
    /// additional cost paid), or the ability's source was kicked, in place of `min` and `max`. The cost is announced before the
    /// targets are chosen, so the slot is asked once it is known (`TargetSpec::when_paid`).
    pub if_paid: Option<(u32, u32)>,
    /// "If the gift was promised, instead choose ..." (CR 702.174a, 601.2b-c): the slot's smallest and largest number of
    /// targets when the spell's gift was promised, in place of `min` and `max`. The gift is announced before the targets
    /// are chosen (CR 702.174m), so the slot is asked once it is known (`TargetSpec::when_promised`).
    pub if_promised: Option<(u32, u32)>,
    /// The rule of the slot's targets together (CR 601.2c, 603.3d, 115.1): a set rule of `cantrip_mechanics::select`
    /// (`Part::is_set_rule`, which a choice of cards and a library search are judged by too, docs/engine-design.md "Selection
    /// rules") - "with total mana value X or less" (`select::total_mana_value_at_most`), "with different mana values"
    /// (`select::DIFFERENT_MANA_VALUES`), "with different names" (`select::DIFFERENT_NAMES`). A quality of each target alone
    /// ("with mana value X or less", "a creature card") is never here but in the slot's `filter`, which reads the X announced
    /// (`Query::announced_x`): as the spell or ability resolves a target that lost it is illegal alone (CR 608.2b), where a
    /// set the rule no longer allows makes every target of the slot illegal.
    ///
    /// The rule must allow a candidate for it to be added to the targets chosen and call them complete for them to be
    /// chosen; a part whose number is `COUNTED` reads the slot's count (the X announced, or what a reflexive ability was
    /// given, `Game::reflexive_trigger_counted`; `StackItem::counted`). A candidate the rule refuses by itself is no legal
    /// target, and a slot whose fewest targets no set the rule allows reaches has no legal choice (CR 601.2c). The targets
    /// are judged together as they are chosen, as they are changed or chosen anew (CR 115.7), and again as the spell or
    /// ability resolves (CR 608.2b): a set the rule no longer allows, a target that has left read as it last was, makes
    /// every target of the slot illegal (Nethroi, Apex of Death's and Run Away Together's rulings). The rule judges the
    /// objects among the targets; a player chosen for the slot is neither judged nor counted by it. `None` asks nothing.
    pub together: Option<Part>,
    /// "Target [thing] of an opponent's choice" (CR 601.7, 602.3): an opponent of the controller chooses the slot's
    /// targets, when its controller would (CR 601.2c by way of 602.2b) - the one the controller chooses where more than
    /// one could (CR 601.7a, 602.3a). The targets are the spell's or ability's all the same, judged as its controller's
    /// (CR 115.1), so the slot is never announced with the action (`targets_with_action`). The opponent is decided before
    /// the targets and kept with the spell or ability (`StackItem::opponent_choosing`): the slot's filter asks about them as
    /// `Query::slot_opponent`, as Preacher's "target creature of an opponent's choice they control" does. A spell's or an
    /// activated ability's slot (`TargetSpec::of_an_opponents_choice`).
    pub opponent_chooses: bool,
}

impl TargetSpec {
    /// The rule of the slot's targets together (`together`), with `counted` read for a number that is `COUNTED`.
    pub fn together_at(&self, counted: u32) -> Option<Part> {
        self.together.map(|p| {
            let mut p = p;
            if p.n == TargetSpec::COUNTED {
                p.n = counted;
            }
            p
        })
    }

    /// Whether the rule of its targets together reads the slot's count (`COUNTED`).
    pub fn together_counted(&self) -> bool {
        self.together.is_some_and(|p| p.n == TargetSpec::COUNTED)
    }

    /// The same slot with `label` as what it is for.
    pub const fn labelled(self, label: &'static str) -> TargetSpec {
        TargetSpec { label, ..self }
    }

    /// A bound of `COUNTED` is the X announced for the spell or ability, or else the number of times it was kicked:
    /// "X target lands" is `min` and `max` both `COUNTED`, "up to X targets" is `min` 0 and `max` `COUNTED`. For a
    /// reflexive triggered ability given a count (`Game::reflexive_trigger_counted`), it is that count: "up to that
    /// many target creatures" (CR 603.12). A triggered ability may read it instead from its trigger event's amount
    /// (`TriggeredDef::counted_by_amount`) or from the game as it is put on the stack (`TriggeredDef::counted_by`).
    pub const COUNTED: u32 = u32::MAX;

    /// "Any number of targets" (CR 115.1d): as many as there are legal ones to choose - no stack item holds fewer.
    pub const ANY_NUMBER: u32 = u32::MAX - 3;

    /// A `max` of this is "for each opponent, up to one target ...": the slot stands for one slot of its own for each
    /// opponent of the controller (CR 601.2c, 115.1), at most one target each, in seat order. It is not valid inside a mode (a modal slot reads a `max` above 1 as a range). The slot for an opponent
    /// is asked about `Query::slot_opponent` (as is the opponent who chooses a slot of an opponent's choice,
    /// `TargetSpec::opponent_chooses`), and an opponent who has left the game keeps their slot, with nothing to
    /// choose, so the others keep their places (CR 800.4a). Its `min` is 0.
    pub const EACH_OPPONENT: u32 = u32::MAX - 2;

    /// Whether a legal target must exist to announce at all (CR 601.2c): a counted slot may be of zero.
    pub const fn required(&self) -> bool {
        self.min > 0 && self.min != TargetSpec::COUNTED
    }

    /// The slot as it is chosen for a spell or source whose optional additional cost was paid `paid` times (a kicker's
    /// times kicked, or 1 for a bargain): with the bounds `if_paid` gives when it was (CR 702.33a, 702.166a, 601.2c),
    /// otherwise as printed.
    pub const fn when_paid(self, paid: u32) -> TargetSpec {
        match self.if_paid {
            Some((min, max)) if paid > 0 => TargetSpec { min, max, if_paid: None, ..self },
            _ => self,
        }
    }

    /// The slot as it is chosen for a spell whose gift was (`promised`) or was not promised: with the bounds `if_promised`
    /// gives when it was (CR 702.174a, 601.2c), otherwise as printed.
    pub const fn when_promised(self, promised: bool) -> TargetSpec {
        match self.if_promised {
            Some((min, max)) if promised => TargetSpec { min, max, if_promised: None, ..self },
            _ => self,
        }
    }

    /// Whether the slot is "any number of targets" (CR 115.1d).
    pub const fn is_any_number(&self) -> bool {
        self.min == 0 && self.max == TargetSpec::ANY_NUMBER
    }

    /// The slot's smallest and largest number of targets, with `counted` read for a bound that is `COUNTED`.
    pub fn bounds(&self, counted: u32) -> (u32, u32) {
        let of = |v: u32| if v == TargetSpec::COUNTED { counted } else { v };
        (of(self.min), of(self.max))
    }
}

/// A cost (CR 118).
#[derive(Clone, Copy)]
pub struct Cost {
    /// Independently identified, static component costs. Empty for an atomic cost.
    pub components: &'static [Cost],
    pub mana: ManaCost,
    /// A waterbend cost beside `mana` (CR 701.67a-b): "waterbend {5}" pays {5} as the rest of the cost's mana is paid, an untapped
    /// artifact or creature tapped for each generic mana of it, which no other mana of the cost may be paid with. Its {X} is
    /// announced with the spell's (CR 107.3a). Part of the total cost the spell or ability asks (`Cost::total_mana`).
    /// Spirit Water Revival's kicker is
    /// `Kicker::waterbend`; this is a cost that must be paid: Benevolent River Spirit, Waterbending Lesson, ward--waterbend.
    pub waterbend: ManaCost,
    /// Choose this many permanents you control that pass the filter, and sacrifice them, return them to their owners'
    /// hands or exile them (CR 601.2h, 118.3): chosen as the cost is chosen, moved as it is paid.
    pub permanents: Option<PermanentCost>,
    /// Pay this much life (CR 119.4): payable only with at least that much, and not at all while the payer can't lose life
    /// (CR 119.8).
    pub life: u32,
    /// Pay energy counters (CR 107.14, 118.3): Primal Prayers, Amped Raptor.
    pub energy: u32,
    /// Remove counters from among the permanents the payer controls that pass the filter (CR 118.3, 122.1), of any kinds or
    /// of one (`CountersAmong`). Which counters, from which permanents, is chosen as the cost is chosen (CR 601.2h), and
    /// they are removed as it is paid. Payable only while there are that many such counters among them.
    pub remove_counters_among: Option<CountersAmong>,
    /// Discard cards from your hand (CR 701.9), chosen as the cost is chosen: each instruction any cards ("discard a card"),
    /// or only cards that pass its filter ("discard a creature card"), a cost that specifies a characteristic of the cards
    /// discarded (CR 701.9c, `ZoneChange::pays_characteristic`).
    pub discard: Discards,
    /// Discard this many cards at random (CR 601.2h, 701.9b), after every nonrandom cost. Exact, never "as many as possible".
    /// Coral Helm, Draconian Cylix and Stormbind use one. Chosen by the core's journalled random-choice authority.
    pub discard_at_random: u32,
    /// Pay X life, X announced with the spell (CR 118.8, 601.2b): Toxic Deluge, Vicious Rivalry.
    pub pay_x_life: bool,
    /// Exile this many cards from your graveyard, other than the source (CR 702.138a escape, and "exile three cards
    /// from your graveyard"), chosen as the cost is chosen (CR 601.2h).
    pub exile_from_graveyard: u32,
    /// The cards `exile_from_graveyard` exiles must pass this filter: "Exile three creature cards from your graveyard"
    /// (Drivnod, Carnage Dominus). `None` takes any card.
    pub exile_from_graveyard_of: Option<ObjectFilter>,
    /// The cards `exile_from_graveyard` exiles come from a single graveyard, any player's, rather than the payer's own:
    /// "Exile two creature cards from a single graveyard" (Night Soil), "Exile a Fungus card from a graveyard" (Thelon of
    /// Havenwood). Which graveyard is chosen with the cards, as the cost is chosen (CR 601.2h by way of 602.2b); payable
    /// only while one graveyard holds that many such cards (CR 118.3).
    pub exile_from_a_graveyard: bool,
    /// Emerge (CR 702.119a): the mana in this cost comes down by the mana value of the permanents it sacrifices
    /// (`permanents`), a cost reduction that takes generic mana only (CR 118.7).
    pub emerge: bool,
    /// Exile this many cards from your hand that pass the filter, other than the source (CR 118.9: "exile a red card from
    /// your hand"), chosen as the cost is chosen.
    pub exile_from_hand: Option<(u32, ObjectFilter)>,
    /// "As an additional cost to cast this spell, you may exile any number of [white] cards from your hand. This spell costs
    /// {2} less to cast for each card exiled this way" (`ExileFromHandForLess`): a spell's additional cost only.
    pub exile_from_hand_for_less: Option<ExileFromHandForLess>,
    /// The `permanents` are tapped instead of sacrificed or returned (CR 118.3, 701.26): "Tap an untapped creature you
    /// control", chosen as the cost is chosen and tapped as it is paid. It is not the {T} symbol (CR 107.5), so a
    /// summoning-sick creature, or the source itself, may be tapped for it.
    pub tap_permanents: bool,

    /// "Reveal the creature type you chose" (CR 118.3, 701.20a): the creature type this permanent's ability chose in secret
    /// (`Game::remember_secret_subtype`), shown to all as the ability is put on the stack. Payable only by the player who chose
    /// it, and only while the permanent is the one that chose it. Kept on the ability (`StackItem::choice`, read with
    /// `StackItem::announced_type`) for its resolution, which is no longer where the choice was kept if the cost sacrificed
    /// the permanent (CR 608.2h, 400.7). A kind of cost that only an activated ability has.
    pub reveal_secret_type: bool,
    /// A part of the cost whose size the payer decides (CR 601.2b, 601.2h).
    pub variable: Option<VariableCost>,
    /// Discard your hand (CR 701.9): every card in it, with no choice to make and payable with an empty hand.
    pub discard_hand: bool,
    /// Its parts that are rules of their own (`cantrip_api::pay`): each kind of cost is to become one
    /// (docs/payment-design.md).
    pub parts: crate::pay::PayParts,
    /// Behold N (CR 701.4a): for each, choose a permanent you control or reveal a card from your hand that passes the
    /// filter ("behold a Dragon"), chosen as the cost is chosen. Nothing moves unless `behold_exile`: a permanent is only chosen, a hand card
    /// is revealed as the cost is paid (CR 601.2h). Payable only with that many to choose among. Dispelling Exhale,
    /// Caustic Exhale, Kinsbaile Aspirant. Paid when a spell is cast only: an activation does not choose or pay it yet.
    /// The quality's name ("Dragon") is what the prompt says.
    pub behold: Option<(u8, ObjectFilter, &'static str)>,
    /// "...and exile it" after the behold (Champion of the Clachan, Champions of the Shoal): each card chosen is exiled as the cost
    /// is paid (CR 601.2h), a permanent from the battlefield and a card from the hand, linked to the spell and so to the
    /// permanent it becomes (CR 607.2q). Only with `behold`. A spell that is countered leaves the card exiled.
    pub behold_exile: bool,
    /// "Choose a creature type and behold [N] creatures of that type" (CR 601.2b-c): the creature type is chosen as the cost is
    /// announced, from the types enough creatures the payer controls or holds share, and each beheld is a permanent or card that
    /// passes the filter and has it. Only with `behold`, paid when a spell is cast. The type is kept on the spell
    /// (`StackItem::choice`, read with `StackItem::announced_type`) for its resolution. Celestial Reunion.
    pub behold_type: bool,
    /// "Choose [an object]" as an additional cost (CR 601.2b, 601.2h): one object the filter accepts, chosen as the cost is
    /// chosen, and nothing happens to it. It is chosen among the permanents on the battlefield and the cards in exile; the
    /// filter says whose and which (Close Encounter's "a creature you control or a warped creature card you own in exile").
    /// Payable only with one to choose (CR 601.2h, 118.3). Paid when a spell is cast only: an activation with it is never
    /// payable. The spell's effect names it with `Query::cost_objects` ("the chosen creature or card"), and a copy of the
    /// spell has the same (CR 707.10). The name is what the prompt says.
    pub choose: Option<(ObjectFilter, &'static str)>,
    /// Blight N (CR 701.68a): put this many -1/-1 counters on a creature you control, chosen as the cost is chosen and
    /// put as it is paid. Payable only with a creature to put them on (CR 701.68b). A spell's (Requiting Hex, Cinder
    /// Strike) or an activated ability's (Dawnhand Dissident, Gristle Glutton, Sting-Slinger).
    pub blight: u32,
    /// Harmonize's additional part (CR 702.180a-b): tap up to one untapped creature you control, and the total cost comes down
    /// by generic mana equal to its power (never by colored mana, CR 601.2f). The creature is chosen as the cost is chosen
    /// (CR 601.2b), its power read as the total cost is determined (CR 601.2f), and it is tapped as the cost is paid. It is not
    /// a {T} ability's cost (CR 107.5), so a summoning-sick creature may be tapped. Only a spell's way of casting carries it.
    pub tap_to_reduce: bool,
    /// Craft's materials (CR 702.167a): "Exile [materials] from among permanents you control and/or cards in your
    /// graveyard", chosen as the cost is chosen (CR 601.2h by way of 602.2b) and exiled as it is paid, together with
    /// the source when the cost also exiles it (`exile_self`). Only an activated ability's cost carries it.
    pub materials: Option<&'static Materials>,
    /// This cost is a way to forage (CR 701.61a): paying it is foraging, and the payer's foraging is recorded once it is
    /// paid (`Event::Foraged`), for "whenever you forage", whether the forage is a cost or what resolves (`Game::may_pay`).
    /// `cantrip_mechanics::forage` sets it on both of its ways.
    pub forage: bool,
}

/// The X of an {X} in a cost paid as a spell or ability resolves (`Game::may_pay_x`, CR 107.3, 118.12): the cost keeps its
/// {X} whatever X is, so it stays a cost that contains {X} (Rosheen Meanderer's ruling: "a cost you're asked to pay as part
/// of the resolution of a spell or ability"), never a number of generic mana.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PayX {
    /// The text leaves X to the payer, who chooses it as they pay (CR 107.3f): any X from 0 up to `most`, where the text
    /// bounds it ("X can't be greater than the amount of life you gained this turn", "where X is less than or equal to the
    /// amount of life you gained"), or with no bound but what the payer can pay where it is `None`.
    Chosen { most: Option<u32> },
    /// The text defines X (CR 107.3c: "where X is the number of +1/+1 counters on it", "where X is its mana value"): the
    /// payer pays it at that X or declines, and chooses nothing.
    Is(u32),
}

impl PayX {
    /// "You may pay {X}" with nothing in the text to bound it.
    pub const ANY: PayX = PayX::Chosen { most: None };

    /// "You may pay {X}" where X can't be greater than `most`.
    pub const fn up_to(most: u32) -> PayX {
        PayX::Chosen { most: Some(most) }
    }
}

/// What a craft ability exiles besides its source (CR 702.167a): `count` objects, or `count` or more, from among the
/// permanents the payer controls and the cards in their graveyard, the source apart, each passing `filter`. The filter
/// reads where the object is: a material named by a type alone ("artifact") is a permanent of that type or a card of
/// that type in the graveyard (CR 702.167b), one named as a card ("red instant and/or sorcery cards") is a graveyard
/// card only.
#[derive(Clone, Copy)]
pub struct Materials {
    pub count: u8,
    /// "One or more", "four or more": at least `count`, as many more as the payer likes.
    pub or_more: bool,
    pub filter: ObjectFilter,
    /// What one material is, as the prompt says it ("artifact", "creature", "Cave").
    pub quality: &'static str,
    /// Materials named one by one ("a Dinosaur, a Merfolk, a Pirate, and a Vampire"): each a separate object passing its
    /// own filter (the Throne of the Grim Captain ruling: one changeling is not enough), chosen one after another. Empty
    /// for materials of one kind; when it is not, `count` is its length and `filter` takes what any of them takes.
    pub parts: &'static [MaterialPart],
}

/// One of materials named one by one: what it must be, and what the prompt calls it.
#[derive(Clone, Copy)]
pub struct MaterialPart {
    pub filter: ObjectFilter,
    pub quality: &'static str,
}

/// "As an additional cost to cast this spell, you may exile any number of [white] cards from your hand. This spell costs {2}
/// less to cast for each card exiled this way": the Marches of Kamigawa: Neon Dynasty (March of Otherworldly Light, March of
/// Swirling Mist, March of Wretched Sorrow, March of Reckless Joy, March of Burgeoning Life). The cards, other cards of the
/// caster's hand that pass the filter, are chosen as the intention to pay is announced (CR 601.2b), before X, so the total
/// cost is determined knowing how many (CR 601.2f): `less_each` generic mana off for each, a reduction applied after any
/// increase, never below {0} and never off colored mana (CR 118.7a). X is announced from the value that reduction pays for.
/// The cards are exiled as the cost is paid (CR 601.2h), chosen again there only if the mana abilities activated while
/// paying (CR 601.2g) changed which cards could pay. How many is no X: the spell's X is its {X}'s alone, and its mana value
/// on the stack X plus the rest of its mana cost (CR 202.3e), whatever was paid.
#[derive(Clone, Copy)]
pub struct ExileFromHandForLess {
    pub filter: ObjectFilter,
    pub less_each: u8,
}

/// A cost part whose size is the payer's to set, chosen as the cost is chosen.
#[derive(Clone, Copy)]
pub enum VariableCost {
    /// Sacrifice X permanents you control that pass the filter, X announced with the spell though its mana cost has no
    /// {X} (CR 601.2b, 107.3a): Immoral Bargain.
    SacrificeX(ObjectFilter),
    /// Sacrifice one or more permanents you control that pass the filter (CR 701.21a): as an optional additional cost, the
    /// spell's `paid` is how many were (Plumb the Forbidden); on an activated ability, X announced as the ability is
    /// activated (at least 1, up to the permanents there are), that many sacrificed, X what its effect reads (Radiant Lotus).
    SacrificeOneOrMore(ObjectFilter),
    /// "As an additional cost to cast this spell, you may sacrifice any number of [permanents]. This spell costs {N} less to
    /// cast for each permanent sacrificed this way" (Rottenmouth Viper): how many is announced as the spell is cast (CR
    /// 601.2b), so the total cost is determined knowing it (CR 601.2f) - `less_each` generic mana off for each, a reduction
    /// applied after any increase, never below {0} (CR 118.7a) - and which ones are chosen as the cost is paid, after the
    /// mana abilities (CR 601.2g-h). The number is no X (its mana cost has none, CR 107.3): it is kept as the spell's
    /// `paid`, how many times the additional cost was paid, and the spell's `x` stays 0.
    SacrificeAnyNumber { filter: ObjectFilter, less_each: u8 },
    /// Exile any number of other cards from your graveyard with this many card types or more among them (CR 205.2a):
    /// Nethergoyf's escape.
    ExileFromGraveyardWithTypes(u8),
    /// Sacrifice one permanent you control that passes the filter and has power X or greater, X announced with the spell
    /// though its mana cost has no {X} (CR 107.3a, 601.2b): casualty X (CR 702.153a), Ob Nixilis, the Adversary's. X is
    /// the spell's X (CR 107.3i: one value for every X of the object, its `x`). The permanent is chosen as the cost is paid
    /// (CR 601.2h), its power read then: the mana abilities activated while paying (CR 601.2g) may have changed it, so X is
    /// announced up to the most a power can be (`i32::MAX`), and the cost is offered while any such permanent is there,
    /// whatever its power now. With none of power X or greater at payment, the cast is taken back.
    SacrificeWithPowerX(ObjectFilter),
    /// Discard one or more cards from your hand that pass the filter, as many as the payer chooses as they pay (CR 701.9):
    /// Loamcrafter Faun's "you may discard one or more land cards" (`Game::may_pay_counted`, which says how many). The
    /// filter names a characteristic of the cards (CR 701.9c), so none of them is put into a hidden zone unrevealed.
    DiscardOneOrMore(ObjectFilter),
    /// An optional resolving cost exiling any selected set from supplied candidates (CR 118.11, 118.12).
    ExileAnyNumber(&'static ExileSelection),
    /// An activated ability's "Remove any number of [kind] counters from this permanent" (CR 118.3, 602.2b): how many is
    /// announced as the ability is activated, up to the counters there are, and is the ability's X (`StackItem::x`), which
    /// its effect reads as "that many" (CR 107.3). The Astonishing Ant-Man.
    RemoveAnyNumberOfCounters(CounterKind),
    /// Blight X (CR 701.68a), X announced with the spell though its mana cost has no {X} (CR 107.3a, 601.2b), "X can't be greater
    /// than the greatest toughness among creatures you control": Soul Immolation. X is the spell's X (CR 107.3i, its `x`), the
    /// -1/-1 counters it puts on the one creature chosen as the cost is chosen (`Cost::blight` is the fixed N of "blight N").
    BlightX,
    /// An activated ability's "Tap X untapped [permanents] you control" (CR 118.3, 602.2b): X is announced as the ability is
    /// activated (CR 107.3a, 601.2b), up to the permanents there are that could pay it, and is the ability's X
    /// (`StackItem::x`, one value for every X of it, CR 107.3i: Necron Overlord's {X} too). The permanents are then chosen and
    /// tapped as a tap cost of X of them (`Cost::tap_untapped`). The filter names the untapped permanents. Secluded
    /// Starforge, Glacian, Merchant's Dockhand. Not a mana ability's (Hazel of the Rootbloom's): `mana_ability` refuses it.
    TapX(ObjectFilter),
    /// An activated ability's cost that takes objects whose measure is X, X announced as the ability is activated (CR 107.3a,
    /// 601.2b by way of 602.2b: "Exile X artifact cards from your graveyard", "Sacrifice a creature you control with mana value
    /// X", "Exile one or more other artifacts you control with total mana value X", "Discard a card with mana value X"). X is
    /// the ability's X (`StackItem::x`, one value for every X of it, CR 107.3i), which its effect and targets read. Which
    /// objects pay is chosen as the
    /// cost is paid (CR 601.2h), the measure read then; X is announced up to what the candidates could measure, and a value
    /// they can't make (no creature of that mana value) is an announcement that can't be paid, taken back (CR 734.1).
    Measured(MeasuredCost),
}

/// What a [`VariableCost::Measured`] cost does with the objects it takes, and from where.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CostTake {
    /// "Sacrifice [permanents] you control" (CR 701.21).
    Sacrifice,
    /// "Exile [permanents] you control" (CR 118.3).
    ExilePermanents,
    /// "Exile [cards] from your graveyard" (CR 118.3).
    ExileFromGraveyard,
    /// "Discard [cards]" from your hand (CR 701.9): a discard, made by the discard verb, so madness and "whenever you discard"
    /// see it. Each card pays an instruction that names a characteristic of it, its mana value or the filter's (CR 701.9c).
    /// Kozilek, the Great Distortion and Knollspine Invocation's "Discard a card with mana value X".
    Discard,
}

/// What the objects a [`VariableCost::Measured`] cost takes must come to, X being what was announced or chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CostMeasure {
    /// X objects (CR 107.3a): "Exile X artifact cards from your graveyard".
    Count,
    /// One object with mana value X (CR 202.3): "Sacrifice a creature you control with mana value X". An {X} in the mana cost of
    /// an object that is not a spell is 0 (CR 107.3g), which `Query::chars` already has.
    ManaValue,
    /// One or more objects with total mana value X: "Exile one or more other artifacts you control with total mana value X".
    TotalManaValue,
}

/// `VariableCost::Measured`: take objects of the payer's that pass `filter` (the source asking, `Asker::source`: "other than
/// this creature" is the filter's), the way `take` says, to the total `measure` says.
#[derive(Clone, Copy)]
pub struct MeasuredCost {
    pub take: CostTake,
    pub filter: ObjectFilter,
    pub measure: CostMeasure,
}

/// Candidate and complete-set rules for a resolving exile cost (CR 118.11, 118.12). Tetravus supplies its linked
/// battlefield tokens; Winter, Cynical Opportunist supplies its graveyard cards and four-type set requirement. The
/// payment procedure is the same for either; the candidate and set rules differ. `valid` must be upward-closed: if any
/// subset can pay, the full candidate set can pay, so offerability can be checked before the choice.
#[derive(Clone, Copy)]
pub struct ExileSelection {
    pub candidates: fn(&dyn Query, &Asker) -> Vec<ObjectId>,
    pub valid: fn(&dyn Query, &Asker, &[ObjectId]) -> bool,
}

impl VariableCost {
    /// What the X announced with this cost governs, in words for the player (`RequestKind::PayCosts::governs`), where it is
    /// not mana's: casualty X's is the least power of the creature sacrificed (CR 702.153a). Empty for the costs whose
    /// announcement is captioned by what it counts.
    pub const fn governs(&self) -> &'static str {
        match self {
            VariableCost::SacrificeWithPowerX(_) => "the least power of the creature you sacrifice",
            VariableCost::RemoveAnyNumberOfCounters(_) => "the number of counters you remove",
            VariableCost::BlightX => "the number of -1/-1 counters you put on a creature you control",
            VariableCost::TapX(_) => "the number of permanents you tap",
            VariableCost::SacrificeX(_) | VariableCost::SacrificeOneOrMore(_) => "the number of permanents you sacrifice",
            VariableCost::Measured(m) => match m.measure {
                CostMeasure::Count => "the number of objects you take",
                CostMeasure::ManaValue if matches!(m.take, CostTake::Discard) => "the mana value of the card you discard",
                CostMeasure::ManaValue => "the mana value of the object you take",
                CostMeasure::TotalManaValue => "the total mana value of the objects you take",
            },
            _ => "",
        }
    }
}

/// What a permanents cost does with the permanents it chose (`PermanentCost::action`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermanentAction {
    /// "Sacrifice N [permanents]" (CR 701.21). Also what a cost that taps them carries (`Cost::tap_permanents`, which
    /// moves nothing).
    Sacrifice,
    /// "Return N [permanents] you control to their owner's hand".
    ReturnToHand,
    /// Return a creature to its owner's hand to pay a beam me up cost. A restriction on being beamed up
    /// forbids this payment (CR 101.2, 118.3), without forbidding other returns to hand.
    BeamUp,
    /// "Exile N [permanents] you control" (CR 118.3): The Soul Stone's and Food Chain's "Exile a creature you control",
    /// Soul Exchange's additional cost. An activated ability's exiles are linked to its source (CR 607.2a: cards "exiled
    /// with" it); an ability's are its cost objects for "the exiled creature" (`Query::cost_objects`, CR 608.2h).
    Exile,
}

/// "Remove N [kind] counters from among [permanents you control]" (CR 118.3, 122.1): `count` counters from among the payer's
/// permanents that pass `filter`. `kind` None takes counters of any kinds - "remove three counters from among creatures you
/// control" (the casts Dawnhand Dissident permits; Tayam, Luminous Enigma; Lieutenant Commander Data). `Some` takes only
/// that kind - "remove two +1/+1 counters from among creatures you control" (Hopeful Initiate, Novijen Sages), "ten oil
/// counters from among permanents you control" (The Filigree Sylex): a -1/-1 or stun counter pays none of it.
#[derive(Clone, Copy)]
pub struct CountersAmong {
    pub count: u32,
    pub filter: ObjectFilter,
    pub kind: Option<CounterKind>,
}

#[derive(Clone, Copy)]
pub struct PermanentCost {
    /// An exact permanent that cannot pay this cost (CR 101.2, 118.3, 601.2h).
    /// Captured when a granted cost is built; object identity survives through payment (CR 400.7).
    pub excluded: Option<ObjectId>,
    pub count: u32,
    pub filter: ObjectFilter,
    pub action: PermanentAction,
    /// Only tapped permanents pay ("return a tapped creature you control", web-slinging, CR 702.188a). Whether one is
    /// tapped is judged as the cost is paid (CR 601.2h), after the mana abilities of CR 601.2g: the permanents are
    /// chosen once the mana is paid, so one tapped for mana while paying may be among them (Spider-Sense's ruling,
    /// 2025-09-19).
    pub tapped: bool,
    /// A rule of the permanents chosen together (CR 601.2h, 118.3): "sacrifice three artifact tokens with different names" is
    /// `select::DIFFERENT_NAMES`, the set rule target slots and searches use. The permanents are chosen as one group in a
    /// question that carries the rule (`RequestKind::ChooseCards`), and the cost is payable only when its eligible permanents
    /// hold a group it allows. Only a cost of one atomic part (no `components`), not of tapped permanents, has one. Held by
    /// reference, a `const` part promoted to a static, so a `Cost`, copied with every payment, stays the size it was.
    pub together: Option<&'static Part>,
}

impl Cost {
    /// Whether a part sacrifices the cost's source: "Sacrifice this permanent" (`pay::source::SACRIFICE`, CR 701.21a).
    pub const fn sacrifices_self(&self) -> bool {
        self.parts.any_from(crate::pay::What::Source, crate::pay::Act::Remove, crate::pay::Zones::BATTLEFIELD, crate::pay::Zones::GRAVEYARD)
    }

    /// Whether a part discards the cost's source: "Discard this card" (CR 701.9a), cycling's included.
    pub const fn discards_self(&self) -> bool {
        self.parts.any_from(crate::pay::What::Source, crate::pay::Act::Remove, crate::pay::Zones::HAND, crate::pay::Zones::GRAVEYARD)
    }

    /// Whether a part exiles the cost's source: "Exile this card" (`pay::source::EXILE`).
    pub const fn exiles_self(&self) -> bool {
        self.parts.any(crate::pay::What::Source, crate::pay::Act::Remove, crate::pay::Zones::EXILE)
    }

    /// Whether a part returns the cost's source to its owner's hand: "Return this permanent to its owner's hand".
    pub const fn returns_self(&self) -> bool {
        self.parts.any(crate::pay::What::Source, crate::pay::Act::Remove, crate::pay::Zones::HAND)
    }

    /// Whether a part puts the cost's source into its owner's library (`put_self_into_library`).
    pub const fn puts_self_into_library(&self) -> bool {
        self.parts.any(crate::pay::What::Source, crate::pay::Act::Remove, crate::pay::Zones::LIBRARY)
    }

    /// Whether a part unattaches the cost's source: "Unattach this Equipment" (CR 701.3d).
    pub const fn unattaches_self(&self) -> bool {
        self.parts.any(crate::pay::What::Source, crate::pay::Act::Unattach, crate::pay::Zones::NONE)
    }

    /// Whether it has {T} (CR 107.5): a part taps its source (`pay::source::TAP`). A bit the parts keep as they are joined
    /// (`PayParts::taps_source`), so asking it is as cheap as a field.
    pub const fn taps(&self) -> bool {
        self.parts.taps_source()
    }

    /// This cost with {T}, where `tap` and it hasn't it already (`TAP`): what a piece of a cost is judged as where another piece
    /// of the same payment taps the source. A cost holds every printed cost's parts and one more (`PayParts::MOST`), so the tap
    /// always fits; one that could not hold it would be kept as it is.
    pub const fn with_tap(self, tap: bool) -> Cost {
        if !tap || self.taps() {
            return self;
        }
        match self.parts.try_and(crate::ability::TAP.parts) {
            Some(parts) => Cost { parts, ..self },
            None => self,
        }
    }

    /// This cost without its {T}: what is left of it to judge where the tap is judged apart.
    pub fn without_tap(self) -> Cost {
        Cost { parts: self.parts.retain(|p| !p.rule.does.taps_source()), ..self }
    }

    /// Whether a part exerts the cost's source: "Exert this permanent" (CR 701.43a, `pay::source::EXERT`).
    pub const fn exerts_self(&self) -> bool {
        self.parts.any(crate::pay::What::Source, crate::pay::Act::Exert, crate::pay::Zones::NONE)
    }

    /// The counters a part removes from the cost's source, of one kind: "Remove N [kind] counters from this permanent"
    /// (`pay::source::REMOVE_COUNTERS`), not a loyalty cost. The first, where there are more.
    pub const fn removes_counters(&self) -> Option<(CounterKind, u32)> {
        match self.parts.find(crate::pay::What::Source, crate::pay::Act::RemoveCounters, crate::pay::Zones::NONE) {
            Some(crate::pay::PayPart { kind: Some(kind), n, .. }) => Some((kind, n)),
            _ => None,
        }
    }

    /// The counters a part puts on the cost's source: "Put N [kind] counters on this permanent" (`pay::source::PUT_COUNTERS`),
    /// not a loyalty cost. The first, where there are more.
    pub const fn puts_counters(&self) -> Option<(CounterKind, u32)> {
        match self.parts.find(crate::pay::What::Source, crate::pay::Act::PutCounters, crate::pay::Zones::NONE) {
            Some(crate::pay::PayPart { kind: Some(kind), n, .. }) => Some((kind, n)),
            _ => None,
        }
    }

    /// Whether a part removes a counter of any kind from the cost's source, the payer naming which: "Remove a counter from this
    /// permanent" (`pay::source::REMOVE_A_COUNTER`).
    pub const fn removes_any_counter(&self) -> bool {
        matches!(
            self.parts.find(crate::pay::What::Source, crate::pay::Act::RemoveCounters, crate::pay::Zones::NONE),
            Some(crate::pay::PayPart { kind: None, .. })
        )
    }

    /// Whether a part of the cost touches the counters of its source: puts them or removes them, its loyalty's included.
    pub fn touches_source_counters(&self) -> bool {
        self.parts.iter().any(|p| p.rule.does.what == crate::pay::What::Source
            && matches!(p.rule.does.act, crate::pay::Act::PutCounters | crate::pay::Act::RemoveCounters))
    }

    /// Whether it is a loyalty cost (CR 606.4): its ability is a loyalty ability (CR 606.3).
    pub const fn is_loyalty(&self) -> bool {
        self.parts.loyalty().is_some()
    }

    /// Its loyalty cost (CR 606.4), as `ability::loyalty` writes it: +N, 0, −N, or `LOYALTY_MINUS_X` for −X.
    pub const fn loyalty(&self) -> Option<i8> {
        match self.parts.loyalty() {
            None => None,
            Some(part) if part.x => Some(crate::ability::LOYALTY_MINUS_X),
            Some(part) if part.rule.does.act as u8 == crate::pay::Act::RemoveCounters as u8 => Some(-(part.n as i8)),
            Some(part) => Some(part.n as i8),
        }
    }

    /// Whether a part of the cost names the permanent that gave the ability (CR 201.5a): sacrificing, exiling or tapping it.
    /// Such a cost can be paid only by an activation that names what gave it (`ActionOption::granted_by`).
    pub const fn names_granter(&self) -> bool {
        self.parts.takes(crate::pay::What::Giver)
    }

    /// Whether the cost is mana and permanents to tap or remove and nothing else (CR 118.3): the parts a spell's optional cost
    /// an ability gave it (`TriggeredDef::cast_option`) pays. Judged by `is_tap_only`, which names every part of a cost.
    pub fn is_mana_and_permanents_only(&self) -> bool {
        Cost { components: &[], mana: ManaCost::ZERO, permanents: None, tap_permanents: false, ..*self }.is_at_most_tap()
            && self.components.iter().all(Cost::is_mana_and_permanents_only)
    }

    /// Whether the cost is mana and nothing else (CR 118.1, 202.1): judged by `is_tap_only`, which names every part of a cost.
    pub fn is_mana_only(&self) -> bool {
        Cost { mana: ManaCost::ZERO, ..*self }.is_at_most_tap()
    }

    /// Whether the cost is {T} and nothing else (CR 107.5): what a basic land's mana ability costs.
    pub fn is_tap_only(&self) -> bool {
        self.taps() && self.is_at_most_tap()
    }

    /// Whether the cost is {T} or nothing, and nothing else: `is_tap_only`, its {T} left out. Every part is named, so a part
    /// added to `Cost` must be judged here too.
    pub fn is_at_most_tap(&self) -> bool {
        let Cost {
            components,
            mana,
            waterbend,
            permanents,
            life,
            energy,
            remove_counters_among,
            discard,
            discard_at_random,
            pay_x_life,
            exile_from_graveyard,
            exile_from_graveyard_of,
            exile_from_a_graveyard,
            emerge,
            exile_from_hand,
            exile_from_hand_for_less,
            tap_permanents,
            reveal_secret_type,
            variable,
            discard_hand,
            parts,
            behold,
            behold_exile,
            behold_type,
            choose,
            blight,
            tap_to_reduce,
            materials,
            forage,
        } = *self;
        components.is_empty() && mana.is_zero() && mana.x == 0
            && waterbend.is_zero()
            && waterbend.x == 0
            && permanents.is_none()
            && life == 0
            && energy == 0
            && remove_counters_among.is_none()
            && discard.is_none()
            && discard_at_random == 0
            && !pay_x_life
            && exile_from_graveyard == 0
            && exile_from_graveyard_of.is_none()
            && !exile_from_a_graveyard
            && !emerge
            && exile_from_hand.is_none()
            && exile_from_hand_for_less.is_none()
            && !tap_permanents
            && !reveal_secret_type
            && variable.is_none()
            && !discard_hand
            && parts.is_at_most_source_tap()
            && behold.is_none()
            && !behold_exile
            && !behold_type
            && choose.is_none()
            && blight == 0
            && !tap_to_reduce
            && materials.is_none()
            && !forage
    }

    /// This cost paid `n` times over (escalate, CR 702.120a, once for each mode beyond the first; squad's, CR 702.157a): its
    /// mana (every symbol, `ManaCost::times`), life, discards, permanents and graveyard exiles each multiplied. The parts that
    /// can only be paid once are left as they are. Every count is 32-bit, multiplied plainly, as many times as play pays it.
    /// `None` only where the mana paid over would pass a count `ManaCost` keeps in a byte (`ManaCost::times`, KI-181):
    /// never a smaller cost than `n` payments.
    pub fn times(self, n: u32) -> Option<Cost> {
        // Paid over, each exile from a single graveyard would choose its own graveyard: not one exile of more cards.
        debug_assert!(n <= 1 || !self.exile_from_a_graveyard, "an exile from a single graveyard can't be paid over");
        let mut c = self;
        c.mana = self.mana.times(n)?;
        c.waterbend = self.waterbend.times(n)?;
        c.life = self.life * n;
        c.energy = self.energy * n;
        c.exile_from_graveyard = self.exile_from_graveyard * n;
        c.blight = self.blight * n;
        c.remove_counters_among = self.remove_counters_among.map(|r| CountersAmong { count: r.count * n, ..r }).filter(|_| n > 0);
        c.exile_from_hand = self.exile_from_hand.map(|(k, f)| (k * n, f)).filter(|_| n > 0);
        debug_assert!(n == 1 || self.parts.is_empty(), "a part of its own is paid once");
        c.discard = self.discard.times(n);
        c.discard_at_random = self.discard_at_random * n;
        c.permanents = self.permanents.map(|p| PermanentCost { count: p.count * n, ..p }).filter(|_| n > 0);
        Some(c)
    }

    /// Independent components of one cost, in declaration order (CR 118.3). Components remain available to the
    /// payment procedure even when their mana and other totals are considered together.
    pub const fn sequence(components: &'static [Cost]) -> Cost {
        let mut whole = Cost::NONE;
        let mut i = 0;
        while i < components.len() {
            let mut part = components[i];
            // A permanents cost chosen under a rule of the group (`PermanentCost::together`) is one atomic part: the
            // components' payment chooses each of their permanents apart and would not see it.
            if let Some(p) = part.permanents { assert!(p.together.is_none(), "a permanents cost under a rule of the group is a cost of one part"); }
            // Permanent components are intentionally kept separately: combining their counts would discard their
            // filters and the identity of each payment. Other costs still contribute to their shared totals.
            part.permanents = None;
            part.tap_permanents = false;
            // Keep the first chooser as aggregate availability metadata. Every independent chooser and its
            // filter remains in components and is scheduled separately; a second must not be merged into it.
            if whole.choose.is_some() { part.choose = None; }
            part.components = &[];
            whole = whole.and(part);
            i += 1;
        }
        whole.components = components;
        whole
    }

    /// This cost and another paid together: the parts of the same kind add (an additional cost's discard and an
    /// escalate cost's discard are discards of one choice). A card writes "{1}, {T}" as `cost("{1}").and(TAP)`.
    pub const fn and(self, other: Cost) -> Cost {
        let mut c = self;
        // The mana added symbol by symbol, every kind (`ManaCost::plus`, CR 601.2f).
        c.mana = self.mana.plus(&other.mana);
        c.waterbend = self.waterbend.plus(&other.waterbend);
        c.pay_x_life |= other.pay_x_life;
        c.emerge |= other.emerge;
        c.tap_to_reduce |= other.tap_to_reduce;
        c.tap_permanents |= other.tap_permanents;
        // Two removals from among permanents are one choice, of the first's permanents: no card has two with different filters.
        // Nor with different kinds, which one choice can't stand for.
        c.remove_counters_among = match (self.remove_counters_among, other.remove_counters_among) {
            (Some(a), Some(b)) => {
                assert!(same_kind(a.kind, b.kind), "two removals of counters from among permanents of different kinds can't be combined");
                Some(CountersAmong { count: a.count + b.count, ..a })
            }
            (None, b) => b,
            (a, None) => a,
        };
        c.life += other.life;
        c.energy += other.energy;
        // Two exiles each from a single graveyard of its own choosing are not one exile from one graveyard.
        assert!(
            self.exile_from_graveyard == 0 || other.exile_from_graveyard == 0 || !self.exile_from_a_graveyard && !other.exile_from_a_graveyard,
            "an exile from a single graveyard can't be combined with another exile from a graveyard"
        );
        c.exile_from_graveyard += other.exile_from_graveyard;
        c.exile_from_a_graveyard |= other.exile_from_a_graveyard;
        if c.exile_from_graveyard_of.is_none() {
            c.exile_from_graveyard_of = other.exile_from_graveyard_of;
        }
        c.exile_from_hand = match (self.exile_from_hand, other.exile_from_hand) {
            (Some((a, f)), Some((b, _))) => Some((a + b, f)),
            (None, b) => b,
            (a, None) => a,
        };
        if c.exile_from_hand_for_less.is_none() {
            c.exile_from_hand_for_less = other.exile_from_hand_for_less;
        }
        c.discard = self.discard.and(other.discard);
        c.discard_at_random = self.discard_at_random + other.discard_at_random;
        c.permanents = match (self.permanents, other.permanents) {
            (Some(a), Some(b)) => {
                // A tapped permanent chosen after the mana and one chosen before are not one choice.
                assert!(a.tapped == b.tapped, "two permanent costs, only one of them for tapped permanents");
                assert!(match (a.excluded, b.excluded) {
                    (Some(a), Some(b)) => a.0 == b.0,
                    (None, None) => true,
                    _ => false,
                }, "two permanent costs exclude different objects");
                // Nor are permanents sacrificed and permanents exiled.
                assert!(a.action as u8 == b.action as u8, "two permanent costs that do different things with them");
                assert!(a.together.is_none() && b.together.is_none(), "two permanent costs, one of them chosen under a rule of the group");
                Some(PermanentCost { count: a.count + b.count, ..a })
            }
            (None, b) => b,
            (a, None) => a,
        };
        c.forage |= other.forage;
        c.reveal_secret_type |= other.reveal_secret_type;
        if c.variable.is_none() {
            c.variable = other.variable;
        }
        c.discard_hand |= other.discard_hand;
        c.parts = self.parts.and(other.parts);
        // Two beholds add only when they ask for the same quality (CR 701.4a): one filter can't stand for two.
        c.behold = match (self.behold, other.behold) {
            (Some((a, f, name)), Some((b, _, other_name))) => {
                assert!(same_str(name, other_name), "two beholds of different qualities can't be combined");
                Some((a + b, f, name))
            }
            (None, b) => b,
            (a, None) => a,
        };
        c.behold_exile |= other.behold_exile;
        c.behold_type |= other.behold_type;
        // One object is chosen for each choice a card prints; two can't be told apart by what it names.
        c.choose = match (self.choose, other.choose) {
            (Some(_), Some(_)) => panic!("two choices of an object can't be combined"),
            (None, b) => b,
            (a, None) => a,
        };
        c.blight += other.blight;
        if c.materials.is_none() {
            c.materials = other.materials;
        }
        c
    }

    pub const NONE: Cost =
        Cost {
            components: &[],
            mana: ManaCost::ZERO,
            waterbend: ManaCost::ZERO,
            permanents: None,
            life: 0,
            energy: 0,
            remove_counters_among: None,
            discard: Discards::NONE,
            discard_at_random: 0,
            pay_x_life: false,
            exile_from_graveyard: 0,
            exile_from_graveyard_of: None,
            exile_from_a_graveyard: false,
            emerge: false,
            exile_from_hand: None,
            exile_from_hand_for_less: None,
            tap_permanents: false,

            reveal_secret_type: false,
            variable: None,
            discard_hand: false,
            parts: crate::pay::PayParts::NONE,
            behold: None,
            behold_exile: false,
            behold_type: false,
            choose: None,
            blight: 0,
            tap_to_reduce: false,
            materials: None,
            forage: false,
        };

    /// "Waterbend {N}" (CR 701.67a-b): `generic` generic mana, each of which an untapped artifact or creature tapped may pay, and
    /// `x` of them times X where it is "waterbend {X}" (an additional cost's X is announced with the spell, CR 107.3a).
    pub const fn waterbend(generic: u32, x: u8) -> Cost {
        Cost { waterbend: ManaCost { generic, x, ..ManaCost::ZERO }, ..Cost::NONE }
    }

    /// The mana the whole cost asks for: `mana` and the waterbend cost's generic mana, which are paid together (CR 701.67b).
    /// {X} is the number of X symbols, announced as the spell's own are.
    pub const fn total_mana(&self) -> ManaCost {
        self.mana.plus(&self.waterbend)
    }

    pub const fn sacrifice(count: u32, filter: ObjectFilter) -> Cost {
        Cost { permanents: Some(PermanentCost { count, filter, action: PermanentAction::Sacrifice, tapped: false, excluded: None, together: None }), ..Cost::NONE }
    }

    /// Sacrifice `count` permanents you control that pass the filter and, together, `rule` (CR 601.2h, 118.3): "Sacrifice three
    /// artifact tokens with different names" is `Cost::sacrifice_together(3, artifact_token, &DIFFERENT_NAMES)`.
    pub const fn sacrifice_together(count: u32, filter: ObjectFilter, rule: &'static Part) -> Cost {
        Cost { permanents: Some(PermanentCost { count, filter, action: PermanentAction::Sacrifice, tapped: false, excluded: None, together: Some(rule) }), ..Cost::NONE }
    }

    /// Tap `count` untapped permanents you control that pass the filter, as a cost (CR 118.3).
    pub const fn tap_untapped(count: u32, filter: ObjectFilter) -> Cost {
        Cost { permanents: Some(PermanentCost { count, filter, action: PermanentAction::Sacrifice, tapped: false, excluded: None, together: None }), tap_permanents: true, ..Cost::NONE }
    }

    pub const fn return_to_hand(count: u32, filter: ObjectFilter) -> Cost {
        Cost { permanents: Some(PermanentCost { count, filter, action: PermanentAction::ReturnToHand, tapped: false, excluded: None, together: None }), ..Cost::NONE }
    }

    /// Return `count` tapped permanents you control that pass the filter to their owners' hands (web-slinging, CR
    /// 702.188a): chosen once the mana is paid (`PermanentCost::tapped`).
    pub const fn return_tapped_to_hand(count: u32, filter: ObjectFilter) -> Cost {
        Cost { permanents: Some(PermanentCost { count, filter, action: PermanentAction::ReturnToHand, tapped: true, excluded: None, together: None }), ..Cost::NONE }
    }

    /// Exile `count` permanents you control that pass the filter, as a cost (CR 118.3): "Exile a creature you control".
    pub const fn exile_permanents(count: u32, filter: ObjectFilter) -> Cost {
        Cost { permanents: Some(PermanentCost { count, filter, action: PermanentAction::Exile, tapped: false, excluded: None, together: None }), ..Cost::NONE }
    }

    pub const fn mana(mana: ManaCost) -> Cost {
        Cost { mana, ..Cost::NONE }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timing {
    Instant,
    /// Main phase, own turn, empty stack (CR 307.1).
    Sorcery,
    /// Any time its controller has priority during their own turn: foretell (CR 702.143a).
    OwnTurn,
    /// Whenever its card could be cast from the hand: at instant speed for an instant or a card with flash, at sorcery
    /// speed for any other (CR 702.62a suspend).
    AsCast,
}

/// Suspend (CR 702.62a): the card may be exiled from the hand with `count` time counters for `cost`, and is cast for
/// free when the last is removed at the beginning of its owner's upkeeps.
#[derive(Clone, Copy)]
pub struct SuspendDef {
    pub count: u8,
    pub cost: ManaCost,
}

/// Whether two optional counter kinds are the same, in a const context.
const fn same_kind(a: Option<CounterKind>, b: Option<CounterKind>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a as u8 == b as u8,
        _ => false,
    }
}

/// Whether two texts are the same, as the compiler can ask it.
pub(crate) const fn same_str(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// The players an ability itself permits to activate it (CR 602.2). The asker names the source's current controller;
/// `player` is the proposed activator. This replaces the default controller/owner permission, not costs or timing.
pub type ActivationPlayers = fn(&dyn Query, &Asker, PlayerId) -> bool;

/// What a spell's text says of the X of its mana cost (CR 107.3, 601.2b): the core owns the announcement and the cost, the
/// card supplies the number. An activated ability's X its text defines is `ActivatedDef::x_defined`.
#[derive(Clone, Copy)]
pub enum XRule {
    /// "X can't be greater than [a value]" (CR 107.3a, 601.2b): X is announced up to it (Winter's Chill's snow lands,
    /// Soul Immolation's creatures). The bound is a `DefinedX` read as X is announced, its targets those announced with the
    /// cast, if any.
    AtMost(DefinedX),
    /// "X is [a value of a player]" (CR 107.3c, 601.2b): the caster chooses which of the players `players` allows X is read
    /// of as it is cast, and X is that player's value (Spoils of War's "an opponent's graveyard"). The player chosen is not
    /// a target.
    OfPlayer {
        players: fn(&dyn Query, &Asker, PlayerId) -> bool,
        value: fn(&dyn Query, &Asker, PlayerId) -> u32,
    },
}

/// An activated ability (CR 602). A card writes one with `ability` or `mana_ability` (`crate::ability`).
#[derive(Clone, Copy)]
pub struct ActivatedDef {
    /// The ability's text, which a scenario's `Ability:` names it by.
    pub text: &'static str,
    pub cost: Cost,
    pub timing: Timing,
    /// "Activate only as an instant" (CR 304.5, 602.5e): requires priority even for a mana ability (CR 605.3a).
    /// Ordinary mana abilities may also be activated while paying; this restriction does not change their classification.
    pub priority_only: bool,
    /// "Any player may activate" or "only [players] may activate" (CR 602.2): permission for this ability alone.
    /// None means its source's controller (owner outside the battlefield). Conditions, costs and timing still apply.
    /// The asker is the source's controller; the ability's condition and effect instead use its actual activator.
    pub activators: Option<ActivationPlayers>,
    pub targets: &'static [TargetSpec],
    pub effect: Effect,
    /// A mana ability's own effect (CR 605.1a), where it does more than add the mana `adds` and `adds_any` list: it
    /// resolves immediately, and `effect` is unused. One with {X} in its cost has X announced first (CR 107.3a, 605.3a);
    /// the effect reads it through `Query::mana_ability_x`. A mana ability with none adds what it lists
    /// (`is_mana_ability`, `add_listed`).
    pub mana: Option<ManaEffect>,
    /// In this ability, positive X changes only the amount of mana produced or how many colors of that mana are chosen.
    /// Its possible mana types can therefore be judged with X=1 (CR 106.7); X=0 is judged separately. This is a contract
    /// of the effect, not a guess from its cost; do not set it when X can change a condition or select different effects.
    pub x_is_mana_amount: bool,
    /// A shared mana recipe's exact CR 106.7 output contract, when its announced amount is unbounded.
    pub mana_capability: Option<crate::ability::ManaCapability>,
    /// This stack ability's `effect` can produce mana (CR 106.7). Capability queries resolve it hypothetically with
    /// legal targets and choices; this does not classify it as a mana ability (CR 605.1a).
    pub produces_mana: bool,
    /// A mana ability that adds mana of any one color: the activation names the color (CR 106.5).
    pub any_color: bool,
    /// The colors an `any_color` ability may name ("Add {B}, {R}, or {G}"); none means all five.
    pub colors: ColorSet,
    /// The mana types an `any_color` ability may name are those the permanent sacrificed to activate it could produce
    /// (CR 106.7): "add one mana of any type that land could produce". Named by colorless as `Action::mana` `Some(C)`; an
    /// ability that adds nothing when the permanent could produce nothing (CR 106.5).
    pub colors_from_sacrifice: bool,
    /// The atomic cost component whose sacrifice supplies those mana types, when more than one component sacrifices.
    pub colors_from_sacrifice_component: Option<usize>,
    /// The colors an `any_color` ability may name, worked out from the game when it is offered ("any of the exiled
    /// card's colors": a linked ability, CR 607.2a). With no colors there is none to choose: the ability is still
    /// offered, and adds no mana (CR 106.5). Overrides `colors`.
    pub colors_from: Option<fn(&dyn Query, &Asker) -> ColorSet>,
    /// The zone it functions from: the battlefield, or the hand for cycling and the like (CR 113.6).
    pub from: ZoneKind,
    /// A second zone it functions from, where its text names two (CR 113.6b): commander ninjutsu's command zone beside the
    /// hand (CR 702.49d). The offer looks for a card's own abilities on the battlefield, in its owner's hand and graveyard and
    /// in the command zone; `functions_from` asks both.
    pub also_from: Option<ZoneKind>,
    /// What a mana ability adds, for whoever wants to know before activating it: fixed kinds, and how many of one
    /// chosen color.
    pub adds: ManaPool,
    pub adds_any: u8,
    pub condition: Option<Condition>,
    /// "Activate only once each turn" (CR 602.5b-c): counted for this object and for each instance of the ability on
    /// its own, whoever activated it.
    pub once_each_turn: bool,
    /// "Activate no more than N times each turn" (CR 602.5b-c: Vampire Bats, Soul Kiss, Manaforge Cinder), counted as
    /// `once_each_turn` is; 0 for no such limit. Said here rather than in `condition`, so that what a player can pay with
    /// counts a mana ability as often as it may still be activated. A number the board decides (Withering Wisps) is a condition.
    pub times_each_turn: u8,
    /// Exhaust (CR 702.177a): "Activate each exhaust ability only once" by this permanent. Implies `once`.
    pub exhaust: bool,
    /// "Activate only once" (CR 602.5b; exhaust 702.177a, power-up 702.193a): this object has never activated this
    /// ability. Asked of the event history, where every activation of an ability, a mana ability's included, is recorded;
    /// a permanent that left and came back is a new object (CR 400.7) with the ability unused.
    pub once: bool,
    /// Power-up (CR 702.193a): "power-up abilities" are named as a class by cards that change them, and the "activate only
    /// once" of `once` may be allowed more times by an `ActivationAllowance` (`LimitedAbilities::PowerUp`). Implies `once`.
    pub power_up: bool,
    /// Boast (CR 702.142a-b): "boast abilities" are named as a class by cards that change them, and the "activate only once
    /// each turn" of `once_each_turn` may be allowed more times by an `ActivationAllowance` (`LimitedAbilities::Boast`). Set
    /// by the keyword's shared mechanics (`boast::ability`), never by a card. Implies `once_each_turn`.
    pub boast: bool,
    /// Its own cost change (CR 601.2f by way of 602.2b): "this ability costs {1} less to activate for each ...", power-up's
    /// "this ability's cost is reduced by this permanent's mana cost" (CR 702.193a). Its `source` is the object whose
    /// ability it is, and it is asked only for this ability, as this ability (`AbilityCostChange`).
    pub cost_change: Option<AbilityCostChange>,
    /// Its modes, chosen on activation before its costs (CR 602.2b, 700.2); `effect` and `targets` are then unused.
    pub modal: Option<&'static ModalDef>,
    /// For a mana ability: its mana can only be spent as this restriction allows (CR 106.6), and goes to the pool
    /// apart from unrestricted mana.
    pub restricted: Option<ManaRestriction>,
    /// The card's delayed ability "when that mana is spent" its mana carries (`Adds::when_spent`, CR 603.7a).
    pub mana_rider: Option<u8>,
    /// Its mana cost is a waterbend cost (CR 701.67a): each generic mana of it may be paid by tapping an untapped
    /// artifact or creature its controller has, instead.
    pub waterbend: bool,
    /// "For each mana in this ability's activation cost, you may tap an untapped creature you control rather than pay that
    /// mana" (CR 118.3, 601.2h): each generic mana of it may be paid by tapping an untapped creature (Heirloom Epic).
    pub tap_creatures_for_mana: bool,
    /// A special action (CR 116.2): taken with priority, paid for and done at once, using no stack and with no chance to
    /// respond. Plot (CR 702.170a) is one. It is not an activation (CR 602): nothing triggers on it.
    pub special_action: bool,
    /// An equip ability (CR 702.6a): "equip abilities" are named as a class by cards that change how they work.
    pub equip: bool,
    /// Its targets are chosen after X is announced (CR 601.2b-c by way of 602.2b), because what may be targeted depends on
    /// X ("target creature card in your graveyard with mana value X": Likeness Looter): never with the action, even for
    /// one slot of one target.
    pub late_targets: bool,
    /// Plot's special action (CR 702.170a, 116.2k): "plotting cards" is named as a class by a card that changes its cost
    /// (Doc Aurlock, Grizzled Genius).
    pub plot: bool,
    /// A cycling ability (CR 702.29a), typecycling's included (CR 702.29e-f): discarding its card to pay its cost is
    /// cycling it, which the core announces as `Event::Cycled` ("when you cycle this card", CR 702.29c). Set by the
    /// keyword's shared mechanics (`triggers::cycling`, `typecycling`), never by a card, and held to the words by
    /// `cantrip-cards/tests/cycling_matches_oracle.rs`.
    pub cycling: bool,
    /// A ninjutsu ability (CR 702.49a), commander ninjutsu's included, which is a variant of it (CR 702.49d): "ninjutsu
    /// abilities" are named as a class by a card that changes their cost (Silver-Fur Master), and `from` tells them from no
    /// other ability of a card in hand. Set by the keyword's shared mechanics (`ninjutsu::ninjutsu`), never by a card, and
    /// held to the words by `cantrip-cards/tests/ninjutsu_matches_oracle.rs`.
    pub ninjutsu: bool,
    /// "Sacrifice an artifact or discard a nonland card", "Pay {3} or discard a card" (CR 601.2b, 602.2b, 118.3): the part of
    /// the cost that names a choice between ways of paying, one of which the player chooses as the ability is announced,
    /// before X and its targets; it is paid with `cost`, the two together. A way may be or include mana: that mana is part
    /// of the activation cost, so of the total determined once the targets are announced, with what increases or reduces
    /// it (CR 601.2f), paid with the rest after mana abilities (CR 601.2g-h). The ability is offered only where some way
    /// could be paid, its mana included; a way whose parts other than mana can't be paid is not offered, and a lone one is
    /// taken without asking. An alternative cost (`CardDef::ability_alternatives`, CR 118.9) is paid rather than the whole
    /// cost, so no way is chosen. A way has no {X} and no X life (`cantrip-engine`'s tests refuse one). A mana ability names one as any
    /// ability does (CR 605.3a, `activate_mana_as`; Thornvault Forager's "{T}, Forage"), but a special action names none
    /// (`cantrip-cards/tests/no_cost_choice_on_special_actions.rs`). Empty when the cost names no choice. A spell's is `CardDef::additional_choice`.
    pub cost_choice: &'static [ExtraCost],
    /// "X can't be 0" (CR 107.3a, 601.2b by way of 602.2b): the X of its activation cost is announced as 1 or more, and it is
    /// offered only where it could be paid with X as 1 (Lair of the Hydra, Helm of Obedience, Aladdin's Lamp).
    pub x_cant_be_zero: bool,
    /// "X is [a value]" (CR 107.3c): the X of its activation cost is defined by its text, not announced, and is determined
    /// with the total cost (`DefinedX`). Written `.x_is(..)`. None for an X its controller announces (CR 107.3a).
    pub x_defined: Option<DefinedX>,
    /// "Spend only [type] mana on X" (CR 107.3, 601.2h by way of 602.2b): what mana may pay the X of its activation cost
    /// (Crypt Rats, Crimson Hellkite, Atalya, Samite Master's modes), `XMana::ANY` for most. Written `.x_mana(..)`; held to
    /// the Oracle text by `cantrip-cards/tests/x_mana_matches_oracle.rs`.
    pub x_mana: XMana,
    /// "This ability can't be copied" (CR 101.2, 707.10): no effect copies it while it is on the stack, and an effect that
    /// would does nothing (Gogo, Master of Mimicry).
    pub cant_be_copied: bool,
    /// Its first target slot divides a total among its targets (CR 601.2d by way of 602.2b): the targets and each one's share
    /// are announced together, after X and before the total cost (CR 601.2f), never with the action.
    pub divide: Option<Divide>,
}

/// An effect that does nothing: a mode that only names its targets for a `ModalDef::shared` instruction.
pub fn no_effect(_: &mut dyn Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

pub(crate) fn no_match(_: &dyn Query, _: ObjectId, _: &Event) -> Option<Fired> {
    None
}

impl ActivatedDef {
    /// Whether it functions from a card in `zone` (CR 113.6, 113.6b): its zone, or the second one its text names.
    #[inline]
    pub fn functions_from(&self, zone: ZoneKind) -> bool {
        self.from == zone || self.also_from == Some(zone)
    }

    /// A loyalty ability (CR 606.2): an activated ability with a loyalty symbol in its cost.
    pub const fn is_loyalty_ability(&self) -> bool {
        self.cost.is_loyalty()
    }

    /// A mana ability (CR 605.1a): one with an effect of its own that adds mana, or one that lists the mana it adds.
    pub const fn is_mana_ability(&self) -> bool {
        if self.special_action {
            return false;
        }
        if self.mana.is_some() || self.adds_any > 0 || matches!(self.mana_capability, Some(crate::ability::ManaCapability::FiniteBundles(..))) {
            return true;
        }
        let mut i = 0;
        while i < 6 {
            if self.adds.0[i] > 0 {
                return true;
            }
            i += 1;
        }
        false
    }

    pub const BLANK: ActivatedDef = ActivatedDef {
        text: "",
        cost: Cost::NONE,
        timing: Timing::Instant,
        priority_only: false,
        activators: None,
        targets: &[],
        effect: no_effect,
        mana: None,
        x_is_mana_amount: false,
        mana_capability: None,
        produces_mana: false,
        any_color: false,
        colors: ColorSet::NONE,
        colors_from: None,
        colors_from_sacrifice: false,
        colors_from_sacrifice_component: None,
        from: ZoneKind::Battlefield,
        also_from: None,
        adds: ManaPool([0; 6]),
        adds_any: 0,
        condition: None,
        once_each_turn: false,
        times_each_turn: 0,
        exhaust: false,
        once: false,
        power_up: false,
        boast: false,
        cost_change: None,
        restricted: None,
        mana_rider: None,
        waterbend: false,
        tap_creatures_for_mana: false,
        equip: false,
        late_targets: false,
        plot: false,
        cycling: false,
        ninjutsu: false,
        x_cant_be_zero: false,
        x_defined: None,
        x_mana: XMana::ANY,
        cant_be_copied: false,
        divide: None,
        special_action: false,
        modal: None,
        cost_choice: &[],
    };
}

impl TriggeredDef {
    /// Whether `event` is this ability's trigger event (CR 603.2), for the ability `asker` names: its source and the player
    /// who controls the ability.
    #[inline]
    pub fn fires(&self, q: &dyn Query, asker: &Asker, event: &Event) -> Option<Fired> {
        if let Some(only_if) = self.only_if
            && !only_if(q, asker)
        {
            return None;
        }
        self.condition_matches(q, asker, event)
    }

    /// Its trigger condition asked of `event`, without "this ability triggers only if" (`only_if`, which `fires` asks
    /// first). An "is dealt damage" condition (`dealt`) is the engine's own over a damage event: the recipient its filter
    /// accepts is the subject and the amount `data[0]`; damage of 0 is not dealt (CR 120.8).
    #[inline]
    pub fn condition_matches(&self, q: &dyn Query, asker: &Asker, event: &Event) -> Option<Fired> {
        if let Some(filter) = self.dealt
            && let Some(dealt) = crate::history::DamageDealt::of(event)
        {
            return (dealt.amount > 0 && filter(q, asker, &dealt)).then_some(Fired { subject: dealt.target, data: [dealt.amount, 0] });
        }
        match self.asked {
            Some(asked) => asked(q, asker, event),
            None => (self.matches)(q, asker.source, event),
        }
    }

    /// Whether a triggering of this ability on an event of kind `kind` (`EventMask::bit`, `TriggerCause::kind`) is added up
    /// with the others of its batch about the same subject (CR 603.2c): one stated so (`sums_per_subject`), or an "is dealt damage"
    /// condition's triggering on damage - the damage dealt to one recipient at once is one event, however many sources dealt
    /// it (the enrage ruling of Ripjaw Raptor), where "whenever a source deals damage to ..." is one for each source.
    pub fn sums(&self, kind: Option<u8>) -> bool {
        self.sums_per_subject || (self.dealt.is_some() && kind == Some(EventMask::DAMAGE.bit()))
    }

    /// How many times `event`, which this ability's trigger condition matched, triggers it (CR 603.2c): once, unless its
    /// trigger event is a single counter (`each_counter`), which an event putting or removing several counters at once
    /// contains that many times. Before anything makes it trigger an additional time (CR 603.2d), which multiplies each.
    #[inline]
    pub fn occurrences(&self, event: &Event) -> u32 {
        if !self.each_counter {
            return 1;
        }
        match *event {
            Event::CountersPut { amount, .. } | Event::CountersRemoved { amount, .. } => amount.max(0) as u32,
            Event::PlayerCountersPut { amount, .. } => amount,
            _ => 1,
        }
    }

    /// Whether it could look back on some event (`CardTable::looks_back`): it listens for one that can. What `CardTable::look_back` and
    /// `settle::Then` count.
    pub fn may_look_back(&self) -> bool {
        self.listens.intersects(EventMask::LOOKS_BACK)
    }

    pub const BLANK: TriggeredDef = TriggeredDef {
        keyword_family: None,
        text: "",
        listens: EventMask(0),
        matches: no_match,
        asked: None,
        dealt: None,
        targets: &[],
        effect: no_effect,
        functions: crate::ability::ON_THE_BATTLEFIELD,
        condition: None,
        only_if: None,
        once_per_batch: false,
        each_counter: false,
        batch_by_data: false,
        mana_ability: false,
        produces_mana: false,
        mana_combination: None,
        mana_yield: TriggeredMana::Unstated,
        sums_per_subject: false,

        damage_amount: false,
        sums_at_least: 0,

        triggers_each_turn: 0,
        triggers_only_once: false,
        members_of: None,
        counted_by_amount: false,
        counted_by: None,
        chapter: 0,
        state: None,
        modal: None,
        divide: None,
        subject_chooses_targets: false,
        ward: false,
        flanking: false,
        attack_option: None,
        attack_condition: None,
        cast_option: None,
    };
}

/// What a triggered mana ability (CR 605.1b) adds each time it triggers on what a mana ability's activation does - a
/// permanent tapped for mana, a permanent sacrificed to pay its cost (Crime Novelist's) - to the player who activated it:
/// stated so the advice of what a player can pay counts it before anything is tapped (CR 601.2g), as the effect itself is code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TriggeredMana {
    /// Not stated: the advice counts nothing for it. Only for mana no cost the advice judges could be paid with (Snowfall's,
    /// spent only on cumulative upkeep, which is paid as an ability resolves and offered whatever the advice says).
    Unstated,
    /// One mana of this type: "add an additional {G}" (Nissa, Who Shakes the World; High Tide; Badgermole Cub).
    One(Mana),
    /// One mana of any type that permanent produced (Mana Flare, Lavaleaper).
    OneOfProduced,
    /// One mana of the color its source chose as it entered (Utopia Sprawl).
    ChosenColor,
    /// One mana of any color (CR 106.1a), chosen as it resolves: "add an additional one mana of any color" (Regal Behemoth,
    /// Buried in the Garden).
    OneOfAnyColor,
}

/// What a half of a fuse card has that the core's fused split spell (CR 702.102) does not make - each a choice or cost of
/// its own as a spell is cast (CR 601.2b-f), or text the core runs otherwise - named for the refusal; none for a half the
/// fused spell plays exactly. No printed fuse card has any of these.
pub fn fused_half_unbuilt(half: &CardDef) -> Option<&'static str> {
    [
        (half.spell.is_none(), "no spell"),
        (half.modal.is_some(), "modes"),
        (half.cost.x > 0, "an {X}"),
        (half.kicker.is_some(), "a kicker"),
        (half.optional_cost.is_some(), "an optional additional cost"),
        (half.additional_cost.is_some(), "an additional cost"),
        (!half.additional_choice.is_empty(), "a choice of additional costs"),
        (half.gift.is_some(), "a gift"),
        (half.divide.is_some(), "a divided total"),
        (half.late_targets, "targets chosen late"),
        (half.cost_of_targets.is_some(), "a cost read from its targets"),
        (half.cast_fact.is_some(), "a fact kept as it is cast"),
        (!half.end_step_riders.is_empty(), "an end step rider"),
        (half.untimely_cleanup_rider, "a cleanup rider"),
        (!half.ways.is_empty(), "ways of its own to be cast"),
        (half.overload.is_some(), "overload"),
        (half.cast_only_if.is_some(), "a condition on casting it"),
        (!half.own_cost_changes.is_empty(), "its own cost changes"),
        (half.pay_with.any(), "convoke, delve or improvise"),
        (half.cast_as_though_flash, "a cast as though it had flash"),
        (half.flash_if.is_some(), "a conditional cast as though it had flash"),
        (half.paradigm.is_some(), "paradigm"),
        (half.rebound, "rebound"),
        (half.splice.is_some(), "splice"),
    ]
    .into_iter()
    .find_map(|(has, what)| has.then_some(what))
}

/// A terminal color-combination instruction (CR 106.4, 608.2c-d). The preparation runs fully and
/// returns the actual amount its preceding instructions produced, for example counters removed.
/// There is no opaque callback after the mana choice: actual resolution and CR 106.7 use this same
/// executable instruction. Color-combination output is the procedure printed on Wizard's Rockets
/// and Vivi Ornitier; preparation, such as Coalition Relic's counter removal, remains card-specific.
#[derive(Clone, Copy)]
pub struct ManaCombinationEffect {
    pub prepare: fn(&mut dyn Game, &StackItem) -> Result<u32, Suspend>,
    pub colors: ColorSet,
}

/// Keyword families represented by triggered definitions rather than `Keywords` bits (CR 702.23, 702.24): what Balduvian
/// Shaman's "that doesn't have cumulative upkeep" and Rapid Fire's "if it doesn't have rampage" ask. A family is semantic metadata supplied by its shared keyword implementation,
/// never inferred from display text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum KeywordFamily { CumulativeUpkeep, Rampage }

/// A triggered ability (CR 603).
#[derive(Clone, Copy)]
pub struct TriggeredDef {
    pub keyword_family: Option<KeywordFamily>,
    pub text: &'static str,
    pub listens: EventMask,
    pub matches: TriggerMatch,
    /// The trigger event asked with the ability's controller (`AskedMatch`), in place of `matches` when set.
    pub asked: Option<AskedMatch>,
    /// An "is dealt damage" trigger condition (`when_dealt_damage`): asked of a damage event in place of `matches` and
    /// `asked`, which then answer only the other events it listens for (`Trigger::or_when`). Its triggerings on damage are
    /// added up per recipient (`TriggeredDef::sums`).
    pub dealt: Option<DealtDamageFilter>,
    pub targets: &'static [TargetSpec],
    pub effect: Effect,
    /// The zones it functions in (CR 113.6): the battlefield, unless its trigger condition can't trigger from there and
    /// functions where it can (CR 113.6k: "when you cast this spell" from the stack, `when_this_spell_is_cast`), or its
    /// text names the zone (CR 113.6b, 113.6m: `AbilityDef::functions_in`). The engine asks an object's ability only in
    /// these zones; a matcher never checks its own zone. An emblem's abilities function in the command zone (CR 113.6p).
    pub functions: ZoneKinds,
    pub condition: Option<TriggerCondition>,
    /// "This ability triggers only if ..." (CR 702.169c, a Case's "Solved — [triggered ability]"): asked with the trigger
    /// event, as part of it, and never again. Not an intervening "if" (CR 603.4), which `condition` is: that is asked again
    /// as the ability resolves.
    pub only_if: Option<TriggerCondition>,
    /// A "one or more" ability (CR 603.2c): the events of one simultaneous batch that it matches trigger it once.
    /// `matches` is asked of each event and the subject objects of those that match are the batch's members, which
    /// the resolving ability reads with `Query::event_objects`. So is a "for the first time" ability, of the events that are
    /// the first at one time (`Trigger::for_the_first_time`).
    pub once_per_batch: bool,
    /// Its trigger event is one counter's being put on or removed from something (CR 603.2c: "it can trigger repeatedly if
    /// one event contains multiple occurrences"): "whenever a +1/+1 counter is put on this creature" triggers once for each
    /// counter of a placement that puts several at once, an object entering with them included (CR 122.6; the rulings of
    /// Fathom Mage and Bloodcrazed Hoplite), and "whenever a +1/+1 counter is removed from this creature" once for each one
    /// removed (Protean Hydra's). The engine records the counters of one kind put on or taken off one object (or player) at
    /// once as one event with an amount (`Event::CountersPut`, `CountersRemoved`, `PlayerCountersPut`); this makes each of
    /// that amount a triggering of its own (`TriggeredDef::occurrences`), each its own object on the stack, counted against
    /// "triggers only N times each turn" and multiplied by what makes it trigger an additional time (CR 603.2d) one by one.
    /// "One or more counters are put" is one trigger event however many (CR 603.2c) and never sets it. Set by the shared
    /// trigger condition that has the wording (`Trigger::each_counter`), never by a card's own declaration.
    pub each_counter: bool,
    /// With `once_per_batch`: events of the batch whose `data[1]` differ are different batches, each triggering it once (CR 603.2c):
    /// "whenever one or more cards are put into a library" is one for each library (Wan Shi Tong, All-Knowing).
    pub batch_by_data: bool,
    /// A triggered mana ability (CR 605.1b): one whose event arises from the activation or resolution of an activated mana ability
    /// - a permanent's being tapped for mana (`Event::TappedForMana`), a sacrifice that paid the mana ability's cost (Crime
    /// Novelist's) - resolves at once, not on the stack, as part of the mana ability that triggered it (CR 605.4a). `matches` is
    /// asked of every permanent that has one; `effect` adds the mana. Where the same kind of event arises elsewhere (an artifact
    /// sacrificed for a Clue's ability) it is no mana ability and waits on the stack as any triggered ability does.
    pub mana_ability: bool,
    /// Its effect can produce mana if resolving now (CR 106.7). This identifies capability without changing
    /// whether it uses the stack (CR 605.1b), or making its trigger event happen.
    pub produces_mana: bool,
    /// What a triggered mana ability adds to the player who activated the mana ability each time it triggers (`TriggeredMana`):
    /// what the advice of whether a cost can be paid counts for each mana source it would trigger on (CR 601.2g, 605.1b).
    pub mana_yield: TriggeredMana,
    /// The executable effect instead of `effect`, generated by `triggered_mana_combination`.
    /// This is a terminal instruction, not metadata about an independent opaque callback.
    pub mana_combination: Option<ManaCombinationEffect>,
    /// Events of one batch that are about the same subject trigger it once, with their `data[0]` added up (CR 120.2,
    /// 603.2c): damage dealt to one creature at once is one event, however many sources dealt it. "Whenever a creature
    /// you control is dealt damage ... that much damage" (The Sensational She-Hulk, Screaming Nemesis). An "is dealt damage"
    /// condition (`dealt`) is added up so without it (`TriggeredDef::sums`), and never states it: this is for what the text
    /// makes one event otherwise - "one or more creatures deal combat damage to a player" (one per player), "whenever this
    /// deals damage" (all it deals at once), the counters put on one creature at once.
    pub sums_per_subject: bool,

    /// Capture the exact amount of an already-matched Damage event in the core
    /// payload. Its matcher must match only Damage events. With sums_per_subject,
    /// sum only those matched events, preserving every matcher filter.
    pub damage_amount: bool,
    /// With `sums_per_subject`, "deals N or more damage" (CR 603.2c, 510.2): it triggers only if its batch's events about one
    /// subject add up to at least this, so damage dealt at once to several creatures and players counts as one total, and less
    /// than it triggers nothing at all. 0 for any amount. Spinneret and Spiderling (4, any recipients) and Deus of Calamity (6,
    /// to one opponent: the opponent is the subject) print it.
    pub sums_at_least: u32,

    /// "This ability triggers only N times each turn" (no numbered rule; CR 603.2h is "do this only once each turn"): 0 for no limit. A triggering that would exceed it
    /// does not happen, and one that happens uses one up.
    pub triggers_each_turn: u8,
    /// "This ability triggers only once" (no numbered rule; the rulings of Acrobatic Cheerleader): once it has triggered, it
    /// never triggers again for as long as its source remains the same object, even if the triggered ability was countered
    /// or what it did is gone. A new object (CR 400.7) has not triggered yet.
    pub triggers_only_once: bool,
    /// The objects the ability is about, found as it triggers (`TriggerMembers`) and read back by the resolving ability with
    /// `Query::event_objects`, whichever way it triggered: as `once_per_batch` carries a batch's subjects, for an ability whose
    /// objects are not events' subjects. A state trigger (CR 603.8) is about no event, so its subject is `Target::None`.
    pub members_of: Option<TriggerMembers>,
    /// "Choose up to that many target ...", that many being the amount the trigger event carried (`Fired::data[0]`: the life gained):
    /// a `TargetSpec::COUNTED` bound reads it as the ability is put on the stack (CR 603.3d, 601.2c).
    pub counted_by_amount: bool,
    /// "Up to X target ..." where X is read from the game as the ability is put on the stack - Prismabasher's number of colors
    /// among permanents its controller controls (the ruling: it is fixed when the ability triggers, then read again as it
    /// resolves): a `TargetSpec::COUNTED` bound reads it (CR 603.3d, 601.2c). Asked of the ability's source and controller.
    pub counted_by: Option<fn(&dyn Query, &Asker) -> u32>,
    /// A Saga's chapter ability (CR 715.2): it triggers when lore counters are put on its source and their number
    /// becomes at least this, having been less. `listens` and `matches` are not used; the core owns the trigger.
    pub chapter: u8,
    /// A state trigger (CR 603.8): it triggers when this game state is true, asked of its source and controller, rather
    /// than on an event - at once, and again only once it has left the stack (resolved, countered or otherwise) and the
    /// state still holds. `listens` and `matches` are not used; the core owns the trigger.
    pub state: Option<TriggerCondition>,
    /// A modal ability's modes (CR 700.2): "choose one". Chosen, with each chosen mode's targets, as the ability is put on
    /// the stack (CR 603.3c); `effect` and `targets` are then unused.
    pub modal: Option<&'static ModalDef>,
    /// Its first target slot divides a total among its targets (CR 601.2d).
    pub divide: Option<Divide>,
    /// "That player chooses target ..." (CR 603.3d): the player the event was about, not the ability's controller, chooses its
    /// targets (Oath of Druids and Oath of Mages at each player's upkeep). Targeting is otherwise the controller's: legality, hexproof
    /// and the ability itself stay theirs.
    pub subject_chooses_targets: bool,
    /// A ward ability (CR 702.21a): a targeting rule can stop it from triggering (`TargetingRuleKind::SuppressWard`).
    pub ward: bool,
    /// A flanking ability (CR 702.25a): "a creature without flanking" asks whether a creature has one (`Query::triggered_ability`).
    pub flanking: bool,
    /// The optional cost to attack (CR 508.1g) this ability is linked to (CR 607.2h): enlist's (CR 702.154a-b), or "you may
    /// exert this creature as it attacks" (CR 701.43d). The static ability that offers the cost and this "when you do"
    /// ability are kept as one, so each instance of the pair offers its own cost and triggers only on its own payment (CR
    /// 702.154d): an attacker with it is offered the cost as attackers are declared (`turn::declare_attackers`), and it
    /// triggers on that instance's `Event::PaidToAttack` - the core owns the trigger, `listens` and `matches` are not used.
    /// Its subject is the creature the cost tapped (enlist's), or none.
    pub attack_option: Option<AttackOption>,
    /// Whether this optional cost may be chosen as attackers are declared (CR 508.1g). This is the static
    /// permission, distinct from the linked trigger's intervening `condition` (CR 603.4); it is never checked
    /// again as that trigger resolves. Combat Celebrant restricts exert to an object not exerted this turn.
    pub attack_condition: Option<TriggerCondition>,
    /// The optional additional cost to cast a spell (CR 601.2b) this ability is linked to (CR 607.2h): casualty's (CR 702.153a)
    /// or conspire's (CR 702.78a), on a spell whose abilities include it - its own card's `delayed` ability given to it by
    /// another object ("Each instant and sorcery spell you cast has casualty 1") - beside the printed one
    /// (`CardDef::optional_cost`). The static ability that offers the cost and this "when you cast this spell, if its cost was
    /// paid" ability are kept as one, so each instance of the pair offers its own cost and triggers only on its own payment
    /// (CR 702.153b, 702.78b): the cost is announced as the spell is cast, after the printed one, and paid with its other
    /// costs; the ability triggers on the `SpellCast` whose `options` has the bit of its place among the spell's abilities
    /// that have such a cost. The core owns the trigger: `listens` and `matches` are not used.
    pub cast_option: Option<OptionalCost>,
}

#[derive(Clone, Copy)]
pub enum AbilityDef {
    Activated(ActivatedDef),
    Triggered(TriggeredDef),
    /// A static ability an effect gives an object (CR 613.1f, 613.7a): "[this creature] gains 'This creature's base power is
    /// equal to the number of cards in your hand.'" It is one of a card's `delayed` list, granted with `EffectKind::AddAbility`.
    /// It affects only the object that has it, with that object as its source (its "you" is the object's controller), in a
    /// layer after the abilities are settled (`Layer::PtDefine` on): see `StaticDef`.
    Static(StaticDef),
    /// A play rule given to an object (CR 613.1f, layer 6): a static ability of the kind a card prints in its `play_rules`,
    /// one of a card's `delayed` list (`granted_play_rule`). An effect gives it with `EffectKind::AddAbility`, or a static
    /// ability gives it as it gives any ability; the object has it among its abilities from layer 6 on, so a later "loses all
    /// abilities" takes it (CR 613.7) and it ends with the effect. While the object has it on the battlefield, the rule applies
    /// to its controller as a printed one would (`permissions::each_play_rule`), named by this `AbilityRef::delayed` (`Grant`).
    PlayRule(PlayRuleDef),
    /// A static regeneration prohibition an effect grants, named through the
    /// granting card's `delayed` table. It functions while the holder has this
    /// ability, just as a printed `CardDef::regeneration_bans` rule does.
    RegenerationBan(RegenerationBanDef),
    /// An ability of this creature allowing additional attackers to be blocked (CR 509.1a).
    /// Unlike a rule another permanent imposes, this is lost and copied as an ability.
    BlockAllowance(BlockAllowanceDef),
    /// Parameterized banding keyword (CR 702.22), held in the ordinary ability slots.
    BandsWithOthers(BandsWithOthersDef),
    /// A static ability an effect or another static ability gives an object that makes triggered abilities trigger an additional
    /// time (CR 603.2d, 613.1f): "Equipped creature has 'If a creature dying causes a triggered ability of this creature or an
    /// emblem you own to trigger, that ability triggers an additional time.'" It is one of a card's `delayed` list
    /// (`granted_additional_trigger`), and applies while the object has it among its abilities on the battlefield, with that
    /// object as its source and its controller as the rule's "you": a later "loses all abilities" takes it (CR 613.7). A
    /// holder leaving the battlefield with the event still has it for an ability that looks back (CR 603.10a).
    TriggersAgain(TriggersAgainDef),
    /// A way of casting cards an object is given (CR 613.1f, 601.3, 604.1): a static ability of the kind a card prints in its
    /// `granted_ways`, one of a card's `delayed` list (`granted_way`) - Exploration Broodship's 8+ striation's "Once during each
    /// of your turns, you may cast a permanent spell from your graveyard by sacrificing a land in addition to paying its other
    /// costs" (CR 722.2b). An effect gives it with `EffectKind::AddAbility`, or a static ability gives it as it gives any
    /// ability; the object has it among its abilities from layer 6 on, so a later "loses all abilities" takes it and one
    /// older leaves it (CR 613.7, 613.6), and it ends with the effect. While a permanent has it, it gives the way as a printed
    /// one does (`permissions::granted_ways_of`), named by this `AbilityRef::delayed` (`Grant`); the indices it holds
    /// (`gains`, `end_step_rider`, `spell_replacement`) are of the same card's lists.
    GrantedWay(GrantedWay),
}

/// The named quality of "bands with other [quality]". The quality describes
/// creatures independently of the holder: legendary creatures, or creatures
/// named Wolves of the Hunt. The holder must itself match to form such a band.
pub type BandQuality = fn(&dyn Query, ObjectId) -> bool;

#[derive(Clone, Copy)]
pub struct BandsWithOthersDef {
    pub quality: BandQuality,
    pub text: &'static str,
}

/// A creature's own ability to block additional attackers. `u32::MAX` means any number.
/// Palace Guard and Wall of Glare permit any number; Foriysian Brigade permits one more.
#[derive(Clone, Copy)]
pub struct BlockAllowanceDef {
    pub additional: u32,
    pub additional_by: Option<fn(&dyn Query, &Asker) -> u32>,
    pub text: &'static str,
}

pub const fn block_allowance(additional: u32, text: &'static str) -> AbilityDef {
    AbilityDef::BlockAllowance(BlockAllowanceDef { additional, additional_by: None, text })
}

/// The additional allowance can depend on the current holder and game state (e.g. Kemba's Legion).
pub const fn block_allowance_by(additional: fn(&dyn Query, &Asker) -> u32, text: &'static str) -> AbilityDef {
    AbilityDef::BlockAllowance(BlockAllowanceDef { additional: 0, additional_by: Some(additional), text })
}

#[derive(Clone, Copy)]
pub struct RegenerationBanDef {
    pub rule: RegenerationBan,
    pub text: &'static str,
}

/// A rule that makes abilities trigger again, as an ability an object is given (`AbilityDef::TriggersAgain`): the rule, asked as a
/// printed `CardDef::additional_triggers` entry is, and the quoted text that gives it.
#[derive(Clone, Copy)]
pub struct TriggersAgainDef {
    pub rule: AdditionalTrigger,
    pub text: &'static str,
}

/// A play rule as an ability an object is given (`AbilityDef::PlayRule`): the rule, and the quoted text that gives it.
#[derive(Clone, Copy)]
pub struct PlayRuleDef {
    pub rule: PlayRule,
    pub text: &'static str,
}

impl AbilityDef {
    pub fn text(&self) -> &'static str {
        match self {
            AbilityDef::Activated(a) => a.text,
            AbilityDef::Triggered(t) => t.text,
            AbilityDef::Static(s) => s.text,
            AbilityDef::PlayRule(p) => p.text,
            AbilityDef::RegenerationBan(ban) => ban.text,
            AbilityDef::BlockAllowance(allowance) => allowance.text,
            AbilityDef::BandsWithOthers(bands) => bands.text,
            AbilityDef::TriggersAgain(again) => again.text,
            AbilityDef::GrantedWay(way) => way.text,
        }
    }
}

/// Which keyword a way is, where a card asks how another was cast ("if that creature was cast for its warp cost"): the
/// way's identity, set by the keyword's own constructor. Other keywords' ways are `Other` until a card asks about them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WayKind {
    Other,
    /// Warp (CR 702.185a).
    Warp,
    /// Web-slinging (CR 702.188a).
    WebSlinging,
    /// Escape (CR 702.138a), the card's own or one a permanent gives it (`GrantedWay::kind`): "escaped" asks it (CR 702.138b).
    Escape,
    /// Mayhem (CR 702.187a), the card's own or the one a permanent gives it (`GrantedWay::kind`, CR 702.187b): "mayhem cost was paid" asks it.
    Mayhem,
    /// Morph (CR 702.37a): cast as a 2/2 face-down creature spell for {3} (`intrinsic::MORPHED`), and turned face up for its
    /// morph cost (`WayDef::turn_up`) as a special action (CR 702.37e).
    Morph,
    /// Megamorph (CR 702.37b): a morph whose permanent gets a +1/+1 counter as it is turned face up for its megamorph cost.
    /// A megamorph cost is a morph cost.
    Megamorph,
    /// Disguise (CR 702.168a): cast as a 2/2 face-down creature spell with ward {2} for {3} (`intrinsic::DISGUISED`), and
    /// turned face up for its disguise cost (`WayDef::turn_up`) as a special action (CR 702.168d).
    Disguise,
    /// Surge (CR 702.117a): "cast for its surge cost" asks it.
    Surge,
    /// Evoke (CR 702.74a), the card's own or one a permanent gives it (`GrantedWay::kind`): "if its evoke cost was paid" asks
    /// which of them it was.
    Evoke,
    /// Freerunning (CR 702.173a): "cast for its freerunning cost" asks it.
    Freerunning,
    /// Sneak (CR 702.190a): "if his sneak cost was paid" asks it of the permanent the spell became.
    Sneak,
    /// Mutate (CR 702.140a): cast for it, the card is a mutating creature spell (`mutating_face`) that targets a non-Human
    /// creature with the same owner (`intrinsic::MUTATE_TARGET`), and merges with it as it resolves (CR 702.140c, 731).
    Mutate,
    /// Flashback (CR 702.34a): "a card with flashback" asks it of the card's own ways.
    Flashback,
    /// Dash (CR 702.109a): "as long as this permanent's dash cost was paid" asks it.
    Dash,
    /// Impending (CR 702.176a): "if this permanent's impending cost was paid" asks it.
    Impending,
}

impl WayKind {
    /// A way that casts the card face down (CR 702.37c, 702.168b, 708.4): morph, megamorph and disguise.
    pub const fn face_down(self) -> bool {
        matches!(self, WayKind::Morph | WayKind::Megamorph | WayKind::Disguise)
    }

    /// Its keyword is morph, megamorph's included (CR 702.37b: "a megamorph cost is a morph cost").
    pub const fn morph(self) -> bool {
        matches!(self, WayKind::Morph | WayKind::Megamorph)
    }
}

/// An alternative way to cast a card (CR 118.9): flashback (CR 702.34) from the graveyard, Fireblast's sacrifice.
#[derive(Clone, Copy)]
pub struct WayDef {
    pub text: &'static str,
    pub cost: Cost,
    /// The zone it is cast from this way.
    pub from: ZoneKind,
    /// Its own text names that zone: warp's "You may cast this card from your hand for its warp cost" (CR 702.185a). A way
    /// from the hand that names no zone (Force of Will's, evoke's, web-slinging's) is an alternative cost that may be paid
    /// whatever zone a rule or permission has the spell cast from (CR 118.9, 601.3); one that names the hand is not open to a
    /// card cast from anywhere else, as a warped card cast from exile later is not (CR 702.185a).
    pub only_from: bool,
    /// Exiled instead of going anywhere else as it leaves the stack (flashback, CR 702.34a).
    pub exile_after: bool,
    pub condition: Option<Condition>,
    /// It may be cast this way whenever its caster could cast an instant, whatever the card's own type (sneak, CR 702.190a:
    /// "any time you could cast an instant during your declare blockers step"). `condition` says when that is.
    pub instant_speed: bool,
    /// A permanent spell cast this way enters tapped and attacking the same player, planeswalker or battle as the creature
    /// its cost returned to its owner's hand was attacking (sneak, CR 702.190b, 506.3, 508.4). What that creature attacked
    /// is kept on the spell as the cost is paid, in its `StackItem::subject`.
    pub enters_attacking: bool,
    /// Which keyword's way this is.
    pub kind: WayKind,
    /// The cost a face-down permanent of this card is turned face up for, as a special action, where its way casts it face
    /// down: the morph, megamorph or disguise cost (CR 702.37e, 702.168d). `Cost::NONE` for every other way.
    pub turn_up: Cost,
    /// What changes `turn_up` where the card says so of its own cost: "This cost is reduced by {1} for each instant and sorcery
    /// card in your graveyard" after Fugitive Codebreaker's disguise cost (CR 702.168a, 118.7), asked as a face-down permanent
    /// of the card is turned face up (CR 702.37e, 702.168d) - the cost it states, which the special action pays - and for no
    /// other cost of the permanent or the spell (`WayDef::turn_up_change`).
    pub turn_up_change: Option<CostChange>,
}

#[derive(Clone, Copy)]
pub struct Kicker {
    pub cost: ManaCost,
    /// What the cost is beside mana (Squad--Exile four cards from your graveyard, CR 702.157a), paid once for each time it
    /// is kicked, with the mana (`Cost::times`); `None` for a cost that is mana alone.
    pub extra: Option<Cost>,
    /// Payable any number of times.
    pub multi: bool,
    /// A waterbend cost (CR 701.67a-b): as it is paid, an untapped artifact or creature may be tapped for each generic mana of
    /// it, and for no other mana of the spell's total cost. Spirit Water Revival's "you may waterbend {6}".
    pub waterbend: bool,
}

/// One way of paying an additional cost that names a choice ("discard a card or pay 3 life", CR 601.2b): its text,
/// which the question offers it by, and what paying it costs.
#[derive(Clone, Copy)]
pub struct ExtraCost {
    pub text: &'static str,
    pub cost: Cost,
}

/// A spell or ability that divides a total among its targets as they are chosen (CR 601.2d): its first target slot is
/// asked for together with each target's share, in one question. The slot's `max` is how many targets it may have.
#[derive(Clone, Copy)]
pub struct Divide {
    /// The total to divide, or `TargetSpec::COUNTED` for the X announced.
    pub total: u32,
    /// The total where it is neither of those, worked out as the division is announced (CR 601.2d), from the X announced
    /// ("if X is 6 or more, twice X damage divided instead": Shatterskull Smashing) or from the game ("damage equal to its
    /// power divided as you choose": Living Inferno; "where X is the greatest power among creatures you control as you
    /// activate this ability": Lukka, Bound to Ruin). It is locked in there, and what is divided stays as it was announced
    /// whatever later changes what it was read from. A negative value is a total of nothing (CR 107.1b, 120.8).
    pub reads: Option<fn(&dyn crate::Query, &Asker, u32) -> u32>,
}

impl Divide {
    /// The total to divide with `x` announced, for what `asker` names.
    pub fn total_for(&self, q: &dyn crate::Query, asker: &Asker, x: u32) -> u32 {
        match self.reads {
            Some(reads) => reads(q, asker, x),
            None if self.total == TargetSpec::COUNTED => x,
            None => self.total,
        }
    }
}

/// An optional additional cost that is not mana (CR 601.2b): teamwork's "tap any number of creatures you control with
/// total power N or more". Announced once, like a kicker, by choosing between paying it and not, before any target;
/// paid with the other costs. A spell that paid it has `paid` 1 (how many, for a cost that sacrifices one or more),
/// which is not `kicked`: a card with a kicker and an optional cost of this kind is not ambiguous.
///
/// A kicker whose cost is not mana (Kicker - Sacrifice an artifact or creature, CR 702.33a) is announced the same way, but
/// paying it is being kicked: `cantrip_mechanics::kicker::non_mana` sets `kicked` instead of `paid`, and every rule that reads "if this spell
/// was kicked" reads it.
#[derive(Clone, Copy)]
pub struct OptionalCost {
    pub cost: Cost,
    /// Paying it kicks the spell (CR 702.33a): the spell is `kicked` once rather than `paid`.
    pub kicker: bool,
    /// Paid any number of times (CR 702.56a: replicate's "you may pay [cost] any number of times"): the count is
    /// announced before any target, as a multikicker's is, and the trigger of the ability that offers it fires with how
    /// many times this instance's was paid as its first datum (`Event::PaidRepeatedly`, CR 702.56b). A cost of mana only
    /// (`repeated`).
    pub repeatable: bool,
    /// Paying it is using the card's own "you may cast this spell as though it had flash if you pay [cost] more to cast it"
    /// (CR 601.2b, 702.8, 307.5): the spell may be cast whenever its caster could cast an instant, but only if they pay it; at a
    /// time it could be cast anyway it may be paid or not as any optional cost is (the rulings), and it is no mana cost and so
    /// no part of the mana value (CR 202.3). The spell is `paid` once, as for any optional cost.
    pub flash: bool,
}

impl OptionalCost {
    /// An optional additional cost that is not a kicker.
    pub const fn new(cost: Cost) -> OptionalCost {
        OptionalCost { cost, kicker: false, repeatable: false, flash: false }
    }

    /// An optional additional cost of `mana` that may be paid any number of times (CR 702.56a), an object giving a spell
    /// replicate: paid with the other costs, and counted for its instance alone (CR 702.56b).
    pub const fn repeated(mana: ManaCost) -> OptionalCost {
        OptionalCost { cost: Cost { mana, ..Cost::NONE }, kicker: false, repeatable: true, flash: false }
    }
}

/// One mode of a modal spell or ability (CR 700.2). Its target slots are each one target (CR 700.2c); `cost` is what
/// choosing it adds to the total cost, for spree (CR 702.172a) and tiered (CR 702.183a).
#[derive(Clone, Copy)]
pub struct ModeDef {
    pub text: &'static str,
    pub targets: &'static [TargetSpec],
    pub effect: Effect,
    pub cost: ManaCost,
    /// How many pawprint symbols ({P}) the mode is listed with (CR 107.18, 700.2i), 0 for a mode with a bullet point. Only a
    /// modal with a pawprint budget (`ModalDef::pawprints`) reads it.
    pub pawprints: u8,
}

/// Modes chosen as a spell is cast or an ability activated (CR 601.2b, 602.2b, 700.2): between `min` and `max` of
/// them, each at most once unless `repeat`, run in printed order as it resolves (CR 608.2c). Each chosen mode beyond the
/// first costs `escalate` more (CR 702.120a): mana, a discard, life.
#[derive(Clone, Copy)]
pub struct ModalDef {
    pub modes: &'static [ModeDef],
    pub min: u8,
    pub max: u8,
    pub escalate: Option<Cost>,
    /// "You may choose the same mode more than once" (CR 700.2d): Mystic Confluence, Fiery Confluence. Each choice is
    /// an instance of its own, with targets of its own, run in sequence.
    pub repeat: bool,
    /// Whether mode `i` may be chosen now, beyond its targets (CR 700.2): "choose one that hasn't been chosen" (Gollum,
    /// Riddle Master) reads the modes this object chose before from the event history (`Event::ModesChosen`). A
    /// triggered ability left with too few modes it may choose is removed as it would be put on the stack (CR 603.3c).
    pub allowed: Option<fn(&dyn Query, &Asker, u8) -> bool>,
    /// How many modes a spell chooses, `(min, max)`, instead of `min` to `max` when its optional additional cost is paid or it
    /// is kicked: "Choose one. If this spell's additional cost was paid, choose both instead" (Pyrrhic Strike), "If this
    /// spell was kicked, choose any number instead" (Inscription of Abundance, Inscription of Insight, Inscription of Ruin).
    /// The intention to pay is announced in the same step as the modes (CR 601.2b), and the number of modes is defined by
    /// it, so the cost is announced first and the modes after it. An optional additional cost (`CardDef::optional_cost`) is
    /// offered only when that many modes could be chosen (CR 700.2a). Only that cost is gated: a kicker is not yet (no card
    /// in content is a kicked modal spell), and gating it is owed with the first one.
    /// A spell's own: a modal triggered ability (Depth Defiler's) does not read it.
    pub when_paid: Option<(u8, u8)>,
    /// A modal spell or ability's maximum number of modes when a condition is true (CR 601.2b, 700.2a-b): "if you control a
    /// Wizard as you cast this spell, you may choose two instead" (Flame of Anor), "if you have no cards in hand, choose one
    /// or more instead" (Captain James T. Kirk). The condition is checked once, as the modes are chosen: as a spell is cast or
    /// an ability activated, or as a triggered ability is put on the stack.
    pub up_to_if: Option<(ModeCondition, u8)>,
    /// An instruction common to every mode, done once after the chosen modes on all of the item's targets (`ModalDef::shared`).
    pub shared: Option<Effect>,
    /// "Choose up to N {P} worth of modes" (CR 700.2i): the modes chosen may list N pawprint symbols together at most
    /// (`ModeDef::pawprints`), any number of modes, none too. 0 for a modal without pawprints, whose `min` and `max` count modes.
    pub pawprints: u8,
}

impl ModalDef {
    /// A `max` of this is "choose up to that many" (CR 603.12a, 700.2b): a triggered ability's most modes is its count, read
    /// as it is put on the stack - what a reflexive ability was given (`Game::reflexive_trigger_counted`; Tranquil Frillback,
    /// Hawkeye, Master Marksman) - as a `TargetSpec::COUNTED` slot reads it (`most`). Only a triggered ability has a count to
    /// read: a spell or an activated ability can't be given this (`modal_ability`, `AbilityDef::modal`).
    pub const COUNTED: u8 = u8::MAX;

    /// The most modes it may choose now: `up_to_if`'s maximum while its condition holds, else `max`, with `counted` the count
    /// a `COUNTED` maximum reads. More than it has modes only
    /// matters for a modal that repeats; a count past a byte allows 255, more choices than any mask holds (`COUNT_BITS`).
    pub fn most(&self, q: &dyn Query, asker: &Asker, counted: u32) -> u8 {
        let max = self.up_to_if
            .filter(|(condition, _)| condition(q, asker))
            .map_or(self.max, |(_, max)| max);
        if max == Self::COUNTED { u8::try_from(counted).unwrap_or(u8::MAX) } else { max }
    }

    /// How many bits a mode's count takes in a `StackItem::modes` mask, for a modal that repeats: counts up to 15, past the
    /// five the Seasons choose of one mode (CR 700.2d), for up to eight modes.
    const COUNT_BITS: usize = 4;
    const COUNT_MAX: u32 = (1 << Self::COUNT_BITS) - 1;

    /// Where mode `i`'s bit, or its count's bits for a modal that repeats, are in a mask: `None` past the mask's width.
    fn shift(&self, i: usize) -> Option<u32> {
        let at = if self.repeat { Self::COUNT_BITS * i } else { i };
        (at < 32).then_some(at as u32)
    }

    /// How many times mode `i` is chosen in a `StackItem::modes` mask. A mask holds a bit for each mode, or, for a
    /// modal that repeats, four bits for each: its count.
    pub fn times(&self, mask: u32, i: usize) -> u8 {
        let Some(at) = self.shift(i) else { return 0 };
        let width = if self.repeat { Self::COUNT_MAX } else { 1 };
        ((mask >> at) & width) as u8
    }

    /// The mask of mode `i` chosen once.
    pub fn once(&self, i: usize) -> u32 {
        self.with(0, i)
    }

    /// The mask of one more choice of mode `i` on top of `mask`. A count already at its most takes no more, and never
    /// carries into the next mode's.
    pub fn with(&self, mask: u32, i: usize) -> u32 {
        let Some(at) = self.shift(i) else { return mask };
        if !self.repeat {
            return mask | (1 << at);
        }
        if u32::from(self.times(mask, i)) >= Self::COUNT_MAX { mask } else { mask + (1 << at) }
    }

    /// How many modes a mask chooses, repeats included.
    pub fn chosen(&self, mask: u32) -> u8 {
        (0..self.modes.len()).map(|i| self.times(mask, i)).fold(0u8, u8::saturating_add)
    }

    /// How many pawprint symbols the modes a mask chooses list together, each as often as it is chosen (CR 700.2i).
    pub fn pawprints_of(&self, mask: u32) -> u32 {
        (0..self.modes.len()).map(|i| u32::from(self.times(mask, i)) * u32::from(self.modes[i].pawprints)).sum()
    }

    /// The pawprints of each mode, for a question of the modes (`RequestKind::ChooseModes::pawprints`): empty for a modal
    /// without a pawprint budget.
    pub fn pawprint_weights(&self) -> Vec<u8> {
        if self.pawprints == 0 { Vec::new() } else { self.modes.iter().map(|m| m.pawprints).collect() }
    }
}

impl SpellDef {
    /// The spell ability of a modal spell: it has no effect of its own (`CardDef::modal` holds the modes).
    pub const MODAL: SpellDef = SpellDef { targets: &[], effect: no_effect };
}

/// A spell's own ability (CR 113.3a): what an instant or sorcery does.
#[derive(Clone, Copy)]
pub struct SpellDef {
    pub targets: &'static [TargetSpec],
    pub effect: Effect,
}

/// Whether a modal spell or ability may choose up to its conditional maximum.
pub type ModeCondition = fn(&dyn Query, &Asker) -> bool;

/// What the board was as a spell was cast, for its effect to read later: "if you controlled a Faerie as you cast this
/// spell" (Faerie Fencing), "if you controlled a Mount" (Steer Clear), "a modified creature" (Flame Discharge), "for each
/// modified creature you controlled" (Lethal Exploit), "the greatest power among creatures you controlled" (Lifestream's
/// Blessing). Asked once, of the spell (`Asker::source`) and its caster, as it becomes cast (CR 601.2i) - once its costs are
/// paid, so a permanent sacrificed or one a mana ability sacrificed while paying is gone - and kept in its `Cast` record of
/// the history (`history::Cast::fact`). What happens to the board afterwards changes nothing (the rulings). A copy of the
/// spell was not cast (CR 707.10), so it has no such record and no such fact: Draconic Roar's ruling, "the copy wasn't
/// cast, so whether you controlled a Dragon won't matter".
pub type CastFact = fn(&dyn Query, &Asker) -> u32;

/// An additional cost worked out from a spell's announced targets (`CardDef::cost_of_targets`, CR 601.2f).
pub type TargetedCost = fn(&dyn Query, &Asker, &[Target]) -> Cost;

/// The cost a card in a graveyard or a hand may be cast for by a static ability's say-so (CR 113.6, 118.9), or none when it
/// may not be: asked of the granting permanent (`Asker`), the card (as the face being cast) and the player casting it.
/// Underworld Breach's escape is the card's mana cost and exiling three other cards; mayhem is its mana cost; a way for
/// nothing would be `Cost::NONE`, "without paying its mana cost". For a way that is an ability the permanent gives the card
/// (not `GrantedWay::permission`), `Some` says the card has it - asked with the card's owner as its caster,
/// `Query::has_granted_way` - so when it may be used is no part of it but the way's `condition`, as a card's own way has
/// its own (`WayDef::condition`).
///
/// Whether X is announced follows from the cost (CR 107.3a-b): a cost that includes the card's mana cost has its {X}, and
/// one that is neither the mana cost nor includes X ("without paying its mana cost") leaves 0 the only legal choice for X.
pub type GrantedCost = fn(&dyn Query, &Asker, ObjectId, PlayerId) -> Option<Cost>;

/// When a card may be cast by a way a permanent gives it (`GrantedWay::condition`), asked as `GrantedCost` is: mayhem's "if
/// you discarded it this turn" (CR 702.187a), sneak's declare blockers step (CR 702.190a).
pub type GrantedCondition = fn(&dyn Query, &Asker, ObjectId, PlayerId) -> bool;

/// A way of casting cards from graveyards, or from a hand, that a permanent gives (CR 604, 118.9).
#[derive(Clone, Copy)]
pub struct GrantedWay {
    /// What the way is called, which a scenario's `Ability:` names it by and a menu row shows beside the cast.
    pub text: &'static str,
    pub cost: GrantedCost,
    /// The zone of the caster's own the way casts cards from (CR 601.3): their graveyard (Lurrus, escape, mayhem) or their
    /// hand (a way given only to cards in a hand). Another zone's rule or permission does not open it. An alternative cost
    /// for spells cast from wherever (Omniscience's, Dracogenesis's, the web-slinging Amazing Spider-Man gives) is a
    /// `SpellAlternative` instead.
    pub from: ZoneKind,
    /// The way also lets a land card in the graveyard be played (CR 305.1) rather than cast: `cost` is asked of the land
    /// card too, and any `Some` allows the play (the land has no cost). It uses the land drop, and the history marks the
    /// use as it marks a cast's, so "once during each of your turns" is shared between the play and the casts. Serra Paragon.
    pub lands: bool,
    /// "If you do, it gains [ability]": the index in the granting card's `delayed` abilities of the ability the spell cast or
    /// the land played this way has from then on (CR 611.3d): the spell gains it as it is put on the stack (CR 601.2a), and the
    /// permanent it becomes has it as it enters (CR 400.7a-b), whether or not the permanent that gave the way is still there.
    /// Serra Paragon's exile-and-gain-2-life. An ability the spell gains whatever it is cast for is a `SpellGain`.
    pub gains: Option<u8>,
    /// The way is flashback the permanent gives the card ("each instant and sorcery card in your graveyard has flashback",
    /// CR 702.34a): a spell cast this way is exiled instead of put anywhere else any time it would leave the stack, whether
    /// it resolves, is countered or is returned to a hand, and whether or not the permanent is still there. Iroh, Grand
    /// Lotus; Lier, Disciple of the Drowned and Kess's kin that give flashback as a static ability would use it.
    pub flashback: bool,
    /// The way is a permission and no alternative cost (CR 601.3): "you may cast a permanent spell with mana value 2 or less
    /// from your graveyard" (Lurrus of the Dream-Den, Serra Paragon), its `cost` the face's own mana cost. The card is cast
    /// by it as it would be by any permission - for its mana cost or an alternative cost another object gives or the card
    /// has (CR 118.9: Primal Prayers' energy, evoke), every additional cost owed - rather than only for `cost`.
    pub permission: bool,
    /// Which keyword's way this is, as `WayDef::kind` is for a card's own: set by the keyword's constructor
    /// (`cantrip_mechanics::escape::granted` for Underworld Breach's escape), so a spell cast by it is known to have been cast
    /// with that keyword whatever gave it (CR 702.138b: "cast from a graveyard with an escape ability").
    pub kind: WayKind,
    /// "If you cast a spell this way, [it is replaced]" (CR 614.1a, 614.1c): the index in the granting card's
    /// `granted_replacements` of a replacement effect about the spell cast by the way (the top-of-library permission's is
    /// `PlayRule::LibraryTopSpells`'s second field, the same effect), which the core makes as the spell is
    /// put on the stack (CR 601.2a), controlled by the granting permanent's controller then. It is a rule of how the
    /// spell was cast, not an ability of the permanent: it applies whether or not the permanent is still there (Kess,
    /// Dissident Mage's and Lier, Disciple of the Drowned's rulings), as the definition says - "that creature enters with a
    /// finality counter on it" (Leonardo, Sewer Samurai; `affected` the spell, entering from the stack), "if a spell cast this
    /// way would be put into your graveyard, exile it instead" (Kess, Dissident Mage). It is about that spell, the object
    /// (CR 400.7): a copy of it was not cast (CR 707.10) and has none, and it ends as the spell leaves the stack, wherever
    /// it goes - the permanent it becomes, or the card countered into a graveyard, is a new object it knows nothing of
    /// beyond that move. A land played by the way (`lands`) is no spell, and gets none.
    pub spell_replacement: Option<u8>,
    /// As `WayDef::instant_speed`: the way is offered whenever an instant could be cast, whatever the card is (sneak, CR
    /// 702.190a). The times it may be used at are the `condition`'s.
    pub instant_speed: bool,
    /// As `WayDef::condition`: when the card may be cast by the way, apart from which cards have it (`cost`) - mayhem only for
    /// a card discarded this turn (CR 702.187a), sneak only in its caster's declare blockers step (CR 702.190a). A card that
    /// has the ability has it whether or not it may be used now (CR 113.6). None for any time.
    pub condition: Option<GrantedCondition>,
    /// As `WayDef::enters_attacking`: a permanent spell cast by the way enters tapped and attacking what the creature its cost
    /// returned to hand was attacking (sneak, CR 702.190b).
    pub enters_attacking: bool,
    /// As `CardDef::end_step_riders` for a card's own way: the index in the granting card's `delayed` abilities of the one
    /// the way leaves behind to happen at the beginning of the next end step (CR 608.3g, 603.7a), about the permanent the
    /// spell cast by the way becomes, created as that permanent enters. Warp given to a hand's cards (CR 702.185a: "exile this
    /// permanent at the beginning of the next end step"): Tannuk, Steadfast Second.
    pub end_step_rider: Option<u8>,
    /// What is owed on top of the cost of every cast by a way that is a `permission` (CR 118.8, 601.2b): "by paying 1 life in
    /// addition to their other costs" (Festival of Embers; Noctis, Prince of Lucis's "by paying 3 life in addition to paying
    /// their other costs"). Added to the spell's total cost as the cast is made, beside any alternative cost the card is cast
    /// for; a total its caster can't pay is not offered (CR 119.4, 601.2h). `Cost::NONE` for none.
    pub additional: Cost,
    /// What is owed on top of the cost, as `additional` is, where it is one of several ways of paying (CR 601.2b, 118.8): "by
    /// foraging in addition to paying their other costs" (Osteomancer Adept; forage is exiling three cards from a graveyard or
    /// sacrificing a Food, CR 701.61a). The caster chooses one they can pay as the spell is announced, as for
    /// `CardDef::additional_choice`; a cast where none can be paid is not offered. Empty for none.
    pub additional_choice: &'static [ExtraCost],
    /// "If you cast a spell this way, it is a [subtype] in addition to its other types" (CR 205.1b, 613.1d, 611.2a): the layer
    /// effects the core puts on the spell as it is cast by the way, for as long as it is that object and on the permanent it
    /// becomes (CR 400.7a, `carry_effects`) - "the creature spell will be a Vampire in addition to its other types while on the
    /// stack. The resulting creature will be a Vampire" (The Tomb of Aclazotz's ruling). A rule of how the spell was cast, as
    /// `spell_replacement` is: it applies though the permanent that gave the way is gone. Each is written with the printed
    /// words; the core reads them through the words of the text that gives the way (CR 612.2, `EffectKind::worded`). Empty
    /// for none.
    pub spell_effects: &'static [EffectKind],
}

impl GrantedWay {
    /// A way that casts only and grants nothing, for a card's file to start from.
    pub const CAST: GrantedWay = GrantedWay {
        text: "",
        cost: |_, _, _, _| None,
        from: ZoneKind::Graveyard,
        lands: false,
        gains: None,
        flashback: false,
        permission: false,
        kind: WayKind::Other,
        spell_replacement: None,
        instant_speed: false,
        condition: None,
        enters_attacking: false,
        end_step_rider: None,
        additional: Cost::NONE,
        additional_choice: &[],
        spell_effects: &[],
    };
}

/// A static ability by which spells gain an ability as they are cast (CR 610.5, 601.2a): "Elemental permanent spells you cast
/// from your hand gain evoke {4} as you cast them" (Ashling, the Limitless: evoke's triggered ability, its cost a `GrantedWay`),
/// "creature spells you cast gain offspring {2} as you cast them" (Zinnia, Valley's Voice). It is a one-shot effect, made once as
/// the spell is put on the stack, whatever the spell is then cast for: the spell has the ability there, and the permanent it
/// becomes has it as it enters (CR 400.7a-b, 611.3d), though the permanent that gave it has left or lost its abilities since. A
/// copy of the spell has not (CR 707.2). "Spells you cast have [ability]" is a `StaticDef` instead, which lasts only while it
/// applies.
#[derive(Clone, Copy)]
pub struct SpellGain {
    /// Whether the spell, on the stack as the face it is cast as, gains the ability, cast by this player: "Elemental permanent
    /// spells you cast from your hand" (`cantrip_mechanics::cast_from_your_hand`; not `Obj::cast_from`, which is any hand).
    pub gains: fn(&dyn Query, &Asker, ObjectId, PlayerId) -> bool,
    /// The ability: its index in the card's `delayed` abilities.
    pub ability: u8,
}

/// What a static ability lets a spell be cast for rather than its mana cost (CR 118.9, `SpellAlternative::cost`).
#[derive(Clone, Copy)]
pub enum InsteadOfManaCost {
    /// "Without paying its mana cost" (Dracogenesis, Omniscience): no mana, and X is 0 (CR 107.3b).
    WithoutPaying,
    /// "You may pay [cost] rather than pay the mana cost" (Jodah, Archmage Eternal's and Fist of Suns' {W}{U}{B}{R}{G},
    /// Rooftop Storm's {0}): that mana, and X is 0, as it is not the mana cost (CR 107.3b).
    Mana(ManaCost),
    /// "By paying {E} rather than paying their mana costs" (Primal Prayers): energy counters (CR 107.14), no mana, and X is 0
    /// (CR 107.3b).
    Energy(u8),
    /// A cost with more in it than mana and energy: the web-slinging Amazing Spider-Man gives, "{G}{W}{U}, return a tapped
    /// creature you control to its owner's hand" (CR 702.188a). X is 0 (CR 107.3b).
    Cost(Cost),
}

impl InsteadOfManaCost {
    /// The mana paid rather than the mana cost.
    pub const fn mana(self) -> ManaCost {
        match self {
            InsteadOfManaCost::WithoutPaying | InsteadOfManaCost::Energy(_) => ManaCost::ZERO,
            InsteadOfManaCost::Mana(mana) => mana,
            InsteadOfManaCost::Cost(cost) => cost.mana,
        }
    }

    /// The whole of what is paid rather than the mana cost: its mana, its energy and anything else it names.
    pub const fn cost(self) -> Cost {
        match self {
            InsteadOfManaCost::Energy(n) => Cost { energy: n as u32, ..Cost::NONE },
            InsteadOfManaCost::Cost(cost) => cost,
            other => Cost::mana(other.mana()),
        }
    }
}

/// A static ability of a permanent that gives an alternative cost to spells a player casts (CR 118.9, 601.2b, 604.1):
/// "you may cast Dragon spells without paying their mana costs" (Dracogenesis), "you may pay {W}{U}{B}{R}{G} rather than pay
/// the mana cost for spells that you cast" (Jodah, Archmage Eternal; Fist of Suns), "you may pay {0} rather than pay the mana
/// cost for Zombie creature spells you cast" (Rooftop Storm), "you may cast spells from your hand without paying their mana
/// costs" (Omniscience, `applies` asking for the hand).
///
/// It is a way of paying and no permission (CR 601.3): it stands beside every cast the player may already make of the face
/// it judges - from a hand, a graveyard (Yawgmoth's Will, the card's own say-so, aftermath), exile (an Adventure, a
/// permanent's permission, a "you may cast it" effect), a library's top (a permanent's rule) or as an effect resolves "you
/// may cast that card" (CR 608.2g) - and offers it for this cost instead of the mana cost, at the same time. It is the one
/// alternative cost of that cast (CR 118.9a), so it is not offered where the cast already is for one: flashback, a
/// permission's own "without paying" or "rather than", life for its mana value, a card's own alternative cost (evoke,
/// bestow, overload), a way a permanent grants. Additional costs (kicker, a permission's "in addition", CR 118.9d) and what
/// raises or lowers the total (CR 601.2f) apply to it as to the mana cost; X is 0 (CR 107.3b). A card with no mana cost may
/// be cast for it (CR 118.6a). It functions while the permanent is on the battlefield with its abilities.
#[derive(Clone, Copy)]
pub struct SpellAlternative {
    /// What the cast is called on the menu (and what a scenario's `Ability:` names it by): "Without paying its mana cost".
    pub text: &'static str,
    /// Whether `player` may cast `spell` for it (CR 118.9): asked of the permanent (`Asker`, its controller "you"), with the
    /// spell as the face that would be cast (a Room's door, an Adventure, a back face through a view of that face alone,
    /// CR 709.3a, 716.3a, 712.6a), in the zone it is cast from, before it moves (CR 601.2a). "Spells you cast" asks
    /// `player == asker.controller`; "Dragon spells", the face's subtypes.
    pub applies: fn(&dyn Query, &Asker, ObjectId, PlayerId) -> bool,
    /// What is paid rather than the mana cost.
    pub cost: InsteadOfManaCost,
    /// "If you cast a spell this way, you may cast it as though it had flash" (Primal Prayers, CR 307.5, 702.8a): a cast for
    /// this cost may be made whenever its caster could cast an instant, by whatever lets the card be cast from where it is;
    /// what forbids casting at such a time (Teferi, Time Raveler) still does (CR 101.2).
    pub flash: bool,
    /// Which keyword's cost it is, as `WayDef::kind` and `GrantedWay::kind` say for a way: the web-slinging Amazing
    /// Spider-Man gives (`cantrip_mechanics::web_slinging::granted`), so a spell cast for it is known to have been cast using
    /// web-slinging (CR 702.188a) whatever zone it was cast from. `WayKind::Other` for a cost no keyword names.
    pub kind: WayKind,
}

/// A static ability of a permanent that lets a player cast cards in exile (CR 601.3, 604.1): "you may cast spells from among
/// cards exiled with this" (Rona, Disciple of Gix; Kheru Mind-Eater), "during your turn, you may cast creature spells from
/// among cards you own exiled with this creature by removing three counters from among creatures you control in addition to
/// paying their other costs" (Dawnhand Dissident). It is a permission, not a way of paying: the card is cast for its mana
/// cost or any alternative cost it has (CR 601.2b, 118.9), as its own Adventure or Omen too where `allows` says so, at the
/// time its type allows (Dawnhand Dissident's ruling: "normally ... only during your main phase while the stack is empty"),
/// and `additional` is owed on top of whatever it is cast for (CR 118.8, 601.2f). A permanent's functions while it is on the
/// battlefield and has its abilities; a cast begun by it goes on if the permanent leaves while it is paid for (the same
/// card's ruling: sacrificed to pay an additional cost, or destroyed in response). A card may also list one for itself - "you
/// may cast this card from exile" (Khan, Vengeful Heart), or "you may cast this card from your graveyard by discarding a card
/// in addition to paying its other costs" (Alien Symbiosis, Wickerfolk Indomitable) - which functions while the card is in
/// that zone (CR 113.6e-f), read off the card there (`cantrip-rules`' `own_zone_casts`) with the card's controller, its
/// owner, as "you". It is named for exile, where every permanent's is.
#[derive(Clone, Copy)]
pub struct ExileCast {
    /// What a cast by it is called on the menu, and on the card in exile it may cast.
    pub text: &'static str,
    /// The zone the card cast by it is in: `Exile` for every permanent's, which only cards in exile are cast by; a card's own
    /// may name its owner's graveyard instead ("you may cast this card from your graveyard by ..."), and is then read off the
    /// card only there.
    pub from: ZoneKind,
    /// Whether `player` may cast `card`, a card in exile, by it now: asked of what the permission belongs to (`Asker`, its
    /// controller "you" - the permanent's, or for a card's own permission the card itself, in exile), with the card as the
    /// spell it would be (its Adventure or Omen through a view of that face, CR 716.3a, 721.3a), so "creature spells" refuses
    /// a creature card's instant Adventure.
    pub allows: fn(&dyn Query, &Asker, ObjectId, PlayerId) -> bool,
    /// The additional cost owed on each cast by it (CR 118.8); `Cost::NONE` for none.
    pub additional: Cost,
    /// "And mana of any type can be spent to cast that spell" (CR 609.4b): any mana pays any symbol of what a cast by it
    /// costs (`ManaCost::paid_with_any_type`), as a play permission's `PlayGrant::any_type` pays. Null Summoner's threshold ability.
    pub any_type: bool,
    /// "And you may spend mana as though it were mana of any color to cast those spells" (CR 609.4b): any mana pays a colored
    /// symbol of what a cast by it costs, and a {C} symbol still takes colorless mana (`ManaCost::paid_with_any_color`), as a
    /// play permission's `PlayGrant::any_color` pays. Tibalt, Cosmic Impostor's emblem.
    pub any_color: bool,
    /// "You may play" rather than "cast" (CR 305.1): a land card it allows may be played from exile (or, for a card's own permission with `from` the graveyard, from
    /// there), as one of the player's land plays, at the time the rules let them play a land. The Temporal Anchor, Nightveil
    /// Specter, Valgavoth, Terror Eater; Oscorp Industries' mayhem from the graveyard.
    pub lands: bool,
    /// "If you cast a spell this way, pay life equal to its mana value rather than pay its mana cost" (CR 118.9, 119.4): the one
    /// alternative cost a cast by it may be made for (CR 118.9a); an X in its cost is 0 (CR 107.3), and additional costs are
    /// paid as usual (CR 118.8). As a play permission's `PlayGrant::life_for_mana_value` pays. Valgavoth, Terror Eater.
    pub life_for_mana_value: bool,
    /// "You may cast [it] without paying its mana cost" (CR 118.9): the cost a cast by it is made for rather than the mana cost,
    /// `Some(ManaCost::ZERO)` for none. As a play permission's `PlayGrant::instead` does. It is the one alternative cost of the
    /// cast (CR 118.9a); an X in the cost is 0 (CR 107.3b), and additional costs are still paid (CR 118.8). Maralen, Fae Ascendant.
    pub instead: Option<ManaCost>,
    /// "If you cast a spell this way, [it is replaced]" (CR 614.1a, 614.1c), as `GrantedWay::spell_replacement` is a granted
    /// way's: the index in the card's `granted_replacements` of a replacement effect about the spell cast by the permission,
    /// which the core makes as the spell is put on the stack (CR 601.2a), controlled by the permanent's controller then. A rule
    /// of how the spell was cast, it applies whether or not the permanent is still there as the spell resolves (Intrepid
    /// Paleontologist's ruling, as Kess's and Lier's): "that creature enters with a finality counter on it". `None` for none.
    pub spell_replacement: Option<u8>,
}

/// A static ability of a permanent that gives cards in a hand miracle (CR 702.94a): "each instant and sorcery card in your
/// hand has miracle {2}" (Lorehold, the Historian), "nonland cards in your hand have miracle {0}" (Molecule Man), "each
/// enchantment card in your hand has miracle; its miracle cost is equal to its mana cost reduced by {4}" (Aminatou, Veil
/// Piercer). It functions while the permanent is on the battlefield and has its abilities (CR 113.6, 613.1f); a card it
/// gives miracle to has that miracle ability as long as it does, the revealing as it is drawn included, and the linked
/// triggered ability, once it has triggered, is independent of the permanent (CR 113.7a, 607.5).
#[derive(Clone, Copy)]
pub struct GrantedMiracle {
    /// What the choice between several miracle abilities calls this one (`Label::Miracle`), worded with the permanent's name.
    pub text: &'static str,
    /// Whether the card, in a hand, has this miracle ability: asked of the granting permanent (`Asker`, its controller
    /// "you").
    pub has: fn(&dyn Query, &Asker, ObjectId) -> bool,
    /// Its miracle cost before `less`, for a card or the face of it being cast: the whole card as it is revealed, and the
    /// half, Adventure or face being cast as the linked ability resolves (CR 709.3a, 716.3a, 712.6a: only that face is
    /// evaluated). None is a cost based on the mana cost of a card that has none, which can't be paid (CR 118.6). An {X} in
    /// it is announced as the card is cast (CR 107.3a).
    pub cost: fn(&dyn Query, CardId) -> Option<ManaCost>,
    /// Generic mana the miracle cost is that cost reduced by ("its mana cost reduced by {4}"), 0 for none: part of what the
    /// cost is, so before anything increases it (CR 601.2f); generic mana only, never below nothing, and what the cost's
    /// own generic mana cannot take comes off X's once X is announced (CR 118.7a). See `reduced_by`.
    pub less: u8,
}

/// One miracle ability a card in a hand has (CR 702.94a): its own (`granter` none) or one a permanent gives it, named by the
/// granting card and the grant's index in its `granted_miracles`, which is what the linked triggered ability carries
/// (`StackItem::data`), since it is linked to that ability alone (CR 607.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Miracle {
    pub granter: Option<(CardId, u8)>,
    /// Its cost for the whole card, as it is revealed; none for a cost that can't be paid (CR 118.6).
    pub cost: Option<ManaCost>,
}

impl Miracle {
    /// The linked triggered ability's data: 0 for the card's own miracle, else the granting card's id plus one and the index.
    pub fn data(&self) -> [u32; 2] {
        self.granter.map_or([0; 2], |(card, i)| [card.0 as u32 + 1, i as u32])
    }

    /// The miracle ability a linked triggered ability's data names, for the card it was revealed with.
    pub fn of_data(q: &dyn Query, card: ObjectId, data: [u32; 2]) -> Option<Miracle> {
        if data[0] == 0 {
            return q.card(q.obj(card).card).miracle.map(|cost| Miracle { granter: None, cost: Some(cost) });
        }
        let granter = CardId((data[0] - 1) as u16);
        let grant = q.card(granter).granted_miracles.get(data[1] as usize)?;
        Some(Miracle { granter: Some((granter, data[1] as u8)), cost: (grant.cost)(q, q.obj(card).card).map(|c| reduced_by(c, u32::from(grant.less)).0) })
    }

    /// Its cost for casting `face` of the card (CR 709.3a, 716.3a, 712.6a): the card's own miracle cost whatever face is
    /// cast, a granted one as the grant reads that face.
    pub fn cost_as(&self, q: &dyn Query, face: CardId) -> Option<ManaCost> {
        match self.granter {
            None => self.cost,
            Some((granter, i)) => {
                q.card(granter).granted_miracles.get(i as usize).and_then(|grant| (grant.cost)(q, face).map(|c| reduced_by(c, u32::from(grant.less)).0))
            }
        }
    }

    /// The ability, named for a question about `card` (the card's id).
    pub fn of(&self, card: CardId) -> MiracleOf {
        match self.granter {
            None => MiracleOf { card, granter: card, index: MiracleOf::OWN },
            Some((granter, index)) => MiracleOf { card, granter, index },
        }
    }
}

/// A cost reduced by `less` generic mana (CR 118.7a): its generic mana comes off first, never below nothing, and colored mana
/// never; what is left of the reduction is taken off what an {X} in the cost adds once X is announced, and is 0 for a cost
/// with no {X}. The mana value of the spell is not changed (CR 202.3).
pub fn reduced_by(cost: ManaCost, less: u32) -> (ManaCost, u32) {
    let off = less.min(cost.generic);
    (ManaCost { generic: cost.generic - off, ..cost }, if cost.x > 0 { less - off } else { 0 })
}

/// A named miracle ability's cost (CR 702.94a) for casting `face` of its card, reduced as its grant says, read from the card
/// table alone: the card's own miracle cost, or the granting card's grant read for that face; with what is left of the
/// reduction for X (`reduced_by`). None for a cost that can't be paid (CR 118.6).
pub fn miracle_cost_and_x_less(q: &dyn Query, miracle: MiracleOf, face: CardId) -> Option<(ManaCost, u32)> {
    if miracle.is_own() {
        q.card(miracle.card).miracle.map(|cost| (cost, 0))
    } else {
        let grant = q.card(miracle.granter).granted_miracles.get(miracle.index as usize)?;
        (grant.cost)(q, face).map(|cost| reduced_by(cost, u32::from(grant.less)))
    }
}

/// A named miracle ability's cost for casting `face` of its card, reduced as its grant says (`miracle_cost_and_x_less`).
pub fn miracle_cost(q: &dyn Query, miracle: MiracleOf, face: CardId) -> Option<ManaCost> {
    miracle_cost_and_x_less(q, miracle, face).map(|(cost, _)| cost)
}

/// A static ability that says whether a player may cast spells right now from a zone (CR 101.2, 601.3): false forbids it,
/// for every spell cast from that zone, a cast an effect offers during resolution too. The zone is told with whose it is: a
/// library, hand or graveyard is its owner's, and so is every card in it (CR 400.1, 400.3), so "their hands" is the caster's
/// own hand (`Zone::is_own`), never another player's they cast from (Sen Triplets); exile and the command zone are shared
/// (the state keeps exile by owner). "Your opponents can't cast spells during your turn" (Voice of Victory) ignores the
/// zone; "players can't cast spells from graveyards or libraries" (Grafdigger's Cage) reads its kind; "your opponents
/// can't cast spells from anywhere other than their hands" (Drannith Magistrate) reads whose it is too.
pub type CastRule = fn(&dyn Query, &Asker, PlayerId, Zone) -> bool;

/// A static ability that forbids casting spells with certain qualities (CR 101.2, 601.3): whether `player` may cast `spell`,
/// false forbidding it. "Noncreature spells with mana value 4 or greater can't be cast" (Gaddock Teeg), "noncreature
/// spells with {X} in their mana costs can't be cast" (Gaddock Teeg). It reads the spell's characteristics through the
/// query: a card that is to be cast is seen as the face it would be cast as (CR 601.3e, 709.3a, 716.3a, 712.6a), with X
/// as 0 (CR 202.3e), and asked again of the spell on the stack once its proposal is complete (CR 601.6), with X as
/// announced; a cast no longer allowed then is illegal and taken back (CR 734). Where the cast announces an X and the rule
/// reads the spell's mana value (`Query::mana_value`), the card may be begun to be cast if some X it could be announced
/// with gives it a mana value the rule allows (CR 601.3a: "Your opponents can't cast spells with mana value 3 or less",
/// Brisela, Voice of Nightmares, lets Walking Ballista be cast with an X of 2): the core asks the rule again of each such
/// X. A rule that reads X another way than through the mana value is asked with X 0 alone.
pub type SpellRule = fn(&dyn Query, &Asker, PlayerId, ObjectId) -> bool;

/// A static ability that limits who may block whom (CR 509.1b): asked, while the object that has it is on the battlefield,
/// of every possible block - the blocker and the attacker, either of which may be the object itself, or neither; false
/// forbids the block. "This creature can't block or be blocked by non-Spirit creatures" (Wan Shi Tong's Spirits),
/// "Creatures you control with power 2 or less can't be blocked by creatures with power 3 or greater" (Delney, Streetwise
/// Lookout).
pub type BlockRule = fn(&dyn Query, ObjectId, ObjectId, ObjectId) -> bool;

/// The participants counted by a declaration restriction, not combat events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CombatRole { Attacker, Blocker }

/// A restriction on how many creatures a complete declaration has (CR 508.1c, 509.1b), every attacking (or blocking)
/// creature counted: with no `about`, Caverns of Despair's "No more than two creatures can attack each combat"; with one,
/// only a declaration that has a creature it is true of is limited - Errantry's "Enchanted creature can only attack alone"
/// (CR 506.5) is `at_most: 1` about the enchanted creature, and Orcish Conscripts' "This creature can't attack unless at
/// least two other creatures attack" is `at_least: 3` about itself, the creature counted with the two others. The core
/// snapshots membership, judges full declarations and maximizes requirements with it.
#[derive(Clone, Copy)]
pub struct CombatGroupRule {
    pub role: CombatRole,
    /// The creatures the restriction is about, asked of each eligible creature with the source's asker; `None` for all.
    pub about: Option<fn(&dyn Query, &Asker, ObjectId) -> bool>,
    /// The fewest creatures, those it is about among them, a declaration that has one it is about may have; 0 for none.
    pub at_least: u32,
    pub at_most: u32,
}

/// Landwalk ignored when judging this block (CR 509.1b, 609.4, 702.14c), not abilities removed from the attacker.
/// Great Wall and Deadfall ignore their named landwalk; Staff of the Ages ignores every landwalk. The callback may
/// restrict the blocker or attacker and reads named land types through the source's words (CR 612). Named basic
/// landwalk references include their snow counterparts, as for other ability references (CR 702.1d).
/// Every other blocking restriction still applies. Sources with no functioning abilities provide no exception.
pub type LandwalkException = fn(&dyn Query, &Asker, ObjectId, ObjectId) -> Keywords;


/// Additional attackers a blocker may block because of a static rule of this source (CR 509.1a).
/// Unlike an ability granted to the blocker, the rule holds if the blocker loses its abilities.
/// Brave the Sands and High Ground each permit a creature their controller controls to block one more.
pub type AdditionalBlocks = fn(&dyn Query, ObjectId, ObjectId) -> u32;

/// A restriction on blocking that a resolving spell or ability makes for a duration (CR 509.1b, 611.2a): "this creature can't
/// be blocked this turn except by creatures with haste" (Gingerbrute; Resilient Roadrunner, Run for Your Life and Joven's Tools
/// say the like). The effect (`EffectKind::BlockRestriction`) is on its `affected` object, not an ability of it or of its
/// source (CR 113.1a, 611.2c), so it holds whatever abilities either loses afterwards (CR 613.1f) and ends when that object
/// leaves (CR 400.7). A card lists these in its `lasting_block_rules`.
#[derive(Clone, Copy)]
pub struct LastingBlockRule {
    /// What it says of the object it is on, without its duration ("Can't be blocked except by creatures with haste"): shown
    /// on that object, with how long it lasts, while it does.
    pub text: &'static str,
    /// Whether it allows `blocker` to block `attacker`, asked of every possible block while the effect lasts: a `BlockRule`
    /// whose `source` is the effect's `affected` object; false forbids the block.
    pub allows: BlockRule,
}

/// What a defending player's declaration of blockers would have been made over (CR 509.1a), handed to the effect that
/// replaces it (`BlockersInstead`): the player, the attacking creatures for which that player is the defending player (CR
/// 506.2, 508.5), in the order they attack, and every creature that player controls with how many attackers it can block
/// (CR 509.1a: one, more for "can block an additional creature", `u32::MAX` for any number) - tapped ones and ones that can't
/// block included, which an effect may still name but which then block nothing.
#[derive(Clone, Debug)]
pub struct DefendingCreatures {
    pub defender: PlayerId,
    pub attackers: Vec<ObjectId>,
    pub creatures: Vec<(ObjectId, u32)>,
}

/// A replacement effect a resolving spell or ability makes for a duration that replaces a defending player's declaration of
/// blockers with another procedure (CR 614.1a, 509.1): "this turn, instead of declaring blockers, ..." (Camouflage). `blocks`
/// carries the procedure out - asking what it asks, choosing at random what it chooses - and names each creature that blocks
/// an attacker if it can: the blocks it names that the restrictions allow (CR 509.1b; flying, a tapped creature, "can't
/// block") are made, as many of them as the restrictions allow together (menace, "can't be blocked by more than one
/// creature", CR 509.1c read for "does so"), and an attacker none blocks becomes unblocked (CR 509.1h). The effect
/// (`EffectKind::BlockersInstead`) is about no object, so it outlives its source and applies to each declaration of
/// blockers while it lasts. A card lists these in its `blockers_instead`.
#[derive(Clone, Copy)]
pub struct BlockersInstead {
    /// What it says, in the card's own words with their duration: shown beside its controller's life total while it lasts.
    pub text: &'static str,
    /// The procedure, asked as the effect's source and controller, over the declaration it replaces.
    pub blocks: fn(&mut dyn Game, &Asker, &DefendingCreatures) -> Result<Vec<(ObjectId, ObjectId)>, Suspend>,
}

/// Whether a rule a resolving spell or ability made about an open set of objects applies to the object `id` now (CR
/// 611.2c) - a permanent, or a card outside the battlefield for a rule about cards (`LastingRuleKind::CantBePlayed`,
/// `RevealedInHand`): asked whenever the rule is read, of the object as it is then, so the set takes in what arrives or comes to
/// match it later and lets go of what stops matching. `asker` is the effect's source - which may have left the battlefield,
/// so it is never asked who controls it - and the effect's controller, "you"; `about` is what the effect's words named as
/// it resolved, as `EffectKind::LastingRule` holds it: "target opponent" (Exhaustion), or `Target::None`.
pub type OpenSet = fn(&dyn Query, &Asker, Target, ObjectId) -> bool;

/// What a `LastingRule` says of each permanent it applies to: the rules read of one object (`EffectKind`'s `CantBlock` and
/// `DoesntUntap`, and "attacks each combat if able" as a requirement, not an ability), here of a set. "Can't attack", "can't
/// be blocked" and "blocks if able" join it with the first printed card that says one of a set. Two are about cards outside the
/// battlefield rather than permanents: "can't be played" and "revealed in a hand".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LastingRuleKind {
    /// "Can't attack" (CR 508.1c): a resolved rule about an open set that takes the creature in, as Peace in Our Time's
    /// "that player can't attack this turn" does for the creatures that player controls. Read as attackers are declared.
    CantAttack,
    /// "Can't block" (CR 509.1b): Falter's "creatures without flying", Aragorn, King of Gondor's "creatures", Headliner
    /// Scarlett's "creatures target player controls".
    CantBlock,
    /// The affected set can block this many additional attackers; u32::MAX means any number.
    AdditionalBlocks(u32),
    /// "Attacks [this turn] if able" (CR 508.1d): one requirement for each such effect. The creature's controller still
    /// chooses what it attacks (the Goblin Diplomats ruling). Goblin Diplomats, Bident of Thassa.
    MustAttack,
    /// "Attacks each combat if able and attacks a player other than you if able" (CR 508.1d): two requirements for each such
    /// effect, attacking and attacking a player other than its controller (the rule's "you"). The same as goad's (CR
    /// 701.15b), but no creature becomes goaded (the rulings), so a second such rule, or a goad by the same player, is a
    /// requirement of its own. Maximum Carnage, Kardur, Doomscourge.
    MustAttackPlayerOtherThanYou,
    /// "Must be blocked [this turn] if able" (CR 509.1c): one requirement on each attacker the rule takes in, obeyed by any creature
    /// blocking it, however many do (as `CardDef::must_be_blocked` of a printed ability), and so none of an attacker no creature may
    /// block. A rule of the game about an open set, so it reaches creatures that arrive later (CR 611.2c). Joraga Invocation.
    MustBeBlocked,
    /// "Doesn't untap during [its controller's] untap step" (CR 502.3), as `EffectKind::DoesntUntap` reads it: in the untap
    /// step of the player who controls the permanent, and with `Duration::DuringNextUntapStepOf`, only in that player's.
    /// Exhaustion, Mana Vapors.
    DoesntUntap,
    /// "Can't attack you" (CR 508.1c): a resolved rule about an open set that forbids the creatures it takes in an attack on
    /// the player the effect's words named (its "you", the rule's `about`). That player alone: the planeswalkers and battles
    /// they control or protect may still be attacked. Read beside the static attack rules as attackers are declared
    /// (`static_rules::lasting_rules_barring_attacks`). Chronomantic Escape's "until your next turn, creatures can't attack
    /// you".
    CantAttackYou,
    /// "Can't attack you or planeswalkers you control" (CR 508.1c): `CantAttackYou` and the planeswalkers that player controls
    /// too, read under their current controller and types as attackers are declared. Battles stay attackable. Sandswirl
    /// Wanderglyph's "they can't attack you or planeswalkers you control this turn".
    CantAttackYouOrPlaneswalkers,
    /// "Can't attack you unless their controller pays [this] for each of those creatures" (CR 508.1d, 508.1h, 611.2c): a
    /// resolved rule about an open set that makes each creature it takes in, as attackers are declared, cost this much to
    /// declare as an attacker of the player the effect's words named (its "you", the rule's `about`) - that player alone,
    /// never the planeswalkers they control or the battles they protect (Ghostly Prison's ruling: "a creature that can't
    /// attack you can still attack a planeswalker you control"). Gathered, totalled, locked in and paid with the static
    /// abilities' costs to attack (`CardDef::attack_costs`; `static_rules::attack_costs`, `lock_attack_costs`), so each such
    /// effect adds its own cost - two of them, or one beside Propaganda, add up - and a cost is never a requirement (CR
    /// 508.1d). The cost is printed, so it is the rule's own; each effect the rule makes is its own effect, which is how
    /// two add up. It is no ability, so it outlives the source and holds whatever abilities the source loses (CR 611.2a,
    /// 613.1f), and the player it protects is the one named as it resolved, whoever controls the source later. Summon:
    /// Yojimbo's "until your next turn, creatures can't attack you unless their controller pays {2} for each of those
    /// creatures". Forbidding Spirit's "... you or planeswalkers you control ..." would be its planeswalker sibling, as
    /// `CantAttackYouOrPlaneswalkers` is `CantAttackYou`'s; War Tax's {X}, fixed as its ability resolves, is no printed cost.
    AttackingYouCosts(ManaCost),
    /// "[That player] can't play [that card]" (CR 101.2, 601.3, 305.1, 701.18b): the player the rule's words named (its `about`,
    /// `Target::Player`) may not cast a card the set takes in as a spell or play it as a land, from wherever it is and by
    /// whatever lets them - a restriction takes precedence over every permission (CR 101.2). Another player an effect lets play
    /// it (Sen Triplets) still may; a rule that named no player (`Target::None`) binds every player. Asked of the card as a cast
    /// or a land play is offered or begun (CR 601.2a); putting it onto the battlefield is no play, so an effect that does still
    /// may. Firestorm Phoenix's "that player ... can't play it". A rule about each player and their own zone is one such rule
    /// for each player, its set read through `about`: Memory Vessel's "they can't play cards from their hand" binds each player
    /// to the cards in `Zone::hand` of that player (CR 109.5, 400.3), so a card another player's hand holds is not barred to
    /// someone an effect lets play it.
    CantBePlayed,
    /// "Plays with [that card] revealed in their hand" (CR 701.20a, 701.18c): a card in a hand that the set takes in is public
    /// while the rule lasts, as a hand a static ability reveals is (`PlayRule::HandRevealed`), one card of it rather than all:
    /// `hand_visibility` shows it to every seat and records it, and the moves into and out of the hand say it was public. Only
    /// a card in a hand: one that leaves it is a new object (CR 400.7). Firestorm Phoenix.
    RevealedInHand,
    /// "Attacking doesn't cause [the set] to tap" (CR 508.1f, 611.2c): a creature the set takes in as attackers are declared
    /// doesn't become tapped by being declared, as one with vigilance doesn't (CR 702.20b) - but it is no ability, so it gives
    /// no vigilance and holds whatever abilities the creature or the source loses (CR 613.1f). The set is asked of every
    /// attacker before any becomes tapped, since the declaration taps them at once (CR 508.1f). Johan's "attacking doesn't
    /// cause creatures you control to tap this combat if Johan is untapped".
    AttackingDoesntCauseTap,
    /// "Can't be regenerated" (CR 701.19c, 611.2c): a permanent the set takes in as its destruction would be replaced is not
    /// regenerated - neither a shield nor a static regeneration replacement saves it - as `EffectKind::CantBeRegenerated` reads
    /// it of one permanent, here of a set that takes in permanents as they come to match it. It is no ability, so it holds
    /// whatever abilities the permanent or the source loses (CR 613.1f), and it outlives the source (CR 611.2a). Runesword's
    /// "if the creature deals damage to a creature this turn, the creature dealt damage can't be regenerated this turn".
    CantBeRegenerated,
    /// "Damage that would be dealt to [it] can't be prevented" (CR 615.12, 611.2c): no prevention effect applies to damage that
    /// would be dealt to a permanent the set takes in - judged at the recipient the damage would be dealt to now, as the effects
    /// applied so far have left it (CR 616.1f) - as `CardDef::unpreventable_damage` reads it of a static ability. It is no
    /// ability, so it holds whatever abilities the permanent or the source loses (CR 613.1f), and it outlives the source (CR
    /// 611.2a). Whippoorwill's "damage that would be dealt to that creature this turn can't be prevented".
    DamageCantBePrevented,
    /// "Damage that would be dealt to [it] can't be dealt instead to another permanent or player" (CR 614.9, 611.2c): no
    /// redirection effect applies, whole or in part, to damage that would be dealt to a permanent the set takes in, judged as
    /// `DamageCantBePrevented` is, as `CardDef::unredirectable_damage` reads it of a static ability. Whippoorwill's "damage that
    /// would be dealt to that creature this turn can't be ... dealt instead to another permanent or player".
    DamageCantBeRedirected,
    /// "[Spells] can't be countered [this turn]" (CR 101.2, 701.6a, 611.2c): a spell the set takes in as a spell or ability
    /// would counter it is not countered - that spell or ability still resolves and does the rest of what it says (the
    /// rulings of Veil of Summer and Determined). A rule about spells (`about_spells`): the set is asked only of a spell on
    /// the stack, as the counter would happen, so it takes in a spell on the stack as the effect began and one cast later
    /// alike, and "spells you control" is judged on who controls the spell then. Only spells: an ability on the stack is no
    /// object of a set. It is no ability of the spell, so the spell need not have it as it is cast; and it outlives the source
    /// (CR 611.2a). Veil of Summer's "spells you control can't be countered this turn", Determined's "other spells you control
    /// can't be countered this turn", Domri, Anarch of Bolas's "creature spells you cast this turn can't be countered".
    CantBeCountered,
}

impl LastingRuleKind {
    /// Whether the rule is about spells (CR 611.2c): read only of a spell on the stack, and taking in no permanent or card
    /// elsewhere, whatever its set's words say of them (`CantBeCountered`).
    pub const fn about_spells(self) -> bool {
        matches!(self, LastingRuleKind::CantBeCountered)
    }
}

/// A rule a resolving spell or ability gives an open set of objects for a duration (CR 611.2c): "creatures without flying
/// can't block this turn" (Falter), "each creature attacks this turn if able" (Goblin Diplomats), "creatures and lands target
/// opponent controls don't untap during their next untap step" (Exhaustion, Mana Vapors). The effect
/// (`EffectKind::LastingRule`, made by `Game::add_lasting_rule`) is about no object and gives none an ability, so it reaches
/// permanents that arrive later and holds whatever abilities they or its source lose (CR 613.1f). A card lists these in
/// its `lasting_rules`.
#[derive(Clone, Copy)]
pub struct LastingRule {
    /// What it says, in the card's own words with their duration ("Creatures without flying can't block this turn."):
    /// shown beside its controller's life total, and on each object it applies to, while it lasts.
    pub text: &'static str,
    /// What the rule is.
    pub rule: LastingRuleKind,
    /// Which objects it applies to, asked as the rule is read: permanents, or the cards a rule about cards reads.
    pub applies: OpenSet,
}

/// A static ability that limits how many creatures may block an attacker (CR 509.1b), a restriction on the whole declaration
/// rather than on one block: asked, while the object that has it is on the battlefield with its abilities, of each attacker
/// (the object itself or another), `Some(n)` saying it can't be blocked by more than `n` creatures. Another permanent's
/// "enchanted creature ... can't be blocked by more than one creature" (Meltstrider's Resolve) gives the creature no ability
/// (CR 113.1a), so a creature that loses its abilities is still under it; the creature's own is
/// `Keyword::CantBeBlockedByMoreThanOne`. Familiar Ground and Challenger Troll say the same of creatures their controller
/// controls.
pub type BlockerLimit = fn(&dyn Query, ObjectId, ObjectId) -> Option<usize>;

/// A static ability that lets a creature block more than one attacker (CR 509.1a): asked, while the object that has it is on
/// the battlefield with its abilities, of each creature that could block - the object as `source`, then the creature - and
/// `Some` names how many more it can block. A creature's own "this creature can block any number of creatures" (Wall of
/// Glare) or "an additional creature each combat" (Two-Headed Giant of Foriys) asks `blocker == source`; another permanent's
/// "enchanted creature can block any number of creatures" (Entangler), "equipped creature ..." (Echo Circlet) or "each
/// creature you control ..." (High Ground) gives the creature no ability (CR 113.1a), so a creature that loses its abilities
/// still can. What several give adds up (`BlockCapacity::total`). A resolved spell or ability's "can block any number of
/// creatures this turn" (Valor Made Real) is `EffectKind::BlockCapacity` instead.
pub type BlockCapacityRule = fn(&dyn Query, ObjectId, ObjectId) -> Option<BlockCapacity>;

/// A static ability that requires a creature to block a particular attacker if able (CR 509.1c): asked, while the object that
/// has it is on the battlefield with its abilities, of each block the restrictions allow - the object as `source`, then the
/// blocker and the attacker; true makes that block a requirement. "All creatures able to block enchanted creature do so"
/// (Lure: every creature able to block the creature it enchants has a requirement to block it). The defending player's
/// declaration must obey as many requirements as any declaration that obeys every restriction could (CR 509.1c).
pub type BlockRequirement = fn(&dyn Query, ObjectId, ObjectId, ObjectId) -> bool;

/// A static ability that requires an attacker to be blocked if able (CR 509.1c): asked, while the object that has it is on the
/// battlefield with its abilities, of each attacker some block is allowed for - the object as `source`, then the attacker; true
/// makes one requirement on that attacker, obeyed once by any creature blocking it, however many do. "This creature must be
/// blocked if able" (Raphael, Ninja Destroyer, Canopy Stalker).
pub type MustBeBlocked = fn(&dyn Query, ObjectId, ObjectId) -> bool;

/// A static ability that says a creature can't attack (CR 508.1c), or can't attack a given player, planeswalker or battle,
/// usually unless something holds: asked, while the object that has it is on the battlefield with its abilities, of each
/// creature that could otherwise be declared an attacker (the object itself or another) and each player, planeswalker and
/// battle it could attack, with the object's `Asker`; false forbids that one attack. A creature every attack of which is
/// forbidden can't attack at all; one forbidden some still attacks the rest, and its requirements count only what it can
/// still attack (CR 508.1d).
///
/// A rule that does not care what is attacked ignores `at`: "Delirium - This creature can't attack or block unless there are
/// four or more card types among cards in your graveyard" (Patchwork Beastie), Moat's "Creatures without flying can't
/// attack". A rule that does names it: "Creatures with flying can't attack you" (Storm, Windrider) and "Creatures can't
/// attack you" (Blazing Archon) forbid an attack on the source's controller only, leaving their planeswalkers and battles
/// open (CR 506.2, 508.1b); "Creatures with flying can't attack you or planeswalkers you control" (Sandwurm Convergence) and
/// the Vows' "enchanted creature ... can't attack you or planeswalkers you control" forbid both
/// (`cantrip_mechanics::statics::attacks_you_or_your_planeswalker`). It is judged as attackers are declared: a creature
/// whose condition fails afterwards stays attacking (CR 506.4).
pub type AttackRule = fn(&dyn Query, &Asker, ObjectId, Target) -> bool;

/// Permission to ignore summoning sickness for one attack (CR 302.6, 508.1a,
/// 609.4): Instill Energy and Chaos Lord. True permits this creature to attack
/// this defender as though it had haste; it grants no keyword, no tap/untap
/// cost permission, and overrides no other attack restriction.
pub type AttackHasteRule = fn(&dyn Query, &Asker, ObjectId, Target) -> bool;

/// A static ability that makes attacking cost something (CR 508.1d, 508.1h): "creatures can't attack you unless their
/// controller pays {2} for each creature they control that's attacking you" (Propaganda, Ghostly Prison, Windborn Muse),
/// "creatures can't attack you or planeswalkers you control unless their controller pays {1} for each of those creatures"
/// (Baird, Steward of Argive, Archon of Absolution). Asked, while its source is on the battlefield and has its abilities,
/// of each creature that may be declared an attacker and each player, planeswalker or battle it may attack: the cost of that
/// one attack, or `None` when this ability asks nothing of it. Every such cost of every such ability is added up (two
/// Ghostly Prisons ask {4} a creature) and locked in once the attackers are declared (CR 508.1h); the attacking player may
/// activate mana abilities and pays it all (CR 508.1i-j), or declares again. A cost is never a requirement: a creature
/// that attacks each combat if able need not attack where every attack open to it costs something (CR 508.1d).
/// `cantrip_mechanics::statics` has the shared ones.
pub type AttackCostRule = fn(&dyn Query, &Asker, ObjectId, Target) -> Option<ManaCost>;

/// A static ability that makes blocking cost something (CR 509.1d): "this creature can't block creatures with power 3 or
/// greater unless you pay {1}" (Hipparion). Asked, while its source is on the battlefield and has its abilities, of each
/// block the restrictions allow - the blocker, then the attacker it would be declared blocking: the cost of that one block,
/// or `None` when this ability asks nothing of it. Each ability is paid once for each creature whose declared blocks it taxes,
/// however many of them it taxes: Hipparion blocking two creatures with power 3 or more asks {1}, and Archangel of Tithes'
/// "{1} for each of those creatures" counts blocking creatures. Every such ability's cost is added up and locked in once the
/// blockers are declared (CR 509.1d); the defending player may activate mana abilities and pays it all (CR 509.1e-f), or
/// declares again (CR 509.1, 734). A cost is never a requirement: a creature that must block if able need not make a block
/// that costs something (CR 509.1c).
pub type BlockCostRule = fn(&dyn Query, &Asker, ObjectId, ObjectId) -> Option<ManaCost>;

/// A fixed cost for each attack to which `applies` is true (CR 508.1h-j).
/// Flooded Woodlands and Reclamation ask for a land per matching attacker;
/// Leviathan asks for two Islands. The declaring player pays, with filters and
/// self references read from this rule's source and linked text. All applicable
/// costs are locked after attackers tap, before mana abilities, then paid by
/// the ordinary cost scheduler in the payer's chosen order. Announced X and
/// optional cost announcements are not part of this fixed-cost interface.
#[derive(Clone, Copy)]
pub struct AttackPayment {
    pub applies: fn(&dyn Query, &Asker, ObjectId, Target) -> bool,
    /// Mana, if any, and one sacrifice of permanents and nothing else (`CardTable::new` refuses any other): what the
    /// declaration's validator can judge payable before it is paid (`AttackRules::sacrifices`, CR 508.1j). A card whose
    /// attacks cost anything else extends that judgment first.
    pub cost: Cost,
    /// The rule makes one permanent payment for all matching attacks (for example, sacrifice a land for each).
    /// Different rule sources remain separate payments.
    pub grouped: bool,
    /// One permanent of the sacrifice, with its article, and several, as the rule names them ("a land", "lands"): how a
    /// client says what attacking costs. In the card's printed words: shown read through the words of its text (CR 612.1,
    /// `AttackSacrifice::words`), so Leviathan's "an Island" reads "a Swamp" once its Island became Swamp.
    pub one: &'static str,
    pub many: &'static str,
}

/// A static ability that says how many creatures may attack a given player, planeswalker or battle in one declaration of
/// attackers (CR 508.1c): asked, while the object that has it is on the battlefield with its abilities, of every player,
/// planeswalker and battle a creature could attack; `None` when this ability limits none, else the most that may attack
/// it, the smallest where several abilities limit the same target. It caps the declaration alone: a creature put onto the
/// battlefield attacking that target, or stated to be attacking it, is not under it (CR 508.4c), nor is a change of what
/// an already-attacking creature attacks (the ruling on Tomik, Orzhov Lawmage).
///
/// What the target itself is, and what it has, is the rule's to check, not the core's: the core reads a rule only while
/// its source has its abilities. A cap an ability gives the target - Tomik, Orzhov Lawmage's "Planeswalkers you control
/// have 'No more than one creature can attack this planeswalker each combat.'" - is the target's ability, which layer 6
/// gives or takes in timestamp order (CR 613.1f, 613.7): the source grants it as a delayed ability
/// (`statics::grant_delayed_ability`) and the rule asks whether the target has it (`q.chars(id).abilities` holds that
/// `AbilityRef`), never whether the target has lost all its abilities - a "loses all abilities" older than the grant
/// leaves the target the granted ability. Any condition on the source is the rule's too, as Mirri, Weatherlight Duelist's
/// is on her being tapped. The same cap printed on the permanent it protects (The Eternal Wanderer) needs neither.
/// Printed: The Eternal Wanderer and Tomik's granted form (a planeswalker); Judoon Enforcers and, while tapped, Mirri,
/// Weatherlight Duelist (the source's controller).
pub type AttackLimitRule = fn(&dyn Query, &Asker, Target) -> Option<u32>;

/// What a [`TargetingRule`] changes about targeting.
#[derive(Clone, Copy, Debug)]
pub enum TargetingRuleKind {
    /// The creatures it names "can be the targets of spells and abilities as though they didn't have hexproof" (CR 702.11b,
    /// 609.4): hexproof, granted before or after, does not stop targeting them. Shroud and protection still do.
    IgnoreHexproof,
    /// "Ward abilities of those creatures don't trigger" (CR 702.21a): a ward ability of the object it names does not trigger
    /// when it becomes a target.
    SuppressWard,
    /// "[It] can't be the target of [spells or abilities ...]" (CR 601.2c, 602.2b, 603.3d, 608.2b): the objects it names
    /// can't be chosen as a target of a spell or ability the function says - and a target that has become one of them
    /// is illegal as the spell or ability resolves. "Thrun can't be the target of nongreen spells your opponents control or
    /// abilities from nongreen sources your opponents control" (Thrun, Breaker of Silence), "This creature can't be the
    /// target of black or red spells your opponents control" (Fiendslayer Paladin), "Creatures you control can't be the
    /// targets of blue spells or abilities from blue sources" (Spellbane Centaur). No hexproof ability (CR 702.11d is the
    /// keyword): what lets a player target as though there were no hexproof (CR 702.11e) does not lift it.
    Forbid(TargetingForbid),
    /// "[It] can't be enchanted by other Auras" (CR 303.4: "Other effects can limit what a permanent can be enchanted by"):
    /// the objects it names can't be enchanted by an Aura other than the rule's source. It is no targeting restriction: an
    /// Aura spell's legal targets are its enchant ability's alone (CR 303.4a, 115.1b, 702.5a), so another Aura spell may
    /// target them, and as it resolves it is put into its owner's graveyard instead of entering (CR 303.4i). An Aura can't
    /// enter attached to them (CR 303.4f, 303.4i) nor move onto them (CR 303.4j), and an
    /// Aura already attached to one is put into its owner's graveyard (CR 303.4c, 704.5m) - Consecrate Land's ruling: "those
    /// Auras are put into their owners' graveyards". Each such rule names its own source the one exception, so two of them on
    /// one object leave no Aura it may have, and the two remove each other. Consecrate Land and Anti-Magic Aura print it
    /// (`cantrip_mechanics::attach::ENCHANTED_NO_OTHER_AURAS`).
    NoOtherAuras,
    /// "[They] can't be enchanted. This effect doesn't remove Auras already attached to [them]" (CR 303.4: "Other effects can
    /// limit what a permanent can be enchanted by"; the wording of CR 702.16n): the objects it names can't become enchanted -
    /// by any Aura, the rule's source included - and nothing more. An Aura entering attached to one, an Aura spell resolving
    /// included, does not enter (CR 303.4f, 303.4i), and one on the battlefield does not move onto it (CR 303.4j, 701.3b); as
    /// with `NoOtherAuras`, an Aura spell may still target it (CR 303.4a, 115.1b, 702.5a). An Aura already attached stays,
    /// however and whenever it became attached - while the rule did not name the object, or before the rule's source
    /// arrived - and is not put into its owner's graveyard (CR 303.4c, 704.5m do not apply). "Attaching" an Aura to the object
    /// it is already attached to does nothing (CR 701.3b), so nothing here is asked of it. Guardian Beast prints it, for its
    /// controller's noncreature artifacts while it is untapped.
    NoNewAuras,
}

/// The rule of a `TargetingRuleKind::Forbid`: asked of the static ability's source, the spell or ability that would
/// target (`Asker::spell` tells which; `Asker::controller` controls it), and the characteristics of its source - the spell
/// itself, or the ability's source as it is now or as it last existed (CR 608.2b, 113.7a) - read as the targets are chosen
/// and again as it resolves. True when it can't target. A color word it reads is read through the words of the static
/// ability's source (CR 612.1, `LayerQuery::words`).
///
/// Which spell or ability it is - not only what its source is - is `Asker::targeting`: the face of the card the spell is, or
/// the very ability (its card and its place in that card's list), wherever the targets are judged - chosen as it is cast,
/// activated or put on the stack triggered, changed or chosen anew for a copy (CR 115.7, 707.10c), and again as it resolves
/// (CR 608.2b), its source gone or not. A rule that refuses particular spells and abilities by name names them with
/// [`Targeter`]: "This creature can't be the target of spells that can target only Walls or of abilities that can target
/// only Walls" (Wall of Shadows) lists the ones that can. The function reads the game too (`LayerQuery`), so a category no
/// keyword has - a quality of the spell's mana value, its modes, its controller's history - is the card's to write here.
pub type TargetingForbid = fn(&dyn LayerQuery, ObjectId, &Asker, &Chars) -> bool;

/// One spell or one ability of a card, as another card's targeting rule names it (`TargetingForbid`, `Asker::targeting`):
/// the spell a card - or the face, split half or Adventure it is cast as (CR 709.3, 716.3, 712.6) - is, or one ability its
/// card prints, named by that card's definition and the ability's own text. Named through the definition (`&super::tunnel::CARD`)
/// and the text, never a bare index: the ability is found in the card's `abilities` (or `delayed`) as the static that holds
/// the name is compiled, and a text that names no ability of that card, or more than one, fails the build - so an ability
/// reordered, reworded or removed in its card's file is never silently another one.
///
/// It is the ability wherever it is: printed on its card, on a copy of the card (CR 707.2), given to another object by an
/// effect that grants that card's abilities (CR 613.1f: Koh, the Face Stealer, Necrotic Ooze), or on the stack after its
/// source has left (CR 113.7a), and a copy of the spell or ability (CR 707.10). A spell is the face it is cast as - on the
/// stack, a copy of it too - so a card's whole spell is named by its definition and each half by its half's.
///
/// ```
/// use cantrip_api::*;
/// fn nothing(_: &mut dyn Game, _: &StackItem) -> Result<(), Suspend> { Ok(()) }
/// static TEAM: CardDef = CardDef { abilities: &[ability(TAP, nothing, "{T}: Destroy target Wall.")], ..CardDef::BLANK };
/// static NAMED: Targeter = Targeter::ability(&TEAM, "{T}: Destroy target Wall.");
/// ```
///
/// A text the card has no ability with does not build:
///
/// ```compile_fail
/// use cantrip_api::*;
/// fn nothing(_: &mut dyn Game, _: &StackItem) -> Result<(), Suspend> { Ok(()) }
/// static TEAM: CardDef = CardDef { abilities: &[ability(TAP, nothing, "{T}: Destroy target Wall.")], ..CardDef::BLANK };
/// static NAMED: Targeter = Targeter::ability(&TEAM, "{T}: Destroy target Walls.");
/// ```
#[derive(Clone, Copy)]
pub struct Targeter {
    card: &'static CardDef,
    /// The ability as `AbilityRef::index` numbers it: its place in `abilities`, or `DELAYED` past it in `delayed`; for the
    /// spell, `AbilityRef::SPELL`.
    index: u8,
}

impl Targeter {
    /// The spell `card` is - a card, or the face, half or Adventure of one it is cast as.
    pub const fn spell(card: &'static CardDef) -> Targeter {
        Targeter { card, index: AbilityRef::SPELL }
    }

    /// The ability of `card` whose text is `text`, exactly as its card's file writes it ("{T}: Destroy target Wall."): one of
    /// its printed abilities, or one of the abilities its effects create (`CardDef::delayed`, a reflexive or delayed
    /// triggered ability). Evaluated as a constant: a text that matches no ability of the card, or several, stops the build.
    pub const fn ability(card: &'static CardDef, text: &'static str) -> Targeter {
        let mut found: Option<u8> = None;
        let mut i = 0;
        while i < card.abilities.len() {
            if const_str_eq(ability_text(&card.abilities[i]), text) {
                assert!(found.is_none(), "Targeter::ability: two abilities of the card have this text");
                found = Some(i as u8);
            }
            i += 1;
        }
        let mut k = 0;
        while k < card.delayed.len() {
            if const_str_eq(ability_text(&card.delayed[k]), text) {
                assert!(found.is_none(), "Targeter::ability: two abilities of the card have this text");
                found = Some(AbilityRef::DELAYED + k as u8);
            }
            k += 1;
        }
        match found {
            Some(index) => Targeter { card, index },
            None => panic!("Targeter::ability: no ability of the card has this text"),
        }
    }

    /// Whether `asker`, a spell or ability about to target or targeting (`TargetingForbid`), is this one.
    pub fn is(&self, q: &dyn LayerQuery, asker: &Asker) -> bool {
        asker.targeting(q.cards(), q.state()).is_some_and(|r| r.index == self.index && std::ptr::eq(q.cards().get(r.card), self.card))
    }

    /// Whether `asker` is any of `list`.
    pub fn any(list: &[Targeter], q: &dyn LayerQuery, asker: &Asker) -> bool {
        let Some(r) = asker.targeting(q.cards(), q.state()) else { return false };
        let card = q.cards().get(r.card);
        list.iter().any(|t| t.index == r.index && std::ptr::eq(card, t.card))
    }
}

/// An ability's text (`AbilityDef::text`), as a constant.
const fn ability_text(def: &AbilityDef) -> &'static str {
    match def {
        AbilityDef::Activated(a) => a.text,
        AbilityDef::Triggered(t) => t.text,
        AbilityDef::Static(s) => s.text,
        AbilityDef::PlayRule(p) => p.text,
        AbilityDef::RegenerationBan(ban) => ban.text,
        AbilityDef::BlockAllowance(allowance) => allowance.text,
        AbilityDef::BandsWithOthers(bands) => bands.text,
        AbilityDef::TriggersAgain(again) => again.text,
        AbilityDef::GrantedWay(way) => way.text,
    }
}

const fn const_str_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// A static ability that changes targeting rules - or what may enchant (`TargetingRuleKind::NoOtherAuras`, `NoNewAuras`) - for
/// the objects it names (CR 604, 609.4), while its source is on the battlefield: `applies` is asked of the source and of an
/// object that is or would be a target or a host, and sees the layers as they are before the abilities layer. "Creatures your opponents control can be the targets of spells and abilities as though they
/// didn't have hexproof. Ward abilities of those creatures don't trigger" (Nowhere to Run).
#[derive(Clone, Copy)]
pub struct TargetingRule {
    pub kind: TargetingRuleKind,
    pub applies: fn(&dyn LayerQuery, ObjectId, ObjectId) -> bool,
}

/// A static ability that gives players a keyword ability (CR 702.18a "This permanent or player can't be the target of
/// spells or abilities", 702.11c), while its source is on the battlefield with its abilities: `applies` is asked of the
/// source and a player. Shroud and hexproof are the keywords a player can have; "You have shroud" (True Believer, Ivory
/// Mask) and "You have hexproof" (Leyline of Sanctity) print it. `cantrip_mechanics::statics` has the shared ones.
#[derive(Clone, Copy)]
pub struct PlayerKeywordRule {
    pub keyword: Keyword,
    pub applies: fn(&dyn LayerQuery, ObjectId, PlayerId) -> bool,
}

/// A static ability that gives players protection (CR 702.16), while its source is on the battlefield with its abilities:
/// `applies` is asked of the source and a player, and `apply` gives a player it applies to the protection, both seeing the
/// layers as they are before the abilities layer. `apply` is what a static ability giving a permanent the same protection
/// has (`StaticDef::apply`): it writes the protection fields of a `Chars` that has nothing else (`Chars::PLAYER`), so a
/// player's protection can be from anything a permanent's can (CR 702.16a) and covers a source by the same question
/// (`Chars::protected_from_by`). "You and creatures you control have protection from [quality]" is one `apply` in two rules.
///
/// The protected player can't be targeted by spells with the quality or abilities of sources with it (CR 702.16b), can't be
/// enchanted by Auras with it (CR 702.16c), and damage from sources with it is prevented (CR 702.16e); nothing else changes -
/// an effect that targets no one still applies to them. From a player, the quality is being controlled by that player, or
/// owned by them while no one controls it (CR 702.16k). Absolute Virtue prints protection from each opponent (CR 702.16i).
#[derive(Clone, Copy)]
pub struct PlayerProtectionRule {
    pub applies: fn(&dyn LayerQuery, ObjectId, PlayerId) -> bool,
    pub apply: fn(&dyn LayerQuery, ObjectId, &mut Chars),
}

/// A triggered ability that an event would trigger, as a [`TriggerRule`] or an [`AdditionalTrigger`] is asked about it: its
/// source (a permanent, or a card in another zone whose ability functions there), the player who would control it, and its
/// definition.
#[derive(Clone, Copy)]
pub struct Triggering<'a> {
    pub source: ObjectId,
    pub controller: PlayerId,
    pub def: &'a TriggeredDef,
    /// It is an ability of a permanent: its source is on the battlefield, or was there as it last existed for an ability
    /// that looks back (CR 603.10a). What "a triggered ability of a permanent you control" and "abilities of permanents your
    /// opponents control" ask. False for a card in another zone, an emblem (CR 114.4), and a delayed triggered ability,
    /// which is no ability the object has (CR 603.2d, 603.7).
    pub permanent: bool,
    /// It looks back in time on the event it triggers on (CR 603.10, `CardTable::looks_back`): what stops it triggering or
    /// makes it trigger again is what was on the battlefield just before the event.
    pub looks_back: bool,
    /// Its trigger condition asked of another event exactly as it was asked of the event it matched - the same game (the
    /// board then, for one that looks back), the same asker and text: what tells which part of the event the condition
    /// names (`on_sacrifice`). Asked only when a rule needs it, so a triggering nothing asks about pays nothing. None for an
    /// ability whose event the rules fix - a player's inherent ability, a delayed "when any of them leaves the battlefield" -
    /// which names no sacrifice.
    pub condition: Option<&'a dyn Fn(&Event) -> bool>,
}

impl Triggering<'_> {
    /// Whether it is "a triggered ability of a permanent [`player`] controls" (CR 603.2d): the permanent as it is now, or as it
    /// last existed for an ability that looks back.
    pub fn of_a_permanent_controlled_by(&self, player: PlayerId) -> bool {
        self.permanent && self.controller == player
    }

    /// Whether its trigger event is the sacrifice (CR 701.21a) that `event` is, rather than the zone change the sacrifice
    /// made: its condition matched this sacrifice and would not have matched the same move for any other reason. "Whenever
    /// you sacrifice a creature" and "when you sacrifice this" name the sacrifice; "whenever a creature dies", "whenever an
    /// artifact is put into a graveyard from the battlefield" and "when this leaves the battlefield" name the move, whatever
    /// made it (the rulings of Hushbringer, Teysa Karlov and Drivnod, Carnage Dominus: "an ability that triggers on an event
    /// that causes a creature to die" is not triggered by the dying). The rules decide it from what the condition names, so
    /// the engine derives it from the condition itself and no card states it.
    pub fn on_sacrifice(&self, event: &Event) -> bool {
        let Event::ZoneChange { reason: ZoneReason::Sacrifice, .. } = *event else { return false };
        let mut moved = *event;
        if let Event::ZoneChange { reason, .. } = &mut moved {
            *reason = ZoneReason::Other;
        }
        self.condition.is_some_and(|matches| !matches(&moved))
    }
}

/// A static ability that stops abilities from triggering (CR 603.2, 603.2g, 604.1): "Creatures entering don't cause abilities
/// to trigger" (Torpor Orb, Tocatli Honor Guard, Hushwing Gryff), "Artifacts and creatures entering ..." (Doorkeeper Thrull),
/// "Creatures entering or dying ..." (Hushbringer), "Permanents entering don't cause abilities of permanents your opponents
/// control to trigger" (Elesh Norn, Mother of Machines). Asked, with the rule's own asker, of one event and one triggered
/// ability that event matched; true stops that ability triggering on that event, and it is not put on the stack nor counted
/// against "triggers only N times each turn". Another event of the same batch still triggers it.
///
/// Which rules are asked is the core's (CR 603.10): for an ability that triggers on the board as it is after the event (an
/// enters ability, CR 603.6a), the permanents on the battlefield after it, so a rule entering with the permanent applies
/// (the rulings: "If Torpor Orb and a creature enter the battlefield at the same time ..."); for a leaves-the-battlefield
/// ability, which looks back (CR 603.10a), those on the battlefield before it, so one leaving with the dying creature applies
/// too. What an event is about is judged by the rule through `Query`: an entering permanent as it is on the battlefield, its
/// continuous effects applied (the rulings' Opalescence and March of the Machines), a creature that died as it last was there
/// (`Query::chars` of the old object). Replacement effects and "as [this] enters" (CR 614.1c, 614.12) are not triggered
/// abilities and are never asked about.
pub type TriggerRule = fn(&dyn Query, &Asker, &Event, &Triggering) -> bool;

/// A static ability that makes triggered abilities trigger an additional time (CR 603.2d): "If a permanent entering causes a
/// triggered ability of a permanent you control to trigger, that ability triggers an additional time" (Elesh Norn, Mother of
/// Machines, Yarok, Panharmonicon), "If a creature dying causes ..." (Teysa Karlov), "If a triggered ability of a Shaman or
/// another Wizard you control triggers ..." (Harmonic Prodigy). Asked as a [`TriggerRule`] is, of one event and one triggered
/// ability that event triggered and nothing stopped; true makes that ability trigger once more on that event. Each such
/// static ability adds one: two Elesh Norns make three (the rulings), and a "one or more" ability that triggers once for a
/// batch (CR 603.2c) triggers once more for each ability that applies to any of the batch's events. "That many times" is
/// each a separate triggering (CR 603.2d): each is put on the stack with its own modes and targets, and each is counted
/// against "triggers only N times each turn" (no numbered rule; CR 603.2h is "do this only once each turn"). Which static abilities are asked follows CR 603.10 as for
/// `TriggerRule` (one entering or dying with the event applies), and a delayed triggered ability is never asked about.
pub type AdditionalTrigger = fn(&dyn Query, &Asker, &Event, &Triggering) -> bool;

/// The turn that would begin, as a [`TurnBeginRule`] is asked about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TurnBeginning {
    /// The player whose turn it is.
    pub player: PlayerId,
    /// Whether it is an extra turn (CR 500.7): one an effect created ("an 'extra turn' is any turn created by a spell or
    /// ability", the rulings of the cards that skip them), whoever created it and during whatever turn. The turn of the
    /// ordinary rotation a player takes because an extra turn was skipped is not one.
    pub extra: bool,
}

/// A replacement of a turn beginning (CR 614.10, 500.11), a static ability of a permanent: the turn is skipped instead - it
/// never begins, so it is not taken: its steps, its untap and its number are not used, nothing "at the beginning of" it
/// triggers, nothing waiting for "your next turn" is used up by it (CR 614.10a), and the next turn begins in its place. Two
/// kinds are printed:
///
/// - "If you would begin your turn while [condition], you may skip that turn instead. If you do, [on_skip]" (Time Vault):
///   `question` is `Some`, asked of its controller, and only of a turn of its controller's own;
/// - "If [a player / an opponent] would begin an extra turn, that player skips that turn instead" (Trouble in Pairs,
///   Stranglehold, Ugin's Nexus, Gerrard's Hourglass Pendant): `question` is `None`, and it skips every turn it `applies`
///   to, whoever's it is - its controller's or another player's - and is never used up.
///
/// The player whose turn it is chooses among those that apply with the effects that make them skip their next turn
/// (CR 616.1, `turn_skip` in `cantrip-rules`). The source's abilities are read as the turn would begin: one that has left the
/// battlefield, or lost its abilities, skips nothing (Trouble in Pairs's ruling: "if Trouble in Pairs leaves the battlefield
/// before that happens, the extra turns will be unaffected").
#[derive(Clone, Copy)]
pub struct TurnBeginRule {
    /// Whether it applies to the turn that would begin, judged on the board as it is. The asker's controller is the
    /// permanent's controller now.
    pub applies: fn(&dyn Query, &Asker, TurnBeginning) -> bool,
    /// What the effect does once it has skipped the turn ("If you do, untap this artifact"); `None` for nothing more.
    pub on_skip: Option<fn(&mut dyn Game, &Asker) -> Result<(), Suspend>>,
    /// For "you may skip that turn instead", what its controller is asked, in the card's words; `None` for "skips that turn
    /// instead", which must be applied.
    pub question: Option<&'static Question>,
    /// What it does, for the player who orders it with another effect that would skip the turn (CR 616.1): "you skip this
    /// turn and untap it".
    pub hint: &'static str,
}

/// A replacement of the draw step beginning (CR 614.10, 500.11): "if you would begin your draw step, you may skip that step
/// instead. If you do, [on_skip]". Fasting. It is the draw step of its controller's turn alone that it may skip, and nothing
/// of a skipped draw step happens: no draw, no "at the beginning of" trigger, no priority. A static ability that must skip
/// the same step (`SkipStep`: Necropotence) leaves its controller the choice which applies (CR 616.1), so it is still asked:
/// declining leaves the step to the effect that must skip it.
#[derive(Clone, Copy)]
pub struct StepBeginRule {
    /// What the effect does once its controller has chosen to skip the draw step.
    pub on_skip: fn(&mut dyn Game, &Asker) -> Result<(), Suspend>,
    /// What its controller is asked, in the card's words.
    pub question: &'static Question,
}

/// The condition of a "for as long as" duration a card's spell or ability gives its effect (CR 611.2b), as
/// `Duration::AsLongAs`: Old Man of the Sea's "for as long as this creature remains tapped and that creature's power remains
/// less than or equal to this creature's power".
#[derive(Clone, Copy)]
pub struct Lasting {
    /// The condition after "for as long as", for the client: `{source}` is where the name of the effect's source goes.
    pub text: &'static str,
    /// Whether the condition is still true of the effect (its source and the object it affects), judged on the game now.
    pub holds: fn(&dyn Query, &ContinuousEffect) -> bool,
}

/// What a spell or ability may be forbidden to cause a player to do (`CauseRule`, CR 101.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CauseKind {
    /// Discard cards (CR 701.9).
    Discard,
    /// Sacrifice permanents (CR 701.21).
    Sacrifice,
    /// Search a library (CR 701.23): the one of `library`'s owner.
    Search { library: PlayerId },
}

/// A static ability that says whether a spell or ability may cause a player to discard cards, sacrifice permanents or search
/// a library (CR 101.2): true allows it. `causer` is the controller of the spell or ability, `player` who would do it.
/// "Spells and abilities your opponents control can't cause you to discard cards or sacrifice permanents."
pub type CauseRule = fn(&dyn Query, &Asker, PlayerId, PlayerId, CauseKind) -> bool;

/// A static ability that says some damage can't be prevented (CR 615.12): true for the damage a source is about to deal to
/// a recipient - whom the damage would be dealt to now, as the effects applied so far have left it (CR 616.1f) - `combat`
/// or not. "Combat damage that would be dealt by creatures you control can't be prevented"; "if Lava Burst would deal
/// damage to a creature, that damage can't be prevented".
pub type UnpreventableRule = fn(&dyn Query, &Asker, ObjectId, Target, bool) -> bool;

/// A static ability that says some damage can't be dealt instead to another permanent or player: no redirection effect
/// (CR 614.9) applies to it, whole or in part. True, as `UnpreventableRule` is, for the damage a source is about to deal to
/// the recipient it would be dealt to now. Lava Burst's "that damage can't be ... dealt instead to another permanent or
/// player".
pub type UnredirectableRule = fn(&dyn Query, &Asker, ObjectId, Target, bool) -> bool;

/// A static ability that says an activated or triggered ability on the stack can't be countered (CR 101.2, 701.6a): true
/// for `item`, asked as an effect would counter it. Spider-Punk's "Spells and abilities can't be countered" (its spells half
/// is a layer 6 static granting `Keyword::CantBeCountered`, as a spell's own "can't be countered" is).
pub type UncounterableAbilityRule = fn(&dyn Query, &Asker, &StackItem) -> bool;

/// A static ability that says some unspent mana is not lost as steps and phases end (CR 106.4, 500.5): true for the mana
/// of one type in a player's pool. "You don't lose unspent red mana as steps and phases end" (Electro, Assaulting Battery),
/// "... green mana ..." (Omnath, Locus of Mana), "Players don't lose unspent mana ..." (Upwelling).
pub type ManaKeptRule = fn(&dyn Query, &Asker, PlayerId, Mana) -> bool;

/// A static ability that says some unspent mana a player would lose becomes mana of one type instead (CR 106.4, 614.1a):
/// the type for `player`'s mana, if any. "If you would lose unspent mana, that mana becomes red instead" (Ozai, the Phoenix King).
pub type ManaLostBecomesRule = fn(&dyn Query, &Asker, PlayerId) -> Option<Mana>;

/// A static ability that says a player can't gain life (CR 119.7): true for `player`. "Players can't gain life" (Sunspine
/// Lynx), "Your opponents can't gain life" (Knight of Dusk's Shadow). `cantrip_mechanics::statics` has both.
pub type LifeGainRule = fn(&dyn Query, &Asker, PlayerId) -> bool;

/// A static ability that says a player can't gain control of a permanent (CR 101.2, 613.1b): true when `player` can't
/// gain control of the permanent `permanent`. Asked only as layer 2 would change that permanent's controller from the player
/// who controls it now to `player`, of the game as it is before the change - who controls the permanent and the source now
/// (`Query::controller`), whether the source is tapped - so a rule about "artifacts you control" protects its controller's
/// current artifacts, whoever that is. See `cantrip_rules::static_rules::cant_gain_control` for what a refused change
/// does. "As long as this creature is untapped, ... other players can't gain control of [noncreature artifacts you
/// control]" (Guardian Beast, the one printed card).
pub type ControlBan = fn(&dyn Query, &Asker, ObjectId, PlayerId) -> bool;

/// A static ability that limits the cards a player can draw (CR 121.2b, 121.3, 614.17): true when `player` can't draw `n` more
/// cards right now, the card about to be drawn being the first of them. "Each player can't draw more than one card each
/// turn" (Spirit of the Labyrinth), "each opponent can't draw more than one card each turn" (Narset, Parter of Veils;
/// Leovold, Emissary of Trest): `cantrip_mechanics::statics` has both. Asked by `Game::cant_draw`.
pub type DrawRule = fn(&dyn Query, &Asker, PlayerId, u32) -> bool;

/// A static ability that fixes the result of coins a player flips (CR 705.3): true when the coins `player` is about to flip
/// together come up heads and they win those flips, whatever the coins show and whether or not the flips were called. It is
/// asked once of each set of coins flipped together, before any of them is flipped (`cantrip_rules::static_rules::coin_flips_won_on_heads`). Edgar, King
/// of Figaro's "the first time you flip one or more coins each turn, those coins come up heads and you win those flips".
pub type CoinFlipRule = fn(&dyn Query, &Asker, PlayerId) -> bool;


/// A static ability that says a player can't lose life (CR 119.8): true for `player`. Platinum Emperion's "your life total
/// can't change" is this and a `LifeGainRule` together.
pub type LifeLossRule = fn(&dyn Query, &Asker, PlayerId) -> bool;

/// A static ability that says a player doesn't lose the game (CR 104.3): true for `player` and the way they would lose.
/// "You can't lose the game" is true for every reason (Platinum Angel); "you don't lose the game for having 0 or less life"
/// for `LossReason::Life` alone (Phyrexian Unlife).
pub type LossRule = fn(&dyn Query, &Asker, PlayerId, crate::event::LossReason) -> bool;

/// A static ability that says a player can't win the game (CR 104.2b): true for `player`. Platinum Angel's "your opponents
/// can't win the game".
pub type WinRule = fn(&dyn Query, &Asker, PlayerId) -> bool;

/// A static ability under which damage dealt to `player` is dealt as though its source had infect (CR 702.90b): true for
/// that player now. Phyrexian Unlife.
pub type InfectDamageRule = fn(&dyn Query, &Asker, PlayerId) -> bool;

/// A static ability under which a source is colorless as a source of damage, without being colorless (CR 604.1, 609.7,
/// 702.16e): true for a source whose own colors are `colors` and which is, or last was, in the zone `zone` -
/// `ZoneKind::Battlefield` for a permanent (one phased out included, as it last existed phased in, CR 702.26b),
/// `ZoneKind::Stack` for a spell. Ghostly Flame's "Black and/or red permanents and spells are colorless sources of damage".
/// What it changes is asked through `Query::damage_source_chars` and `Query::damage_colors`, never of the object's colors.
pub type ColorlessDamageSourceRule = fn(&dyn Query, &Asker, ColorSet, ZoneKind) -> bool;

/// A static ability that says a permanent can't have counters of a kind put on it (CR 122.6, 101.2): true for `object` as
/// it would have them - `controller` its controller then, which for a permanent entering with counters is the player it
/// enters under - and `kind`. Melira, Sylvok Outcast; Solemnity.
pub type CounterBan = fn(&dyn Query, &Asker, ObjectId, PlayerId, CounterKind) -> bool;

/// A static ability that says cards in some zones can't enter the battlefield (CR 101.2): whether `card` may be put onto
/// the battlefield from where it is now, false forbidding it. The card is judged as it exists in that zone, not as it would
/// exist on the battlefield (Grafdigger's Cage's ruling: a Phyrexian Metamorph in a graveyard is a creature card whatever it
/// would copy), and a card turned face down to be manifested or cloaked as the face-down card it then is (CR 701.40f,
/// 701.58f). Asked of every card put onto the battlefield from a zone other than the stack, by any effect or rule (a land
/// played too, CR 305.1); one that can't stays where it is, nothing of its entering asked or applied (CR 101.3).
/// "Creature cards in graveyards and libraries can't enter the battlefield" (Grafdigger's Cage), "creature cards in
/// graveyards ..." (Kunoros, Hound of Athreos), "permanent cards in graveyards ..." (Soulless Jailer), "nonland permanent
/// cards in graveyards and libraries ..." (Weathered Runestone).
pub type EnterRule = fn(&dyn Query, &Asker, ObjectId) -> bool;

/// A static ability that says some permanents can't enter the battlefield (CR 101.2, 614.17): whether `permanent`, about to
/// enter, may, false forbidding it. Unlike an `EnterRule`, which names cards where they are, it is judged on the permanent as
/// it would exist on the battlefield (CR 614.17d) - `Query::chars` of it answers so - with the replacement effects that have
/// modified how it enters so far (an "enters as a copy", CR 616.1c), its own static abilities and the continuous effects that
/// would apply to it there. Asked of every permanent about to enter, from anywhere and however - a card put there, a land
/// played, a permanent spell resolving, a token created - before any replacement effect modifies its entry and again after
/// each one does; once one forbids it, the event can't happen, and no other replacement effect modifies or replaces it
/// (CR 614.17c): a card stays where it is, a permanent spell is put into its owner's graveyard (CR 608.3e), a token is not
/// created. "Lands can't enter the battlefield" (Worms of the Earth: a Clone entering as a copy of Dryad Arbor can't, the
/// example of CR 608.3e).
pub type PermanentEnterRule = fn(&dyn Query, &Asker, ObjectId) -> bool;

/// A static ability that says some lands can't be played (CR 101.2, 305.1, 116.2a): whether `player` may play `land`, a card
/// where it is now, as `face` - the card itself, or the land back face of a modal double-faced card (CR 712.9) - false
/// forbidding it. It is asked of every land play whatever allows it: from a hand by the rules, from a graveyard, a
/// library's top or exile by a permission or a way a permanent gives, and a land an effect has its controller play as it
/// resolves (CR 305.1, 608.2g). A restriction takes precedence over any permission to play (CR 101.2). It says nothing of a
/// land put onto the battlefield by an effect, which is not played (`EnterRule` is for that). "Your opponents can't play
/// land cards from graveyards" (Tomik, Distinguished Advokist) reads the player and the zone; "you can't play lands"
/// (Aggressive Mining) the player alone; "players can't play nonbasic lands with the same name as a nontoken permanent"
/// (Cornered Market) the face.
pub type LandPlayRule = fn(&dyn Query, &Asker, PlayerId, ObjectId, CardId) -> bool;

/// The counters a player may get (CR 122.1), for `PlayerCounterBan`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlayerCounter {
    Poison,
    Energy,
    Experience,
    /// Rad counters (CR 122.1i, 729).
    Rad,
}

/// A static ability that says a player can't get counters of a kind (CR 122.1, 101.2): true for `player` and `kind`.
/// Melira, Sylvok Outcast's "you can't get poison counters"; Solemnity's "players can't get counters".
pub type PlayerCounterBan = fn(&dyn Query, &Asker, PlayerId, PlayerCounter) -> bool;

/// What a cost is paid for, as a `CostBan` reads it: casting a spell (CR 601.2h), or activating an activated ability that
/// is a mana ability (CR 605.1a, 605.3a) or one that isn't (CR 602.2b). A cost paid as a spell or ability resolves (CR
/// 118.12) and a special action's (CR 116.2) are none of these, and no `CostBan` reaches them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CostFor {
    Spell,
    Ability,
    ManaAbility,
}

/// A payment a `CostBan` may forbid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CostPayment {
    /// Paying more than 0 life (CR 119.4): 0 life can always be paid, even when an effect says life can't be (CR 119.4b,
    /// 118.3b), so a payment of 0 is never asked about.
    Life,
    /// Sacrificing this permanent (CR 701.21a), judged as it is now.
    Sacrifice(ObjectId),
    /// Returning this permanent to its owner's hand to pay a beam me up cost.
    BeamUp(ObjectId),
}

/// A static ability that forbids some payments of the costs to cast spells and activate abilities (CR 101.2, 118.3, 601.2h,
/// 602.2b): true when `player` can't make `payment` for a cost paid for `paid_for`. It stops the action, not words on a card
/// (Angel of Jubilation's ruling: "Sacrifice an artifact" may still be paid with a noncreature artifact), so a cost that
/// can only be paid that way can't be paid, and its spell can't be cast or its ability activated - while a cost with
/// another way to pay it (Phyrexian mana's color, a land for "sacrifice a permanent") is paid that way. What a resolving
/// spell or ability has a player pay is untouched. Yasharn, Implacable Earth ("Players can't pay life or sacrifice nonland
/// permanents to cast spells or activate abilities"), Angel of Jubilation ("... or sacrifice creatures ..."), Karn's Sylex
/// ("Players can't pay life to cast spells or to activate abilities that aren't mana abilities").
pub type CostBan = fn(&dyn Query, &Asker, PlayerId, CostFor, CostPayment) -> bool;

/// A static ability that lets a player pay life rather than pay the mana of a colored symbol in a cost (CR 601.2h, 118.3):
/// K'rrik, Son of Yawgmoth's "For each {B} in a cost, you may pay 2 life rather than pay that mana". It reaches any cost the
/// player pays - a spell's, an activated ability's (a mana ability's too), a special action's, one paid as a spell or ability
/// resolves (K'rrik's rulings: "Any time you pay mana, that's a cost") - and changes only how a symbol is paid, never the
/// cost or its mana value. It reaches each symbol of `color`, and a hybrid symbol with `color` for a half, chosen to be paid
/// with that half (its ruling: "you choose how you'll pay it before you do so"); never generic mana, even one only mana of
/// `color` may pay. `payer` says whom it is for: true for a player it lets pay so ("you": the source's controller, read as
/// the life is paid, so a stolen source serves its new controller). Several such abilities give each symbol one choice,
/// never two payments.
#[derive(Clone, Copy)]
pub struct LifeForSymbol {
    pub color: Color,
    /// The life paid for each symbol.
    pub life: u8,
    pub payer: fn(&dyn Query, &Asker, PlayerId) -> bool,
}

/// A static ability that says permanents can't be sacrificed (CR 101.2, 701.21a): true for a permanent on the battlefield that
/// can't be, judged as it is now. It is the source's effect, no ability of the permanent, so one that loses its abilities is
/// still under it: Assault Suit's "equipped creature ... can't be sacrificed", Garland, Royal Kidnapper's "creatures you
/// control but don't own ... can't be sacrificed". A permanent's own "this permanent can't be sacrificed", printed or
/// granted, is `Keyword::CantBeSacrificed`; the core reads both (`Game::can_sacrifice`).
pub type SacrificeBan = fn(&dyn Query, &Asker, ObjectId) -> bool;

/// A static ability saying a permanent can't be regenerated (CR 101.2, 701.19b-c).
/// The source's abilities must function, but losing the affected permanent's
/// abilities does not end the prohibition. Bone Shaman grants such an ability;
/// Incinerate and Hurr Jackal make the same prohibition as a resolved effect.
pub type RegenerationBan = fn(&dyn Query, &Asker, ObjectId) -> bool;

/// A static ability that says face-down permanents can't be turned face up (CR 101.2, 708.7): true for a face-down
/// permanent on the battlefield that can't be, judged as it is now. "Can't" beats every "can" (CR 101.2), so it stops each
/// way the rules or an effect turn it up - the special actions for its mana cost (CR 701.40b, 701.58b), its morph cost
/// (CR 702.37e) and its disguise cost (CR 702.168d), and "turn it face up" as an instruction. It is the source's effect, no
/// ability of the permanent, so one that loses its abilities is still under it: Unable to Scream's "as long as enchanted
/// creature is face down, it can't be turned face up" (`cantrip_mechanics::attach::attached_to_it`), Karlov Watchdog's
/// "permanents your opponents control can't be turned face up during your turn". The core reads it wherever a permanent
/// would be turned face up.
pub type FaceUpBan = fn(&dyn Query, &Asker, ObjectId) -> bool;

/// A static ability that says permanents can't become suspected (CR 701.60, 101.2): true for a permanent that can't be,
/// judged as it is now. "Can't" beats the instruction to suspect it, so a spell or ability that suspects it does nothing to
/// it. It is the source's effect, no ability of the permanent, so one that loses its abilities is still under it (CR 613.1f):
/// Airtight Alibi's "enchanted creature ... can't become suspected" (`cantrip_mechanics::attach::attached_to_it`). A
/// permanent that is already suspected stays so (`Game::unsuspect` ends that). The core reads it wherever a permanent
/// would be suspected.
pub type SuspectBan = fn(&dyn Query, &Asker, ObjectId) -> bool;

/// A static ability that says permanents don't untap during their controllers' untap steps (CR 502.3): true for a permanent
/// of the active player, judged as it is now, before anything untaps. It is the source's effect, no ability of the
/// permanent - "doesn't untap" has no "has" (CR 113.1a) - so one that loses its abilities is still under it (CR 613.1f), and
/// it is never in that permanent's keywords ("creatures with no abilities", Muraganda Petroglyphs, asks them): Intruder
/// Alarm's "creatures don't untap during their controllers' untap steps", Infinite Coursework's "enchanted creature ...
/// doesn't untap during its controller's untap step". A permanent's own, printed or granted, is `Keyword::DoesNotUntap`.
pub type UntapBan = fn(&dyn Query, &Asker, ObjectId) -> bool;

/// A limit on the active player's simultaneous untap (CR 502.3): Smoke limits
/// creatures, Damping Field artifacts and Winter Orb lands. Every applicable
/// limit constrains the same selection; a permanent of several kinds counts
/// toward each. This is neither an untap ban nor a limit on untapping by effects.
#[derive(Clone, Copy, Debug)]
pub struct UntapLimit {
    pub applies: fn(&dyn Query, &Asker, PlayerId) -> bool,
    pub permanents: ObjectFilter,
    pub amount: u32,
}

/// A static ability that skips a step for the players it names (CR 500.11, 614.10):
/// Stasis skips every untap step; Necropotence skips its controller's draw step.
/// The supported steps are Untap, Upkeep and Draw. No step begins, so neither
/// its actions nor beginning triggers occur.
#[derive(Clone, Copy, Debug)]
pub struct SkipStep {
    pub applies: fn(&dyn Query, &Asker, PlayerId) -> bool,
    pub step: Step,
}

/// A static ability that says a permanent can't phase in (CR 702.26a, 101.2), asked of the permanent that would phase in:
/// The City on the Edge of Forever's Human token, "Permanents can't phase in." A rule of the game, not an ability of the
/// permanent that would phase in, so it holds whatever abilities that one has lost (CR 613.1f).
pub type PhaseInBan = fn(&dyn Query, &Asker, ObjectId) -> bool;

/// A static ability that says permanents can't become untapped (CR 101.2, 701.26b): true for a permanent on the battlefield
/// that can't, judged as it is now. Unlike `UntapBan` it holds in the untap step and everywhere else - an effect that untaps
/// it, a stun counter that would replace its untap (CR 122.1d) - and it is the source's effect, no ability of the permanent,
/// so one that loses its abilities is still under it (CR 613.1f): Frozen in Ice's and Blossombind's "enchanted creature ...
/// can't become untapped".
pub type CantBecomeUntapped = fn(&dyn Query, &Asker, ObjectId) -> bool;

/// Whether a static ability makes this creature assign combat damage equal to its toughness rather than its power
/// (CR 510.1a): given the rule's own asker.
pub type DamageByToughnessRule = fn(&dyn Query, &Asker, ObjectId) -> bool;

/// "This creature stations Spacecraft and crews Vehicles as though its power were tripled" (CR 702.122b, 702.184a): the
/// power the creature whose ability it is counts with when tapped for a crew, saddle or station cost, from the power it
/// has and the permanent being crewed, saddled or stationed. The asker's source is that creature; the core asks it of no
/// other creature. Sulu, Heroic Helmsman.
pub type TapPowerRule = fn(&dyn Query, &Asker, i32, ObjectId) -> i32;

/// Whether a static ability makes this creature assign combat damage as though negative power were positive
/// (CR 510.1a, 609.4): given the rule's own asker. This changes combat assignment alone, never the creature's power.
pub type DamageByAbsolutePowerRule = fn(&dyn Query, &Asker, ObjectId) -> bool;

/// Whether a static ability makes this creature station permanents using its toughness rather than its power (CR 702.184c):
/// given the rule's own asker, and the creature as it last existed on the battlefield if it has left. It changes only how many
/// charge counters a station ability puts, never the creature's power.
pub type StationByToughnessRule = fn(&dyn Query, &Asker, ObjectId) -> bool;

/// Whether a static ability keeps the damage marked on this permanent through the cleanup step (CR 514.2): given the
/// rule's own asker. "Damage isn't removed from this creature during cleanup steps" (Ancient Adamantoise); "from creatures
/// your opponents control" (Patient Zero, Uthgardt Fury) and "from creatures" (Case of the Market Melee) are the same kind.
pub type DamageStaysRule = fn(&dyn Query, &Asker, ObjectId) -> bool;

/// Whether a static ability untaps this permanent during each untap step of a player other than the ability's controller
/// (CR 502.3, 611.3a), given the rule's own asker, read before anything untaps: "untap this artifact" (Bender's Waterskin) is
/// true of its source, "untap all permanents you control" (Seedborn Muse) of every permanent its controller controls.
pub type OthersUntapRule = fn(&dyn Query, &Asker, ObjectId) -> bool;

/// What a card's abilities ask of the mana spent about where it came from (CR 106.3, `CardDef::mana_told_apart`): whether the
/// asking object itself produced it ("using mana produced by [this]", Barracks of the Thousand), and whether its source was
/// one of these kinds as it produced it (`ManaFrom::kinds`), whatever that is by now ("mana from a Treasure", Kalain, Reclusive
/// Painter).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ManaAsked {
    pub own: bool,
    pub kinds: SourceKinds,
}

impl ManaAsked {
    pub const NOTHING: ManaAsked = ManaAsked { own: false, kinds: SourceKinds::NONE };
    /// "Mana produced by [this]".
    pub const OWN: ManaAsked = ManaAsked { own: true, kinds: SourceKinds::NONE };

    /// "Mana from a [kind]".
    pub const fn from(kind: SourceKind) -> ManaAsked {
        ManaAsked { own: false, kinds: SourceKinds::of(kind) }
    }

    /// What either asks.
    pub const fn and(self, other: ManaAsked) -> ManaAsked {
        ManaAsked { own: self.own || other.own, kinds: self.kinds.and(other.kinds) }
    }
}

/// Whether a static ability keeps this planeswalker on the battlefield with 0 loyalty: it isn't put into its owner's
/// graveyard by the state-based action of CR 704.5i. Given the rule's own asker and the planeswalker. "Planeswalkers you
/// control aren't put into their owners' graveyards for having 0 loyalty" (Sanctum Lurker). Only that state-based action
/// is changed: a planeswalker that is destroyed or has its loyalty abilities' costs to pay is judged as always.
pub type ZeroLoyaltyRule = fn(&dyn Query, &Asker, ObjectId) -> bool;

/// Whether a static ability says the "legend rule" doesn't apply to this legendary permanent (CR 704.5j), given the rule's
/// own asker and the permanent: "The 'legend rule' doesn't apply" (Mirror Gallery, every permanent). Only that state-based
/// action is changed.
pub type LegendRuleExemption = fn(&dyn Query, &Asker, ObjectId) -> bool;

/// Whether a static ability lets this creature attack this player, planeswalker or battle as though it didn't have defender
/// (CR 702.3b, 609.4): given the rule's own asker, the creature and what it would attack (CR 508.1b). Demon Wall's "as long
/// as this creature has a counter on it, it can attack as though it didn't have defender"; Rolling Stones' "Wall creatures
/// can attack as though they didn't have defender" and High Alert's "creatures you control" are the same kind, true of every
/// defender. Weathered Sentinels' "can attack players who attacked you during their last turn as though it didn't have
/// defender" is true of those players alone - not of their planeswalkers or battles, which are attacked apart from the
/// player (CR 508.1b). It changes only whether the creature may make that attack: the creature keeps defender for every
/// other purpose (CR 609.4), and attacks nothing a rule does not permit.
pub type AttackDespiteDefenderRule = fn(&dyn Query, &Asker, ObjectId, Target) -> bool;

/// A payment a "spend mana as though it were mana of any color" rule is asked about (CR 609.4b): the player paying, what the
/// cost is for - the permanent whose ability is activated, the spell, the source of an "unless pays" - and what kind of
/// payment it is. `source` is `None` when the question is whether the player may do so for every payment whatever it
/// is for (Mycosynth Lattice's "players may spend mana as though it were mana of any color"), which the payments' advice
/// asks once.
#[derive(Clone, Copy, Debug)]
pub struct Spending {
    pub player: PlayerId,
    pub source: Option<ObjectId>,
    pub purpose: SpendingFor,
}

/// What kind of payment a `Spending` is (CR 609.4b: "to cast ... spells", "to activate abilities of ...").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpendingFor {
    /// The total cost of casting `source`, a spell (CR 601.2h). Before it is cast, whether the card could be cast is
    /// judged with `source` the card read as the spell it would be, the face it would be cast as (CR 712.8c, 709.3a,
    /// 716.4).
    Casting,
    /// An activation cost of an ability of `source` (CR 602.2b), with its source as it was when the activation began (CR
    /// 602.2a, 113.7a), as restricted mana judges it (`ManaPayment::Ability`, or `ManaPayment::PlayerAbility`): an ability
    /// on the stack is still an ability of what its source was once a cost or a mana ability activated while paying has
    /// sacrificed it (CR 601.2g-h). Before an activation, what it would be.
    ///
    /// With it, which of `source`'s abilities it is, and how `source` has it (`AbilityInstance`, CR 113.2c): read as the
    /// activation is announced and kept, so what the ability was then - one another creature lent - it still is while its costs
    /// are paid, whatever has become of the lender since (CR 602.2a, 113.7a; Drana and Linvala's ruling: "once an ability has
    /// been activated, it doesn't matter if Drana and Linvala loses that ability"). "Those abilities", the ones an ability of
    /// this permanent gives it, are `acquisition.lent_by(asker.source)`.
    Activating(ManaPayment, AbilityInstance),
    /// Anything else: a special action's cost (CR 116.2), an "unless pays" (CR 118.12), a cost to attack (CR 508.1h).
    Other,
}

/// What a static ability lets a player spend as though it were mana of another kind for a payment (CR 609.4b), given the
/// rule's own asker and the payment: "as though it were mana of any color" (`AnyMana::Color`: Agatha's Soul Cauldron's "you
/// may ... to activate abilities of creatures you control", Oath of Nissa's "to cast planeswalker spells", Mycosynth
/// Lattice's "players may ...") or "mana of any type can be spent" (`AnyMana::Type`: Vizier of the Menagerie's "to cast
/// creature spells"); `AnyMana::No` where it does not apply. It changes how the cost may be paid, not the cost
/// (`AnyMana::view`).
pub type SpendAnyManaRule = fn(&dyn Query, &Asker, &Spending) -> AnyMana;

/// Whether a static ability lets `player` spend a unit of the first type of mana as though it were the second, for every
/// payment they make (CR 609.4b), given the rule's own asker: "You may spend white mana as though it were red mana" (Sunglasses
/// of Urza) answers for its controller, white and red. It changes only how a cost may be paid: the cost is not changed, nor
/// what mana was spent (the unit stays white for converge, "if {R} was spent" and the history). The payer chooses, unit by
/// unit, to spend such mana as though it were the other type (`ActionOption::spend_as`).
pub type SpendAsThoughRule = fn(&dyn Query, &Asker, PlayerId, Mana, Mana) -> bool;

/// A rule a resolved spell or ability gives a player for paying one spell's mana cost this turn (CR 609.4b, 611.2a,
/// `Game::mana_cost_rule_for_one_spell_this_turn`): "for one spell this turn, you may spend mana as though it were mana of
/// any type to pay that spell's mana cost" (North Star). `lets` is asked as a `SpendAnyManaRule` is, of the payment for a
/// spell of that player's
/// (`SpendingFor::Casting`: the spell on the stack, or the card as the spell it would be where its castability is judged),
/// with the effect's source and controller as its asker; what it lets reaches only the share of the spell's total cost
/// that is its mana cost (CR 601.2f) - not an alternative cost paid instead (CR 118.9), nor additional costs or cost
/// increases, which are still paid normally. `text` is what the page says while it lasts.
#[derive(Clone, Copy)]
pub struct ManaCostSpendRule {
    pub text: &'static str,
    pub lets: SpendAnyManaRule,
}

/// Whether a static ability lets its controller activate the abilities of this creature as though it had haste (CR 302.6):
/// given the rule's own asker and the creature whose ability is activated.
pub type ActivateAsThoughHasteRule = fn(&dyn Query, &Asker, ObjectId) -> bool;

/// The class of activated abilities an `ActivationAllowance` speaks of, as the rules name them (CR 702.142b, 702.193a), each
/// with the limit its keyword gives it: a power-up ability's "activate only once", a boast ability's "activate only once each
/// turn". Told by the flag its keyword's shared mechanics set (`ActivatedDef::power_up`, `ActivatedDef::boast`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitedAbilities {
    PowerUp,
    Boast,
}

impl LimitedAbilities {
    /// Whether `ability` is of this class.
    pub const fn includes(self, ability: &ActivatedDef) -> bool {
        match self {
            LimitedAbilities::PowerUp => ability.power_up,
            LimitedAbilities::Boast => ability.boast,
        }
    }

    /// Whether `ability` is of a class an `ActivationAllowance` can speak of: the only abilities whose limit is asked of them.
    pub const fn any_includes(ability: &ActivatedDef) -> bool {
        ability.power_up || ability.boast
    }
}

/// How many times an `ActivationAllowance` lets each ability it applies to be activated, within its limit's span (ever, or
/// each turn).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivationTimes {
    /// "Can be activated an additional time": this many times more than the limit allows. Each permanent that says so adds
    /// its own (two Wonder Men: three times in all).
    Additional(u8),
    /// "Twice ... rather than once": this many times in all, in place of once. Several permanents that say so allow it the
    /// most any of them says, not their sum (two Birgis: still twice).
    RatherThanOnce(u8),
}

/// A static ability that lets a class of activated abilities be activated more times than the limit its keyword gives them
/// (CR 602.5b), asked as one of them would be activated (CR 602.5) of every permanent on the battlefield with its abilities
/// that has one (`CardDef::activation_allowances`), never of one that has lost its abilities (CR 613.1f). Wonder Man,
/// Hollywood Hero: "Each power-up ability of permanents you control can be activated an additional time"; Birgi, God of
/// Storytelling: "Creatures you control can boast twice during each of your turns rather than once". The count it is held
/// to is the limit's own (CR 602.5b-c): the activations of that ability of that object, whoever controlled it, so one that
/// boasted under another player's control has used one of them, and a copy or a new object has used none.
#[derive(Clone, Copy, Debug)]
pub struct ActivationAllowance {
    pub abilities: LimitedAbilities,
    pub times: ActivationTimes,
    /// Whether it applies to the ability of the object `ObjectId` as that ability would be activated, asked as the permanent
    /// with the allowance (its `source` and `controller`): "of permanents you control", "creatures you control ... during
    /// each of your turns".
    pub applies: fn(&dyn Query, &Asker, ObjectId) -> bool,
}

/// A static ability that lets an ability that can only be activated at sorcery speed (a loyalty ability, CR 606.3) be
/// activated whenever its activator could cast an instant: asked of the ability's source, its index in the source's
/// computed list and the activator.
pub type InstantActivationRule = fn(&dyn Query, &Asker, ObjectId, u8, PlayerId) -> bool;

/// A static ability that lets its controller cast some spells as though they had flash (CR 307.5, 702.8): asked of the spell
/// (a card in the zone it is cast from) and the player casting it. Sigarda's Aid's Auras and Equipment.
pub type FlashRule = fn(&dyn Query, &Asker, ObjectId, PlayerId) -> bool;

/// A static ability that says whether an activated ability may be activated at all (CR 602.5, 605): asked of the permanent
/// that has the rule, the player who would activate it (who need not control the source: "any player may activate this
/// ability"), the object whose ability it would be (in whatever zone it functions from) and that ability. False forbids it,
/// mana abilities included. "Activated abilities of artifacts, creatures, and planeswalkers can't be
/// activated" (Clarion Conqueror); Null Rod's and Stony Silence's "of artifacts" is the same rule over fewer types. A
/// special action (CR 116.2: turning a face-down creature face up, foretelling, suspending, plotting, unlocking a door) is
/// no activated ability, so the rules never ask a rule about one: a card need not tell them apart.
pub type ActivationRule = fn(&dyn Query, &Asker, PlayerId, ObjectId, &ActivatedDef) -> bool;

/// A permanent's standing rule about what its controller may play (CR 305.2, 305.1).
#[derive(Clone, Copy, Debug)]
pub enum PlayRule {
    /// "You may play an additional land on each of your turns" (CR 305.2): Icetill Explorer.
    ExtraLandPlays(u8),
    /// "Each player may play an additional land on each of their turns" (CR 305.2): Rites of Flourishing, Ghirapur Orrery,
    /// Storm Cauldron. `ExtraLandPlays` for every player, whoever controls the permanent: counted once for each player, its
    /// controller too, and with every other effect that increases the number, one of these or not.
    PlayersExtraLandPlays(u8),
    /// "You may play any number of lands on each of your turns" (CR 305.2): Fastbond.
    AnyNumberOfLandPlays,
    /// "You may play lands from your graveyard" (CR 305.1): Icetill Explorer.
    LandsFromGraveyard,
    /// "You may play lands and cast spells from the top of your library. If you cast a spell this way, pay life equal
    /// to its mana value rather than pay its mana cost" (CR 305.1, 601.3, 118.9): Bolas's Citadel.
    LibraryTop,
    /// "You may cast [spells that pass the filter] from the top of your library" (CR 601.3), for their mana cost: Mystic Forge's
    /// artifact and colorless spells, Traveling Chocobo's Bird spells. Lands are not played from there. The filter is asked
    /// with the permanent whose rule it is and its controller (`Asker`), so that a creature type it names is read through
    /// that permanent's words (CR 612), and the card on top. A card with {X} may be begun to be cast where some X would give
    /// it what the filter asks (its mana value: Glarb, Calamity's Augur's "mana value 4 or greater"), and the spell is asked
    /// again with its X announced once its proposal is complete, the cast taken back if it is no longer allowed (CR 601.6).
    ///
    /// The second field is the rule's "If you cast a [creature] spell this way, [it is replaced]" (CR 614.1a, 614.1c), as
    /// `GrantedWay::spell_replacement` is a granted way's: the index in the permanent's card's `granted_replacements` of a
    /// replacement effect about the spell cast by the rule, which the core makes as the spell is put on the stack (CR
    /// 601.2a), controlled by its caster. A rule of how the spell was cast, it applies whether or not the permanent is still
    /// there when it resolves (the owner's ruling, as for Kess, Lier and Leonardo): Mikey & Don, Party Planners' "that
    /// creature enters with an additional +1/+1 counter on it". `None` for a rule with no such rider.
    LibraryTopSpells(fn(&dyn Query, &Asker, ObjectId) -> bool, Option<u8>),
    /// "You may play lands from the top of your library" (CR 305.1): Case of the Locked Hothouse, solved. Bolas's Citadel's
    /// `LibraryTop` includes it.
    LibraryTopLands,
    /// "The top card of your library has plot. The plot cost is equal to its mana cost. You may plot nonland cards from the
    /// top of your library" (CR 702.170a, 116.2k): Fblthp, Lost on the Range. Plot's special action is taken from the top
    /// card of its controller's library, not only from a hand: for the card's mana cost (X as 0, CR 107.3g-h), and for the
    /// plot cost the card prints too, each its own option (the card's rulings: "using its own plot cost or the plot cost given
    /// to it by Fblthp"). Offered as the player's own special actions are (`PLAYER_SPECIAL_ACTION`), at sorcery timing.
    LibraryTopPlot,
    /// "You may look at the top card of your library any time" (CR 401.2): the player sees it whenever they could look, which
    /// the host shows them. Bolas's Citadel, Mystic Forge, Case of the Locked Hothouse (solved).
    LookAtLibraryTop,
    /// "Play with the top card of your library revealed" (CR 401.5, 401.6, 701.20a):
    /// Benjamin Sisko, Besieged and Garruk's Horde. Every player sees the current top,
    /// subject to the announcement barrier of CR 401.5. This grants no play permission.
    RevealLibraryTop,
    /// "Players play with the top card of their libraries revealed" (CR 401.5, 401.6, 701.20a): Field of Dreams, Lantern of
    /// Insight, Wizened Snitches. `RevealLibraryTop` for every player in the game, whoever controls the permanent - a player
    /// who controls nothing too. Two such rules, or one beside a player's own `RevealLibraryTop`, reveal the one top once.
    PlayersRevealLibraryTop,
    /// The selected players play with their hands revealed: Enduring Renewal, Revelation, Zur's Weirding.
    /// The predicate is asked with the rule's source/controller and the player whose hand it opens.
    HandRevealed(fn(&dyn Query, &Asker, PlayerId) -> bool),
    /// "You may look at face-down creatures [your opponents control / you don't control] any time" (CR 708.5): the rule's
    /// controller may look at the face-down permanents on the battlefield the predicate passes, asked with the rule's
    /// source/controller and the permanent. Its face is theirs to see while the rule applies - and only then, so one that
    /// ends (Lumbering Laundry's "until end of turn") leaves nothing seen - and the predicate is asked as it is now, so a
    /// creature turned face down after the rule began is seen too. Face-down spells on the stack stay hidden (the rulings
    /// of Found Footage and Lumbering Laundry). Found Footage; Lumbering Laundry's activated ability grants it.
    LookAtFaceDown(fn(&dyn Query, &Asker, ObjectId) -> bool),
    /// "As long as [condition], [rules]": the rules apply only while the condition holds, asked with the permanent as source
    /// and its controller. A Case's "Solved - [static ability]" means "As long as this Case is solved, [static ability]"
    /// (CR 702.169b): `cantrip_mechanics::solved::play_rules`.
    While(Condition, &'static [PlayRule]),
    /// "Your maximum hand size is N" or "You have no maximum hand size" (`None`) (CR 402.2): The Ten Rings; Ms. Marvel, Proft's
    /// Eidetic Memory, Roaring Furnace and Tamiyo. It sets what the default seven is: the effect with the newest timestamp
    /// wins, whichever way it reads (CR 613.11, 613.7), an effect of a resolved spell (`EffectKind::MaximumHandSize`) in the
    /// same order.
    MaximumHandSize(Option<u32>),
    /// "The chosen player's maximum hand size is four" (CR 402.2): Cursed Rack. `MaximumHandSize` for each player `applies`
    /// names - asked with the permanent as source and its controller, so a player other than its controller too - judged
    /// with the other maximum-hand-size effects in the same timestamp order (CR 613.11, 613.7). The maximum is asked the same
    /// way when the rule is judged, so it may vary: Winter, Misanthropic Guide's seven minus the card types in its
    /// controller's graveyard (Cursed Rack's is always four).
    MaximumHandSizeOf(fn(&dyn Query, &Asker, PlayerId) -> bool, fn(&dyn Query, &Asker) -> Option<u32>),
}

/// What else may pay a spell's total cost besides mana (CR 601.2f-h): convoke (CR 702.51a), delve (CR 702.66a) and
/// improvise (CR 702.126a). Characteristics of the card, generated from its Oracle text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PayWith {
    pub convoke: bool,
    pub delve: bool,
    pub improvise: bool,
    /// Assist (CR 702.132a): another player its caster chooses may pay any amount of the generic mana of its total cost.
    pub assist: bool,
}

impl PayWith {
    pub const NONE: PayWith = PayWith { convoke: false, delve: false, improvise: false, assist: false };

    pub const fn any(self) -> bool {
        self.convoke || self.delve || self.improvise
    }
}

/// What a card in an opening hand may do before the game begins (CR 103.6a): "begin the game with it on the battlefield". The
/// players decide in turn order, the starting player first, after mulligans.
#[derive(Clone, Copy)]
pub struct OpeningHandAction {
    /// Whether this player may take it: Gemstone Caverns's "if you're not the starting player".
    pub condition: Condition,
    /// The counter it enters with.
    pub counter: Option<(CounterKind, u8)>,
    /// "If you do, exile this many cards from your hand."
    pub exile_from_hand: u8,
}

/// A player's starting deck, as a companion's condition reads it (CR 702.139b): their deck once any sideboard cards are set
/// aside (CR 103.2a), before it is shuffled into their library.
pub struct StartingDeck<'a> {
    pub player: PlayerId,
    /// Its cards, in no order that means anything.
    pub cards: &'a [ObjectId],
    /// The minimum deck size of the game's format (CR 100.2a, 100.2b): "the minimum deck size" a condition may name.
    pub minimum_size: u32,
}

/// The condition of a companion ability (CR 702.139a): whether a starting deck fulfils it, so that its owner may reveal the card
/// from outside the game before the game begins (CR 103.2b). Built by `cantrip_mechanics::companion`.
pub type CompanionCondition = fn(&dyn Query, &StartingDeck) -> bool;

/// A static ability that goads creatures (CR 701.15a): whether `source`, the `Asker`, goads the creature, the goader
/// being the source's controller (CR 701.15b).
pub type GoadRule = fn(&dyn Query, &Asker, ObjectId) -> bool;

/// A card: characteristics from the Oracle data, behavior as code.
#[derive(Clone, Copy)]
pub struct CardDef {
    /// This physical card's pregame color identity (CR 903.4), including every face and alternative characteristic.
    /// Arcane Signet and Command Tower read it through the Commander query, never the current colors.
    pub color_identity: ColorSet,
    pub name: &'static str,
    /// Whether these are a card's characteristics, generated from its Oracle data (a face of a card included), rather than
    /// a token's or an emblem's written in code: only a card's name may be chosen as a card name (CR 201.4, 114.5). The
    /// oracle sets it; everything built on `CardDef::BLANK` leaves it false. A dungeon (CR 309), written in code, is a
    /// card too: `CardTable::card_named` counts it.
    pub oracle: bool,
    /// A token the creating text doesn't name (CR 111.4): the subtypes that text gives it, in the order it writes them, which
    /// are its name followed by "Token" ("Phyrexian Hydra Token"). Set by `token!`, which sets `name` and `subtypes` with it,
    /// so a definition never writes such a name; a text change of the creating text changes the name with the subtypes
    /// (CR 612.2a, `CardDef::token_name_under`). Empty for every card, and for a token the text names ("create Boo, a
    /// legendary ... token", "a ... token named Moloid", the Roles and the Walker of CR 111.10).
    pub token_words: &'static [Subtype],
    pub cost: ManaCost,
    /// Whether it has a mana cost at all (CR 118.6): a card without one cannot be cast for it.
    pub has_cost: bool,
    /// Its color indicator or defined colors, where they are not its cost's.
    pub colors: Option<ColorSet>,
    pub types: TypeSet,
    pub supertypes: Supertypes,
    pub subtypes: SubtypeSet,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub loyalty: Option<i32>,
    /// A battle's printed defense (CR 310.4a): it enters with that many defense counters (CR 310.4b).
    pub defense: Option<i32>,
    pub keywords: Keywords,
    /// Its printed toxic N (CR 702.164a), 0 for none: a keyword ability, part of its copiable values and lost as keywords
    /// are. What the layers grant is added to it (`Chars::toxic`, its total toxic value, CR 702.164b).
    pub toxic: u16,
    /// It prints riot (CR 702.136a): a keyword ability, part of its copiable values and lost as keywords are. What the layers
    /// grant is an instance more each (`Chars::riot`, CR 702.136b).
    pub riot: bool,
    /// Its printed "hexproof from [quality]" abilities (CR 702.11d): a keyword ability, so it is part of its copiable values
    /// and is lost as keywords are (CR 702.11e). A color word in it is a word of its text (CR 612.2): a text-changing effect
    /// changes the color.
    pub hexproof_from: HexproofFrom,
    /// Its printed "protection from [color]" abilities (CR 702.16a): White Knight's "protection from black". A keyword
    /// ability, so part of its copiable values and lost as keywords are; its color word is a word of its text (CR 612.2),
    /// which a text-changing effect changes.
    pub protection: ColorSet,
    /// Convoke, delve, improvise: what besides mana may pay its total cost.
    pub pay_with: PayWith,
    pub spell: Option<SpellDef>,
    pub abilities: &'static [AbilityDef],
    /// Alternative ways to cast it; way n is `ways[n - 1]`, way 0 its mana cost.
    pub ways: &'static [WayDef],
    /// Overload (CR 702.96a): the cost it may be cast for instead of its mana cost, changing every "target" in its text to
    /// "each". Cast that way (`WAY_OVERLOAD`) it has no targets, and its effect reads `item.way` to reach everything the
    /// target would have been chosen from.
    pub overload: Option<ManaCost>,
    /// An optional additional cost paid once, or any number of times (kicker, multikicker, squad: CR 702.33,
    /// 702.157).
    pub kicker: Option<Kicker>,
    /// An optional additional cost that is not mana (teamwork), announced as a kicker is. The question offers it by
    /// `labels`: the first is "Cast without it", the second the cost's text.
    pub optional_cost: Option<OptionalCost>,
    /// Its spell's first target slot divides a total among its targets (CR 601.2d), as Pyrokinesis's damage does.
    pub divide: Option<Divide>,
    /// Its modes, chosen as it is cast (CR 601.2b, 700.2); its `spell` is `SpellDef::MODAL`.
    pub modal: Option<&'static ModalDef>,
    /// What the board was as it was cast, which its effect reads from the history (CR 601.2i): `CastFact`.
    pub cast_fact: Option<CastFact>,
    /// An additional cost that depends on the targets announced (CR 601.2b-c, 601.2f): "as an additional cost to cast this
    /// spell, collect evidence X, where X is the total mana value of the permanents this spell targets" (Urgent Necropsy).
    /// Asked of the spell (`Asker::source`) and its caster with the targets in slot order once they are chosen, and added to
    /// the total cost determined then; a total its caster can't pay takes the cast back (CR 601.2h).
    pub cost_of_targets: Option<TargetedCost>,
    /// Its targets are chosen after the kicker and X are announced, because what may be targeted depends on them
    /// (CR 601.2b-c): Bloodchief's Thirst's kicked target.
    pub late_targets: bool,
    /// "X can't be 0" (CR 107.3a, 601.2b): the X of its mana cost is announced as 1 or more (Mind Grind, Ertai's Meddling,
    /// Welcome the Darkness), so it is offered only where it could be paid with X as 1, and it can't be cast where X would
    /// have to be 0, without paying its mana cost or for an alternative cost with no {X} (CR 107.3b; Mind Grind's ruling).
    /// For a kicker with {X} (Thieving Skydiver's), the kicker is paid with X as 1 or more: announcing 0 is not kicking it.
    pub x_cant_be_zero: bool,
    /// "Spend only [type] mana on X" (CR 107.3, 601.2h): what mana may pay the X of its mana cost or of its kicker (Drain
    /// Life, Consume Spirit: `XMana::only(Mana::B)`; Emblazoned Golem: `XMana::COLORED_ONE_EACH`), `XMana::ANY` for most.
    /// Held to the Oracle text by `cantrip-cards/tests/x_mana_matches_oracle.rs`.
    pub x_mana: XMana,
    /// What its text says of the X of its mana cost (CR 107.3, 601.2b, `XRule`): a bound on the X announced, or the player
    /// X is read of. None for an X its caster announces freely.
    pub x_rule: Option<XRule>,
    /// Delayed abilities a spell cast for a way creates as the permanent it becomes is put onto the battlefield, with no
    /// stack item of their own (CR 608.3g, 603.7a): a pair of the way (as `ways[n - 1]`) and the index in `delayed`. The
    /// ability triggers at the beginning of the next end step, aimed at that permanent: dash's "return it to its owner's
    /// hand" (CR 702.109a), blitz's.
    pub end_step_riders: &'static [(u8, u8)],
    /// A cost it always adds to its mana cost (CR 118.8, 601.2b): Tinker's "sacrifice an artifact".
    pub additional_cost: Option<Cost>,
    /// An additional cost of which one of these is paid, chosen as it is cast (CR 601.2b): Bitter Triumph.
    pub additional_choice: &'static [ExtraCost],
    /// Its own entering replacements, applied as it enters from anywhere (CR 614.12), ordered by its controller with the other
    /// replacements of its entry as ones any of which may be chosen (CR 616.1e). So none of them may make it a copy (that is
    /// `enters_as_copy`, CR 616.1c), change under whose control it enters (CR 616.1b) or the face it enters with (CR 616.1d):
    /// each of those is chosen before the others, and a card that prints one needs a hook of that tier, as `enters_as_copy`
    /// is for copies. A verifying run stops on any of the three.
    pub enters: Option<Enters>,
    /// Its replacement that has it enter as a copy (CR 707.9): "you may have this creature enter as a copy of ..." (Clone,
    /// Glasspool Mimic; built with `cantrip_mechanics::copy::enter_as_copy*`). Applied before every other replacement of how
    /// it enters, a back face up included, which is then judged on the copy (CR 616.1c, 616.1d, 702.145b). The one of what it
    /// became a copy of is applied next, and so on until one makes no copy (CR 616.1f). One that changes the permanent's own
    /// copiable values and copies nothing (CR 707.2: Primal Clay's "it becomes your choice of ...") goes here too: it is no copy
    /// effect, so it sets `Entering::copy` itself, and what an earlier copy effect does besides still happens.
    pub enters_as_copy: Option<Enters>,
    /// Its "as this transforms into [this face]" ability (CR 701.27i), on the face it is printed on: applied as the permanent
    /// turns over to this face. See `AsTransforms`.
    pub as_transforms: Option<AsTransforms>,
    /// Its "as this permanent is turned face up" ability (CR 708.11), applied as it is turned face up. See `AsTurnedFaceUp`.
    pub as_turned_face_up: Option<AsTurnedFaceUp>,
    /// Abilities its effects create to trigger later (CR 603.7), as `AbilityRef::delayed(card, n)`.
    pub delayed: &'static [AbilityDef],
    /// Its prepare spell (CR 723): what a copy cast while it is prepared is a copy of.
    pub prepare: Option<&'static CardDef>,
    /// Madness (CR 702.35): the cost it may be cast for when discarded. A discard puts it into exile instead of the
    /// graveyard, and a triggered ability then lets its owner cast it for this or puts it into the graveyard.
    pub madness: Option<ManaCost>,
    /// Miracle (CR 702.94): the cost it may be cast for when revealed as the first card drawn in a turn.
    pub miracle: Option<ManaCost>,
    /// "You may cast this card from your graveyard using its bestow ability" (CR 702.103): the bestowed Aura is cast from
    /// the graveyard for its bestow cost, and the card is not otherwise cast from there.
    pub bestow_from_graveyard: bool,
    /// A restriction on when this spell may be cast at all (CR 601.3): "Cast this spell only before the combat damage
    /// step". Judged for every way of casting it, from any zone.
    pub cast_only_if: Option<Condition>,
    /// A split card (CR 709): its two halves, each a card of its own that is the spell on the stack when it is cast
    /// (CR 709.3). The card itself has both halves' characteristics together in every other zone (CR 709.4). The
    /// definitions must be in the card table (listed in the card's `EXTRA`).
    pub split: Option<(&'static CardDef, &'static CardDef)>,
    /// Fuse (CR 702.102): a split card that may be cast from its owner's hand as both halves at once (`WAY_FUSED`), the
    /// fused split spell, with the card's combined characteristics (CR 702.102b, 709.4) and both halves' mana costs (CR
    /// 702.102c). The core makes it from `split`: the left half's targets and then the right half's
    /// (`CardTable::spell_targets_of`), and as it resolves the left half's instructions and then the right half's (CR
    /// 702.102d). A fuse card needs nothing else.
    pub fuse: bool,
    /// Aftermath (CR 702.127a): this half may be cast only from its owner's graveyard, and is exiled when it leaves the
    /// stack.
    pub aftermath: bool,
    /// Reconfigure (CR 702.151): an Equipment creature with it may be attached to a creature (CR 301.5c).
    pub reconfigure: bool,
    /// Foretell (CR 702.143): the cost it is cast for from exile, on a later turn, once foretold.
    pub foretell: Option<ManaCost>,
    /// The suspend it prints (CR 702.62): its number and cost, what the static ability that exiles it from the hand reads. That
    /// it has suspend is a keyword of its characteristics (`Keyword::Suspend`, from `printed_keywords`), which an effect can
    /// give or take.
    pub suspend: Option<SuspendDef>,
    /// Its Adventure (CR 716): a second set of characteristics it can be cast with from hand. The definition must be
    /// in the card table (listed in the card's `EXTRA`).
    pub adventure: Option<&'static CardDef>,
    /// Its Omen (CR 721): the alternative characteristics it may be cast with as an Omen instant or sorcery (CR 721.2,
    /// 721.3), the only ones it has on the stack (CR 721.3b), and shuffled into its owner's library as it resolves (CR
    /// 721.3d). The definition must be in the card table (listed in the card's `EXTRA`).
    pub omen: Option<&'static CardDef>,
    /// Bestow (CR 702.103): the card as it is cast bestowed, for `bestow_cost` - an Aura enchantment with "enchant creature", and
    /// the rest as the card has it, with what that cast costs besides (`additional_cost`). Whether it may be cast, its costs and its
    /// target are judged on it (CR 702.103b, 702.103d). The bestowed spell and permanent are the card's own definition still
    /// (`CardTable::current`): bestow's effects on them, which the layers apply (CR 613.1d, 613.1f), give them this one's card types,
    /// subtypes and enchant ability, and nothing else of it is read. The definition must be in the card table (listed in the card's
    /// `EXTRA`).
    pub bestow: Option<&'static CardDef>,
    /// The bestow cost (CR 702.103a), with `bestow`: an alternative cost (CR 118.9), paid rather than the mana cost, so the
    /// bestowed spell's mana value is still its mana cost's (CR 202.3).
    pub bestow_cost: ManaCost,
    /// Prototype (CR 702.160a, 719): the second set of mana cost, power and toughness its inset frame prints, which it has
    /// on the stack and on the battlefield when cast prototyped (CR 719.2-719.3), and in no other case (CR 719.4). From the
    /// content key `prototype`; the core makes the prototyped face (`prototyped_face`) and casts it by `WAY_PROTOTYPE`.
    pub prototype: Option<Prototype>,
    /// Meld (CR 701.42, 713.1): a meld card's pair - the card it melds with, and the combined back face the two make, half
    /// printed on each (CR 713.1a). From the content key `meld`. Not a back face (`back`): a meld card can't transform or
    /// convert (CR 713.1c), and its back face has no characteristics outside the melded permanent (CR 713.1b). The combined
    /// face is registered in the card table by itself, so it can be named (CR 201.4e).
    pub meld: Option<Meld>,
    /// It is a prototype card's prototyped face (`prototyped_face`, CR 719.3b): what a prototyped spell and the permanent it
    /// becomes are, and a copy of either (CR 719.3c-d). Its `prototype` is its card's: the existence of the alternative
    /// characteristics is part of the copiable values (CR 719.2a).
    pub prototyped: bool,
    /// It is a mutate card's mutating face (`mutating_face`, CR 702.140a): the card itself as the mutating creature spell its
    /// mutate way casts, which targets a non-Human creature with the same owner (`intrinsic::MUTATE_TARGET`). Only a spell
    /// has it: one that ceases to be mutating (CR 702.140b) or merges (CR 702.140c) is its card again.
    pub mutating: bool,
    /// Rebound (CR 702.88a): cast from its caster's hand and resolving, it is exiled instead of put into the
    /// graveyard, and its controller may cast it from exile at the beginning of their next upkeep (`REBOUND_ABILITY`). That it has
    /// rebound is a keyword of its characteristics (`Keyword::Rebound`, from `printed_keywords`), which an effect can give a spell.
    pub rebound: bool,
    /// Paradigm (CR 702.192a): its two spell abilities. The one given here (`cantrip_mechanics::paradigm::SPELL_ABILITY`) runs
    /// after the card's own effect and makes the delayed triggered ability; the core does the other, "exile this spell", as it
    /// leaves the stack having resolved.
    pub paradigm: Option<Effect>,
    /// Its standing rules about playing lands and cards from other zones, in force while it is on the battlefield.
    pub play_rules: &'static [PlayRule],
    /// Texts its questions offer as options (`Label::Card`).
    pub labels: &'static [&'static str],
    /// Its static abilities that change characteristics (CR 604, 613).
    pub statics: &'static [StaticDef],
    /// Its replacement effects (CR 614): "if this would happen, that happens instead". Functioning while it is on the
    /// battlefield, or in every zone for its own move (`ReplacementDef::own_everywhere`).
    pub replacements: &'static [ReplacementDef],
    /// The replacement effects its resolving spells and abilities make for a duration (CR 611.2, 614): `EffectKind::Replacement`
    /// and `ReplacementRule` name the nth, with this card. Not standing abilities: they function only while such an effect lasts.
    pub granted_replacements: &'static [GrantedReplacementDef],
    /// Its prevention effects (CR 615) of static abilities: "prevent all damage that would be dealt to [this]". Functioning
    /// while it is on the battlefield.
    pub preventions: &'static [PreventionDef],
    /// The prevention effects its resolving spells and abilities make for a duration (CR 611.2, 615): `EffectKind::Prevention`
    /// names the nth.
    pub granted_preventions: &'static [GrantedPreventionDef],
    /// "Each player can't cast more than this many spells each turn" (CR 101.2), while it is on the battlefield; 0 for
    /// no such limit. Archon of Emeria, High Noon, Rule of Law.
    pub cast_limit: u8,
    /// Its static abilities that make other things cost more or less (CR 601.2f), while it is where they function
    /// (`cost_changes_function_in`: the battlefield). Asked of every activated ability, mana abilities included (CR 605.3,
    /// 602.2b): a change that leaves mana abilities alone ("unless they're mana abilities", "that aren't mana abilities")
    /// says so itself (`ActivatedDef::is_mana_ability`).
    pub cost_changes: &'static [CostChange],
    /// Its static abilities that add a cost of permanents to what other things cost (CR 118.8, 601.2f), while it is where
    /// they function (`cost_changes_function_in`): asked as `cost_changes` are, of every spell cast and every activated
    /// ability, mana abilities included.
    pub cost_additions: &'static [CostAddition],
    /// The zones its `cost_changes` and `cost_additions` function in (CR 113.6, 113.6b), as a triggered ability's
    /// (`Trigger::functions`): the battlefield, unless its text names others. Eminence names the command zone too: "as long
    /// as The Ur-Dragon is in the command zone or on the battlefield, other Dragon spells you cast cost {1} less to cast" is
    /// `ZoneKinds::of(&[ZoneKind::Command, ZoneKind::Battlefield])`. A card in the command zone is controlled by no one, so
    /// the "you" its change reads (`Query::controller` of its source) is its owner (CR 108.4a, 109.5). Never asked for the
    /// spell it is on as that spell is cast: the card is on the stack by the time its total cost is determined (CR 601.2a,
    /// 601.2f). Only the battlefield and the command zone (an emblem's are the command zone's whatever this says, CR 113.6p).
    /// The words are held to the declaration (`cantrip-cards/tests/functioning_zones_match_text.rs`).
    pub cost_changes_function_in: ZoneKinds,
    /// A spell's own cost changes (CR 601.2f): "this spell costs {1} less to cast for each ..." (affinity, Embercleave).
    /// They work wherever the spell is cast from, and the spell is their `source`. The core asks them only as the card is
    /// cast (`Costed::Spell`), never for an ability of it or of its permanent, nor for a special action (CR 116.1), so a
    /// change here need not look at what is costed: "this ability costs ... less to activate" (channel) is the ability's own
    /// (`ActivatedDef::cost_change`).
    pub own_cost_changes: &'static [CostChange],
    /// The cost changes its resolving spells and abilities make for a duration (CR 611.2c, 601.2f): `EffectKind::SpellCostChange`
    /// names the nth. Not standing abilities: they function only while such an effect lasts.
    pub lasting_cost_changes: &'static [LastingCostChange],
    /// The rules for paying spells' mana costs its resolving spells and abilities give a player for a duration (CR 609.4b,
    /// 611.2a): `EffectKind::ManaCostRuleForOneSpell` names the nth. Not standing abilities: they function only while such an
    /// effect lasts.
    pub mana_cost_spend_rules: &'static [ManaCostSpendRule],
    /// The restrictions on blocking its resolving spells and abilities make for a duration (CR 509.1b, 611.2a):
    /// `EffectKind::BlockRestriction` names the nth. Not standing abilities: they function only while such an effect lasts.
    pub lasting_block_rules: &'static [LastingBlockRule],
    /// The rules its resolving spells and abilities give an open set of objects for a duration (CR 611.2c):
    /// `EffectKind::LastingRule` names the nth. Not standing abilities: they function only while such an effect lasts.
    pub lasting_rules: &'static [LastingRule],
    /// The replacements of the declaration of blockers its resolving spells and abilities make for a duration (CR 614.1a,
    /// 509.1): `EffectKind::BlockersInstead` names the nth. Not standing abilities: they function only while such an effect lasts.
    pub blockers_instead: &'static [BlockersInstead],
    /// Its static abilities that give the spells a player casts convoke, delve or improvise (CR 601.2f-h), while it is on the
    /// battlefield.
    pub grants_pay_with: &'static [PayWithGrant],
    /// Its static abilities that let a player pay a cost of mana rather than an activated ability's activation cost (CR
    /// 118.9, 602.2b), while it is on the battlefield.
    pub ability_alternatives: &'static [AbilityAlternative],
    /// Ways it gives cards in graveyards to be cast, while it is on the battlefield (CR 604, 118.9).
    pub granted_ways: &'static [GrantedWay],
    /// Abilities it gives spells as they are cast, while it is on the battlefield with its abilities (CR 610.5): "Elemental
    /// permanent spells you cast from your hand gain evoke {4} as you cast them".
    pub spell_gains: &'static [SpellGain],
    /// Alternative costs it gives the spells a player casts, from wherever they are cast, while it is on the battlefield
    /// with its abilities (CR 118.9, 601.2b): Dracogenesis's "you may cast Dragon spells without paying their mana costs".
    pub spell_alternatives: &'static [SpellAlternative],
    /// The alternative costs its resolving spells and abilities give the next spell a player casts for a duration (CR 611.2c,
    /// 118.9): `EffectKind::SpellAlternative` names the nth. Not standing abilities: they function only while such an effect
    /// lasts, and `applies` says which spells each is for, as for `spell_alternatives`.
    pub lasting_spell_alternatives: &'static [SpellAlternative],
    /// The ways of casting cards that this card's resolved spells and abilities give a player for a duration (CR 611.2a, 601.3):
    /// "Until end of turn, you may cast creature spells from your graveyard by foraging in addition to paying their other costs"
    /// (Osteomancer Adept). Each is a `GrantedWay`, as a permanent's static ability gives it, made by `Game::give_a_way_this_turn`.
    pub lasting_ways: &'static [GrantedWay],
    /// Its static abilities that let a player cast cards in exile (CR 601.3, 604.1), while it is on the battlefield with its
    /// abilities: "you may cast spells from among cards exiled with this".
    pub exile_casts: &'static [ExileCast],
    /// Miracle it gives cards in its controller's hand, while it is on the battlefield (CR 702.94a, 113.6): Lorehold, the
    /// Historian's "each instant and sorcery card in your hand has miracle {2}".
    pub granted_miracles: &'static [GrantedMiracle],
    /// What it may do from an opening hand (CR 103.6a): begin the game on the battlefield.
    pub opening_hand: Option<OpeningHandAction>,
    /// Its companion ability's condition (CR 702.139a), which functions outside the game: the core asks it before the game
    /// begins of the card in its owner's sideboard (CR 103.2b). None for a card without companion.
    pub companion: Option<CompanionCondition>,
    /// Its back face (CR 711): the characteristics of the object when it is transformed. A double-faced card's
    /// back face is not a card of its own: nothing can be drawn or cast as it.
    pub back: Option<&'static CardDef>,
    /// Its back face is a land that may be played from where the card could be played as a land (CR 712.9, 305.1): a
    /// modal double-faced card. The land enters as the back face (CR 712.11a).
    pub back_land: bool,
    /// Its printed basic land types' mana, in printed order: the order its intrinsic mana abilities have (CR 305.6).
    pub basic_land_types: &'static [Mana],
    pub text: &'static str,
    /// What an Aura may enchant (CR 303.4a, 702.5): the one target of the Aura spell, and what a legal host is for as
    /// long as it is attached (CR 704.5m).
    pub enchant: Option<TargetSpec>,
    /// The enchant ability (CR 702.5a) this card's own effects give an object they make an Aura (CR 303.4, 613.1d, 613.1f),
    /// granted with `EffectKind::Enchant` of this card: Necromancy's "enchant creature put onto the battlefield with
    /// Necromancy", Animate Dead's "enchant creature put onto the battlefield with Animate Dead" (gained as it loses its
    /// printed one, `EffectKind::LoseEnchant`), Old-Growth Troll's "enchant Forest you control" (`EntersAs::aura`). Not an Aura spell's, so it targets nothing.
    pub becomes_aura_enchant: Option<TargetSpec>,
    /// \"You may cast this spell as though it had flash\" (CR 307.5, 702.8): it may be cast whenever its caster could cast an instant.
    pub cast_as_though_flash: bool,
    /// \"You may cast this spell as though it had flash if [condition]\" (CR 307.5, 702.8): the same permission as
    /// `cast_as_though_flash` while the condition holds for its caster, asked with the card as source and the player who would
    /// cast it as controller, as the spell is about to be cast (the rulings: only as the casting begins, never again). Bard's
    /// Company ("if you control a Human"), Illusion Spinners ("a Faerie") and Scarring Memories ("an attacking legendary
    /// creature") print it.
    pub flash_if: Option<Condition>,
    /// Ascend (CR 702.131): while a permanent of this card is on the battlefield and its controller controls ten or more
    /// permanents, they get the city's blessing.
    pub ascend: bool,
    /// Storied (CR 702.195a): while a permanent of this card is on the battlefield and its controller controls three or
    /// more permanents that are artifacts, Sagas and/or legendary, they have an enduring story for the rest of the game.
    pub storied: bool,
    /// Start your engines! (CR 702.179a): a player who controls a permanent of this card and has no speed gets a speed
    /// of 1, as a state-based action (CR 704.5aa).
    pub start_your_engines: bool,
    /// These are what a face-down permanent is (CR 708.2): the copiable values the rule that turned it face down lists - a
    /// 2/2 creature for a manifested one (CR 701.40a, 708.2a), and with ward {2} for a cloaked one (CR 701.58a). An object
    /// whose copiable values are such a definition was turned face down before it entered (CR 708.3); its first ability
    /// turns it face up (`intrinsic::TURN_FACE_UP`). Only the rules' own definitions (`crate::intrinsic`) set it.
    pub face_down: bool,
    /// "If you cast it any time a sorcery couldn't have been cast, the controller of the permanent it becomes sacrifices it at
    /// the beginning of the next cleanup step", which follows `cast_as_though_flash`'s "you may cast this spell as though it
    /// had flash" (Necromancy, Armor of Thorns, Spider Climb and the rest of Weatherlight's cycle). A static ability that
    /// functions on the stack: if the spell was cast at such a time by that permission of its own (`Marks::untimely_by_own_flash`;
    /// where another permission would allow the cast too, its caster chooses which they cast it by, CR 601.3, Necromancy's
    /// 2022-12-08 ruling), the core creates the rules' delayed triggered ability `intrinsic::UNTIMELY_SACRIFICE` as the spell
    /// becomes a permanent (CR 608.3g, 603.7a), about that permanent and controlled by the spell's controller (CR 603.7d). It
    /// triggers at the beginning of the next cleanup step (CR 514.3a).
    pub untimely_cleanup_rider: bool,
    /// Its text reads the order of a graveyard (CR 404.2): "the top creature card of your graveyard" (Corpse Dance, Shallow
    /// Grave), "with a creature card directly above it". While any object of the game is (or is a copy of) such a card, the
    /// owner of cards put into a graveyard together is asked their order (CR 404.3, `ops::move_together`); without one no
    /// order can ever be told apart, and nobody is asked. A card that creates an object whose text reads it declares it too.
    /// `cantrip-cards/tests/graveyard_order_matches_oracle.rs` holds it to the Oracle text.
    pub reads_graveyard_order: bool,
    /// Splice onto Arcane (CR 702.47): the cost paid to add this card's spell effect to an Arcane spell as it is cast. The
    /// spell ability it adds must have no targets.
    pub splice: Option<ManaCost>,
    /// A dungeon card (CR 309): for each room, the rooms the arrows from it lead to (CR 309.5a); a room with none is
    /// the bottommost. The room's ability is the ability of the same index, and its name and text the label.
    pub dungeon: &'static [&'static [u8]],
    /// Its static abilities that forbid casting spells (CR 101.2).
    pub cast_rules: &'static [CastRule],
    /// Its static abilities that forbid casting spells with certain qualities (CR 101.2, 601.3), while it is on the battlefield
    /// with its abilities.
    pub spell_rules: &'static [SpellRule],
    /// Its static abilities that limit blocking (CR 509.1b), while it is on the battlefield.
    pub block_rules: &'static [BlockRule],
    /// Landwalk abilities ignored for a block, without removing those abilities (CR 609.4).
    pub landwalk_exceptions: &'static [LandwalkException],
    /// Static rules that let a blocker block additional attackers (CR 509.1a).
    pub additional_blocks: &'static [AdditionalBlocks],
    /// Its static abilities that limit how many creatures may block an attacker (CR 509.1b), while it is on the battlefield.
    pub blocker_limits: &'static [BlockerLimit],
    /// Its static abilities that let a creature block more than one attacker (CR 509.1a), while it is on the battlefield.
    pub block_capacities: &'static [BlockCapacityRule],
    /// Its static abilities that require creatures to block (CR 509.1c), while it is on the battlefield.
    pub block_requirements: &'static [BlockRequirement],
    /// Its static abilities that require an attacker to be blocked (CR 509.1c), while it is on the battlefield.
    pub must_be_blocked: &'static [MustBeBlocked],
    /// Its static abilities that make blocking cost something (CR 509.1d), while it is on the battlefield. An {X} its text
    /// defines is `ManaCost::defined_x`, as for `attack_costs`.
    pub block_costs: &'static [BlockCostRule],
    /// Its static abilities that keep creatures from attacking, or from attacking a given player, planeswalker or battle
    /// (CR 508.1c), while it is on the battlefield.
    pub attack_rules: &'static [AttackRule],
    /// Count restrictions on complete attack/block declarations.
    pub combat_groups: &'static [CombatGroupRule],
    /// Its static abilities that make attacking cost something (CR 508.1d, 508.1h), while it is on the battlefield. An {X}
    /// its text defines ("pays {X} for each of those creatures, where X is ...": Sphere of Safety) is `ManaCost::defined_x`:
    /// the cost keeps its {X}, which mana for costs that contain {X} may pay (CR 107.3c, 106.6), never a number of generic
    /// mana in its place.
    pub attack_costs: &'static [AttackCostRule],
    /// Fixed costs, including nonmana components, for individual attacks.
    pub attack_cost_rules: &'static [AttackPayment],
    /// Its static abilities that limit how many creatures may attack a player, planeswalker or battle (CR 508.1c), while
    /// it is on the battlefield with its abilities: Judoon Enforcers' and, while she is tapped, Mirri, Weatherlight
    /// Duelist's "No more than one creature can attack you each combat"; The Eternal Wanderer's and Tomik, Orzhov
    /// Lawmage's granted "No more than one creature can attack this planeswalker each combat" (`AttackLimitRule`).
    pub attack_limits: &'static [AttackLimitRule],
    /// Its static abilities that let creatures attack as though they didn't have defender (CR 702.3b, 609.4), while it is
    /// on the battlefield with its abilities: each asked of a creature with defender and one thing it could attack, as
    /// attackers are declared (`AttackDespiteDefenderRule`).
    pub attacks_despite_defender: &'static [AttackDespiteDefenderRule],
    /// Its static abilities that goad creatures (CR 701.15a), while it is on the battlefield with its abilities: "All
    /// Tribbles ... are goaded". The goader is the source's controller (CR 701.15b).
    pub goads: &'static [GoadRule],
    /// Attack-only exceptions to summoning sickness while this permanent has its abilities.
    pub attacks_as_though_haste: &'static [AttackHasteRule],
    /// Its static abilities that change who can target what and whether ward triggers, while it is on the battlefield.
    pub targeting_rules: &'static [TargetingRule],
    /// Its static abilities that give players keyword abilities ("You have shroud", CR 702.18a), while it is on the
    /// battlefield with its abilities.
    pub player_keywords: &'static [PlayerKeywordRule],
    /// Its static abilities that give players protection (CR 702.16: "You have protection from each of your opponents", "You
    /// ... have protection from the chosen card type"), while it is on the battlefield with its abilities.
    pub player_protection: &'static [PlayerProtectionRule],
    /// Its static abilities that make some damage unpreventable (CR 615.12), while it is on the battlefield with its
    /// abilities - or, an instant or sorcery's, while it is a spell on the stack (CR 113.6).
    pub unpreventable_damage: &'static [UnpreventableRule],
    /// Its static abilities that keep some damage from being redirected (CR 614.9), where `unpreventable_damage` functions.
    pub unredirectable_damage: &'static [UnredirectableRule],
    /// Its static abilities that keep activated and triggered abilities on the stack from being countered (CR 101.2,
    /// 701.6a), while it is on the battlefield with its abilities.
    pub uncounterable_abilities: &'static [UncounterableAbilityRule],
    /// Its static abilities that keep unspent mana in players' pools as steps and phases end (CR 500.5), while it is on the
    /// battlefield with its abilities.
    pub mana_kept: &'static [ManaKeptRule],
    /// Its static abilities that turn the unspent mana a player would lose, as steps and phases end or to an effect, into mana
    /// of one type that stays (CR 106.4, 614.1a), while it is on the battlefield with its abilities.
    pub mana_lost_becomes: &'static [ManaLostBecomesRule],
    /// Its static abilities that stop players from gaining life (CR 119.7), while it is on the battlefield: the gain, the
    /// part of an exchange or a new life total that would raise the total, does not happen (CR 119.5).
    pub cant_gain_life: &'static [LifeGainRule],
    /// Its static abilities that stop players from gaining control of permanents (CR 101.2, 613.1b), while it is on the
    /// battlefield with its abilities and its controller is in the game. See `ControlBan`.
    pub control_bans: &'static [ControlBan],
    /// Its static abilities that stop players from losing life (CR 119.8), while it is on the battlefield with its abilities:
    /// the loss - damage's, a payment's, an effect's, a new life total's that would lower the total - does not happen, and a
    /// cost that pays more than 0 life can't be paid.
    pub cant_lose_life: &'static [LifeLossRule],
    /// Its static abilities that stop players from drawing cards (CR 121.2b, 614.17), while it is on the battlefield with its
    /// abilities: a draw that can't happen does not, and no replacement effect replaces it (CR 614.17c); a choice to draw
    /// that many can't be taken (CR 121.3). See `Game::cant_draw`.
    pub cant_draw: &'static [DrawRule],
    /// Its static abilities that fix the result of the coins a player flips (CR 705.3). See `CoinFlipRule`.
    pub coin_flip_rules: &'static [CoinFlipRule],
    /// Its static abilities that keep a player from losing the game (CR 104.3, 704.5a-c), while it is on the battlefield with
    /// its abilities: "you can't lose the game" (Platinum Angel), "you don't lose the game for having 0 or less life"
    /// (Phyrexian Unlife). A concession still loses (CR 104.3a), and nothing stops a draw (CR 104.4).
    pub loss_rules: &'static [LossRule],
    /// Its static abilities that keep a player from winning the game (CR 104.2b), while it is on the battlefield with its
    /// abilities: "your opponents can't win the game" (Platinum Angel). The last player left still wins (CR 104.2a).
    pub win_rules: &'static [WinRule],
    /// Its static abilities that make damage dealt to a player be dealt as though its source had infect (CR 702.90b, 120.3b),
    /// while it is on the battlefield with its abilities: Phyrexian Unlife's "as long as you have 0 or less life".
    pub infect_damage_to: &'static [InfectDamageRule],
    /// Its static abilities that make sources colorless as sources of damage (CR 609.7, 702.16e), while it is on the
    /// battlefield with its abilities: Ghostly Flame's "Black and/or red permanents and spells are colorless sources of
    /// damage". The objects keep their colors (the rulings); what looks at a source of damage sees none.
    pub colorless_damage_sources: &'static [ColorlessDamageSourceRule],
    /// Its static abilities that keep counters from being put on permanents (CR 122.6, 101.2), while it is on the battlefield
    /// with its abilities: Melira, Sylvok Outcast's "creatures you control can't have -1/-1 counters put on them", Solemnity's
    /// "artifacts, creatures, enchantments, and lands can't have counters put on them". It entering with counters is
    /// counters being put on it too (CR 122.6).
    pub counter_bans: &'static [CounterBan],
    /// Its static abilities that say this permanent can't have more than N counters of a kind on it (CR 122.4), each that
    /// kind and its N: while it has more than N of that kind on it, all but N are removed from it as a state-based action
    /// (CR 704.5r). Nothing stops them being put on it first. Read off every rules text the permanent has while it has its
    /// abilities (CR 613.1f), so one that becomes a copy of the card has it too. Rasputin Dreamweaver's "can't have more
    /// than seven dream counters on it".
    pub counter_ceilings: &'static [(CounterKind, i32)],
    /// Its static abilities that keep cards in some zones from entering the battlefield (CR 101.2), while it is on the
    /// battlefield with its abilities: Grafdigger's Cage's "creature cards in graveyards and libraries can't enter the
    /// battlefield".
    pub enter_rules: &'static [EnterRule],
    /// Its static abilities that keep some permanents from entering the battlefield, judged as they would exist there
    /// (CR 101.2, 614.17d), while it is on the battlefield with its abilities: Worms of the Earth's "lands can't enter the
    /// battlefield". See `PermanentEnterRule`.
    pub permanent_enter_rules: &'static [PermanentEnterRule],
    /// Its static abilities that keep some lands from being played (CR 101.2, 305.1), while it is on the battlefield with its
    /// abilities: Tomik, Distinguished Advokist's "your opponents can't play land cards from graveyards". See `LandPlayRule`.
    pub land_play_rules: &'static [LandPlayRule],
    /// Its static abilities that keep players from getting counters (CR 122.1, 101.2), while it is on the battlefield with
    /// its abilities: Melira's "you can't get poison counters", Solemnity's "players can't get counters".
    pub player_counter_bans: &'static [PlayerCounterBan],
    /// Its static abilities that forbid some payments of the costs to cast spells and activate abilities (CR 101.2, 118.3,
    /// 601.2h, 602.2b), while it is on the battlefield with its abilities: Yasharn, Implacable Earth's "players can't pay life
    /// or sacrifice nonland permanents to cast spells or activate abilities". See `CostBan`.
    pub cost_bans: &'static [CostBan],
    /// Its static abilities that let a player pay life rather than the mana of a colored symbol in a cost (CR 601.2h), while
    /// it is on the battlefield with its abilities: K'rrik, Son of Yawgmoth's "For each {B} in a cost, you may pay 2 life
    /// rather than pay that mana". See `LifeForSymbol`.
    pub life_for_symbols: &'static [LifeForSymbol],
    /// Its static abilities that say permanents can't be sacrificed (CR 101.2, 701.21a), while it is on the battlefield with
    /// its abilities: Assault Suit's "equipped creature ... can't be sacrificed". See `SacrificeBan`.
    pub sacrifice_bans: &'static [SacrificeBan],
    /// Static rules that forbid regenerating a permanent (CR 701.19b-c).
    /// They do not prevent creating regeneration shields. See `RegenerationBan`.
    pub regeneration_bans: &'static [RegenerationBan],
    /// Its static abilities that say face-down permanents can't be turned face up (CR 101.2, 708.7), while it is on the
    /// battlefield with its abilities: Karlov Watchdog's "permanents your opponents control can't be turned face up during
    /// your turn". See `FaceUpBan`.
    pub face_up_bans: &'static [FaceUpBan],
    /// Its static abilities that say permanents can't become suspected (CR 701.60, 101.2), while it is on the battlefield
    /// with its abilities: Airtight Alibi's "enchanted creature ... can't become suspected". See `SuspectBan`.
    pub suspect_bans: &'static [SuspectBan],
    /// Its static abilities that say permanents don't untap during their controllers' untap steps (CR 502.3), while it is on
    /// the battlefield with its abilities. See `UntapBan`.
    pub untap_bans: &'static [UntapBan],
    /// Simultaneous untap limits while this permanent has its abilities. See `UntapLimit`.
    pub untap_limits: &'static [UntapLimit],
    /// Steps skipped while this permanent has its abilities. See `SkipStep`.
    pub skip_steps: &'static [SkipStep],
    /// Its static abilities that say permanents can't phase in (CR 702.26a, 101.2), while it is on the battlefield with
    /// its abilities: The City on the Edge of Forever's Human token. See `PhaseInBan`.
    pub phase_in_bans: &'static [PhaseInBan],
    /// Its static abilities that say permanents can't become untapped (CR 101.2, 701.26b), while it is on the battlefield with
    /// its abilities: Frozen in Ice's "enchanted creature ... can't become untapped". See `CantBecomeUntapped`.
    pub cant_become_untapped: &'static [CantBecomeUntapped],
    /// "Each creature you control assigns combat damage equal to its toughness rather than its power" (CR 510.1a):
    /// Assault Formation, Doran, the Siege Tower. A creature's own "this creature assigns ...", printed or granted, is
    /// `Keyword::AssignsDamageByToughness`.
    pub damage_by_toughness: &'static [DamageByToughnessRule],
    /// "If [this creature]'s power is negative, it assigns combat damage as though its power were positive"
    /// (CR 510.1a, 609.4), while the source has its abilities: Loot, the Anomaly. The rule selects the creatures;
    /// the core computes the positive magnitude only where combat assignment uses their power.
    pub damage_by_absolute_power: &'static [DamageByAbsolutePowerRule],
    /// "This creature stations Spacecraft and crews Vehicles as though its power were tripled" (CR 702.122b, 702.184a):
    /// what this creature, and no other, counts as towards a crew, saddle or station cost, given the power it has and the
    /// permanent being crewed or stationed, while it is on the battlefield with its abilities. Sulu, Heroic Helmsman. See
    /// `TapPowerRule`.
    pub tap_power: &'static [TapPowerRule],
    /// "Each creature you control with toughness greater than its power stations permanents using its toughness rather than
    /// its power" (CR 702.184c), while the source is on the battlefield with its abilities as the station ability resolves:
    /// Tapestry Warden. See `StationByToughnessRule`.
    pub stations_by_toughness: &'static [StationByToughnessRule],
    /// Its static abilities that keep damage on permanents during cleanup steps (CR 514.2), while it is on the battlefield
    /// with its abilities. An effect that removes all damage (regeneration, CR 701.19a) still removes it.
    pub damage_stays: &'static [DamageStaysRule],
    /// What its abilities ask about where the mana spent came from (CR 106.3), of whatever payment: "for each mana from a Cave
    /// spent to cast it", "if mana from a Treasure was spent to cast it". Mana that differs in it is spent only as its payer
    /// chooses (CR 601.2h), never where other mana of its type would do. Said of the card and not of when its abilities
    /// function: which mana pays, and so which stays in the pool, is chosen before the ability that asks may be there at all
    /// (`static_rules::mana_asked`).
    pub mana_told_apart: ManaAsked,
    /// Its static abilities that keep planeswalkers with 0 loyalty on the battlefield (CR 704.5i), while it is on the
    /// battlefield with its abilities.
    pub zero_loyalty_stays: &'static [ZeroLoyaltyRule],
    /// Its static abilities that keep the "legend rule" (CR 704.5j) from applying to some permanents, while it is on the
    /// battlefield with its abilities.
    pub legend_rule_exempt: &'static [LegendRuleExemption],
    /// "You may spend mana as though it were mana of any color to activate abilities of creatures you control" (CR 609.4b):
    /// Agatha's Soul Cauldron; "... to cast planeswalker spells": Oath of Nissa; "Players may spend mana as though it were
    /// mana of any color": Mycosynth Lattice. "You can spend mana of any type to cast creature spells" (`AnyMana::Type`, {C}
    /// too): Vizier of the Menagerie. One rule, answering none, color or type, for a payment (`SpendAnyManaRule`).
    pub spend_any_mana: &'static [SpendAnyManaRule],
    /// "You may spend white mana as though it were red mana" (CR 609.4b): Sunglasses of Urza; "You may spend white mana as
    /// though it were mana of any color" is the same kind (Celestial Dawn's first sentence). For every payment its player
    /// makes, one type of mana as though it were another (`SpendAsThoughRule`). Consulted only while a permanent with one is
    /// on the battlefield (`static_rules::spend_as_though`).
    pub spend_as_though: &'static [SpendAsThoughRule],
    /// "You may activate each of those abilities only once each turn" (CR 602.5b): how many of a permanent's instances of
    /// an activated ability are ones its static ability gave it with that limit (Locus of Enlightenment's of the exiled
    /// cards used to craft it, Mairsil, the Pretender's of the caged cards), asked of the permanent of this card as the
    /// ability would be activated. Each such instance may be activated once each turn; an instance of the same ability it
    /// has another way is not limited.
    pub granted_once_each_turn: Option<fn(&dyn Query, ObjectId, AbilityRef) -> usize>,
    /// Its static abilities that change how many times a class of activated abilities may be activated despite the "only
    /// once" or "only once each turn" its keyword gives them (CR 602.5b), while this permanent is on the battlefield with its
    /// abilities: "Each power-up ability of permanents you control can be activated an additional time" (Wonder Man,
    /// Hollywood Hero), "Creatures you control can boast twice during each of your turns rather than once" (Birgi, God of
    /// Storytelling). See `ActivationAllowance`.
    pub activation_allowances: &'static [ActivationAllowance],
    /// "During your turn, as long as you haven't activated an exhaust ability this turn, you may activate exhaust abilities as
    /// though they haven't been activated" (CR 702.177a-b, 609.4): an exhaust ability of a permanent its controller controls is
    /// not "activated only once" while it is that player's turn and they have not begun to activate any exhaust ability this
    /// turn, whether or not it has been activated before, while this permanent is on the battlefield with its abilities. Elvish
    /// Refueler.
    pub exhaust_as_though_unactivated: bool,
    /// "You may activate abilities of creatures you control as though those creatures had haste" (CR 302.6, 702.10c): a
    /// {T} in the cost of an activated ability of such a creature may be paid though it came under its controller's control
    /// this turn. It gives no haste: the creature still can't attack. Shang-Chi, Master of Kung Fu and Thousand-Year
    /// Elixir.
    pub activate_as_though_haste: &'static [ActivateAsThoughHasteRule],
    /// Its static abilities that forbid spells and abilities to cause discards or sacrifices (CR 101.2).
    pub cause_rules: &'static [CauseRule],
    /// Its replacements of a turn beginning (CR 614.10): its controller's, or another player's.
    pub turn_begin: &'static [TurnBeginRule],
    /// Its replacements of its controller's draw step beginning (CR 614.10).
    pub step_begin: &'static [StepBeginRule],
    /// The conditions of the "for as long as" durations its spells and abilities give their effects (CR 611.2b), which a
    /// `Duration::AsLongAs` names by index.
    pub lasting: &'static [Lasting],
    /// "You may choose not to untap this [permanent] during your untap step" (CR 502.3): its controller is asked, as their
    /// untap step untaps their permanents, whether it untaps. Old Man of the Sea, Rubinia Soulsinger, Seasinger print it.
    pub may_not_untap: bool,
    /// "Untap [this permanent / all permanents you control of a kind] during each other player's untap step" (CR 502.3,
    /// 611.3a): while it is on the battlefield with its abilities, in each untap step of a player other than its
    /// controller, the tapped permanents not controlled by the active player that a rule is true of untap, at the same
    /// time as the active player's, and with no choice (ruling). "Doesn't untap during its controller's untap step" and
    /// "you may choose not to untap" speak of that player's own untap step, so they don't stop it; a stun counter still
    /// replaces the untap (CR 122.1d). "This": Bender's Waterskin, Victory Chimes, Endbringer, Thousand Moons Infantry;
    /// "all permanents you control": Seedborn Muse; of a kind: Prophet of Kruphix, Unwinding Clock, Drumbellower.
    pub untap_in_others_untap_steps: &'static [OthersUntapRule],
    /// Its static abilities that allow sorcery-speed abilities at instant speed (CR 606.3).
    pub instant_activation: &'static [InstantActivationRule],
    /// Its static abilities that let spells be cast as though they had flash (CR 307.5): "You may cast Aura and Equipment spells
    /// as though they had flash" (Sigarda's Aid). The battlefield is searched for these only when something is cast.
    pub flash_rules: &'static [FlashRule],
    /// Its static abilities that forbid activating abilities (CR 602.5): Clarion Conqueror, Null Rod, Stony Silence.
    pub activation_rules: &'static [ActivationRule],
    /// Its static abilities that stop abilities from triggering (CR 603.2), while it is on the battlefield: Torpor Orb.
    pub trigger_rules: &'static [TriggerRule],
    /// Its static abilities that make triggered abilities trigger an additional time (CR 603.2d), while it is on the
    /// battlefield: Elesh Norn, Mother of Machines, Panharmonicon, Teysa Karlov.
    pub additional_triggers: &'static [AdditionalTrigger],
    /// Gift (CR 702.174): an optional additional cost of promising an opponent a gift, given as it resolves, before its
    /// other effects (an instant or sorcery), or when it enters (a permanent).
    pub gift: Option<GiftDef>,
}

/// A card's gift (CR 702.174a): which gift it is, for the promise to name, and what giving it does to the chosen
/// player. `cantrip_mechanics::gift` has one for each kind.
#[derive(Clone, Copy)]
pub struct GiftDef {
    pub kind: Gift,
    /// Gives the gift to the chosen opponent (CR 702.174d-i).
    pub give: fn(&mut dyn Game, PlayerId) -> Result<(), Suspend>,
}

impl CardDef {
    pub const BLANK: CardDef = CardDef {
        name: "",
        oracle: false,
        token_words: &[],
        cost: ManaCost::ZERO,
        has_cost: true,
        colors: None,
        color_identity: ColorSet::NONE,
        types: TypeSet::NONE,
        supertypes: Supertypes { basic: false, legendary: false, snow: false, world: false },
        subtypes: SubtypeSet::NONE,
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        keywords: Keywords::NONE,
        toxic: 0,
        riot: false,
        hexproof_from: HexproofFrom::NONE,
        protection: ColorSet::NONE,
        pay_with: PayWith::NONE,
        spell: None,
        abilities: &[],
        ways: &[],
        kicker: None,
        overload: None,
        optional_cost: None,
        divide: None,
        modal: None,
        cast_fact: None,
        cost_of_targets: None,
        end_step_riders: &[],
        late_targets: false,
        x_cant_be_zero: false,
        x_mana: XMana::ANY,
        x_rule: None,
        additional_cost: None,
        additional_choice: &[],
        enters: None,
        enters_as_copy: None,
        as_transforms: None,
        as_turned_face_up: None,
        delayed: &[],
        prepare: None,
        madness: None,
        miracle: None,
        bestow_from_graveyard: false,
        cast_only_if: None,
        split: None,
        fuse: false,
        aftermath: false,
        reconfigure: false,
        foretell: None,
        suspend: None,
        adventure: None,
        omen: None,
        bestow: None,
        bestow_cost: ManaCost::ZERO,
        prototype: None,
        meld: None,
        prototyped: false,
        mutating: false,
        rebound: false,
        paradigm: None,
        play_rules: &[],
        labels: &[],
        statics: &[],
        replacements: &[],
        granted_replacements: &[],
        preventions: &[],
        granted_preventions: &[],
        cast_limit: 0,
        cost_changes: &[],
        cost_additions: &[],
        cost_changes_function_in: crate::ability::ON_THE_BATTLEFIELD,
        own_cost_changes: &[],
        lasting_cost_changes: &[],
        mana_cost_spend_rules: &[],
        lasting_block_rules: &[],
        lasting_rules: &[],
        blockers_instead: &[],
        grants_pay_with: &[],
        ability_alternatives: &[],
        granted_ways: &[],
        spell_gains: &[],
        spell_alternatives: &[],
        lasting_spell_alternatives: &[],
        lasting_ways: &[],
        exile_casts: &[],
        granted_miracles: &[],
        opening_hand: None,
        companion: None,
        back: None,
        back_land: false,
        basic_land_types: &[],
        text: "",
        enchant: None,
        becomes_aura_enchant: None,
        cast_as_though_flash: false,
        flash_if: None,
        ascend: false,
        storied: false,
        start_your_engines: false,
        face_down: false,
        untimely_cleanup_rider: false,
        reads_graveyard_order: false,
        splice: None,
        dungeon: &[],
        cast_rules: &[],
        spell_rules: &[],
        block_rules: &[],
        landwalk_exceptions: &[],
        additional_blocks: &[],
        blocker_limits: &[],
        block_capacities: &[],
        block_requirements: &[],
        must_be_blocked: &[],
        block_costs: &[],
        attack_rules: &[],
        combat_groups: &[],
        attack_costs: &[],
        attack_cost_rules: &[],
        attack_limits: &[],
        attacks_despite_defender: &[],
        goads: &[],
        attacks_as_though_haste: &[],
        targeting_rules: &[],
        player_keywords: &[],
        player_protection: &[],
        unpreventable_damage: &[],
        unredirectable_damage: &[],
        uncounterable_abilities: &[],
        mana_kept: &[],
        mana_lost_becomes: &[],
        cant_gain_life: &[],
        control_bans: &[],
        cant_lose_life: &[],
        cant_draw: &[],
        coin_flip_rules: &[],
        loss_rules: &[],
        win_rules: &[],
        infect_damage_to: &[],
        colorless_damage_sources: &[],
        counter_bans: &[],
        counter_ceilings: &[],
        enter_rules: &[],
        permanent_enter_rules: &[],
        land_play_rules: &[],
        player_counter_bans: &[],
        cost_bans: &[],
        life_for_symbols: &[],
        sacrifice_bans: &[],
        regeneration_bans: &[],
        face_up_bans: &[],
        suspect_bans: &[],
        untap_bans: &[],
        untap_limits: &[],
        skip_steps: &[],
        phase_in_bans: &[],
        cant_become_untapped: &[],
        damage_by_toughness: &[],
        damage_by_absolute_power: &[],
        tap_power: &[],
        stations_by_toughness: &[],
        damage_stays: &[],
        mana_told_apart: ManaAsked::NOTHING,
        zero_loyalty_stays: &[],
        legend_rule_exempt: &[],
        spend_any_mana: &[],
        spend_as_though: &[],
        granted_once_each_turn: None,
        activation_allowances: &[],
        exhaust_as_though_unactivated: false,
        activate_as_though_haste: &[],
        cause_rules: &[],
        turn_begin: &[],
        step_begin: &[],
        lasting: &[],
        may_not_untap: false,
        untap_in_others_untap_steps: &[],
        instant_activation: &[],
        flash_rules: &[],
        activation_rules: &[],
        trigger_rules: &[],
        additional_triggers: &[],
        gift: None,
    };

    pub fn colors(&self) -> ColorSet {
        self.colors.unwrap_or_else(|| self.cost.colors())
    }

    /// The spells printed in an inset frame that it may be cast as instead of itself (CR 716.2, 721.2): its Adventure, cast
    /// with `WAY_ADVENTURE`, and its Omen, cast with `WAY_OMEN`.
    pub fn inset_faces(&self) -> impl Iterator<Item = (u8, &'static CardDef)> {
        [self.adventure.map(|a| (crate::WAY_ADVENTURE, a)), self.omen.map(|o| (crate::WAY_OMEN, o))].into_iter().flatten()
    }

    /// The face it is cast as by an inset way (`WAY_ADVENTURE` or `WAY_OMEN`), if it has one.
    pub fn inset_face(&self, way: u8) -> Option<&'static CardDef> {
        self.inset_faces().find(|&(w, _)| w == way).map(|(_, f)| f)
    }

    /// Whether anything of this card can be cast as a spell, whatever lets it be cast and from wherever. A land card is played,
    /// never cast (CR 305.1, 305.9), but one printed with an inset face is cast as that (CR 716.3: Lindblum, Industrial Regency's
    /// Mage Siege), and one with a way that casts it face down as the face-down creature spell, which is no land (CR 601.3e,
    /// 702.37c, 702.168b, 708.4: Branch of Vitu-Ghazi). What casts it judges that spell, never the land.
    pub fn can_be_cast(&self) -> bool {
        !self.is(CardType::Land) || self.inset_faces().next().is_some() || self.ways.iter().any(|way| way.kind.face_down())
    }

    /// Whether it is a double-faced card (CR 712.1): a transforming or a modal double-faced card, which has a back face
    /// (`back`, CR 712.2-712.3). A meld card is none (`meld`, CR 713.1), whatever is printed on its other side.
    pub fn double_faced(&self) -> bool {
        self.back.is_some()
    }

    /// A Room (CR 709.5): a split card whose halves share a type line, each half a door.
    pub fn is_room(&self) -> bool {
        self.split.is_some() && self.subtypes.has(Subtype::Room)
    }

    /// What this door of a Room has that the engine does not take from its door (CR 709.5), if anything. An unlocked
    /// door's text is the permanent's (`CardTable::texts` walks it right after the Room's card), so its abilities
    /// (`layers::doors`), its static abilities and every standing rule a card lists are read off the door exactly as off
    /// any permanent's card, and a locked door's are not. What is left is what the walk can't give a door, refused by
    /// `CardTable::new` so that it is never quietly absent: a characteristic-defining ability, which functions in every
    /// zone (CR 604.3), and a static ability that takes abilities or sets land types, which the entering and layer guards
    /// read off the Room's card; replacement and prevention effects and an entering rule, which would be asked of the
    /// Room as it enters, before or as its door is unlocked; a triggered ability that functions outside the battlefield,
    /// as a door has no text anywhere else; a keyword, which would be the whole card's whether or not the door is
    /// unlocked; and the rules that are read off the object's own card rather than its texts (a cast limit, a
    /// designation keyword, a permanent's rule, a cleanup rider, basic land types, cause rules), or by a reader with no
    /// card table (untap limits, `untap_limits::rules`), or off a card in its own zone (casting it from exile, ways to
    /// cast it). What a door does as a spell (its cost, targets and effect, its own cost changes) is its own.
    pub fn door_unsupported(&self) -> Option<&'static str> {
        let refused = [
            (self.statics.iter().any(|s| s.own || s.loses_all || s.sets_land_subtypes), "a characteristic-defining, ability-removing or land-type-setting static ability"),
            (!self.replacements.is_empty(), "replacement effects"),
            (!self.preventions.is_empty(), "prevention effects"),
            (self.enters.is_some() || self.enters_as_copy.is_some(), "an enters rule"),
            (self.keywords != Keywords::NONE, "keywords"),
            (self.abilities.iter().any(|a| matches!(a, AbilityDef::Triggered(t) if t.functions != crate::ability::ON_THE_BATTLEFIELD)), "a triggered ability that functions outside the battlefield"),
            (self.abilities.iter().any(|a| matches!(a, AbilityDef::Static(_))), "a static ability in its abilities"),
            (self.cast_limit > 0, "a cast limit"),
            (!self.granted_ways.is_empty(), "ways it gives to cast cards"),
            (!self.exile_casts.is_empty(), "casting from exile it allows"),
            (!self.combat_groups.is_empty(), "combat group restrictions"),
            (!self.cause_rules.is_empty(), "cause rules"),
            (!self.untap_limits.is_empty(), "untap limits"),
            (self.ascend || self.storied || self.start_your_engines, "a designation keyword"),
            (self.may_not_untap || self.granted_once_each_turn.is_some() || !self.activation_allowances.is_empty() || self.exhaust_as_though_unactivated, "a permanent's rule"),
            (self.untimely_cleanup_rider, "a cleanup rider"),
            (!self.basic_land_types.is_empty(), "basic land types"),
        ];
        refused.into_iter().find(|&(has, _)| has).map(|(_, what)| what)
    }

    /// The doors of a Room that the unlocked designations `doors` name, left first (CR 709.5c).
    pub fn unlocked_doors(&self, doors: u8) -> impl Iterator<Item = &'static CardDef> {
        let (left, right) = self.split.map_or((None, None), |(l, r)| (Some(l), Some(r)));
        [left.filter(|_| doors & DOOR_LEFT != 0), right.filter(|_| doors & DOOR_RIGHT != 0)].into_iter().flatten()
    }

    /// The mana cost of a Room permanent with the unlocked designations `doors`: the combined costs of its unlocked
    /// doors, and none at all when neither is (CR 709.5, 709.4b).
    pub fn room_cost(&self, doors: u8) -> ManaCost {
        self.unlocked_doors(doors).fold(ManaCost::ZERO, |sum, half| sum.plus(&half.cost))
    }

    pub fn is(&self, t: CardType) -> bool {
        self.types.has(t)
    }

    /// The target slots of its spell (CR 601.2c): an instant's or sorcery's own, or the one an Aura spell has in its
    /// enchant ability (CR 303.4a).
    pub fn spell_targets(&'static self) -> &'static [TargetSpec] {
        match (&self.spell, &self.enchant) {
            (Some(spell), _) => spell.targets,
            (None, Some(enchant)) => std::slice::from_ref(enchant),
            // A mutating creature spell targets a non-Human creature with the same owner as it (CR 702.140a, 115.1e).
            (None, None) if self.mutating => std::slice::from_ref(&crate::intrinsic::MUTATE_TARGET),
            _ => &[],
        }
    }
}

/// The length of the name a token with the subtypes `words` has when its creating text doesn't name it (CR 111.4): the
/// subtypes, a space after each, then "Token". `token!` sizes the name with it.
pub const fn token_name_len(words: &[Subtype]) -> usize {
    let mut len = "Token".len();
    let mut i = 0;
    while i < words.len() {
        len += words[i].name().len() + 1;
        i += 1;
    }
    len
}

/// The bytes of that name (`token_name_len`), built as a constant so `token!` names a token with no code running.
pub const fn token_name_bytes<const N: usize>(words: &[Subtype]) -> [u8; N] {
    let mut out = [0u8; N];
    let mut at = 0;
    let mut i = 0;
    while i < words.len() {
        let word = words[i].name().as_bytes();
        let mut j = 0;
        while j < word.len() {
            out[at] = word[j];
            at += 1;
            j += 1;
        }
        out[at] = b' ';
        at += 1;
        i += 1;
    }
    let token = b"Token";
    let mut j = 0;
    while j < token.len() {
        out[at] = token[j];
        at += 1;
        j += 1;
    }
    out
}

/// A token definition the creating text doesn't name (CR 111.4), to be completed as any `CardDef` is:
/// `CardDef { types: .., power: Some(3), ..token!(Phyrexian Hydra) }` is named "Phyrexian Hydra Token" and has the
/// subtypes Phyrexian and Hydra, written once, in the order the text writes them (`CardDef::token_words`). It has no
/// mana cost (CR 111.3). A token the text names ("a ... token named Moloid", "create Boo, a legendary ... token") is built
/// on `CardDef::BLANK` with its `name` instead.
#[macro_export]
macro_rules! token {
    ($($subtype:ident)*) => {{
        const WORDS: &[$crate::Subtype] = &[$($crate::Subtype::$subtype),*];
        const NAME: [u8; $crate::token_name_len(WORDS)] = $crate::token_name_bytes(WORDS);
        $crate::CardDef {
            name: match ::core::str::from_utf8(&NAME) {
                Ok(name) => name,
                Err(_) => panic!("a subtype's name is UTF-8"),
            },
            token_words: WORDS,
            subtypes: $crate::SubtypeSet::of(WORDS),
            has_cost: false,
            ..$crate::CardDef::BLANK
        }
    }};
}

/// The names of tokens a text change renamed (`CardDef::token_name_under`), each made once: what play can make of them is
/// bounded by the token definitions and the words a text change can name.
static RENAMED_TOKENS: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());

impl CardDef {
    /// The card has a kicker (CR 702.33a): a mana one (`kicker`) or one whose cost is not mana (`OptionalCost::kicker`).
    pub const fn has_kicker(&self) -> bool {
        self.kicker.is_some() || matches!(self.optional_cost, Some(OptionalCost { kicker: true, .. }))
    }

    /// The keywords the card prints: those it lists, morph or disguise where it prints a way of that keyword (CR 702.37a,
    /// 702.168a; `WayKind::Morph`, `Megamorph`, `Disguise`), which the way holds the cost of, and suspend where it prints one
    /// (CR 702.62a; `suspend`, which holds its number and cost),
    /// and rebound where it prints that (CR 702.88a; `rebound`). What the layers start an object of this card from (CR 613.1f
    /// takes them as it takes any ability).
    pub fn printed_keywords(&self) -> Keywords {
        let mut keywords = self.keywords;
        if self.suspend.is_some() {
            keywords = keywords.with(Keyword::Suspend);
        }
        if self.rebound {
            keywords = keywords.with(Keyword::Rebound);
        }
        for way in self.ways {
            if way.kind.morph() {
                keywords = Keywords(keywords.0 | Keywords::of(&[Keyword::Morph]).0);
            } else if way.kind == WayKind::Disguise {
                keywords = Keywords(keywords.0 | Keywords::of(&[Keyword::Disguise]).0);
            } else if way.kind == WayKind::Mutate {
                keywords = Keywords(keywords.0 | Keywords::of(&[Keyword::Mutate]).0);
            }
        }
        keywords
    }

    /// The way of casting cards a permanent gives (CR 601.3, 604.1) that `ability` of this card names: one of its printed
    /// `granted_ways`, or one of its `delayed` abilities that is a way to give an object (`AbilityDef::GrantedWay`). None
    /// for any other ability.
    pub fn permanent_way(&self, ability: AbilityRef) -> Option<&GrantedWay> {
        if ability.is_delayed() {
            return match self.delayed.get(usize::from(ability.index - AbilityRef::DELAYED)) {
                Some(AbilityDef::GrantedWay(way)) => Some(way),
                _ => None,
            };
        }
        self.granted_ways.get(ability.as_granted_way()?)
    }

    /// Whether `a` and `b`, two of the static abilities of this card that let cards be cast or played (`AbilityRef`'s bands),
    /// are entries of one printed ability, so that a use of either is a use of that ability: ways with the one text ("you may
    /// play a permanent card you own from outside the game or from your graveyard", The Holodeck's), and play rules under the
    /// one `PlayRule::While`.
    pub fn one_ability(&self, a: AbilityRef, b: AbilityRef) -> bool {
        if a == b {
            return true;
        }
        if let (Some(a), Some(b)) = (self.permanent_way(a), self.permanent_way(b)) {
            return a.text == b.text;
        }
        let under = |rule: AbilityRef| {
            let k = rule.as_play_rule()?;
            let mut first = 0;
            for rule in self.play_rules {
                let next = first + rule.count();
                if k < next {
                    return matches!(rule, PlayRule::While(..)).then_some(first);
                }
                first = next;
            }
            None
        };
        under(a).is_some_and(|first| under(b) == Some(first))
    }
}

impl PlayRule {
    /// How many of `AbilityRef::play_rule`'s numbers it takes: one, or a `While`'s rules'.
    fn count(&self) -> usize {
        match self {
            PlayRule::While(_, rules) => rules.iter().map(PlayRule::count).sum(),
            _ => 1,
        }
    }
}

impl CardDef {
    /// The name a token of this definition has when the text that creates it has `words` (CR 111.4, 612.2a): a token the
    /// text doesn't name is named for the subtypes the text names now ("Phyrexian Elf Token" once Artificial Evolution
    /// changed Hydra to Elf); `None` when that is its own name, or when the text names it (a name is no subtype, CR 612.2).
    /// Worked out once, as the token is created: its name is part of its copiable values from then on (CR 111.4, 707.2).
    /// Its name is its subtypes (CR 111.4), each once: "Elf Warrior" with both words made "Elf" names an Elf Token.
    pub fn token_name_under(&self, words: Words) -> Option<&'static str> {
        if self.token_words.is_empty() || words.is_printed() || self.token_words.iter().all(|&s| words.subtype(s) == s) {
            return None;
        }
        let mut name = String::new();
        let mut named = SubtypeSet::NONE;
        for &s in self.token_words {
            let now = words.subtype(s);
            if named.has(now) {
                continue;
            }
            named = named.with(now);
            name.push_str(now.name());
            name.push(' ');
        }
        name.push_str("Token");
        let mut names = RENAMED_TOKENS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(&known) = names.iter().find(|&&n| n == name) {
            return Some(known);
        }
        let made: &'static str = Box::leak(name.into_boxed_str());
        names.push(made);
        Some(made)
    }
}

/// The cards of a table that could listen for one kind of event: only what the guard on the game state reads
/// (`cantrip_rules::layers::listened`), which has the event looked at for triggers while an object in the game could have an
/// ability that triggers on it.
pub struct Listeners {
    /// The kind of event.
    pub kind: EventMask,
    /// Per card, the zones its printed triggered abilities that listen for it function in (`TriggeredDef::functions`).
    pub prints: Vec<ZoneKinds>,
    /// Per card, whether it lists such an ability to give (in `CardDef::delayed`). A static ability may give one no list of its
    /// card's has: one another object prints (`prints`), lent.
    pub grants: Vec<bool>,
    /// The zones other than the battlefield that any card's printed one functions in.
    pub elsewhere: ZoneKinds,
    /// Whether any card prints or gives one: it only spares the look at the game in a table with none.
    pub any: bool,
}

impl Listeners {
    fn among(cards: &[&'static CardDef], kind: EventMask) -> Listeners {
        let functions = |a: &AbilityDef| match a {
            AbilityDef::Triggered(t) if t.listens.intersects(kind) => t.functions,
            _ => ZoneKinds::NONE,
        };
        let prints: Vec<ZoneKinds> = cards.iter().map(|c| c.abilities.iter().fold(ZoneKinds::NONE, |z, a| z.union(functions(a)))).collect();
        let grants: Vec<bool> = cards.iter().map(|c| c.delayed.iter().any(|a| functions(a).0 != 0)).collect();
        let elsewhere = ZoneKinds(prints.iter().fold(0, |z, k| z | k.0) & !crate::ability::ON_THE_BATTLEFIELD.0);
        let any = prints.iter().any(|z| z.0 != 0) || grants.iter().any(|&g| g);
        Listeners { kind, prints, grants, elsewhere, any }
    }

    /// Whether `ability` listens for this kind of event.
    pub fn listens(&self, ability: &AbilityDef) -> bool {
        matches!(ability, AbilityDef::Triggered(t) if t.listens.intersects(self.kind))
    }
}

/// Declares `RuleList`: each variant with what makes a card have it.
macro_rules! rule_lists {
    ($($name:ident => |$d:ident| $present:expr,)*) => {
        /// The rules a card lists beside its abilities that are asked of the permanents (and emblems) where they function, one
        /// kind of question each - "can't cast spells from" (`CardDef::cast_rules`), "can't lose the game" (`loss_rules`), a way
        /// of casting it gives (`granted_ways`) - each named for the field of `CardDef` it is. What `CardTable::rule_lists` records
        /// of each card, so that the layers' list of sources for a position (`StaticSources::rules`) knows which objects' texts
        /// have each, and a question visits only those. A card has one exactly where `present` says, the one place that names
        /// the field each reads.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u8)]
        pub enum RuleList {
            $($name,)*
        }

        impl RuleList {
            /// Every kind, in order.
            pub const ALL: &'static [RuleList] = &[$(RuleList::$name,)*];

            /// Whether `d` lists rules of this kind.
            pub fn present(self, d: &CardDef) -> bool {
                match self {
                    $(RuleList::$name => { let $d = d; $present })*
                }
            }
        }
    };
}

rule_lists! {
    ManaKept => |d| !d.mana_kept.is_empty(),
    ManaLostBecomes => |d| !d.mana_lost_becomes.is_empty(),
    CastRules => |d| !d.cast_rules.is_empty(),
    SpellRules => |d| !d.spell_rules.is_empty(),
    EnterRules => |d| !d.enter_rules.is_empty(),
    PermanentEnterRules => |d| !d.permanent_enter_rules.is_empty(),
    LandPlayRules => |d| !d.land_play_rules.is_empty(),
    UnpreventableDamage => |d| !d.unpreventable_damage.is_empty(),
    UnredirectableDamage => |d| !d.unredirectable_damage.is_empty(),
    UncounterableAbilities => |d| !d.uncounterable_abilities.is_empty(),
    DamageStays => |d| !d.damage_stays.is_empty(),
    ZeroLoyaltyStays => |d| !d.zero_loyalty_stays.is_empty(),
    AttackLimits => |d| !d.attack_limits.is_empty(),
    LegendRuleExempt => |d| !d.legend_rule_exempt.is_empty(),
    AttacksAsThoughHaste => |d| !d.attacks_as_though_haste.is_empty(),
    AttackCosts => |d| !d.attack_costs.is_empty(),
    AttackCostRules => |d| !d.attack_cost_rules.is_empty(),
    BlockCosts => |d| !d.block_costs.is_empty(),
    SpendAnyMana => |d| !d.spend_any_mana.is_empty(),
    SpendAsThough => |d| !d.spend_as_though.is_empty(),
    ActivateAsThoughHaste => |d| !d.activate_as_though_haste.is_empty(),
    StationsByToughness => |d| !d.stations_by_toughness.is_empty(),
    DamageByToughness => |d| !d.damage_by_toughness.is_empty(),
    DamageByAbsolutePower => |d| !d.damage_by_absolute_power.is_empty(),
    FlashRules => |d| !d.flash_rules.is_empty(),
    SpellGains => |d| !d.spell_gains.is_empty(),
    AbilityAlternatives => |d| !d.ability_alternatives.is_empty(),
    InstantActivation => |d| !d.instant_activation.is_empty(),
    BlockRequirements => |d| !d.block_requirements.is_empty(),
    MustBeBlocked => |d| !d.must_be_blocked.is_empty(),
    SkipSteps => |d| !d.skip_steps.is_empty(),
    CombatGroups => |d| !d.combat_groups.is_empty(),
    ActivationAllowances => |d| !d.activation_allowances.is_empty(),
    LifeForSymbols => |d| !d.life_for_symbols.is_empty(),
    ControlBans => |d| !d.control_bans.is_empty(),
    CantLoseLife => |d| !d.cant_lose_life.is_empty(),
    LossRules => |d| !d.loss_rules.is_empty(),
    CantDraw => |d| !d.cant_draw.is_empty(),
    CoinFlipRules => |d| !d.coin_flip_rules.is_empty(),
    WinRules => |d| !d.win_rules.is_empty(),
    InfectDamageTo => |d| !d.infect_damage_to.is_empty(),
    ColorlessDamageSources => |d| !d.colorless_damage_sources.is_empty(),
    CounterBans => |d| !d.counter_bans.is_empty(),
    PlayerCounterBans => |d| !d.player_counter_bans.is_empty(),
    CostBans => |d| !d.cost_bans.is_empty(),
    UntapBans => |d| !d.untap_bans.is_empty(),
    PhaseInBans => |d| !d.phase_in_bans.is_empty(),
    CantBecomeUntapped => |d| !d.cant_become_untapped.is_empty(),
    FaceUpBans => |d| !d.face_up_bans.is_empty(),
    SuspectBans => |d| !d.suspect_bans.is_empty(),
    SacrificeBans => |d| !d.sacrifice_bans.is_empty(),
    RegenerationBans => |d| !d.regeneration_bans.is_empty(),
    GrantedWays => |d| !d.granted_ways.is_empty(),
    ExileCasts => |d| !d.exile_casts.is_empty(),
    SpellAlternatives => |d| !d.spell_alternatives.is_empty(),
    ExhaustAsThoughUnactivated => |d| d.exhaust_as_though_unactivated,
    CastLimit => |d| d.cast_limit > 0,
}

// A set of kinds is a `u64`, a bit each.
const _: () = assert!(RuleList::ALL.len() <= 64);

impl RuleList {
    /// Its bit in a set of kinds (`RuleList::set`, `CardTable::rule_lists`).
    pub const fn bit(self) -> u64 {
        1 << self as u8
    }

    /// The set of these kinds, a bit each.
    pub fn set(kinds: &[RuleList]) -> u64 {
        kinds.iter().fold(0, |set, k| set | k.bit())
    }

    /// The kinds `d` lists rules of, a bit each.
    pub fn of(d: &CardDef) -> u64 {
        RuleList::ALL.iter().filter(|k| k.present(d)).fold(0, |set, k| set | k.bit())
    }
}

/// Every card the game knows, built once per process and shared, never copied.
pub struct CardTable {
    pub cards: Vec<&'static CardDef>,
    /// Per card: the zones other than the battlefield that one of its triggered abilities functions in (`TriggeredDef::functions`),
    /// so a card is looked at only in those, and the rest never outside the battlefield.
    pub functions_elsewhere: Vec<ZoneKinds>,
    /// Which cards have static abilities: the layers look for sources only among them.
    pub statics: Vec<bool>,
    /// Per card: what it, or any face or part it brings, asks about where the mana spent came from (`CardDef::mana_told_apart`).
    pub mana_told_apart: Vec<ManaAsked>,
    /// Which cards have a control-changing static ability (CR 613.1b, `Layer::Control`): what tells whether control could
    /// change without working out the static sources.
    pub control_statics: Vec<bool>,
    /// Definitions whose own activated abilities name different activators. Checked on live source texts; an ability
    /// acquired from another source is checked separately through the layers' acquisition guard.
    pub other_activators: Vec<bool>,
    /// Printed Worlds and definitions that can change the world supertype in layer 4, including abilities they grant.
    /// Checked on live game sources, never as a global card-table guard.
    pub world_sensitive: Vec<bool>,
    /// Which cards could have a triggered ability that may look back in time (CR 603.10, `TriggeredDef::may_look_back`) of
    /// their own: one they print, one they list to give (`CardDef::delayed`), any a static ability of theirs could give
    /// themselves, or, for a Room, one a door prints (CR 709.5; `CardTable::new`) - the objects a look-back pass needs as
    /// they were just before the event.
    pub look_back: Vec<bool>,
    /// The triggered abilities whose condition says what its event can't show (`read_zone_words`), by ability, sorted; and which
    /// cards have one, so the rest are never searched.
    pub zone_words: Vec<(AbilityRef, ZoneWords)>,
    pub zone_word_cards: Vec<bool>,
    /// Which cards have a static ability of layer 6 that affects other objects (CR 613.1f), which may give one an ability.
    pub ability_statics: Vec<bool>,
    /// What each card's static abilities do as timestamps order them (CR 613.7, `footprint`), on the battlefield: its own, what
    /// those it gives others do, and its own with those of every face and part it brings.
    pub footprints: Vec<Footprint>,
    pub lent: Vec<Footprint>,
    pub footprints_of_whole: Vec<Footprint>,
    /// How each card, or any face or part it brings, makes a permanent something else that keeps its timestamp.
    pub becoming: Vec<Becoming>,
    /// Whether any card has a static ability that functions from a graveyard, so graveyards are looked in at all.
    pub graveyard_statics: bool,
    /// Whether any card has a static ability that functions from exile (cipher's, CR 702.99a), so exile is looked in.
    pub exile_statics: bool,
    /// Which cards have play rules, and whether any does: land plays look for them only when one might.
    pub play_rules: Vec<bool>,
    pub any_play_rules: bool,
    /// Definitions that list continuous hand visibility, including rules they can grant. Checked on live sources.
    pub hand_visibility: Vec<bool>,
    /// Which cards list a play rule to give (`AbilityDef::PlayRule` in `delayed`), and whether any does: what objects were
    /// given is looked for only when one might have been.
    pub grants_play_rules: Vec<bool>,
    pub any_granted_play_rules: bool,
    /// Which cards list a rule that makes abilities trigger again to give (`AbilityDef::TriggersAgain` in `delayed`), and whether
    /// any does: what objects were given is looked for only when one might have been.
    pub grants_additional_triggers: Vec<bool>,
    pub any_granted_additional_triggers: bool,
    /// Which cards list a way of casting cards to give (`AbilityDef::GrantedWay` in `delayed`), and whether any does: what
    /// objects were given is looked for only when one might have been.
    pub grants_ways: Vec<bool>,
    pub any_granted_ways: bool,
    /// The cards that could listen for a triggered ability being put on the stack (`Event::TriggerOnStack`, CR 603.3b).
    pub trigger_on_stack: Listeners,
    /// The cards that could listen for a spell or ability resolving (`Event::Resolved`, CR 608.2n, 608.3).
    pub resolved: Listeners,
    /// Which cards have replacement or prevention effects of static abilities (CR 614, 615), and whether any does: events
    /// look for sources only when one might be.
    pub replaces: Vec<bool>,
    pub any_replaces: bool,
    /// Which cards have a replacement effect of a static ability on mana a permanent tapped for mana produces (CR 106.12b,
    /// `ReplacementKind::ManaProduction`): a tap for mana proposes its mana, and its yield is predicted through them, only
    /// while one of these is on the battlefield.
    pub mana_replaces: Vec<bool>,
    /// Which cards have a static ability whose end, as their permanent leaves the battlefield, could let mana be made that
    /// could not be before (`could_hold_mana_back`): the permanents a payment is judged without, where a mana ability could
    /// take them (CR 601.2g-h). Read of the permanents on the battlefield, never to ask the table.
    pub holds_mana_back: Vec<bool>,
    /// Which cards, as permanents, could change where others go or whether they enter (Containment Priest, Rest in Peace; CR
    /// 614.1, 614.17): what holds back a card that would return, or reach a graveyard, as mana is paid.
    pub changes_moves: Vec<bool>,
    /// Which cards have a static ability that functions from a graveyard (Anger's, CR 113.6b).
    pub graveyard_sources: Vec<bool>,
    /// Which cards, as permanents, could have what mana can be made hang on the cards in a graveyard (Necrotic Ooze, Lys Alana
    /// Dignitary): a static ability, a cost change or a mana ability, and rules text that says "graveyard".
    pub reads_graveyard: Vec<bool>,
    /// Which cards have a mana ability whose effect may sacrifice its source (Gemstone Mine's "If there are no mining counters on
    /// this land, sacrifice it"): one with an effect of its own whose text, after its cost, says "sacrifice". Whether it does now is
    /// not asked: such a source may take itself (`cantrip_rules`' `unsure::may_free`).
    pub mana_effect_sacrifices: Vec<bool>,
    /// What the characteristics a card's static abilities give, as a permanent's, could hang on (`StaticReads`).
    pub statics_read: Vec<StaticReads>,
    /// What the mana abilities of a card do beside adding mana that a cost paid after them could hang on (`ManaChanges`).
    pub mana_changes: Vec<ManaChanges>,
    /// Which cards have a mana ability that is activated from the hand (Elvish Spirit Guide's, CR 113.6, 605.1a).
    pub hand_mana: Vec<bool>,
    /// Whether any card limits the spells cast each turn.
    pub any_cast_limit: bool,
    /// Which cards have block rules, blocker limits (CR 509.1b) or block capacities (CR 509.1a): the permanents whose static
    /// abilities limit blocking, or let a creature block more.
    pub block_rules: Vec<bool>,
    /// Which cards have attack rules (CR 508.1c).
    pub attack_rules: Vec<bool>,
    /// Which cards goad creatures with a static ability (CR 701.15a).
    pub goads: Vec<bool>,
    /// Per card: it has a targeting rule. Read to find the few battlefield sources of one, never to ask the table.
    pub targeting_rules: Vec<bool>,
    /// Per card: the kinds of rules it lists beside its abilities (`RuleList::of`), a bit each. Read to find the few
    /// battlefield and emblem sources of each kind as the layers' sources for a position are found (`StaticSources::rules`),
    /// never to ask the table.
    pub rule_lists: Vec<u64>,
    /// Per card: it gives players keyword abilities (`CardDef::player_keywords`) or protection (`CardDef::player_protection`).
    /// Read to find the few battlefield sources of one.
    pub player_keywords: Vec<bool>,
    /// Which cards could have a triggered mana ability (CR 605.1b) of their own, as `look_back` says for look-back abilities:
    /// one they print (a Room's doors' included), one they list to give, or any a static ability of theirs could give
    /// themselves. With every other way an ability is given (`settle::could_have`), the permanents looked at when a
    /// permanent is tapped for mana.
    pub mana_triggers: Vec<bool>,
    /// Which cards could have a triggered ability that listens for an ability being activated (`EventMask::ABILITY_ACTIVATED`),
    /// as `mana_triggers` says for triggered mana abilities. With every other way an ability is given (`settle::could_have`),
    /// what decides whether a mana ability's activation is looked at for triggers at all (`settle::activation_watched`).
    pub activation_triggers: Vec<bool>,
    /// Which cards have a triggered ability that listens for an ability being activated (`EventMask::ABILITY_ACTIVATED`) and
    /// functions off the battlefield (`TriggeredDef::functions`, CR 113.6): the only cards that `settle::collect_batch` asks of
    /// such an event in a hand, a graveyard, exile, a library or on the stack. False for every card printed so far.
    pub activation_triggers_elsewhere: Vec<bool>,
    /// Per-card candidates for ordinary triggers on tapping for mana, read
    /// against actual objects in the game; triggered mana abilities are separate.
    pub mana_tap_observers: Vec<bool>,
    pub mana_tap_observers_elsewhere: Vec<bool>,
    /// Per card: the fused split spell's target specs of a split card with fuse (CR 702.102b: the left half's, then the right
    /// half's), made once as the table is.
    pub fused_targets: Vec<Option<&'static [TargetSpec]>>,
    /// Which cards have a state trigger (CR 603.8), printed, a Room's door's, or among the abilities they give (`CardDef::delayed`): looked for
    /// among the permanents as the game changes with no event (an effect beginning in the middle of a resolution).
    pub state_triggers: Vec<bool>,
    /// Which cards have a static ability that gives other objects abilities (layer 6, CR 613.1f): with one on the board, any
    /// permanent may have a state trigger its card does not print.
    pub ability_grants: Vec<bool>,
    /// Which cards have cost changes or cost additions (CR 601.2f, 118.8) that function on the battlefield: the board is looked
    /// at for their sources, never for the card table's sake (a table holds every card, so "does any card" is always true).
    pub cost_changes: Vec<bool>,
    /// Which cards have cost changes or cost additions that function in the command zone (`CardDef::cost_changes_function_in`,
    /// CR 113.6b: eminence): the command zone is looked at for their sources, as the board is for `cost_changes`'.
    pub command_cost_changes: Vec<bool>,
    /// Which cards give spells convoke, delve or improvise (`CardDef::grants_pay_with`): their sources are found on the board.
    pub pay_with_grants: Vec<bool>,
    /// Which cards forbid activating abilities (CR 602.5): their sources are found on the board, as cost changes' are.
    pub activation_rules: Vec<bool>,
    /// Which cards stop abilities from triggering (CR 603.2) or make them trigger additional times (CR 603.2d): their sources
    /// are found on the board when something triggers.
    pub trigger_rules: Vec<bool>,
    /// Which cards give their controller a designation once the board allows it (ascend, CR 702.131b; storied, CR
    /// 702.195a): their sources are found on the board, and the board counted only for a player one of them works for.
    pub designators: Vec<bool>,
    /// Which cards have start your engines! (CR 702.179a): their permanents are found on the board for a player with no
    /// speed (CR 704.5aa).
    pub engines: Vec<bool>,
    /// The rules' own abilities (`crate::intrinsic`): what a basic land type gives a land (CR 305.6).
    pub intrinsic: CardId,
    /// What a manifested permanent is (CR 701.40a, 708.2a): its copiable values.
    pub face_down: CardId,
    /// What a cloaked permanent is (CR 701.58a): its copiable values.
    pub cloaked: CardId,
    /// What a permanent put onto the battlefield face down otherwise is (CR 708.2a, `FaceDown::Bare`): a morph spell's
    /// permanent's values (`intrinsic::MORPHED`).
    pub morphed: CardId,
    /// What a face-down card outside the battlefield and the stack is (CR 406.3a): nothing.
    pub no_characteristics: CardId,
    /// A Room's two doors (CR 709.5), by the Room's id: the ids of its halves, whose abilities its permanent has while
    /// they are unlocked.
    pub halves: Vec<Option<(CardId, CardId)>>,
    /// A double-faced card's back face, by the front's id (CR 711).
    pub backs: Vec<Option<CardId>>,
    /// The front face of a back face, by the back's id: a decklist may name either face.
    pub fronts: Vec<Option<CardId>>,
    /// The card a face's abilities are printed on as linked abilities know it (CR 607.1b), by the face's id: a transforming
    /// double-faced card's back face is that card, and so is a Room's door. None for a card that is its own.
    pub wholes: Vec<Option<CardId>>,
    /// The Aura a card with bestow is cast as bestowed (`CardDef::bestow`, CR 702.103b), by the card's id.
    pub auras: Vec<Option<CardId>>,
    /// The card a definition is printed on as a part of it, by the part's id, for a part that is no card by itself: a split
    /// card's half or a Room's door (CR 709.1, 709.5), an adventurer card's Adventure (CR 716.2c), an omen card's Omen (CR
    /// 721.2c), a preparation card's prepare spell (CR 723.2c), a bestowed Aura face (CR 702.103), and a meld pair's combined
    /// back face (CR 713.1b: the first card of the pair in the table). None for a card, a double-faced card's back face
    /// (`fronts`), a token and an emblem. What a decklist's name deals reads it (`cantrip_engine::decklist_card`).
    pub part_of: Vec<Option<CardId>>,
    /// The Undercity dungeon card, which the initiative ventures into (CR 727.2), if the game has it.
    pub undercity: Option<CardId>,
    /// A card's characteristics when nothing acts on it (the layers' fast path), made on first use: `[0]` before the
    /// ability layer, `[1]` with the abilities the rules give lands and Sieges. A pure function of the card alone.
    pub printed: Vec<[std::sync::OnceLock<Box<Chars>>; 2]>,
    /// The words of each card's rules text a text change can change (`rules_text::rules_words`), read from its text on
    /// first use: only an object with text changes that could depend on one another asks (`text_changes`).
    pub rules_words: Vec<std::sync::OnceLock<WordSet>>,
    /// Per card: its name is a card's - some definition of that name is a card's (`CardDef::oracle`, or a dungeon) - so a player may
    /// choose it (CR 201.4: "a player may not choose the name of a token unless it's also the name of a card"). False
    /// for a name only a token or an emblem has.
    pub card_named: Vec<bool>,
    /// The waiting abilities and effects cards list whose words refer to their own source (CR 609.7a, `names_its_source`),
    /// read once from their text as the table is made, so no card declares it: sorted (`CardTable::names_its_source`).
    pub source_named: Vec<Waiting>,
    /// For each of the rules' abilities any card may have by its keyword (`KEYWORD_ABILITIES`: rebound's delayed ability,
    /// madness's and miracle's triggers; `CardTable::ability`), whether its words refer to its source, read as `source_named`
    /// is: rebound's "you may cast this card from exile" does (CR 702.88a, 609.7a).
    pub keyword_source_named: [bool; KEYWORD_ABILITIES.len()],
}

/// The rules' abilities a card has by a keyword, named by an index of any card (`AbilityRef::rebound`, `madness`,
/// `miracle`), with their definitions.
pub const KEYWORD_ABILITIES: [(u8, &AbilityDef); 3] =
    [(AbilityRef::REBOUND, &REBOUND_ABILITY), (AbilityRef::MADNESS, &MADNESS_ABILITY), (AbilityRef::MIRACLE, &MIRACLE_ABILITY)];

/// What a triggered ability's trigger condition says about where its trigger event's object comes from, the part of a
/// zone-change trigger condition its event can't show (`CardTable::looks_back`), read from the ability's own words as the
/// table is made, so no card declares it: "from anywhere" (CR 603.6c) - not "from anywhere other than ...", which names the
/// zones it leaves out and is about leaving the others - and a card leaving a graveyard (CR 603.10a), "leave(s) ...
/// graveyard". The condition is the text up to the first comma that doesn't continue a list ("an artifact, creature, or
/// enchantment card"): what follows is the effect or an intervening "if".
pub fn read_zone_words(text: &str) -> ZoneWords {
    let text = text.to_ascii_lowercase();
    let mut segments = text.split(", ");
    let mut condition = segments.next().unwrap_or_default().to_string();
    for next in segments {
        if next.starts_with("or ") || next.starts_with("and ") || !next.contains(' ') {
            condition.push_str(", ");
            condition.push_str(next);
        } else {
            break;
        }
    }
    let from_anywhere = condition.match_indices("from anywhere").any(|(at, w)| !condition[at + w.len()..].starts_with(" other than"));
    let leaves_graveyard = condition.match_indices("leave").any(|(at, _)| condition[at..].contains("graveyard"));
    let control_lost = condition.contains("lose control of")
        || (condition.contains("gains control of") && condition.ends_with(" from you"));
    ZoneWords { from_anywhere, leaves_graveyard, control_lost }
}

/// Something that waits, made by a spell or ability, whose words may refer to the object that made it (CR 609.7a: "a source
/// of your choice" may be "any object referred to by ... a replacement or prevention effect that's waiting to apply, or by a
/// delayed triggered ability that's waiting to trigger (even if that object is no longer in the zone it used to be in)"):
/// a delayed or reflexive triggered ability a card lists in its `delayed` (by its `AbilityRef`), or a replacement or
/// prevention effect a card lists in its `granted_replacements` or `granted_preventions` (by card and index).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Waiting {
    Delayed(AbilityRef),
    Replacement(CardId, u8),
    Prevention(CardId, u8),
}

/// The words Oracle text uses for the object a text is on, after "this": its card types, "permanent", "spell", "card" and
/// the like, and a Room's "door" (CR 709.5); a capitalized word after "this" is a subtype ("this Aura", "this Vehicle",
/// "this Saga"). "This turn", "this way", "this ability" and "this cost" are not among them.
const SELF_WORDS: &[&str] = &[
    "artifact", "battle", "creature", "enchantment", "instant", "kindred", "land", "planeswalker", "sorcery", "permanent", "spell", "card",
    "token", "emblem", "door",
];

/// Words of a name that are never a short name on their own: Oracle shortens a legendary name to a part that names it.
const NAME_STOP_WORDS: &[&str] = &["the", "of", "a", "an", "and", "at", "to", "in", "on", "from", "for", "with", "by", "&"];

/// Whether `text` - the words of a delayed or reflexive triggered ability, or of a replacement or prevention effect a spell
/// or ability makes - refers to its own source, the object a card's text is on (CR 609.7a), read as Oracle text words it
/// (CR 201.5: a card's name in its own text means that object):
///
/// - "this" and a word for the object ("this creature", "this land", "this spell", "this card", "this permanent", "this
///   door"), or a capitalized subtype ("this Aura", "this Vehicle", "this Saga");
/// - the name of any face of its card (`names`), not after "named" (a name, not the object);
/// - for a legendary card, the short name Oracle gives it (`short_name`: a capitalized phrase made of a face's name's words,
///   "Aang" for Aang at the Crossroads, "Dragonhawk" for Dragonhawk, Fate's Tempest, "General Traag", "Minsc & Boo",
///   "Lieutenant Sulu" for Lieutenant Hikaru Sulu); and a personal pronoun, which Oracle uses for a legendary character and only for its own (Red Hulk's "he deals damage
///   equal to the number of +1/+1 counters on him"), not "he or she" or "his or her" (a player, in older wordings).
///
/// Parenthesized reminder text and quoted abilities (an ability given to an object, whose "this creature" is that object) are
/// left out. "It" alone is never read as the source: Oracle uses it for an object the text has named before ("Return it to
/// its owner's hand"), which a waiting ability names by what it is about (`subject`, `members`).
pub fn names_its_source(text: &str, names: &[&str], legendary: bool) -> bool {
    let text = unquoted(text);
    let words: Vec<(usize, &str)> = word_spans(&text).collect();
    let this = words.windows(2).any(|w| {
        let (first, next) = (w[0].1, w[1].1.trim_end_matches("'s").trim_end_matches("\u{2019}s"));
        first.eq_ignore_ascii_case("this")
            && (SELF_WORDS.contains(&next) || next.chars().next().is_some_and(char::is_uppercase) && next.chars().skip(1).all(|c| c.is_lowercase() || c == '-'))
    });
    if this {
        return true;
    }
    let named = |at: usize| text[..at].trim_end().ends_with("named");
    let appears = |phrase: &str| {
        text.match_indices(phrase).any(|(at, _)| {
            let before = text[..at].chars().next_back();
            let after = text[at + phrase.len()..].chars().next();
            !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric) && !named(at)
        })
    };
    if names.iter().any(|name| !name.is_empty() && appears(name)) {
        return true;
    }
    if !legendary {
        return false;
    }
    if short_name(&text, &words, names) {
        return true;
    }
    const PRONOUNS: &[&str] = &["he", "him", "his", "himself", "she", "her", "hers", "herself"];
    words.iter().enumerate().any(|(i, &(_, w))| {
        let lower = w.to_ascii_lowercase();
        let player = |k: usize| words.get(k).is_some_and(|&(_, o)| o == "or") && words.get(k + 1).is_some_and(|&(_, p)| PRONOUNS.contains(&p.to_ascii_lowercase().as_str()));
        let after_or = i >= 2 && words[i - 1].1 == "or" && PRONOUNS.contains(&words[i - 2].1.to_ascii_lowercase().as_str());
        PRONOUNS.contains(&lower.as_str()) && !player(i + 1) && !after_or
    })
}

/// Whether `text` (its `words`) calls a legendary card by a short name Oracle gives it: a capitalized phrase - capitalized
/// words, with the stop words between them ("Minsc & Boo") - every word of which is a word of one of its `names`, in order
/// ("Aang" for Aang at the Crossroads, "General Traag", "Lieutenant Sulu" for Lieutenant Hikaru Sulu, "Dr. McCoy"). A phrase
/// starting a sentence leaves out its first word when that is not one of the name's ("Transform Aang", "When Dr. McCoy
/// enters"). Not a phrase with any other capitalized word in it - another object's name ("Partner with Jacob Frye", "Sword of
/// Kaldra", "create Karox Bladewing") - nor a token's ("create Boo, a legendary 1/1 red Hamster", "Mutagen tokens"), nor a
/// creature, artifact, enchantment or land type alone ("Goblin" in Krenko of the Goblins' "Goblin you control").
fn short_name(text: &str, words: &[(usize, &str)], names: &[&str]) -> bool {
    fn key(word: &str) -> &str {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '&');
        word.strip_suffix("'s").or_else(|| word.strip_suffix("\u{2019}s")).unwrap_or(word)
    }
    let stop = |w: &str| NAME_STOP_WORDS.contains(&key(w).to_ascii_lowercase().as_str());
    let capital = |w: &str| key(w).chars().next().is_some_and(char::is_uppercase);
    let is_type = |w: &str| Subtype::named(key(w)).is_some_and(|t| !t.card_types().has(CardType::Planeswalker));
    let name_words: Vec<Vec<&str>> = names.iter().map(|n| n.split(' ').map(key).filter(|w| !w.is_empty()).collect()).collect();
    // Whether `phrase` (stop words left out) is made of one name's words, in order.
    let of_a_name = |phrase: &[&str]| {
        name_words.iter().any(|name| {
            let mut at = 0;
            phrase.iter().all(|w| match name[at..].iter().position(|n| n == w) {
                Some(found) => {
                    at += found + 1;
                    true
                }
                None => false,
            })
        })
    };
    let mut i = 0;
    while i < words.len() {
        if !capital(words[i].1) || stop(words[i].1) {
            i += 1;
            continue;
        }
        // The phrase: capitalized words joined by spaces, and stop words between two of them.
        let mut end = i + 1;
        while end < words.len() && text[words[end - 1].0 + words[end - 1].1.len()..words[end].0].trim().is_empty() {
            let w = words[end].1;
            if capital(w) && !stop(w) {
                end += 1;
            } else if stop(w) && words.get(end + 1).is_some_and(|n| capital(n.1) && !stop(n.1)) && text[w.len() + words[end].0..words[end + 1].0].trim().is_empty() {
                end += 2;
            } else {
                break;
            }
        }
        let starts_sentence = text[..words[i].0].trim_end().chars().next_back().is_none_or(|c| matches!(c, '.' | '\n' | '\u{2014}' | ':' | '\u{2022}' | ';'));
        let mut phrase: Vec<&str> = words[i..end].iter().map(|&(_, w)| key(w)).filter(|w| !stop(w)).collect();
        if starts_sentence && phrase.len() > 1 && !of_a_name(&phrase[..1]) {
            phrase.remove(0);
        }
        let before = words[..i].last().map(|&(_, w)| w.to_ascii_lowercase());
        let after = words.get(end).map(|&(_, w)| w.to_ascii_lowercase());
        let a_token = matches!(before.as_deref(), Some("create" | "creates" | "named")) || matches!(after.as_deref(), Some("token" | "tokens"));
        if !phrase.is_empty() && of_a_name(&phrase) && !a_token && !(phrase.len() == 1 && is_type(phrase[0])) {
            return true;
        }
        i = end;
    }
    false
}

/// `text` without its parenthesized reminder text and its quoted abilities.
fn unquoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut paren, mut quote) = (0u32, false);
    for c in text.chars() {
        match c {
            '(' => paren += 1,
            ')' => paren = paren.saturating_sub(1),
            '"' => quote = !quote,
            '\u{201c}' => quote = true,
            '\u{201d}' => quote = false,
            _ if paren == 0 && !quote => out.push(c),
            _ => {}
        }
    }
    out
}

/// The words of `text` and where each begins: runs of letters, digits, apostrophes and hyphens ("+1/+1" is two).
fn word_spans(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let is_word = |c: char| c.is_alphanumeric() || c == '\'' || c == '\u{2019}' || c == '-' || c == '&';
    let mut at = 0;
    std::iter::from_fn(move || {
        let rest = &text[at..];
        let start = at + rest.find(is_word)?;
        let len = text[start..].find(|c: char| !is_word(c)).unwrap_or(text.len() - start);
        at = start + len;
        Some((start, text[start..start + len].trim_end_matches(['\'', '\u{2019}'])))
    })
}

/// What a trigger condition says that its event can't show (`read_zone_words`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ZoneWords {
    /// "Whenever [a card] is put into [a zone] from anywhere" (CR 603.6c): about where the object goes, so never a
    /// leaves-the-battlefield ability, even for an object put there from the battlefield (Planar Void).
    pub from_anywhere: bool,
    /// Its trigger event is a card leaving a graveyard (CR 603.10a): it looks back on a card put onto the battlefield from
    /// a graveyard too, which is otherwise an enters-the-battlefield event judged after it (CR 603.6a) (Hardened Academic).
    pub leaves_graveyard: bool,
    /// Its trigger event is a player losing control of an object, or an opponent gaining control of one from that player
    /// (CR 603.10d): it looks back on a change of control. "Whenever an opponent gains control of ..." without "from you"
    /// does not (a trigger on an object coming under a player's control is judged after it, CR 603.2).
    pub control_lost: bool,
}

/// Whether a triggered ability whose condition says `words` looks back in time (CR 603.10) as it triggers on `event`: it is
/// judged on the game as it was just before the event - which objects had it, what they looked like, who controlled them,
/// and what stopped or multiplied triggering (CR 603.2d) - rather than as it is after. The rules decide it from the trigger
/// event, never the card:
///
/// - a zone change from the battlefield is a leaves-the-battlefield ability's (CR 603.6c, 603.10a), a sacrifice's included,
///   unless the condition is "put into [a zone] from anywhere" (CR 603.6c);
/// - a card leaving a graveyard (CR 603.10a), unless the condition is about where it goes "from anywhere"; one put onto the
///   battlefield is an enters-the-battlefield event (CR 603.6a), looked back on only by a condition about the card leaving
///   the graveyard;
/// - an object all players can see put into a hand or a library (CR 603.10a), "from anywhere" or not: `seen_by_all`, which
///   the move that made the event decided as it was made - one from a public zone, or from exile face up, or face down where
///   every player in the game may look at it (CR 406.3), or a card in a hand or a library while a reveal of it is in effect
///   (CR 400.2, 701.20a);
/// - a permanent phasing out (CR 603.10b), a permanent becoming unattached (CR 603.10c), a spell countered (CR 603.10e) and
///   a player losing the game (CR 603.10f);
/// - a player losing control of an object, or an opponent gaining control of one from that player (CR 603.10d): `words`.
pub fn looks_back(words: ZoneWords, event: &Event, seen_by_all: bool) -> bool {
    match event {
        Event::ZoneChange { from, to, .. } => {
            ((to.is(ZoneKind::Hand) || to.is(ZoneKind::Library)) && seen_by_all)
                || (!words.from_anywhere
                    && (from.is(ZoneKind::Battlefield)
                        || (from.is(ZoneKind::Graveyard) && (!to.is(ZoneKind::Battlefield) || words.leaves_graveyard))))
        }
        Event::ControlChanged { .. } => words.control_lost,
        Event::PhasedOut { .. } | Event::Unattached { .. } | Event::Countered { .. } | Event::GameLost { .. } => true,
        _ => false,
    }
}

/// What gives permanents on the battlefield a new timestamp (CR 613.7e-g, `Game::timestamp_order`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewTimestamp {
    /// They become attached to this object.
    Attached(ObjectId),
    /// They transform or convert.
    Transformed,
    TurnedFaceUp,
}

/// How a card is put onto the battlefield face down, which says what it is while it is (CR 708.2): manifested, a 2/2
/// creature (CR 701.40a); cloaked, a 2/2 creature with ward {2} (CR 701.58a). Either is turned face up for its card's
/// mana cost if it is a creature card (CR 701.40b, 701.58b).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceDown {
    Manifested,
    Cloaked,
    /// Put face down by an effect that neither manifests nor cloaks it: Yarus, Roar of the Old Gods's "return it to the
    /// battlefield face down" (CR 708.2a), a 2/2 creature with no text, no name, no subtypes and no mana cost - what a morph
    /// spell's permanent is (`intrinsic::MORPHED`). It is turned face up for its morph or disguise cost if its card has one
    /// (CR 702.37e, 702.168d), never for its mana cost, which only a manifested or cloaked permanent may be (CR 701.40b,
    /// 701.58b).
    Bare,
}

/// What a face-down permanent is turned face up for by a special action (CR 116.2b): its card's mana cost, if it is a
/// manifested or cloaked creature card (CR 701.40b, 701.58b); its morph cost (CR 702.37e, megamorph's included, CR 702.37b);
/// or its disguise cost (CR 702.168d).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnUp {
    ManaCost,
    Morph,
    Disguise,
}

impl TurnUp {
    /// Whether a way of `kind` is the keyword whose cost this turns a permanent up for: morph's or megamorph's for `Morph`,
    /// disguise's for `Disguise`. No way is a mana cost's.
    pub const fn is(self, kind: WayKind) -> bool {
        match self {
            TurnUp::ManaCost => false,
            TurnUp::Morph => kind.morph(),
            TurnUp::Disguise => matches!(kind, WayKind::Disguise),
        }
    }
}

/// A meld card's pair (CR 701.42b, 713.1): the card it melds with, by name, and the melded permanent's combined back face.
/// Both cards of a pair name the same combined face, and each other.
#[derive(Clone, Copy)]
pub struct Meld {
    /// The name of its counterpart (CR 713.1a).
    pub with: &'static str,
    /// The combined back face (CR 713.5c): the only characteristics the melded permanent has.
    pub into: &'static CardDef,
}

/// A prototype card's alternative characteristics (CR 719.1-719.2): the mana cost, power and toughness in its inset frame,
/// and the keyword line as printed ("Prototype {2}{R} \u{2014} 3/2"), which names the cast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prototype {
    pub cost: ManaCost,
    pub power: i32,
    pub toughness: i32,
    pub text: &'static str,
}

/// The prototyped face of `whole`, a prototype card (CR 719.3b, 719.5): the card itself - its name, types, abilities, every
/// rule it prints - with only its alternative mana cost, power and toughness, and the colors that mana cost gives (CR
/// 105.2; with a color indicator's as well, as "also" in CR 719.3b reads). None for a card without prototype.
///
/// Made from the card, never written beside it, so it can't differ from it in anything else (CR 719.5): one definition for
/// each prototype card for the life of the process, which every card table registers with its card. A prototyped spell and
/// the permanent it becomes have it as their copiable values (`Obj::copy`, CR 719.2a), so a copy of either copies it (CR
/// 719.3c-d), and an object that leaves the stack or the battlefield is a new object without it (CR 719.4, 400.7).
pub fn prototyped_face(whole: &'static CardDef) -> Option<&'static CardDef> {
    use std::sync::{Mutex, OnceLock};
    static FACES: OnceLock<Mutex<Vec<(usize, &'static CardDef)>>> = OnceLock::new();
    let prototype = whole.prototype.filter(|_| !whole.prototyped)?;
    let key = whole as *const CardDef as usize;
    let faces = FACES.get_or_init(|| Mutex::new(Vec::new()));
    let mut faces = faces.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&(_, face)) = faces.iter().find(|(k, _)| *k == key) {
        return Some(face);
    }
    let colors = whole.colors.map(|indicator| ColorSet(indicator.0 | prototype.cost.colors().0));
    let face: &'static CardDef = Box::leak(Box::new(CardDef {
        cost: prototype.cost,
        has_cost: true,
        colors,
        power: Some(prototype.power),
        toughness: Some(prototype.toughness),
        prototyped: true,
        ..*whole
    }));
    faces.push((key, face));
    Some(face)
}

/// The mutating face of `whole`, a card with mutate (CR 702.140a): the card itself as the mutating creature spell its mutate
/// way casts, a creature spell with one target, "a non-Human creature with the same owner as this spell" (`mutating`,
/// `CardDef::spell_targets`). None for a card without a mutate way.
///
/// Made from the card, never written beside it, so it can't differ from it in anything else: one definition for each mutate
/// card for the life of the process, which every card table registers with its card. The spell has it as its copiable values
/// while it is a mutating creature spell (`Obj::copy`), so a copy of it is one too (CR 707.10); one that ceases to be
/// mutating (CR 702.140b) or merges (CR 702.140c) is its card again.
pub fn mutating_face(whole: &'static CardDef) -> Option<&'static CardDef> {
    use std::sync::{Mutex, OnceLock};
    static FACES: OnceLock<Mutex<Vec<(usize, &'static CardDef)>>> = OnceLock::new();
    if whole.mutating || !whole.ways.iter().any(|w| w.kind == WayKind::Mutate) {
        return None;
    }
    let key = whole as *const CardDef as usize;
    let faces = FACES.get_or_init(|| Mutex::new(Vec::new()));
    let mut faces = faces.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&(_, face)) = faces.iter().find(|(k, _)| *k == key) {
        return Some(face);
    }
    let face: &'static CardDef = Box::leak(Box::new(CardDef { mutating: true, ..*whole }));
    faces.push((key, face));
    Some(face)
}

/// What the characteristics a card's static abilities give could hang on that activating mana abilities changes (CR 601.2g): read
/// from their rules text. Where one of these is on the battlefield, what a cost paid after them may take is left to the payment
/// (`cantrip_rules`' `unsure::may_change_by_then`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StaticReads {
    /// What is on the battlefield, in a graveyard, or has happened: it says what its own permanent is (which nothing printed
    /// would where nothing could change it), or counts or asks something of others.
    pub board: bool,
    /// Whether a permanent is tapped ("as long as you control no untapped lands").
    pub taps: bool,
    /// A life total ("as long as you have 30 or more life").
    pub life: bool,
    /// The cards in a hand, a graveyard, a library or exile ("for each card in your graveyard").
    pub cards: bool,
    /// The counters on a permanent.
    pub counters: bool,
}

impl StaticReads {
    fn of(card: &CardDef) -> StaticReads {
        let mut reads = StaticReads::default();
        for s in card.statics.iter().filter(|s| s.from == ZoneKind::Battlefield) {
            let text = if s.text.is_empty() { card.text } else { s.text }.to_lowercase();
            let says = |words: &[&str]| words.iter().any(|w| text.contains(w));
            reads.board |= s.own || says(&["as long as", "for each", "number of", "equal to", "unless", "if "]);
            reads.taps |= says(&["tapped"]);
            reads.life |= says(&["life"]);
            reads.cards |= says(&["card", "graveyard", "hand", "library"]);
            reads.counters |= says(&["counter"]);
        }
        reads
    }
}

/// What a card's mana abilities do beside adding mana, read from the text of their effects: an ability with no effect of its own
/// (`ActivatedDef::mana`) does nothing else, but for a card its cost mills.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ManaChanges {
    /// Something a cost could take may be other than it was, or there at all: a permanent becomes a color (Foraging Wickermaw),
    /// gets counters (Runecarved Obelisk), or is created.
    pub permanents: bool,
    /// Its controller's life total is another (The Great Henge, a painland).
    pub life: bool,
    /// Cards are in other zones (Chromatic Sphere's draw, Charmed Pendant's mill); of what costs move only a mill is among them.
    pub cards: bool,
    /// A card nobody has seen is in a hand or a graveyard: one of them draws or mills, as it is paid for (Millikin) or resolves.
    pub unseen: bool,
}

impl ManaChanges {
    fn of(card: &CardDef) -> ManaChanges {
        let mut changes = ManaChanges::default();
        for ability in card.abilities.iter().chain(card.delayed) {
            let AbilityDef::Activated(d) = ability else { continue };
            if !d.is_mana_ability() {
                continue;
            }
            let whole = d.text.to_lowercase();
            changes.unseen |= ["mill ", "draw a card", "draws a card"].iter().any(|w| whole.contains(w));
            changes.cards |= changes.unseen;
            if d.mana.is_none() {
                continue;
            }
            let text = d.text.split_once(": ").map_or(d.text, |(_, effect)| effect).to_lowercase();
            let says = |words: &[&str]| words.iter().any(|w| text.contains(w));
            changes.permanents |= says(&["becomes", "put ", "create", " get ", " gets "]);
            changes.life |= says(&["gain", "lose", "damage"]);
            changes.cards |= says(&["draw", "mill", "discard", "card"]);
        }
        changes
    }
}

/// Whether a static ability of `card` could keep mana from being made while its permanent is on the battlefield, by what kind
/// of rule it is: one that forbids activating abilities (Collector Ouphe, CR 602.5), paying a cost or sacrificing (CR
/// 101.2), gaining life, which could pay for a mana ability (Rampaging Ferocidon beside The Great Henge and Mana Confluence, CR
/// 119.7), putting a counter on something, or triggering (CR 603.2); one that changes who controls a permanent (Control Magic on
/// the creature of a player its controller assists, CR 613.1b); one that changes the mana a permanent produces (Damping
/// Sphere, CR 106.12b); or one that changes what objects are (Magus of the Moon, CR 305.7, 613.1c-e) or takes abilities away
/// (613.1f). Not one that only gives something - an ability, power - which its permanent's leaving takes away: that could
/// be used before. One that changes what things cost is asked what it changes (`cost_changes`), so it is not counted here.
fn could_hold_mana_back(card: &CardDef) -> bool {
    !card.activation_rules.is_empty()
        || !card.cost_bans.is_empty()
        || !card.sacrifice_bans.is_empty()
        || !card.cant_gain_life.is_empty()
        || !card.counter_bans.is_empty()
        || !card.player_counter_bans.is_empty()
        || !card.trigger_rules.is_empty()
        || card.replacements.iter().any(|r| r.kind == ReplacementKind::ManaProduction)
        || card.statics.iter().any(|s| {
            s.from == ZoneKind::Battlefield && !s.own && (matches!(s.layer, Layer::Control | Layer::Text | Layer::Type | Layer::Color) || s.loses_all)
        })
}

/// A card and every face it brings (`CardDef::back`, `split`, `adventure`, `omen`, `bestow`, `prepare`).
fn faces(card: &'static CardDef, into: &mut Vec<&'static CardDef>) {
    if into.iter().any(|f| std::ptr::eq(*f, card)) {
        return;
    }
    into.push(card);
    for face in [card.back, card.adventure, card.omen, card.bestow, card.prepare].into_iter().flatten() {
        faces(face, into);
    }
    if let Some((left, right)) = card.split {
        faces(left, into);
        faces(right, into);
    }
}

impl CardTable {
    pub fn new(cards: impl IntoIterator<Item = &'static CardDef>) -> CardTable {
        let mut cards: Vec<&'static CardDef> = cards.into_iter().collect();
        cards.push(&crate::intrinsic::INTRINSIC);
        cards.push(&crate::intrinsic::FACE_DOWN);
        cards.push(&crate::intrinsic::CLOAKED);
        cards.push(&crate::intrinsic::MORPHED);
        cards.push(&crate::intrinsic::DISGUISED);
        cards.push(&crate::intrinsic::NO_CHARACTERISTICS);
        // A back face is registered with its front (the first of a name wins, as for every card).
        let backs: Vec<&'static CardDef> = cards.iter().filter_map(|c| c.back).collect();
        cards.extend(backs);
        // A meld pair's combined back face (CR 713.1a), which each card of the pair names: once, as the same definition.
        let melded: Vec<&'static CardDef> = cards.iter().filter_map(|c| c.meld.map(|m| m.into)).collect();
        cards.extend(melded);
        // A prototype card's prototyped face (CR 719.3b), after its card so that a lookup by name finds the card.
        let prototyped: Vec<&'static CardDef> = cards.iter().filter_map(|&c| prototyped_face(c)).collect();
        cards.extend(prototyped);
        // A mutate card's mutating face (CR 702.140a), after its card so that a lookup by name finds the card.
        let mutating: Vec<&'static CardDef> = cards.iter().filter_map(|&c| mutating_face(c)).collect();
        cards.extend(mutating);
        // Stable, and the first of a name kept: a card's own file comes before its characteristics-only definition.
        cards.sort_by(|a, b| a.name.cmp(b.name));
        // Only the same definition twice is merged: two tokens of one name (a Germ, a Golem) are two definitions,
        // and the registry already leaves out a characteristics-only card that has a file of its own.
        cards.dedup_by(|a, b| std::ptr::eq(*a, *b));
        // A static ability given in layer 6 applies from there on (CR 613.1f): once given, in layer 6 itself, and from 7a on.
        // One of an earlier layer would come into being after its layer was done, and would be quietly absent: refused.
        for card in &cards {
            // A fixed cost to attack is mana and one sacrifice (`AttackPayment::cost`): the permanent part a declaration's
            // validator judges payable (CR 508.1j), and the one part a grouped rule adds its attacks' counts to.
            for rule in card.attack_cost_rules {
                let c = rule.cost;
                assert!(
                    c.components.is_empty()
                        && c.mana.x == 0
                        && c.permanents.is_some_and(|p| p.count > 0 && p.action == PermanentAction::Sacrifice && !p.tapped && p.excluded.is_none())
                        && Cost { mana: ManaCost::ZERO, permanents: None, ..c }.is_at_most_tap(),
                    "{}: a fixed cost to attack is mana and one sacrifice of permanents (AttackPayment::cost)",
                    card.name
                );
            }
            assert!(card.skip_steps.iter().all(|rule| matches!(rule.step, Step::Untap | Step::Upkeep | Step::Draw)),
                "{}: skipped steps currently support Untap, Upkeep and Draw", card.name);
            for ability in card.abilities.iter().chain(card.delayed) {
                if let AbilityDef::Static(s) = ability {
                    assert!(s.layer >= Layer::Ability, "{}: a granted static ability applies in layer 6 or later (CR 613.1f)", card.name);
                }
            }
            // `world::sync` looks for what can make a World on the battlefield and in the command zone.
            for s in card.statics.iter().filter(|s| s.makes_world) {
                assert!(s.from == ZoneKind::Battlefield, "{}: a static ability that makes a World functions on the battlefield", card.name);
            }
            // A play rule given to an object is one ability, named by its place in `delayed`: never printed among its
            // abilities (a card prints its own in `play_rules`), and never an "as long as" holding others.
            assert!(!card.abilities.iter().any(|a| matches!(a, AbilityDef::PlayRule(_))), "{}: a play rule a card prints is in its play_rules", card.name);
            // Nor the other two that are only ever given, which a card prints in `additional_triggers` and `granted_ways`
            // (`layers::given_possible` looks for them among what cards list to give).
            assert!(
                !card.abilities.iter().any(|a| matches!(a, AbilityDef::TriggersAgain(_) | AbilityDef::GrantedWay(_))),
                "{}: a rule that makes abilities trigger again, or a way of casting, is printed in its own list",
                card.name
            );
            assert!(
                !card.delayed.iter().any(|a| matches!(a, AbilityDef::PlayRule(PlayRuleDef { rule: PlayRule::While(..), .. }))),
                "{}: a given play rule is one rule",
                card.name
            );
            // A "loses all abilities" static may function outside the battlefield (Yixlid Jailer, CR 613.1f, 604.2),
            // including cards in graveyards. `everywhere` describes the objects it can affect, not where its source
            // ability functions; `layers::lost_to_statics` applies its layer-6 effect to each affected object. A
            // characteristic-defining ability cannot define or remove abilities (CR 604.3).
            for s in card.statics.iter().filter(|s| s.loses_all) {
                assert!(!s.own, "{}: a characteristic-defining ability cannot make objects lose all abilities (CR 604.3)", card.name);
            }
            // A later part of an effect (CR 613.6) follows the part before it, in a later layer, from the same zone: the
            // layers apply it to the objects that part applied to, which they know only once that part's layer is done.
            for (i, s) in card.statics.iter().enumerate().filter(|(_, s)| s.continues) {
                let before = i.checked_sub(1).map(|j| &card.statics[j]);
                assert!(
                    before.is_some_and(|b| b.layer < s.layer && b.from == s.from && b.everywhere == s.everywhere && !b.own && !s.own),
                    "{}: a static ability that continues an effect follows its earlier part, in a later layer (CR 613.6)",
                    card.name
                );
            }
            // A control-changing ability (CR 613.1b) gives control of permanents: the core asks it of each one on the
            // battlefield.
            for s in card.statics.iter().filter(|s| s.layer == Layer::Control) {
                assert!(!s.everywhere && !s.own && !s.continues, "{}: a control-changing static ability affects other permanents", card.name);
            }
            // A meld pair (CR 713.1a): each card names the other, and both the one combined face, so the melded permanent is
            // the same whichever card's ability melds them.
            if let Some(m) = card.meld
                && let Some(partner) = cards.iter().find(|c| c.name == m.with)
            {
                assert!(
                    partner.meld.is_some_and(|p| p.with == card.name && std::ptr::eq(p.into, m.into)),
                    "{}: a meld card and its counterpart name each other and one combined back face (CR 713.1a)",
                    card.name
                );
            }
            // A fused split spell is made by the core from its halves' targets and instructions alone (CR 702.102b-d): a half
            // with a choice or cost of its own as it is cast (CR 601.2b-f), or text the core would have to run another way,
            // would be cast fused without it, so such a card is refused rather than played wrong.
            if card.fuse {
                assert!(card.spell.is_none(), "{}: a fuse card's fused spell is made from its halves; it has no spell of its own", card.name);
                let Some((left, right)) = card.split else { panic!("{}: fuse is a split card's (CR 702.102a)", card.name) };
                for half in [left, right] {
                    let unbuilt = fused_half_unbuilt(half);
                    assert!(unbuilt.is_none(), "{}: its half {} has {}, which a fused cast does not make (CR 702.102)", card.name, half.name, unbuilt.unwrap_or(""));
                }
            }
            // And what one that sets land subtypes took (`layers::land_text_lost`): it affects lands on the battlefield.
            for s in card.statics.iter().filter(|s| s.sets_land_subtypes) {
                assert!(!s.everywhere && !s.own && s.layer == Layer::Type, "{}: a static ability that sets land subtypes affects permanents in layer 4", card.name);
            }
        }
        // Where a triggered ability can function outside the battlefield: the zones the engine looks in for one (`settle`),
        // a library among them - a card discarded into one (Library of Leng) or cycled into one (Wheel of Sun and Moon)
        // triggers from there (CR 113.6k, 702.29c) - and the command zone, where eminence functions ("if [this] is in the
        // command zone or on the battlefield", CR 113.6b). An ability said to function anywhere else, or a triggered mana
        // ability that functions off the battlefield (CR 605.1b: tapping a permanent), would never be asked, so neither is made.
        let elsewhere =
            ZoneKinds::of(&[ZoneKind::Stack, ZoneKind::Hand, ZoneKind::Graveyard, ZoneKind::Exile, ZoneKind::Library, ZoneKind::Command]);
        let functions_elsewhere = cards
            .iter()
            .map(|c| {
                c.abilities.iter().fold(ZoneKinds::NONE, |zones, a| match a {
                    AbilityDef::Triggered(t) => {
                        let off = ZoneKinds(t.functions.0 & !crate::ability::ON_THE_BATTLEFIELD.0);
                        assert!(off.0 & !elsewhere.0 == 0, "{}: a triggered ability functions in a zone the engine never looks in", c.name);
                        assert!(!t.mana_ability || t.functions == crate::ability::ON_THE_BATTLEFIELD, "{}: a triggered mana ability functions on the battlefield", c.name);
                        assert!(t.functions.0 != 0, "{}: a triggered ability functions in no zone", c.name);
                        // An instant or sorcery is never a permanent: its abilities function on the stack (CR 113.6), so one
                        // left on the battlefield alone could never trigger.
                        assert!(
                            !(c.types.has(CardType::Instant) || c.types.has(CardType::Sorcery)) || t.functions != crate::ability::ON_THE_BATTLEFIELD,
                            "{}: an instant's or sorcery's triggered ability functions only on the battlefield (CR 113.6)",
                            c.name
                        );
                        zones.union(off)
                    }
                    _ => zones,
                })
            })
            .collect();
        let statics: Vec<bool> = cards.iter().map(|c| c.statics.iter().any(|s| !s.own)).collect();
        let mana_told_apart: Vec<ManaAsked> = cards
            .iter()
            .map(|&c| {
                let mut all = Vec::new();
                faces(c, &mut all);
                all.extend(c.meld.map(|m| m.into));
                all.iter().fold(ManaAsked::NOTHING, |asked, f| asked.and(f.mana_told_apart))
            })
            .collect();
        let control_statics: Vec<bool> = cards.iter().map(|c| c.statics.iter().any(|s| s.layer == Layer::Control)).collect();
        let other_activators = cards.iter().map(|c| c.abilities.iter()
            .any(|a| matches!(a, AbilityDef::Activated(d) if d.activators.is_some()))).collect();
        // A World card, or one with a static ability that can make something a World (a given static ability never
        // applies in layer 4, as `new` asserts above).
        let world_sensitive = cards.iter().map(|c| c.supertypes.world || c.statics.iter().any(|s| s.makes_world)).collect();
        let looks_back = |a: &AbilityDef| matches!(a, AbilityDef::Triggered(t) if t.may_look_back());
        let look_back: Vec<bool> = cards
            .iter()
            .map(|c| {
                c.abilities.iter().any(looks_back)
                    || c.delayed.iter().any(looks_back)
                    || c.statics.iter().any(|s| s.own && s.layer == Layer::Ability)
            })
            .collect();
        // Read once, from each triggered ability's words (`read_zone_words`): a card's place in `cards` is its id.
        let mut zone_words: Vec<(AbilityRef, ZoneWords)> = Vec::new();
        for (id, card) in cards.iter().enumerate() {
            let listed = card.abilities.iter().enumerate().map(|(i, a)| (i as u8, a));
            let delayed = card.delayed.iter().enumerate().map(|(i, a)| (AbilityRef::DELAYED + i as u8, a));
            for (index, ability) in listed.chain(delayed) {
                if let AbilityDef::Triggered(t) = ability {
                    let words = read_zone_words(t.text);
                    if words != ZoneWords::default() {
                        zone_words.push((AbilityRef { card: CardId(id as u16), index }, words));
                    }
                }
            }
        }
        zone_words.sort_unstable_by_key(|&(a, _)| a);
        let mut zone_word_cards = vec![false; cards.len()];
        for &(a, _) in &zone_words {
            zone_word_cards[a.card.0 as usize] = true;
        }
        let ability_statics: Vec<bool> = cards.iter().map(|c| c.statics.iter().any(|s| !s.own && s.layer == Layer::Ability)).collect();
        let footprints: Vec<Footprint> = cards.iter().map(|c| Footprint::of_card(c, ZoneKind::Battlefield)).collect();
        let lent: Vec<Footprint> = cards.iter().map(|c| Footprint::lent_by(c)).collect();
        let (mut footprints_of_whole, mut becoming) = (Vec::with_capacity(cards.len()), Vec::with_capacity(cards.len()));
        for &card in &cards {
            let mut whole = Vec::new();
            faces(card, &mut whole);
            if let Some(meld) = card.meld {
                faces(meld.into, &mut whole);
            }
            footprints_of_whole.push(whole.iter().fold(Footprint::NONE, |all, c| all.union(Footprint::of_card(c, ZoneKind::Battlefield))));
            becoming.push(whole.iter().fold(Becoming::default(), |all, c| all.union(Becoming::of_card(c))));
        }
        let graveyard_statics = cards.iter().any(|c| c.statics.iter().any(|s| s.from == ZoneKind::Graveyard));
        let exile_statics = cards.iter().any(|c| c.statics.iter().any(|s| s.from == ZoneKind::Exile));
        let play_rules: Vec<bool> = cards.iter().map(|c| !c.play_rules.is_empty()).collect();
        let any_play_rules = play_rules.iter().any(|&s| s);
        fn opens_hand(rule: &PlayRule) -> bool {
            match rule {
                PlayRule::HandRevealed(_) => true,
                PlayRule::While(_, rules) => rules.iter().any(opens_hand),
                _ => false,
            }
        }
        let hand_visibility = cards.iter().map(|c| c.play_rules.iter().any(opens_hand)
            || c.delayed.iter().any(|a| matches!(a, AbilityDef::PlayRule(d) if opens_hand(&d.rule)))).collect();
        let grants_play_rules: Vec<bool> = cards.iter().map(|c| c.delayed.iter().any(|a| matches!(a, AbilityDef::PlayRule(_)))).collect();
        let any_granted_play_rules = grants_play_rules.iter().any(|&g| g);
        let grants_additional_triggers: Vec<bool> = cards.iter().map(|c| c.delayed.iter().any(|a| matches!(a, AbilityDef::TriggersAgain(_)))).collect();
        let any_granted_additional_triggers = grants_additional_triggers.iter().any(|&g| g);
        let grants_ways: Vec<bool> = cards.iter().map(|c| c.delayed.iter().any(|a| matches!(a, AbilityDef::GrantedWay(_)))).collect();
        let any_granted_ways = grants_ways.iter().any(|&g| g);
        let trigger_on_stack = Listeners::among(&cards, EventMask::TRIGGER_ON_STACK);
        let resolved = Listeners::among(&cards, EventMask::RESOLVED);
        let replaces: Vec<bool> = cards.iter().map(|c| !c.replacements.is_empty() || !c.preventions.is_empty()).collect();
        let any_replaces = replaces.iter().any(|&r| r);
        let mana_replaces: Vec<bool> =
            cards.iter().map(|c| c.replacements.iter().any(|r| r.kind == ReplacementKind::ManaProduction)).collect();
        let holds_mana_back: Vec<bool> = cards.iter().map(|c| could_hold_mana_back(c)).collect();
        let changes_moves: Vec<bool> = cards
            .iter()
            .map(|c| {
                !c.enter_rules.is_empty()
                    || !c.permanent_enter_rules.is_empty()
                    || c.replacements.iter().any(|r| r.kind == ReplacementKind::ZoneChange && !r.own_everywhere)
            })
            .collect();
        let graveyard_sources: Vec<bool> = cards.iter().map(|c| c.statics.iter().any(|s| s.from == ZoneKind::Graveyard)).collect();
        let reads_graveyard: Vec<bool> = cards
            .iter()
            .map(|c| {
                let says = |text: &str| text.contains("graveyard");
                let of_mana = |a: &AbilityDef| match a {
                    AbilityDef::Activated(d) => d.is_mana_ability(),
                    AbilityDef::Triggered(t) => t.mana_ability,
                    _ => true,
                };
                let could = !c.statics.is_empty() || !c.cost_changes.is_empty() || !c.cost_additions.is_empty() || c.abilities.iter().chain(c.delayed).any(of_mana);
                could && (says(c.text) || c.abilities.iter().chain(c.delayed).any(|a| says(a.text())) || c.statics.iter().any(|s| says(s.text)))
            })
            .collect();
        let mana_effect_sacrifices: Vec<bool> = cards
            .iter()
            .map(|c| {
                let says = |text: &str| text.split_once(": ").is_some_and(|(_, effect)| effect.contains("sacrifice"));
                c.abilities.iter().chain(c.delayed).any(|a| matches!(a, AbilityDef::Activated(d) if d.is_mana_ability() && d.mana.is_some() && says(d.text)))
            })
            .collect();
        let statics_read: Vec<StaticReads> = cards.iter().map(|c| StaticReads::of(c)).collect();
        let mana_changes: Vec<ManaChanges> = cards.iter().map(|c| ManaChanges::of(c)).collect();
        let hand_mana: Vec<bool> =
            cards.iter().map(|c| c.abilities.iter().any(|a| matches!(a, AbilityDef::Activated(d) if d.from == ZoneKind::Hand && d.is_mana_ability()))).collect();
        let any_cast_limit = cards.iter().any(|c| c.cast_limit > 0);
        // Where a card's cost changes function (`CardDef::cost_changes_function_in`): the zones the engine looks for their
        // sources in, the battlefield and the command zone (CR 113.6b: eminence); one said to function anywhere else would
        // never be asked, so none is made.
        let changes_costs = |c: &CardDef| !c.cost_changes.is_empty() || !c.cost_additions.is_empty();
        let cost_zones = ZoneKinds::of(&[ZoneKind::Battlefield, ZoneKind::Command]);
        for c in cards.iter() {
            let zones = c.cost_changes_function_in;
            assert!(zones.0 != 0 && zones.0 & !cost_zones.0 == 0, "{}: cost changes function on the battlefield or in the command zone", c.name);
            assert!(
                zones == crate::ability::ON_THE_BATTLEFIELD || changes_costs(c),
                "{}: it says where cost changes function, and has none",
                c.name
            );
        }
        let cost_changes: Vec<bool> =
            cards.iter().map(|c| changes_costs(c) && c.cost_changes_function_in.contains(ZoneKind::Battlefield)).collect();
        let command_cost_changes: Vec<bool> =
            cards.iter().map(|c| changes_costs(c) && c.cost_changes_function_in.contains(ZoneKind::Command)).collect();
        let pay_with_grants: Vec<bool> = cards.iter().map(|c| !c.grants_pay_with.is_empty()).collect();
        let activation_rules: Vec<bool> = cards.iter().map(|c| !c.activation_rules.is_empty()).collect();
        let trigger_rules: Vec<bool> = cards.iter().map(|c| !c.trigger_rules.is_empty() || !c.additional_triggers.is_empty()).collect();
        let designators: Vec<bool> = cards.iter().map(|c| c.ascend || c.storied).collect();
        let engines: Vec<bool> = cards.iter().map(|c| c.start_your_engines).collect();
        let block_rules: Vec<bool> =
            cards.iter().map(|c| !c.block_rules.is_empty() || !c.landwalk_exceptions.is_empty() || !c.blocker_limits.is_empty() || !c.block_capacities.is_empty() || !c.additional_blocks.is_empty()).collect();
        let attack_rules: Vec<bool> = cards.iter().map(|c| !c.attack_rules.is_empty()).collect();
        let goads: Vec<bool> = cards.iter().map(|c| !c.goads.is_empty()).collect();
        let targeting_rules: Vec<bool> = cards.iter().map(|c| !c.targeting_rules.is_empty()).collect();
        let rule_lists: Vec<u64> = cards.iter().map(|c| RuleList::of(c)).collect();
        let player_keywords: Vec<bool> = cards.iter().map(|c| !c.player_keywords.is_empty() || !c.player_protection.is_empty()).collect();
        // Like `look_back`: one it prints, one it lists to give, or any a static ability of its own could give itself.
        let mana_triggers: Vec<bool> = cards
            .iter()
            .map(|c| {
                c.abilities.iter().chain(c.delayed).any(|a| matches!(a, AbilityDef::Triggered(t) if t.mana_ability))
                    || c.statics.iter().any(|s| s.own && s.layer == Layer::Ability)
            })
            .collect();
        let activation_triggers: Vec<bool> = cards
            .iter()
            .map(|c| {
                c.abilities.iter().chain(c.delayed).any(|a| matches!(a, AbilityDef::Triggered(t) if t.listens.intersects(EventMask::ABILITY_ACTIVATED)))
                    || c.statics.iter().any(|s| s.own && s.layer == Layer::Ability)
            })
            .collect();
        let activation_triggers_elsewhere: Vec<bool> = cards
            .iter()
            .map(|c| {
                c.abilities.iter().any(|a| {
                    matches!(a, AbilityDef::Triggered(t) if t.listens.intersects(EventMask::ABILITY_ACTIVATED) && t.functions.0 & !crate::ability::ON_THE_BATTLEFIELD.0 != 0)
                })
            })
            .collect();
        let mana_tap_observers: Vec<bool> = cards.iter().map(|c| {
            c.abilities.iter().chain(c.delayed).any(|a| matches!(a, AbilityDef::Triggered(t)
                if !t.mana_ability && t.listens.intersects(EventMask::TAPPED_FOR_MANA)))
                || c.statics.iter().any(|s| s.own && s.layer == Layer::Ability)
        }).collect();
        let mana_tap_observers_elsewhere: Vec<bool> = cards.iter().map(|c| {
            c.abilities.iter().any(|a| matches!(a, AbilityDef::Triggered(t)
                if !t.mana_ability && t.listens.intersects(EventMask::TAPPED_FOR_MANA)
                && t.functions.0 & !crate::ability::ON_THE_BATTLEFIELD.0 != 0))
        }).collect();
        let state_triggers: Vec<bool> = cards
            .iter()
            .map(|c| c.abilities.iter().chain(c.delayed).any(|a| matches!(a, AbilityDef::Triggered(t) if t.state.is_some())))
            .collect();
        let ability_grants: Vec<bool> = cards.iter().map(|c| c.statics.iter().any(|s| !s.own && s.layer == Layer::Ability)).collect();
        let intrinsic = CardId(
            cards.iter().position(|c| std::ptr::eq(*c, &crate::intrinsic::INTRINSIC)).expect("the intrinsic abilities") as u16,
        );
        let face_down = CardId(
            cards.iter().position(|c| std::ptr::eq(*c, &crate::intrinsic::FACE_DOWN)).expect("the face-down values") as u16,
        );
        let cloaked = CardId(
            cards.iter().position(|c| std::ptr::eq(*c, &crate::intrinsic::CLOAKED)).expect("the cloaked values") as u16,
        );
        let morphed = CardId(
            cards.iter().position(|c| std::ptr::eq(*c, &crate::intrinsic::MORPHED)).expect("the morphed values") as u16,
        );
        let no_characteristics = CardId(
            cards.iter().position(|c| std::ptr::eq(*c, &crate::intrinsic::NO_CHARACTERISTICS)).expect("no characteristics") as u16,
        );
        let undercity = cards.iter().position(|c| c.name == "Undercity" && !c.dungeon.is_empty()).map(|i| CardId(i as u16));
        let mut card_names: Vec<&'static str> = cards.iter().filter(|c| c.oracle || !c.dungeon.is_empty()).map(|c| c.name).collect();
        card_names.sort_unstable();
        let card_named = cards.iter().map(|c| card_names.binary_search(&c.name).is_ok()).collect();
        // A fused split spell's targets are its halves' together (CR 702.102b), one list for the table's life.
        let fused_targets = cards
            .iter()
            .map(|c| match c.split {
                Some((left, right)) if c.fuse => {
                    let both: Vec<TargetSpec> = left.spell_targets().iter().chain(right.spell_targets()).copied().collect();
                    Some(&*Vec::leak(both))
                }
                _ => None,
            })
            .collect();
        let mut table = CardTable {
            card_named,
            cards,
            functions_elsewhere,
            statics,
            mana_told_apart,
            control_statics,
            other_activators,
            world_sensitive,
            look_back,
            zone_words,
            zone_word_cards,
            ability_statics,
            footprints,
            lent,
            footprints_of_whole,
            becoming,
            graveyard_statics,
            exile_statics,
            play_rules,
            any_play_rules,
            hand_visibility,
            grants_play_rules,
            any_granted_play_rules,
            grants_additional_triggers,
            any_granted_additional_triggers,
            grants_ways,
            any_granted_ways,
            trigger_on_stack,
            resolved,
            replaces,
            any_replaces,
            mana_replaces,
            holds_mana_back,
            changes_moves,
            graveyard_sources,
            reads_graveyard,
            mana_effect_sacrifices,
            statics_read,
            mana_changes,
            hand_mana,
            any_cast_limit,
            block_rules,
            attack_rules,
            goads,
            targeting_rules,
            rule_lists,
            player_keywords,
            mana_triggers,
            activation_triggers,
            activation_triggers_elsewhere,
            mana_tap_observers,
            mana_tap_observers_elsewhere,
            fused_targets,
            state_triggers,
            ability_grants,
            cost_changes,
            command_cost_changes,
            pay_with_grants,
            activation_rules,
            trigger_rules,
            designators,
            engines,
            intrinsic,
            face_down,
            cloaked,
            morphed,
            no_characteristics,
            undercity,
            backs: Vec::new(),
            halves: Vec::new(),
            fronts: Vec::new(),
            wholes: Vec::new(),
            auras: Vec::new(),
            part_of: Vec::new(),
            printed: Vec::new(),
            rules_words: Vec::new(),
            source_named: Vec::new(),
            keyword_source_named: KEYWORD_ABILITIES.map(|(_, def)| matches!(def, AbilityDef::Triggered(t) if names_its_source(t.text, &[], false))),
        };
        let count = table.cards.len();
        table.printed = (0..count).map(|_| [std::sync::OnceLock::new(), std::sync::OnceLock::new()]).collect();
        table.rules_words = (0..count).map(|_| std::sync::OnceLock::new()).collect();
        table.backs = vec![None; count];
        table.halves = vec![None; count];
        table.fronts = vec![None; count];
        table.wholes = vec![None; count];
        for front in 0..count {
            if let Some(back) = table.cards[front].back {
                let back = table.find(back.name).expect("a back face is in the table");
                table.backs[front] = Some(back);
                table.fronts[back.0 as usize] = Some(CardId(front as u16));
                // A nonmodal double-faced card's abilities are printed on it whichever face is up (CR 607.1b); a modal one's
                // back face (one with a mana cost, or a land) is a face of its own.
                let modal = table.cards[front].back_land || table.cards[back.0 as usize].has_cost;
                if !modal {
                    table.wholes[back.0 as usize] = Some(CardId(front as u16));
                }
            }
            // A Room's doors (CR 709.5): an unlocked one's text is the permanent's (`texts`). What the walk can't give a
            // door is refused (`CardDef::door_unsupported`): never quietly absent.
            let card = table.cards[front];
            if card.is_room() {
                let (left, right) = card.split.expect("a Room is a split card");
                for half in [left, right] {
                    if let Some(what) = half.door_unsupported() {
                        panic!("{}: a door with {what} is not supported yet (CR 709.5)", half.name);
                    }
                }
                // And for the triggered abilities its doors print, which `layers::doors` gives it while they are unlocked:
                // those that look back (CR 603.10a), state triggers (CR 603.8) and triggered mana abilities (CR 605.1b).
                let triggered = |f: fn(&TriggeredDef) -> bool| {
                    left.abilities.iter().chain(right.abilities.iter()).any(|a| matches!(a, AbilityDef::Triggered(t) if f(t)))
                };
                table.look_back[front] |= triggered(TriggeredDef::may_look_back);
                table.state_triggers[front] |= triggered(|t| t.state.is_some());
                table.mana_triggers[front] |= triggered(|t| t.mana_ability);
                table.activation_triggers[front] |= triggered(|t| t.listens.intersects(EventMask::ABILITY_ACTIVATED));
                table.mana_tap_observers[front] |= triggered(|t| !t.mana_ability && t.listens.intersects(EventMask::TAPPED_FOR_MANA));
                let ids = (table.find(left.name), table.find(right.name));
                table.halves[front] = Some((ids.0.expect("a door is in the card table"), ids.1.expect("a door is in the card table")));
                // Both doors are printed on the Room card (CR 607.1, 709.5).
                for door in [ids.0, ids.1].into_iter().flatten() {
                    table.wholes[door.0 as usize] = Some(CardId(front as u16));
                }
            }
        }
        // Each part printed on a card (`part_of`), found by its name and then as the very definition the card names. A prepare
        // spell that is a printed card's own characteristics (Emeritus of Conflict's is Lightning Bolt, the card) is that card:
        // the oracle makes no definition for a prepare spell, so one of its definitions (`CardDef::oracle`) is a card's.
        table.part_of = vec![None; count];
        table.auras = vec![None; count];
        for whole in 0..count {
            let card = table.cards[whole];
            let split = card.split.into_iter().flat_map(|(left, right)| [left, right]);
            let prepare = card.prepare.filter(|p| !p.oracle);
            let parts = [card.adventure, card.omen, prepare, card.bestow, card.meld.map(|m| m.into)].into_iter().flatten().chain(split);
            for part in parts.filter(|part| !std::ptr::eq(*part, card)) {
                let first = table.cards.partition_point(|c| c.name < part.name);
                let at = table.cards[first..].iter().take_while(|c| c.name == part.name).position(|c| std::ptr::eq(*c, part));
                if let Some(at) = at {
                    table.part_of[first + at].get_or_insert(CardId(whole as u16));
                    if card.bestow.is_some_and(|aura| std::ptr::eq(aura, part)) {
                        table.auras[whole] = Some(CardId((first + at) as u16));
                    }
                }
            }
        }
        table.source_named = table.read_source_named();
        table
    }

    /// Every waiting ability and effect a card lists whose words refer to its source (`names_its_source`), sorted: its
    /// delayed and reflexive triggered abilities (`CardDef::delayed`, by their text) and its granted replacement and
    /// prevention effects (by `text`), read with the names of every face of its card - a double-faced card's other face, a
    /// split card's or a Room's halves and the whole, an adventure, an omen, a bestowed or prepared face - and whether any
    /// face is legendary.
    fn read_source_named(&self) -> Vec<Waiting> {
        // Each definition's card, as the faces of every card that brings it: a face is named by the whole card's names.
        let mut cards_of: std::collections::HashMap<usize, Vec<&'static CardDef>> = std::collections::HashMap::new();
        for &card in &self.cards {
            let mut group = Vec::new();
            faces(card, &mut group);
            for &face in &group {
                let of = cards_of.entry(face as *const CardDef as usize).or_default();
                for &f in &group {
                    if !of.iter().any(|o| std::ptr::eq(*o, f)) {
                        of.push(f);
                    }
                }
            }
        }
        let mut named = Vec::new();
        for (id, &card) in self.cards.iter().enumerate() {
            let triggered = |a: &AbilityDef| matches!(a, AbilityDef::Triggered(_));
            if !card.abilities.iter().chain(card.delayed).any(triggered) && card.granted_replacements.is_empty() && card.granted_preventions.is_empty() {
                continue;
            }
            let id = CardId(id as u16);
            let faces = &cards_of[&(card as *const CardDef as usize)];
            let names: Vec<&str> = faces.iter().map(|f| f.name).collect();
            let legendary = faces.iter().any(|f| f.supertypes.legendary);
            // A delayed ability is any triggered ability a card lists: one in its `delayed`, or one of its `abilities` - the
            // rules' own (`crate::intrinsic`: the untimely cleanup sacrifice) are the intrinsic card's.
            let listed = card.abilities.iter().enumerate().map(|(i, a)| (i as u8, a));
            let delayed = card.delayed.iter().enumerate().map(|(i, a)| (AbilityRef::DELAYED + i as u8, a));
            for (index, ability) in listed.chain(delayed) {
                if let AbilityDef::Triggered(t) = ability
                    && names_its_source(t.text, &names, legendary)
                {
                    named.push(Waiting::Delayed(AbilityRef { card: id, index }));
                }
            }
            for (i, r) in card.granted_replacements.iter().enumerate() {
                if names_its_source(r.text, &names, legendary) {
                    named.push(Waiting::Replacement(id, i as u8));
                }
            }
            for (i, p) in card.granted_preventions.iter().enumerate() {
                if names_its_source(p.text, &names, legendary) {
                    named.push(Waiting::Prevention(id, i as u8));
                }
            }
        }
        named.sort_unstable();
        named
    }

    /// Whether a waiting ability or effect refers to its own source (CR 609.7a), as its words were read when the table was
    /// made (`read_source_named`, `keyword_source_named`): while it waits, that object may be chosen as "a source of your
    /// choice" wherever it is now.
    pub fn names_its_source(&self, waiting: Waiting) -> bool {
        if let Waiting::Delayed(ability) = waiting
            && let Some(at) = KEYWORD_ABILITIES.iter().position(|&(index, _)| index == ability.index)
        {
            return self.keyword_source_named[at];
        }
        self.source_named.binary_search(&waiting).is_ok()
    }

    pub fn get(&self, id: CardId) -> &'static CardDef {
        self.cards[id.0 as usize]
    }

    /// The copiable values a permanent put onto the battlefield face down `as` has (CR 708.2).
    pub fn face_down_values(&self, how: FaceDown) -> CardId {
        match how {
            FaceDown::Manifested => self.face_down,
            FaceDown::Cloaked => self.cloaked,
            FaceDown::Bare => self.morphed,
        }
    }

    /// Whether `ability` is one of a face-down permanent's special actions that turn it face up (CR 116.2b): for its card's
    /// mana cost (CR 701.40b, 701.58b), its morph cost (CR 702.37e) or its disguise cost (CR 702.168d).
    pub fn turns_face_up(&self, ability: AbilityRef) -> bool {
        self.turn_up(ability).is_some()
    }

    /// Which special action turning a face-down permanent face up `ability` is (CR 116.2b), if it is one: known by its text
    /// among the abilities of a set of face-down values (`CardDef::face_down`).
    pub fn turn_up(&self, ability: AbilityRef) -> Option<TurnUp> {
        let def = self.get(ability.card);
        if !def.face_down {
            return None;
        }
        match def.abilities.get(ability.index as usize)?.text() {
            crate::intrinsic::TURN_UP_TEXT => Some(TurnUp::ManaCost),
            crate::intrinsic::TURN_UP_MORPH_TEXT => Some(TurnUp::Morph),
            crate::intrinsic::TURN_UP_DISGUISE_TEXT => Some(TurnUp::Disguise),
            _ => None,
        }
    }

    /// The definition an object currently has: a face-down permanent's face-down values, a copy's, else the face showing
    /// (CR 707.2, 708.2a, 712.6d). The printed card of a transformed permanent is its front. What effects make of it is the layers'
    /// to say, the Aura enchantment bestow makes of it among them (CR 702.103b).
    pub fn current(&self, obj: &Obj) -> CardId {
        obj.copied_card().unwrap_or_else(|| self.face(obj.card, obj.transformed))
    }

    /// The definition the spell `obj` was cast as: what it costs and what it targets. The one it has (`current`), but for a bestowed
    /// spell the Aura its card is cast as, whose enchant ability says what it targets (CR 702.103b).
    pub fn cast_as(&self, obj: &Obj) -> CardId {
        self.bestowed_aura(obj).unwrap_or_else(|| self.current(obj))
    }

    /// What bestow's effects on `obj`, while it is bestowed, make it (CR 702.103b): the Aura its card is cast as (`CardDef::bestow`).
    pub fn bestowed_aura(&self, obj: &Obj) -> Option<CardId> {
        if obj.bestowed { self.auras[obj.card.0 as usize] } else { None }
    }

    /// Whether `obj` is an emblem (CR 114): an object in the command zone with no types (CR 114.3), all of whose abilities
    /// function there (CR 113.6p, 114.4). Anything else there is a card - a commander, a dungeon - whose abilities function there only
    /// where they say so (CR 113.6b: eminence), the others on the battlefield alone (CR 113.6).
    pub fn is_emblem(&self, obj: &Obj) -> bool {
        obj.zone.is(ZoneKind::Command) && self.get(self.current(obj)).types == TypeSet::NONE
    }

    /// Every definition an object has rules from now: the one it has (`current`), then, for a merged permanent - or a copy of
    /// one - each of its other components' (CR 702.140e: "a mutated permanent has all abilities of each card and token that
    /// represents it"), which its copiable values carry (`Copiable::merged`). What every rule a card lists beside its
    /// `abilities` is read off - its static abilities, its replacement effects, its cost changes, its trigger, play and
    /// activation rules - each named by the card it is printed on. One definition for any other object; none of a face-down
    /// permanent's components gives it anything (CR 708.2). Last, each text an exception of its copiable values adds
    /// (`Copiable::with_text`, CR 707.9b), once for each instance (CR 113.2c): Firion, Wild Rose Warrior's token's "This
    /// Equipment's equip abilities cost {2} less to activate." A face-down permanent has none of them either. A Room's
    /// unlocked doors come right after the Room's own card (CR 709.5: a locked door's rules text is not the permanent's,
    /// an unlocked one's is), each named by the door it is printed on, so a door's static abilities and standing rules are
    /// read exactly as any card's; a copy of a Room has the doors its own designations unlock (CR 709.5c).
    ///
    /// The hottest walk of the engine (every static, cost change, replacement and trigger reads it, for each permanent): an
    /// object with no exception text anywhere - nearly every one - walks a plain list of its own and its components' cards,
    /// a small iterator; any other - a Room with an unlocked door among them - walks `texts_with_exclusions`, without the
    /// exclusions (which only the layers read), boxed so that the plain walk does not carry its size.
    #[inline]
    pub fn texts<'a>(&self, s: &'a GameState, obj: &'a Obj) -> impl Iterator<Item = CardId> + use<'a> {
        self.texts_of(s, obj, self.current(obj))
    }

    /// The words of `card`'s rules text a text change can change (`rules_text::rules_words`), read from its text once.
    pub fn rules_words(&self, card: CardId) -> WordSet {
        match self.rules_words.get(card.0 as usize) {
            Some(cell) => *cell.get_or_init(|| crate::rules_text::rules_words(self.get(card), self)),
            None => crate::rules_text::rules_words(self.get(card), self),
        }
    }

    /// The words of the text `obj` has (CR 612.1: its type line and its rules text) that a text change can change, when
    /// `card` is the definition it has and `copy` its copiable values (CR 707.2): the type line its copiable values give it
    /// (`copiable_subtypes`), and the rules text of each text it has rules from (`texts_of`: a merged permanent's
    /// components, a Room's unlocked doors, an exception's text), as its copiable values' words make them (a token's text
    /// is what the text that made it said, CR 612.4). What its text changes are ordered on (`text_changes`).
    pub fn text_words(&self, s: &GameState, obj: &Obj, card: CardId, copy: Option<&Copiable>) -> WordSet {
        let base = copy.map_or(Words::NONE, |c| c.words);
        let doors = self.unlocked_door_ids(obj, card);
        let rules = Self::texts_with_exclusions(s, card, doors, copy).fold(WordSet::NONE, |set, (text, _, _)| set.union(self.rules_words(text)));
        WordSet { subtypes: crate::copiable_subtypes(self.get(card), copy), ..WordSet::NONE }.union(rules.read(&base))
    }

    /// The unlocked doors of `obj` when `card` is the Room it has (CR 709.5), left first: none for any other card, and
    /// none for a Room with no unlocked designation (any Room off the battlefield, CR 709.5c), which costs one test.
    #[inline]
    pub fn unlocked_door_ids(&self, obj: &Obj, card: CardId) -> [Option<CardId>; 2] {
        let doors = obj.marks.doors;
        let halves = if doors == 0 { None } else { self.halves.get(card.0 as usize).copied().flatten() };
        halves.map_or([None, None], |(l, r)| [Some(l).filter(|_| doors & DOOR_LEFT != 0), Some(r).filter(|_| doors & DOOR_RIGHT != 0)])
    }

    /// The same text walk when the current definition is already known, preserving component and CDA exclusions.
    #[inline]
    pub fn texts_of<'a>(&self, s: &'a GameState, obj: &'a Obj, card: CardId) -> impl Iterator<Item = CardId> + use<'a> {
        Self::texts_with_doors(s, obj, card, self.unlocked_door_ids(obj, card))
    }

    /// `texts_of` with the Room's unlocked doors given (`unlocked_door_ids`), for a reader with no card table to find
    /// them in, which passes none (`[None, None]`) and so reads no door's rules.
    #[inline]
    pub fn texts_with_doors<'a>(s: &'a GameState, obj: &'a Obj, card: CardId, doors: [Option<CardId>; 2]) -> impl Iterator<Item = CardId> + use<'a> {
        let copy = obj.copy.as_ref().filter(|_| obj.marks.face_down_as.is_none());
        let sources = copy.filter(|c| c.merged != 0).map_or(&[][..], |c| s.merged_sources(c));
        // A Room with an unlocked door is rare, and takes the full walk, so the plain one stays as small as it was.
        if no_exception_texts(copy, sources) && doors == [None, None] {
            Texts::Own(std::iter::once(card).chain(sources.iter().map(|v| v.card)))
        } else {
            let all: Box<dyn Iterator<Item = CardId> + 'a> = Box::new(Self::texts_with_exclusions(s, card, doors, copy).map(|(card, _, _)| card));
            Texts::Excepted(all)
        }
    }

    /// The same text walk with its component of origin and CR 707.9d exclusions. An exception text belongs to the
    /// component whose values acquired it, not the card defining the quoted ability. No state beyond copiable values and a
    /// Room's unlocked `doors`, which are the object's own text (no component's) and copy no exclusion of a copy's
    /// characteristic-defining abilities (`CardDef::door_unsupported` refuses a door that has one).
    fn texts_with_exclusions<'a>(s: &'a GameState, card: CardId, doors: [Option<CardId>; 2], copy: Option<&'a Copiable>) -> impl Iterator<Item = (CardId, Option<CardId>, CdaExclusions)> + use<'a> {
        let sources = copy.filter(|c| c.merged != 0).map_or(&[][..], |c| s.merged_sources(c));
        let excluded = copy.map_or(CdaExclusions::NONE, Copiable::excluded_cdas);
        let merged_excluded = copy.map_or(CdaExclusions::NONE, Copiable::merged_excluded_cdas);
        let components = sources.iter().flat_map(move |v| {
            std::iter::once((v.card, Some(v.card), v.excluded_cdas().union(merged_excluded)))
                .chain(v.extra_texts_with_exclusions().map(move |(card, excluded)| (card, Some(v.card), excluded.union(merged_excluded))))
        });
        let own = std::iter::once((card, None, excluded)).chain(doors.into_iter().flatten().map(|door| (door, None, CdaExclusions::NONE))).chain(components);
        match copy.filter(|c| c.extra_abilities[0].instances > 0) {
            None => Texts::Own(own),
            Some(c) => Texts::Excepted(own.chain(c.extra_texts_with_exclusions().map(|(card, excluded)| (card, None, excluded)))),
        }
    }

    /// `texts`, each with the link an ability printed on it is asked with (CR 607.1, 607.5): `None` for the definition the
    /// object has (`current`), whose abilities are asked as its own text's (`linked_to`), and for a text an exception adds,
    /// which is the copy's own; for each other component of a merged permanent, that component's card (`component_link`), so
    /// a static ability, a replacement effect or a hook of a card under another reads the choices and exiles its own card
    /// made, and names what it gives by its own card. A component's exception texts use that component's link too.
    /// An object with no exception text anywhere walks a plain list, and any other the full walk boxed, as `texts` does.
    pub fn texts_linked<'a>(&'a self, s: &'a GameState, id: ObjectId) -> impl Iterator<Item = (CardId, Option<Linked>)> + use<'a> {
        let obj = s.obj(id);
        let copy = obj.copy.as_ref().filter(|_| obj.marks.face_down_as.is_none());
        let sources = copy.filter(|c| c.merged != 0).map_or(&[][..], |c| s.merged_sources(c));
        let card = self.current(obj);
        if no_exception_texts(copy, sources) && obj.marks.doors == 0 {
            Texts::Own(std::iter::once((card, None)).chain(sources.iter().map(move |v| (v.card, Some(self.component_link(s, id, v.card))))))
        } else {
            let all: Box<dyn Iterator<Item = (CardId, Option<Linked>)> + 'a> =
                Box::new(self.texts_linked_with_exclusions_of(s, id, card, copy).map(|(card, link, _)| (card, link)));
            Texts::Excepted(all)
        }
    }

    /// `texts_linked`, preserving which defining abilities were not copied from each text (CR 707.9d). The layers use
    /// these exclusions instead of treating a final stated characteristic as excluding every subsequently acquired CDA.
    pub fn texts_linked_with_exclusions<'a>(&'a self, s: &'a GameState, id: ObjectId) -> impl Iterator<Item = (CardId, Option<Linked>, CdaExclusions)> + use<'a> {
        let obj = s.obj(id);
        let copy = obj.copy.as_ref().filter(|_| obj.marks.face_down_as.is_none());
        self.texts_linked_with_exclusions_of(s, id, self.current(obj), copy)
    }

    /// The same walk for the values the layers are judging, including a face-down permanent as it would be face up
    /// (CR 708.8). This changes no row: the layers supply the effective primary card and copy values they already use.
    pub fn texts_linked_with_exclusions_of<'a>(&'a self, s: &'a GameState, id: ObjectId, card: CardId, copy: Option<&'a Copiable>) -> impl Iterator<Item = (CardId, Option<Linked>, CdaExclusions)> + use<'a> {
        Self::texts_with_exclusions(s, card, self.unlocked_door_ids(s.obj(id), card), copy).map(move |(card, component, excluded)| {
            (card, component.map(|c| self.component_link(s, id, c)), excluded)
        })
    }

    /// How an ability printed on `card`, one of the merged permanent `id`'s components other than its topmost, is linked (CR
    /// 607.1): by that card's text, acquired with the copiable values that give it (`GameState::copy_acquired`), as the layers
    /// count every ability of an object's copiable values (`cantrip_rules::layers::acquired`), so what one of its abilities
    /// links as it resolves is what its static abilities and replacement effects read.
    pub fn component_link(&self, s: &GameState, id: ObjectId, card: CardId) -> Linked {
        let text = self.linked_card(card);
        Linked { object: id, text, acquired: s.copy_acquired(id, text) }
    }

    /// The link an ability printed on `card`, one of `id`'s texts (`texts`), is asked with: `None` for the text the object has,
    /// a component's for any other (`texts_linked`).
    /// Only a merged permanent, or a copy of one, has texts with a link: any other object's are all `None`, and are not
    /// walked (every ability an effect grants asks this).
    pub fn link_of_text(&self, s: &GameState, id: ObjectId, card: CardId) -> Option<Linked> {
        if s.obj(id).copy.is_none_or(|c| c.merged == 0) {
            return None;
        }
        self.texts_linked(s, id).find(|&(text, _)| text == card).and_then(|(_, link)| link)
    }

    /// The card a face's abilities are printed on, as linked abilities know it (CR 607.1, 607.1b): a transforming
    /// double-faced card for either face, a Room for either door, any other card itself.
    pub fn linked_card(&self, id: CardId) -> CardId {
        self.wholes.get(id.0 as usize).copied().flatten().unwrap_or(id)
    }

    /// An ability `source` has from the text it has now, as linked abilities know it (CR 607.1, 607.5; `Query::linked_to`):
    /// the definition it has (`current`: a copy's, the face up), read as a whole card (`linked_card`), acquired with that
    /// text (`GameState::copy_acquired`).
    pub fn linked_to(&self, s: &GameState, source: ObjectId) -> Linked {
        let text = self.linked_card(self.current(s.obj(source)));
        Linked { object: source, text, acquired: s.copy_acquired(source, text) }
    }

    /// The face of a card that shows when it is transformed (CR 712.6d), or the card itself when it has no back.
    pub fn face(&self, id: CardId, transformed: bool) -> CardId {
        if transformed { self.backs[id.0 as usize].unwrap_or(id) } else { id }
    }

    /// The first card of a name, in the order the registry gave (a card's own definition before the Aura face it has while
    /// bestowed, which shares its name). A card's definition (`CardDef::oracle`, a dungeon) comes before a token's that
    /// has its name (Ajani Resolute's token named Ajani's Pridemate): a name finds a token only where no card has it.
    pub fn find(&self, name: &str) -> Option<CardId> {
        let is_card = |card: &CardDef| card.oracle || !card.dungeon.is_empty();
        let first = self.cards.partition_point(|card| card.name < name);
        let same = self.cards[first..].iter().take_while(|card| card.name == name).count();
        let exact = (same > 0).then(|| (first..first + same).find(|&i| is_card(self.cards[i])).unwrap_or(first));
        let any_case = || {
            let named = |card: &&&CardDef| card.name.eq_ignore_ascii_case(name);
            self.cards.iter().position(|card| named(&card) && is_card(card)).or_else(|| self.cards.iter().position(|card| named(&card)))
        };
        exact.or_else(any_case).map(|i| CardId(i as u16))
    }

    /// What `ability`'s trigger condition says that its event can't show (`read_zone_words`).
    pub fn zone_words(&self, ability: AbilityRef) -> ZoneWords {
        if !self.zone_word_cards.get(ability.card.0 as usize).copied().unwrap_or(false) {
            return ZoneWords::default();
        }
        self.zone_words.binary_search_by_key(&ability, |&(a, _)| a).map(|at| self.zone_words[at].1).unwrap_or_default()
    }

    /// Whether the triggered ability `ability`, triggering on `event`, looks back in time (CR 603.10, `looks_back`).
    /// `seen_by_all`: for a zone change, whether every player could see its object as it moved (`looks_back`).
    #[inline]
    pub fn looks_back(&self, ability: AbilityRef, event: &Event, seen_by_all: bool) -> bool {
        match event {
            Event::ZoneChange { .. } | Event::ControlChanged { .. } => looks_back(self.zone_words(ability), event, seen_by_all),
            _ => looks_back(ZoneWords::default(), event, false),
        }
    }

    pub fn ability(&self, ability: AbilityRef) -> &'static AbilityDef {
        if ability.is_madness() {
            return &MADNESS_ABILITY;
        }
        if ability.is_rebound() {
            return &REBOUND_ABILITY;
        }
        if ability.is_miracle() {
            return &MIRACLE_ABILITY;
        }
        if ability.is_enchant() {
            return &ENCHANT_ABILITY;
        }
        let card = self.get(ability.card);
        let (list, at) = if ability.is_delayed() { (card.delayed, (ability.index - AbilityRef::DELAYED) as usize) } else { (card.abilities, ability.index as usize) };
        // An ability its card doesn't list is a card's mistake (`tests/delayed_abilities_are_listed.rs` in cantrip-cards
        // finds one); in play it is an ability that never triggers and does nothing, never a crash.
        debug_assert!(at < list.len(), "{}: no ability {} (delayed: {})", card.name, at, ability.is_delayed());
        list.get(at).unwrap_or(&NO_ABILITY)
    }

    /// The modes of the modal spell or ability a mode label names (`Label::Mode`): `u8::MAX` for the card's spell, or one of
    /// its abilities - a delayed or reflexive one among them (`AbilityRef::delayed`, CR 603.7, 603.12).
    pub fn modal_of(&self, ability: AbilityRef) -> Option<&'static ModalDef> {
        if ability.index == u8::MAX {
            return self.get(ability.card).modal;
        }
        match self.ability(ability) {
            AbilityDef::Activated(a) => a.modal,
            AbilityDef::Triggered(t) => t.modal,
            AbilityDef::Static(_) | AbilityDef::PlayRule(_) | AbilityDef::RegenerationBan(_) | AbilityDef::BlockAllowance(_) | AbilityDef::BandsWithOthers(_) | AbilityDef::TriggersAgain(_) | AbilityDef::GrantedWay(_) => None,
        }
    }

    /// The way of casting cards a `Grant`'s ability names: a permanent's static way, printed or given
    /// (`CardDef::permanent_way`), or a resolved ability's `lasting_ways` entry.
    pub fn way_of(&self, way: AbilityRef) -> Option<&'static GrantedWay> {
        let def = self.get(way.card);
        match way.as_lasting_way() {
            Some(k) => def.lasting_ways.get(k),
            None => def.permanent_way(way),
        }
    }

    /// The ways of paying the part of an activated ability's cost that names a choice (`ActivatedDef::cost_choice`), which
    /// `Label::AbilityExtra` names one of.
    pub fn cost_choice_of(&self, ability: AbilityRef) -> &'static [ExtraCost] {
        match self.ability(ability) {
            AbilityDef::Activated(a) => a.cost_choice,
            AbilityDef::Triggered(_) | AbilityDef::Static(_) | AbilityDef::PlayRule(_) | AbilityDef::RegenerationBan(_) | AbilityDef::BlockAllowance(_) | AbilityDef::BandsWithOthers(_) | AbilityDef::TriggersAgain(_) | AbilityDef::GrantedWay(_) => &[],
        }
    }

    /// The id a definition has in this table: for token definitions and other cards' own references.
    /// The target specs a spell cast as `def` has (`CardDef::spell_targets`): a split card with fuse is cast as itself only
    /// fused, and then has both halves' (CR 702.102b).
    pub fn spell_targets_of(&self, def: &'static CardDef) -> &'static [TargetSpec] {
        if def.fuse && def.split.is_some() {
            return self.fused_targets[self.id_of(def).0 as usize].unwrap_or(&[]);
        }
        def.spell_targets()
    }

    pub fn id_of(&self, def: &'static CardDef) -> CardId {
        CardId(self.cards.iter().position(|c| std::ptr::eq(*c, def)).expect("a definition in the table") as u16)
    }
}

/// An enchant ability (CR 702.5a) as one of an object's abilities (`AbilityRef::enchant`): a static ability that restricts
/// what the Aura can enchant - its card's `CardDef::enchant` (`AbilityRef::enchant`) or, given, `becomes_aura_enchant`
/// (`AbilityRef::enchant_given`) - read where a legal host is judged, and that generates no continuous effect
/// (it applies in no layer). Lost as every ability is (CR 613.1f).
/// What `CardTable::ability` answers for an ability its card doesn't list: one that never triggers and does nothing.
static NO_ABILITY: AbilityDef = AbilityDef::Triggered(TriggeredDef::BLANK);

pub static ENCHANT_ABILITY: AbilityDef = AbilityDef::Static(StaticDef { text: "Enchant", layer: Layer::End, own: true, ..StaticDef::BLANK });

/// Madness's linked triggered ability (CR 702.35a), the core's own: "when this card is exiled this way, its owner may
/// cast it by paying [its madness cost] rather than its mana cost; if they don't, they put it into their graveyard."
/// The card is the ability's source, in exile where the discard put it, and its cost is the card's `madness`.
pub static MADNESS_ABILITY: AbilityDef = AbilityDef::Triggered(TriggeredDef {
    text: "Madness: cast it for its madness cost or put it into your graveyard.",
    effect: madness_resolves,
    ..TriggeredDef::BLANK
});

fn madness_resolves(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let card = item.object;
    let in_exile = |g: &dyn Game| crate::game::is_live(g, card) && g.obj(card).zone.is(ZoneKind::Exile);
    // Nothing to do for a card something moved out of exile while the ability waited (CR 400.7).
    if !in_exile(g) {
        return Ok(());
    }
    let cost = g.card(g.obj(card).card).madness;
    // Nobody is asked about a card that could not be cast at all (a land, no legal target): it is simply not cast.
    if let Some(cost) = cost
        && g.could_cast_during_resolution(card)
        && matches!(g.ask(item.controller, RequestKind::May { source: card, purpose: Purpose::CastForMadness })?, Answer::Yes)
    {
        g.cast_during_resolution(card, Some(cost))?;
    }
    // "If that player doesn't, they put this card into their graveyard": still in exile means it was not cast.
    if in_exile(g) {
        let owner = g.obj(card).owner;
        g.move_to(card, Zone::graveyard(owner));
    }
    Ok(())
}

/// Miracle's linked triggered ability (CR 702.94a), the core's own: "you may cast it by paying [its miracle cost] rather
/// than its mana cost." The card is the ability's source, still in the hand it was revealed from; nobody is asked about
/// a card that could not be cast at all, and a "no", or a cast given up, leaves it where it is. The cost is that of the
/// miracle ability the card was revealed with (`Miracle::of_data`, CR 607.5): the card's own, or the one a permanent
/// gave it, which still pays though that permanent has left since (CR 113.7a).
pub static MIRACLE_ABILITY: AbilityDef = AbilityDef::Triggered(TriggeredDef {
    text: "Miracle: cast it by paying its miracle cost.",
    effect: miracle_resolves,
    ..TriggeredDef::BLANK
});

fn miracle_resolves(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let card = item.object;
    let Some(miracle) = Miracle::of_data(g, card, item.data) else { return Ok(()) };
    let named = miracle.of(g.obj(card).card);
    // Each face that could be cast, with its miracle cost and what of its reduction is left for X; one whose cost can't be
    // paid (CR 118.6) is not offered.
    let ways: Vec<(CastWay, (ManaCost, u32))> = g
        .cast_ways_during_resolution(card)
        .into_iter()
        .filter_map(|way| miracle_cost_and_x_less(g, named, way.face).map(|cost| (way, cost)))
        .collect();
    if ways.is_empty() || !matches!(g.ask(item.controller, RequestKind::May { source: card, purpose: Purpose::CastForMiracleCost(named) })?, Answer::Yes) {
        return Ok(());
    }
    // Which face is cast is chosen as it is cast (CR 709.3, 716.3, 712.6a), asked as the core asks it.
    let (way, (cost, less)) = if ways.len() == 1 {
        ways[0]
    } else {
        let ask = RequestKind::ChooseModes {
            source: card,
            modes: ways.iter().map(|(w, _)| if w.way == WAY_FUSED { Label::Fused(w.face) } else { Label::Face(w.face) }).collect(),
            eligible: (0..ways.len() as u8).collect(),
            count: 1,
            at_most: 0,
            affordable: Vec::new(),
            additional_cost: false,
            repeat: false,
            pawprints: Vec::new(),
        };
        match g.ask(item.controller, ask)? {
            Answer::Modes(chosen) => ways[chosen.first().copied().unwrap_or(0) as usize % ways.len()],
            _ => ways[0],
        }
    };
    g.cast_during_resolution_as(card, CastTerms { instead: Some(cost), less, way: Some(way.way), ..CastTerms::default() })?;
    Ok(())
}

/// Rebound's delayed triggered ability (CR 702.88a), the core's own: "at the beginning of your next upkeep, you may
/// cast this card from exile without paying its mana cost." The card is the ability's source, in exile where its
/// resolution put it. A card that could not be cast (no legal target), a "may" answered no and a cast given up all leave
/// it in exile, and it is not offered again.
pub static REBOUND_ABILITY: AbilityDef = AbilityDef::Triggered(TriggeredDef {
    text: "Rebound: you may cast this card from exile without paying its mana cost.",
    effect: rebound_resolves,
    ..TriggeredDef::BLANK
});

fn rebound_resolves(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let card = item.object;
    // Nothing to do for a card something moved out of exile while the ability waited (CR 603.7c, 400.7).
    if !crate::game::is_live(g, card) || !g.obj(card).zone.is(ZoneKind::Exile) {
        return Ok(());
    }
    if g.could_cast_during_resolution(card)
        && matches!(g.ask(item.controller, RequestKind::May { source: card, purpose: Purpose::CastFree })?, Answer::Yes)
    {
        g.cast_during_resolution(card, Some(ManaCost::ZERO))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{read_zone_words as zone_words, ZoneWords};

    /// The words read from a zone-change trigger condition (`CardTable::new`): only its condition, a list's commas included,
    /// is read, and "from anywhere other than ..." is about leaving the zones it doesn't name.
    #[test]
    fn zone_words_read_the_trigger_condition_only() {
        let w = |from_anywhere, leaves_graveyard| ZoneWords { from_anywhere, leaves_graveyard, control_lost: false };
        let lost = ZoneWords { from_anywhere: false, leaves_graveyard: false, control_lost: true };
        assert_eq!(zone_words("Whenever another card is put into a graveyard from anywhere, exile that card."), w(true, false));
        assert_eq!(zone_words("Whenever an artifact, creature, or enchantment card is put into a graveyard from anywhere, draw a card."), w(true, false));
        assert_eq!(zone_words("Whenever one or more cards leave your graveyard, put a +1/+1 counter on target creature you control."), w(false, true));
        assert_eq!(zone_words("When this creature enters, choose target permanent card in your graveyard that was put there from anywhere this turn."), w(false, false));
        assert_eq!(zone_words("When this creature enters from anywhere other than a graveyard or exile, roll a 20-sided die."), w(false, false));
        assert_eq!(zone_words("When this creature leaves the battlefield, return the exiled card to its owner's graveyard."), w(false, false));
        // CR 603.10d: losing control, or an opponent gaining control from you, but not any other gaining of control.
        assert_eq!(zone_words("When you lose control of this artifact, destroy it."), lost);
        assert_eq!(zone_words("Whenever an opponent gains control of a permanent from you, you create a Treasure token."), lost);
        assert_eq!(zone_words("Whenever you gain control of a creature, draw a card."), w(false, false));
        assert_eq!(zone_words("Whenever an opponent gains control of a permanent, you draw a card from you."), w(false, false));
        // "From you" alone is not a gain of control.
        assert_eq!(zone_words("Whenever an opponent takes a card from you, you draw a card."), w(false, false));
    }

    /// CR 609.7a: the forms Oracle text refers to its own object by, read from the words (`names_its_source`).
    #[test]
    fn a_text_names_its_source_as_oracle_words_it() {
        let named = |text: &str, names: &[&str], legendary: bool| crate::names_its_source(text, names, legendary);
        // "This" and a word for the object, or a capitalized subtype; not "this turn", "this way", "this ability".
        assert!(named("Exile this permanent at the beginning of the next end step.", &["Nova Hellkite"], false));
        assert!(named("When you do, this creature deals 2 damage to any target.", &["Dahar Master"], false));
        assert!(named("you may cast a copy of this spell from exile", &["Restoration Seminar"], false));
        assert!(named("Return this Aura to its owner's hand.", &["Probe"], false));
        assert!(named("Put a +1/+1 counter on this Vehicle's target.", &["Probe"], false));
        assert!(!named("Draw a card at the beginning of the next turn's upkeep if this ability resolved this turn.", &["Probe"], false));
        assert!(!named("Return that card to the battlefield under its owner's control at the beginning of the next end step.", &["Flickerwisp"], false));
        // The card's name or a face's; not a name after "named", nor the name inside another word.
        assert!(named("When you do, Ill-Timed Explosion deals X damage to each creature.", &["Ill-Timed Explosion"], false));
        assert!(named("If a permanent dealt damage by Torch the Tower would die this turn, exile it instead.", &["Torch the Tower"], false));
        assert!(named("Transform Aang.", &["Aang, at the Crossroads", "Aang, Destined Savior"], true));
        assert!(!named("Search your library for a card named Fog.", &["Fog"], false));
        assert!(!named("Prevent all combat damage that would be dealt this turn.", &["Fog"], false));
        assert!(!named("Create a Fogbank token.", &["Fog"], false));
        // A legendary card's short name: a run of its name's words, not a stop word nor a creature type alone.
        assert!(named("At the beginning of your next end step, Dragonhawk deals 2 damage to each opponent.", &["Dragonhawk, Fate's Tempest"], true));
        assert!(named("When you do, General Traag deals 4 damage to target creature.", &["General Traag, Heart of Stone"], true));
        assert!(named("When you do, Minsc & Boo deals X damage to any target.", &["Minsc & Boo, Timeless Heroes"], true));
        assert!(named("Whenever Lieutenant Sulu becomes tapped, he explores.", &["Lieutenant Hikaru Sulu"], true));
        assert!(named("Copy that spell if its mana value is at most Loki's power.", &["Loki Laufeyson"], true));
        assert!(named("When Dr. McCoy enters, choose one.", &["Dr. Leonard \"Bones\" McCoy"], true));
        assert!(named("Whenever Captain Kirk enters or attacks, choose one.", &["Captain James T. Kirk"], true));
        assert!(!named("Create a 1/1 red Goblin creature token.", &["Goblin Warchief Rex"], true));
        assert!(!named("Each Goblin you control gets +1/+0.", &["Krenko of the Goblins"], true));
        // Not another object's name that shares a word, nor a token's.
        assert!(!named("Partner with Jacob Frye", &["Evie Frye"], true));
        assert!(!named("Attach Sword of Kaldra to it.", &["Shield of Kaldra"], true));
        assert!(!named("At the beginning of your upkeep, you may create Boo, a legendary 1/1 red Hamster creature token.", &["Minsc & Boo, Timeless Heroes"], true));
        assert!(!named("Create X Mutagen tokens.", &["Mutagen Man, Living Ooze"], true));
        // A personal pronoun on a legendary card, which Oracle uses for the character itself; not a player's "he or she".
        assert!(named("When you do, he deals damage equal to the number of +1/+1 counters on him to any other target.", &["Red Hulk"], true));
        assert!(named("Return her to the battlefield transformed.", &["Tamiyo, Inquisitive Student"], true));
        assert!(!named("If that permanent was a Liliana planeswalker, her controller loses 3 life.", &["Liliana's Defeat"], false));
        assert!(!named("Target player discards a card of his or her choice.", &["Probe Legend"], true));
        // "It" alone is the object the text named before (the waiting ability's subject), never read as its source; quoted
        // abilities and reminder text are left out.
        assert!(!named("Return it to its owner's hand.", &["Kolaghan Skirmisher"], false));
        assert!(!named("Target creature gains \"When this creature dies, draw a card.\"", &["Probe"], false));
        assert!(!named("Ward {1} (Whenever this creature becomes the target of a spell or ability an opponent controls, counter it.)", &["Probe"], false));
    }
}

/// Whether neither an object's copiable values (`copy`) nor any of its merged components' (`sources`) has an exception
/// that adds an ability or a text (CR 707.9b): its texts are its own card and its components' cards, nothing more.
#[inline]
fn no_exception_texts(copy: Option<&Copiable>, sources: &[Copiable]) -> bool {
    copy.is_none_or(|c| c.extra_abilities[0].instances == 0) && sources.iter().all(|v| v.extra_abilities[0].instances == 0)
}

/// `CardTable::texts`: an object's own and components' texts (`Own`), or those followed by the texts its copiable values'
/// exceptions add (`Excepted`), so an object with none walks no more than its own.
enum Texts<A, B> {
    Own(A),
    Excepted(B),
}

impl<T, A: Iterator<Item = T>, B: Iterator<Item = T>> Iterator for Texts<A, B> {
    type Item = T;

    #[inline]
    fn next(&mut self) -> Option<T> {
        match self {
            Texts::Own(a) => a.next(),
            Texts::Excepted(b) => b.next(),
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        match self {
            Texts::Own(a) => a.size_hint(),
            Texts::Excepted(b) => b.size_hint(),
        }
    }

    #[inline]
    fn fold<Acc, F: FnMut(Acc, T) -> Acc>(self, init: Acc, f: F) -> Acc {
        match self {
            Texts::Own(a) => a.fold(init, f),
            Texts::Excepted(b) => b.fold(init, f),
        }
    }
}

#[cfg(test)]
mod text_walk_tests {
    use super::*;

    static TOP: CardDef = CardDef { name: "Walk Test Top", ..CardDef::BLANK };
    static LOWER: CardDef = CardDef { name: "Walk Test Lower", ..CardDef::BLANK };
    static LOWER_TEXT: CardDef = CardDef { name: "Walk Test Lower Text", ..CardDef::BLANK };
    static TOP_TEXT: CardDef = CardDef { name: "Walk Test Top Text", ..CardDef::BLANK };

    /// The plain walks (`texts`, `texts_linked`, `link_of_text`), which skip the exclusion bookkeeping for an object with no
    /// exception text anywhere, are exactly the full walk without its exclusions (CR 707.2, 707.9b, 702.140e) for each shape
    /// of copiable values: none, a merged permanent, a component with an exception text of its own, and exception texts on
    /// the top as well.
    #[test]
    fn the_plain_text_walks_are_the_full_walk_without_its_exclusions() {
        let cards: &'static CardTable = Box::leak(Box::new(CardTable::new([&TOP, &LOWER, &LOWER_TEXT, &TOP_TEXT])));
        let [top, lower, lower_text, top_text] = [&TOP, &LOWER, &LOWER_TEXT, &TOP_TEXT].map(|d| cards.id_of(d));
        let mut s = GameState::new(2, 1);
        let id = s.push_obj(Obj::new(top, PlayerId(0), Zone::BATTLEFIELD));
        let check = |s: &GameState, want: &[CardId]| {
            let full: Vec<(CardId, Option<Linked>)> = cards.texts_linked_with_exclusions(s, id).map(|(c, l, _)| (c, l)).collect();
            assert_eq!(full.iter().map(|&(c, _)| c).collect::<Vec<_>>(), want);
            assert_eq!(cards.texts(s, s.obj(id)).collect::<Vec<_>>(), want);
            assert_eq!(cards.texts_linked(s, id).collect::<Vec<_>>(), full);
            for &(card, link) in &full {
                assert_eq!(cards.link_of_text(s, id, card), link, "{card:?}");
            }
        };
        check(&s, &[top]);
        s.update_obj(id, |o| o.copy = Some(Copiable::of(top).with_text(top_text)));
        check(&s, &[top, top_text]);
        let merged = s.merged_sources_push(&[Copiable::of(lower)]);
        s.update_obj(id, |o| o.copy = Some(Copiable { merged, ..Copiable::of(top) }));
        check(&s, &[top, lower]);
        let merged = s.merged_sources_push(&[Copiable::of(lower).with_text(lower_text)]);
        s.update_obj(id, |o| o.copy = Some(Copiable { merged, ..Copiable::of(top) }));
        check(&s, &[top, lower, lower_text]);
        s.update_obj(id, |o| o.copy = Some(Copiable { merged, ..Copiable::of(top).with_text(top_text) }));
        check(&s, &[top, lower, lower_text, top_text]);
    }
}

#[cfg(test)]
mod one_ability_tests {
    use super::*;

    fn always(_: &dyn Query, _: &Asker) -> bool {
        true
    }
    fn no_cost(_: &dyn Query, _: &Asker, _: ObjectId, _: PlayerId) -> Option<Cost> {
        None
    }
    const fn way(text: &'static str) -> GrantedWay {
        GrantedWay { text, cost: no_cost, ..GrantedWay::CAST }
    }

    /// Play rules under one `PlayRule::While` are one printed ability, those under another are another, and one under none is its
    /// own; ways of casting are one by their text.
    static CARD: CardDef = CardDef {
        name: "One Ability Test",
        play_rules: &[
            PlayRule::LookAtLibraryTop,
            PlayRule::While(always, &[PlayRule::LibraryTopLands, PlayRule::LandsFromGraveyard]),
            PlayRule::While(always, &[PlayRule::LibraryTopLands, PlayRule::LibraryTop]),
            PlayRule::LibraryTopLands,
        ],
        granted_ways: &[way("a"), way("a"), way("b")],
        ..CardDef::BLANK
    };

    fn groups(named: fn(CardId, usize) -> AbilityRef, n: usize) -> Vec<usize> {
        let ability = |k| named(CardId(1), k);
        (0..n).map(|k| (0..n).find(|&first| CARD.one_ability(ability(first), ability(k))).expect("each is its own")).collect()
    }

    #[test]
    fn entries_of_one_printed_ability_are_one_ability() {
        assert_eq!(groups(AbilityRef::play_rule, 6), [0, 1, 1, 3, 3, 5]);
        assert_eq!(groups(AbilityRef::granted_way, 3), [0, 0, 2]);
        assert!(!CARD.one_ability(AbilityRef::granted_way(CardId(1), 1), AbilityRef::play_rule(CardId(1), 1)));
        assert!(!CARD.one_ability(AbilityRef::spell_alternative(CardId(1), 0), AbilityRef::spell_alternative(CardId(1), 1)));
    }
}
